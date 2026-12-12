//! The rules of the update feature: which kind of copy is running, how the snapshot the page sees
//! changes, what updates.json holds, and what to show after an update. A port of
//! src/main/update-model.ts; the shapes are `UpdateState` and friends in src/shared/api.ts.

use super::releases::{read_release, release_page_url, sort_releases, GitHubRelease};
use super::version::{compare_versions, is_newer_version, is_prerelease, parse_version, plain_version, plain_version_value};
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::sync::LazyLock;

/// How long after the page has loaded the first automatic check runs.
pub const FIRST_CHECK_DELAY_MS: u64 = 12_000;
pub const CHECK_INTERVAL_MS: i64 = 6 * 60 * 60 * 1000;
/// How often the clock is looked at to see whether a check is due. A sleeping laptop stops timers, not the clock.
pub const CHECK_POLL_MS: u64 = 15 * 60 * 1000;
/// The changelog never lists more releases than this.
pub const MAX_NOTES: usize = 20;
pub const MAX_UPDATES_BYTES: usize = 2 * 1024 * 1024;
/// 0.1.0 had no updater, so it never wrote updates.json.
pub const LAST_VERSION_WITHOUT_UPDATER: &str = "0.1.0";
const MAX_CACHED_RELEASES: usize = 100;
const STORED_VERSION: u32 = 1;
/// How much of a damaged updates.json is searched for the switch: `serialize_stored_updates` writes it second.
pub const RESCUE_SCAN_LENGTH: usize = 512;

// ── The shapes the page reads (src/shared/api.ts) ────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateMode {
    Auto,
    Manual,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdatePhase {
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
    Installing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateErrorKind {
    Offline,
    NotReady,
    RateLimited,
    Corrupt,
    Disk,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum During {
    Check,
    Download,
    Install,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseNote {
    pub version: String,
    pub name: String,
    pub published_at: Option<String>,
    pub url: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOffer {
    pub version: String,
    pub url: String,
    pub notes: Vec<ReleaseNote>,
    pub announced: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgress {
    pub percent: f64,
    pub transferred: f64,
    pub total: f64,
    pub bytes_per_second: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateError {
    pub kind: UpdateErrorKind,
    pub during: During,
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct WhatsNew {
    pub version: String,
    pub from: Option<String>,
    pub url: String,
    pub notes: Vec<ReleaseNote>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub mode: UpdateMode,
    pub current_version: String,
    pub auto_check: bool,
    pub phase: UpdatePhase,
    pub last_checked_at: Option<i64>,
    pub offer: Option<UpdateOffer>,
    pub progress: Option<UpdateProgress>,
    pub error: Option<UpdateError>,
    pub whats_new: Option<WhatsNew>,
}

// ── Which kind of copy is this ───────────────────────────────────────────────

pub struct ModeInput {
    /// PELAGIX_SMOKE=1: a boot test, which must not touch the network or the disk.
    pub smoke: bool,
    pub windows: bool,
    /// A built app, as opposed to `tauri dev` with its dev server.
    pub packaged: bool,
    /// Built as the single-file portable copy (the `portable` feature).
    pub portable: bool,
    /// The setup exe's uninstaller sits beside the running exe.
    pub installed: bool,
    /// The updater has a public key and an update address this build accepts (manifest.rs).
    pub updater_configured: bool,
}

/// Only a copy the setup exe installed downloads and installs by itself (`auto`), as in the
/// Electron build: running the setup from anywhere else would install a second copy somewhere
/// else. The portable exe, and an exe run straight from a build folder, check and show the notes,
/// and the new version is downloaded by hand from the release page (`manual`).
pub fn detect_update_mode(input: &ModeInput) -> UpdateMode {
    if input.smoke || !input.windows || !input.packaged {
        UpdateMode::Off
    } else if input.portable || !input.installed || !input.updater_configured {
        UpdateMode::Manual
    } else {
        UpdateMode::Auto
    }
}

/// Where the setup exe puts its uninstaller: `uninstall.exe` beside the app (Tauri's NSIS template).
pub fn uninstaller_path(exe: &std::path::Path) -> std::path::PathBuf {
    exe.with_file_name("uninstall.exe")
}

// ── Download progress ────────────────────────────────────────────────────────

/// At most one progress snapshot per this many milliseconds.
pub const PROGRESS_INTERVAL_MS: i64 = 250;
/// A setup exe is about 10 MB. A download that passes this is not one, and is stopped.
pub const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;

/// The progress the page shows, from what has arrived so far, the size the server announced (if
/// any) and the time since the download began. Never more than 100%, never a speed out of nothing.
pub fn progress_of(transferred: u64, total: Option<u64>, elapsed_ms: u64) -> UpdateProgress {
    let total = total.unwrap_or(0);
    let percent = if total > 0 { (transferred as f64 / total as f64 * 100.0).min(100.0) } else { 0.0 };
    let bytes_per_second = if elapsed_ms > 0 { transferred as f64 * 1000.0 / elapsed_ms as f64 } else { 0.0 };
    UpdateProgress { percent, transferred: transferred as f64, total: total as f64, bytes_per_second }
}

/// Lets the first report through, then at most one per interval.
#[derive(Debug, Default)]
pub struct ProgressGate {
    last: Option<i64>,
}

impl ProgressGate {
    /// True when a report arriving at `now` should be passed on.
    pub fn pass(&mut self, now: i64) -> bool {
        if let Some(last) = self.last {
            if now >= last && now - last < PROGRESS_INTERVAL_MS {
                return false;
            }
        }
        self.last = Some(now);
        true
    }
}

// ── The snapshot and how it changes ──────────────────────────────────────────

pub fn initial_update_state(mode: UpdateMode, current_version: &str) -> UpdateState {
    UpdateState {
        mode,
        current_version: current_version.to_string(),
        // Nothing checks by itself in mode `off`, so the switch reads as off there.
        auto_check: mode != UpdateMode::Off,
        phase: UpdatePhase::Idle,
        last_checked_at: None,
        offer: None,
        progress: None,
        error: None,
        whats_new: None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum UpdateEvent {
    /// What updates.json held when the app started.
    Restored { auto_check: bool, last_checked_at: Option<i64>, whats_new: Option<WhatsNew> },
    /// A check begins, or the user joins one that is already running.
    CheckStarted { manual: bool },
    CheckSucceeded { offer: Option<UpdateOffer>, at: i64 },
    CheckFailed { manual: bool, kind: UpdateErrorKind, at: i64 },
    DownloadStarted,
    DownloadProgress { progress: UpdateProgress },
    DownloadSucceeded,
    DownloadFailed { kind: UpdateErrorKind, at: i64 },
    DownloadCancelled,
    InstallStarted,
    InstallFailed { kind: UpdateErrorKind, at: i64 },
    /// An earlier run started the installer of `version`, and this is still the old version.
    InstallUnfinished { version: String, at: i64 },
    AutoCheckSet { enabled: bool },
    Announced { version: String },
    WhatsNewSet { whats_new: Option<WhatsNew> },
}

const ZERO_PROGRESS: UpdateProgress = UpdateProgress { percent: 0.0, transferred: 0.0, total: 0.0, bytes_per_second: 0.0 };

/// The next snapshot, or None when the event does not fit the current phase (a late progress
/// report, a second "download finished") or changes nothing: callers then skip the push.
pub fn reduce_update(state: &UpdateState, event: &UpdateEvent) -> Option<UpdateState> {
    use UpdatePhase::*;
    let mut next = state.clone();
    match event {
        UpdateEvent::Restored { auto_check, last_checked_at, whats_new } => {
            if state.auto_check == *auto_check && state.last_checked_at == *last_checked_at && state.whats_new.is_none() && whats_new.is_none() {
                return None;
            }
            next.auto_check = *auto_check;
            next.last_checked_at = *last_checked_at;
            next.whats_new = whats_new.clone();
        }
        UpdateEvent::CheckStarted { manual } => {
            let starting = matches!(state.phase, Idle | Available);
            if !starting && state.phase != Checking {
                return None;
            }
            // Only a step the user asked for clears what the last one left behind.
            let error = if *manual { None } else { state.error.clone() };
            if !starting && error == state.error {
                return None;
            }
            next.phase = Checking;
            next.error = error;
        }
        UpdateEvent::CheckSucceeded { offer, at } => {
            if state.phase != Checking {
                return None;
            }
            // A failed download or install is about one version. The page shows it under whatever
            // is on offer, so it only stays while that is still the same version.
            let same_offer = matches!((&state.offer, offer), (Some(a), Some(b)) if a.version == b.version);
            next.phase = if offer.is_some() { Available } else { Idle };
            next.offer = offer.clone();
            next.last_checked_at = Some(*at);
            // "Could not check" next to a fresh "last checked" would contradict itself.
            next.error = state.error.clone().filter(|e| e.during != During::Check && same_offer);
        }
        UpdateEvent::CheckFailed { manual, kind, at } => {
            if state.phase != Checking {
                return None;
            }
            // A known offer survives a failed check; last_checked_at only moves when GitHub answered.
            next.phase = if state.offer.is_some() { Available } else { Idle };
            // A check the app started by itself fails silently.
            if *manual {
                next.error = Some(UpdateError { kind: *kind, during: During::Check, at: *at });
            }
        }
        UpdateEvent::DownloadStarted => {
            if state.phase != Available || state.offer.is_none() {
                return None;
            }
            next.phase = Downloading;
            next.progress = Some(ZERO_PROGRESS);
            next.error = None;
        }
        UpdateEvent::DownloadProgress { progress } => {
            if state.phase != Downloading {
                return None;
            }
            next.progress = Some(progress.clone());
        }
        UpdateEvent::DownloadSucceeded => {
            if state.phase != Downloading {
                return None;
            }
            next.phase = Ready;
            next.progress = None;
        }
        UpdateEvent::DownloadFailed { kind, at } => {
            if state.phase != Downloading {
                return None;
            }
            next.phase = Available;
            next.progress = None;
            next.error = Some(UpdateError { kind: *kind, during: During::Download, at: *at });
        }
        UpdateEvent::DownloadCancelled => {
            if state.phase != Downloading {
                return None;
            }
            next.phase = Available;
            next.progress = None;
        }
        UpdateEvent::InstallStarted => {
            if state.phase != Ready {
                return None;
            }
            next.phase = Installing;
            next.error = None;
        }
        UpdateEvent::InstallFailed { kind, at } => {
            if state.phase != Installing {
                return None;
            }
            // Back to `available`, not `ready`: the installer could not be started, so it is fetched or verified again.
            next.phase = Available;
            next.error = Some(UpdateError { kind: *kind, during: During::Install, at: *at });
        }
        UpdateEvent::InstallUnfinished { version, at } => {
            if state.phase != Available || state.offer.as_ref().is_none_or(|o| &o.version != version) {
                return None;
            }
            next.error = Some(UpdateError { kind: UpdateErrorKind::Unknown, during: During::Install, at: *at });
        }
        UpdateEvent::AutoCheckSet { enabled } => {
            if state.auto_check == *enabled {
                return None;
            }
            next.auto_check = *enabled;
        }
        UpdateEvent::Announced { version } => {
            let offer = next.offer.as_mut()?;
            if &offer.version != version || offer.announced {
                return None;
            }
            offer.announced = true;
        }
        UpdateEvent::WhatsNewSet { whats_new } => {
            if state.whats_new.is_none() && whats_new.is_none() {
                return None;
            }
            next.whats_new = whats_new.clone();
        }
    }
    Some(next)
}

/// Whether the app should start a check by itself now. `last_attempt_at` is the last check of this launch, of either kind.
pub fn is_auto_check_due(auto_check: bool, phase: UpdatePhase, last_attempt_at: Option<i64>, now: i64) -> bool {
    if !auto_check {
        return false;
    }
    // Never while a check, a download or an install is under way, and not once an installer is waiting.
    if !matches!(phase, UpdatePhase::Idle | UpdatePhase::Available) {
        return false;
    }
    let Some(last) = last_attempt_at else { return true };
    let since = now - last;
    // A clock that was set back must not silence the checks.
    since < 0 || since >= CHECK_INTERVAL_MS
}

// ── Release notes ────────────────────────────────────────────────────────────

pub fn to_release_note(release: &GitHubRelease) -> ReleaseNote {
    ReleaseNote {
        version: release.version.clone(),
        name: release.name.clone(),
        published_at: release.published_at.clone(),
        url: release_page_url(&release.tag),
        body: release.body.clone(),
    }
}

/// The page of `version`: under its real tag when `releases` knows it, under the usual "v" tag otherwise.
pub fn version_page_url(version: &str, releases: &[GitHubRelease]) -> String {
    match releases.iter().find(|r| r.version == version) {
        Some(known) => release_page_url(&known.tag),
        None => release_page_url(&format!("v{version}")),
    }
}

pub fn holds_version(releases: &[GitHubRelease], version: &str) -> bool {
    releases.iter().any(|r| r.version == version)
}

/// The releases whose notes describe the step from `from_exclusive` to `to_inclusive`, newest
/// first: every release with from < version <= to, or the target alone when the old version is
/// not known. Prereleases in between are left out unless the target is one. Empty unless the
/// list holds the target itself: older notes without the newest would mislead.
pub fn select_notes(releases: &[GitHubRelease], from_exclusive: Option<&str>, to_inclusive: &str, limit: usize) -> Vec<GitHubRelease> {
    let Some(to) = parse_version(to_inclusive) else { return Vec::new() };
    let from = match from_exclusive {
        None => None,
        Some(raw) => match parse_version(raw) {
            Some(from) if compare_versions(&to, &from) == Ordering::Greater => Some(from),
            _ => return Vec::new(),
        },
    };
    let allow_pre = is_prerelease(&to);
    let mut picked = Vec::new();
    for release in sort_releases(releases) {
        let Some(version) = parse_version(&release.tag) else { continue };
        let to_target = compare_versions(&version, &to);
        if to_target == Ordering::Greater {
            continue;
        }
        if to_target == Ordering::Less && from.as_ref().is_none_or(|from| compare_versions(&version, from) != Ordering::Greater) {
            continue;
        }
        if to_target == Ordering::Less && release.prerelease && !allow_pre {
            continue;
        }
        picked.push(release);
    }
    if picked.first().map(|r| r.version.clone()) != plain_version(to_inclusive) {
        return Vec::new();
    }
    picked.truncate(limit);
    picked
}

/// The notes the release build wrote into latest.json, as a last resort when GitHub's own cannot
/// be had. HTML is never used (nothing renders it), and neither is an empty text.
pub fn embedded_note(version: &str, notes: Option<&str>) -> Option<GitHubRelease> {
    let text = notes?;
    let start = text.trim_start();
    if start.is_empty() || start.starts_with('<') {
        return None;
    }
    read_release(&json!(format!("v{version}")), &json!(""), &json!(text), &Value::Null, &json!(false)).filter(|r| r.version == version)
}

pub fn to_offer(version: &str, notes: &[GitHubRelease], tag_hint: &Value, announced_version: Option<&str>) -> UpdateOffer {
    let hinted = read_release(tag_hint, &json!(""), &json!(""), &Value::Null, &json!(false));
    let mut known = notes.to_vec();
    known.extend(hinted);
    UpdateOffer {
        version: version.to_string(),
        url: version_page_url(version, &known),
        notes: notes.iter().map(to_release_note).collect(),
        announced: announced_version == Some(version),
    }
}

// ── updates.json ─────────────────────────────────────────────────────────────

/// Notes kept for the What's-new window: `whats_new` once it is due, `pending_notes` before an install.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredNotes {
    pub version: String,
    pub from: Option<String>,
    pub notes: Vec<GitHubRelease>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCache {
    pub fetched_at: i64,
    /// Newest first.
    pub releases: Vec<GitHubRelease>,
}

/// Everything updates.json holds. Per computer, never part of the save.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredUpdates {
    pub auto_check: bool,
    pub last_checked_at: Option<i64>,
    /// The version the check at `last_checked_at` offered; None when it found nothing newer.
    pub offered_version: Option<String>,
    /// The highest version that has run from this data folder.
    pub last_run_version: Option<String>,
    /// The offered version the changelog window has already opened for by itself.
    pub announced_version: Option<String>,
    /// No request to api.github.com before this time (epoch milliseconds).
    pub rate_limited_until: Option<i64>,
    pub whats_new: Option<StoredNotes>,
    pub pending_notes: Option<StoredNotes>,
    pub cache: Option<StoredCache>,
}

impl Default for StoredUpdates {
    fn default() -> Self {
        StoredUpdates {
            auto_check: true,
            last_checked_at: None,
            offered_version: None,
            last_run_version: None,
            announced_version: None,
            rate_limited_until: None,
            whats_new: None,
            pending_notes: None,
            cache: None,
        }
    }
}

const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn timestamp(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    if let Some(n) = value.as_u64() {
        return (n as f64 <= MAX_SAFE_INTEGER).then_some(n as i64);
    }
    let f = value.as_f64()?;
    (f.is_finite() && f.fract() == 0.0 && (0.0..=MAX_SAFE_INTEGER).contains(&f)).then_some(f as i64)
}

fn parse_releases(value: Option<&Value>, max: usize) -> Vec<GitHubRelease> {
    let Some(list) = value.and_then(Value::as_array) else { return Vec::new() };
    let mut out = Vec::new();
    for raw in list.iter().take(max) {
        let Some(object) = raw.as_object() else { continue };
        let field = |key: &str| object.get(key).unwrap_or(&Value::Null);
        if let Some(release) = read_release(field("tag"), field("name"), field("body"), field("publishedAt"), field("prerelease")) {
            out.push(release);
        }
    }
    sort_releases(&out)
}

fn parse_notes(value: Option<&Value>) -> Option<StoredNotes> {
    let object = value?.as_object()?;
    let version = plain_version_value(object.get("version")?)?;
    let from = object.get("from").and_then(plain_version_value).filter(|from| is_newer_version(&version, from));
    Some(StoredNotes { version, from, notes: parse_releases(object.get("notes"), MAX_NOTES) })
}

fn parse_cache(value: Option<&Value>) -> Option<StoredCache> {
    let object = value?.as_object()?;
    let releases = parse_releases(object.get("releases"), MAX_CACHED_RELEASES);
    (!releases.is_empty()).then(|| StoredCache { fetched_at: timestamp(object.get("fetchedAt")).unwrap_or(0), releases })
}

/// Reads the parsed JSON of updates.json. Tolerant field by field: whatever is missing, of the
/// wrong type or not a version falls back to its default, and nothing in the file is trusted
/// further than the same checks a GitHub response gets.
pub fn parse_stored_updates(raw: &Value) -> StoredUpdates {
    let defaults = StoredUpdates::default();
    let Some(object) = raw.as_object() else { return defaults };
    let version = |key: &str| object.get(key).and_then(plain_version_value);
    StoredUpdates {
        auto_check: object.get("autoCheck").and_then(Value::as_bool).unwrap_or(defaults.auto_check),
        last_checked_at: timestamp(object.get("lastCheckedAt")),
        offered_version: version("offeredVersion"),
        last_run_version: version("lastRunVersion"),
        announced_version: version("announcedVersion"),
        rate_limited_until: timestamp(object.get("rateLimitedUntil")),
        whats_new: parse_notes(object.get("whatsNew")),
        pending_notes: parse_notes(object.get("pendingNotes")),
        cache: parse_cache(object.get("cache")),
    }
}

static SWITCHED_OFF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""autoCheck"\s*:\s*false\b"#).unwrap());

/// What can still be told from an updates.json that no longer parses: whether automatic checks
/// were switched off. That is the one thing in the file the user decided. `head` is the start of
/// the file's text.
pub fn rescue_stored_updates(head: &str) -> StoredUpdates {
    let scanned: String = head.chars().take(RESCUE_SCAN_LENGTH).collect();
    StoredUpdates { auto_check: !SWITCHED_OFF.is_match(&scanned), ..StoredUpdates::default() }
}

fn without_notes(record: &Option<StoredNotes>) -> Option<StoredNotes> {
    record.as_ref().map(|r| StoredNotes { notes: Vec::new(), ..r.clone() })
}

/// The text of updates.json, never larger than `MAX_UPDATES_BYTES`. When it would be, the release
/// cache goes first (it can be fetched again), then the saved notes (the release page has them).
pub fn serialize_stored_updates(data: &StoredUpdates) -> String {
    let write = |d: &StoredUpdates| {
        json!({
            "v": STORED_VERSION,
            "autoCheck": d.auto_check,
            "lastCheckedAt": d.last_checked_at,
            "offeredVersion": d.offered_version,
            "lastRunVersion": d.last_run_version,
            "announcedVersion": d.announced_version,
            "rateLimitedUntil": d.rate_limited_until,
            "whatsNew": d.whats_new,
            "pendingNotes": d.pending_notes,
            "cache": d.cache,
        })
        .to_string()
    };
    let full = write(data);
    if full.len() <= MAX_UPDATES_BYTES {
        return full;
    }
    let without_cache = StoredUpdates { cache: None, ..data.clone() };
    let text = write(&without_cache);
    if text.len() <= MAX_UPDATES_BYTES {
        return text;
    }
    write(&StoredUpdates { whats_new: without_notes(&data.whats_new), pending_notes: without_notes(&data.pending_notes), ..without_cache })
}

// ── What's new ───────────────────────────────────────────────────────────────

pub struct WhatsNewInput<'a> {
    pub running: &'a str,
    /// Whether updates.json was there when the app started.
    pub had_updates_file: bool,
    /// Whether save.json was there when the app started, before the page could write one.
    pub had_save_file: bool,
    pub stored: &'a StoredUpdates,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WhatsNewDecision {
    /// What updates.json should hold from now on.
    pub stored: StoredUpdates,
    /// True when `stored` differs from what was read and has to be written.
    pub changed: bool,
    /// Notes that can be shown at once.
    pub show: Option<StoredNotes>,
    /// True when `stored.whats_new` is for this version but has no notes yet.
    pub fetch: bool,
}

/// Decides, once per launch, whether this is the first run after an update and what to show for
/// it. The rules are those of update-model.ts' `decideWhatsNew`.
pub fn decide_whats_new(input: &WhatsNewInput) -> WhatsNewDecision {
    let stored = input.stored;
    let unchanged = WhatsNewDecision { stored: stored.clone(), changed: false, show: None, fetch: false };
    let Some(version) = plain_version(input.running) else { return unchanged };

    let before: Option<String> = if input.had_updates_file {
        stored.last_run_version.clone()
    } else if input.had_save_file {
        Some(LAST_VERSION_WITHOUT_UPDATER.to_string())
    } else {
        None
    };
    let updated = before.as_deref().is_some_and(|b| is_newer_version(&version, b));

    let mut whats_new = stored.whats_new.clone();
    let mut whats_new_replaced = false;
    let mut pending = stored.pending_notes.clone();
    if pending.as_ref().is_some_and(|p| p.version == version) {
        whats_new = pending.take();
        whats_new_replaced = true;
    } else if updated {
        whats_new = Some(StoredNotes { version: version.clone(), from: before, notes: Vec::new() });
        whats_new_replaced = true;
    }
    // Notes for a version this copy has reached or passed some other way will never be wanted.
    if pending.as_ref().is_some_and(|p| !is_newer_version(&p.version, &version)) {
        pending = None;
    }
    if whats_new.as_ref().is_some_and(|w| is_newer_version(&version, &w.version)) {
        whats_new = None;
        whats_new_replaced = true;
    }

    let last_run_version = match &stored.last_run_version {
        Some(last) if !is_newer_version(&version, last) => last.clone(),
        _ => version.clone(),
    };
    let whats_new_changed = whats_new_replaced && !(whats_new.is_none() && stored.whats_new.is_none());
    let pending_changed = stored.pending_notes.is_some() && pending.is_none();
    let changed = whats_new_changed || pending_changed || stored.last_run_version.as_deref() != Some(last_run_version.as_str());
    let mine = whats_new.clone().filter(|w| w.version == version);
    WhatsNewDecision {
        stored: if changed { StoredUpdates { whats_new, pending_notes: pending, last_run_version: Some(last_run_version), ..stored.clone() } } else { stored.clone() },
        changed,
        show: mine.clone().filter(|m| !m.notes.is_empty()),
        fetch: mine.is_some_and(|m| m.notes.is_empty()),
    }
}

pub fn to_whats_new(record: &StoredNotes) -> WhatsNew {
    WhatsNew {
        version: record.version.clone(),
        from: record.from.clone(),
        url: version_page_url(&record.version, &record.notes),
        notes: record.notes.iter().map(to_release_note).collect(),
    }
}

#[cfg(test)]
mod tests;
