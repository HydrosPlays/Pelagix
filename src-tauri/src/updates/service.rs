//! The update feature as the rest of the app sees it: check, download, install, and the
//! What's-new notes after an update. It owns the snapshot the page reads and pushes a new one on
//! every change.
//!
//! Which version is on offer depends on the kind of copy. A copy the setup installed (mode
//! `auto`) asks the signed manifest, latest.json, which the Tauri updater can download, verify
//! and install (`ManifestCheck`, built by installer.rs). Every other copy (mode `manual`) asks
//! GitHub's API for the newest published, non-prerelease release, as electron-updater with
//! `allowPrerelease = false` had it, and the page offers the release page. The notes come from
//! the same API request in both modes; latest.json's own notes are the last resort.

use super::model::*;
use super::releases::{GitHubRelease, ReleaseFetch};
use super::store::{StoredSource, UpdateLog, UpdateStore};
use super::version::is_newer_version;
use futures_util::future::{BoxFuture, FutureExt, Shared};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::Notify;

/// After a request for the release list that GitHub answered, the next one waits at least this long.
pub const LIST_REFETCH_MIN_MS: i64 = 10 * 60 * 1000;
/// A stored "come back after" further away than this is not believed.
const MAX_RATE_LIMIT_MS: i64 = 24 * 60 * 60 * 1000;
/// When updates.json is there but cannot be opened at start-up, it is tried again after these waits.
const READ_RETRY_MS: [u64; 2] = [1500, 4000];
/// How long "Cancel" waits for a download to let go before it answers anyway.
pub const CANCEL_GRACE: Duration = Duration::from_secs(5);

// The only texts of this module that reach the page: fixed, with nothing of the failure in them.
pub const NOTHING_TO_INSTALL: &str = "There is no downloaded update to install.";
pub const INSTALL_NOT_STARTED: &str = "The update could not be started.";
const SETTING_NOT_SAVED: &str = "The setting could not be saved.";

pub type FetchReleases = Arc<dyn Fn() -> BoxFuture<'static, ReleaseFetch> + Send + Sync>;
pub type OnState = Arc<dyn Fn(&UpdateState) + Send + Sync>;
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// What a look at the signed manifest (latest.json) found.
pub enum ManifestCheck {
    /// Nothing newer than this copy.
    UpToDate,
    Newer(ManifestUpdate),
    Failed(UpdateErrorKind),
}

#[derive(Clone)]
pub struct ManifestUpdate {
    pub version: String,
    /// latest.json's `notes`: shown only when GitHub's notes cannot be had.
    pub notes: Option<String>,
    pub download: DownloadFn,
}

/// Told the size of every piece that arrives, and the size the server announced.
pub type ProgressSink = Box<dyn FnMut(u64, Option<u64>) + Send>;
/// Starts the verified setup exe, which ends the app. Returns only when it could not be started.
pub type InstallFn = Arc<dyn Fn() -> Result<(), UpdateErrorKind> + Send + Sync>;
/// Downloads the setup exe and verifies its signature. Dropping the future stops the download.
pub type DownloadFn = Arc<dyn Fn(ProgressSink) -> BoxFuture<'static, Result<InstallFn, UpdateErrorKind>> + Send + Sync>;
/// One request for latest.json. Never fails: a failure is one of the answers.
pub type CheckManifest = Arc<dyn Fn() -> BoxFuture<'static, ManifestCheck> + Send + Sync>;

pub struct ServiceDeps {
    pub mode: UpdateMode,
    pub current_version: String,
    /// Whether updates.json was there when the app started.
    pub had_updates_file: bool,
    /// Whether save.json was there when the app started, read before the page could write one.
    pub had_save_file: bool,
    pub store: UpdateStore,
    pub log: UpdateLog,
    /// One request to GitHub for the release list. Never fails.
    pub fetch_releases: FetchReleases,
    /// The signed manifest. Only a copy in mode `auto` has one, and only that copy downloads.
    pub check_manifest: Option<CheckManifest>,
    /// Returns once no save is being written. Blocks, so it is called off the async threads.
    pub save_idle: Arc<dyn Fn() + Send + Sync>,
    pub on_state: OnState,
    pub now: Clock,
}

type ListAnswer = Result<Vec<GitHubRelease>, UpdateErrorKind>;

#[derive(Clone)]
struct CheckRun {
    manual: Arc<AtomicBool>,
    done: Shared<BoxFuture<'static, ()>>,
}

#[derive(Clone)]
struct DownloadRun {
    id: u64,
    /// Told by "Cancel".
    stop: Arc<Notify>,
    /// Ends when the download has finished, failed or been cancelled.
    settled: Shared<BoxFuture<'static, ()>>,
}

struct Inner {
    state: UpdateState,
    stored: StoredUpdates,
    /// False when updates.json was there but could not be read: it may be good, so this run leaves it alone.
    writable: bool,
    last_attempt_at: Option<i64>,
    /// The last request GitHub answered, and what it said; repeated within `LIST_REFETCH_MIN_MS`.
    last_list: Option<(i64, ListAnswer)>,
    list_fetch: Option<Shared<BoxFuture<'static, ListAnswer>>>,
    check_run: Option<CheckRun>,
    started: bool,
    /// Mode `auto`: the update the last check found, which `download` fetches.
    manifest: Option<ManifestUpdate>,
    /// The releases behind `state.offer.notes`, kept for the What's-new window of the next version.
    offer_notes: Vec<GitHubRelease>,
    download_run: Option<DownloadRun>,
    /// The downloaded and verified setup exe, until it is started.
    installer: Option<InstallFn>,
    /// A version whose installer an earlier run started without the update ever arriving.
    unfinished_install: Option<String>,
    /// An install under way: a second click joins it, so the setup is never started twice.
    install_run: Option<Shared<BoxFuture<'static, Result<(), String>>>>,
}

pub struct UpdateService {
    deps: ServiceDeps,
    inner: Mutex<Inner>,
    ready: tokio::sync::OnceCell<()>,
    persist_seq: AtomicU64,
    download_seq: AtomicU64,
}

enum Next {
    WaitOut(Shared<BoxFuture<'static, ()>>),
    Join(Shared<BoxFuture<'static, ()>>),
}

impl UpdateService {
    pub fn new(deps: ServiceDeps) -> Arc<Self> {
        let state = initial_update_state(deps.mode, &deps.current_version);
        Arc::new(UpdateService {
            inner: Mutex::new(Inner {
                state,
                stored: StoredUpdates::default(),
                writable: true,
                last_attempt_at: None,
                last_list: None,
                list_fetch: None,
                check_run: None,
                started: false,
                manifest: None,
                offer_notes: Vec::new(),
                download_run: None,
                installer: None,
                unfinished_install: None,
                install_run: None,
            }),
            deps,
            ready: tokio::sync::OnceCell::new(),
            persist_seq: AtomicU64::new(0),
            download_seq: AtomicU64::new(0),
        })
    }

    fn auto(&self) -> bool {
        self.deps.mode == UpdateMode::Auto && self.deps.check_manifest.is_some()
    }

    fn off(&self) -> bool {
        self.deps.mode == UpdateMode::Off
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn now(&self) -> i64 {
        (self.deps.now)()
    }

    fn apply(&self, inner: &mut Inner, event: UpdateEvent) {
        if let Some(next) = reduce_update(&inner.state, &event) {
            inner.state = next;
            (self.deps.on_state)(&inner.state);
        }
    }

    /// Writes updates.json. Never fails: what could not be saved still holds until the app closes.
    /// False when nothing was written, for the one caller that has to say so.
    fn persist(&self) -> bool {
        let (data, seq) = {
            let inner = self.lock();
            if !inner.writable {
                return false;
            }
            (inner.stored.clone(), self.persist_seq.fetch_add(1, Ordering::SeqCst) + 1)
        };
        match self.deps.store.write(&data, seq) {
            Ok(()) => true,
            Err(err) => {
                self.deps.log.warn(&format!("could not write updates.json: {err}"));
                false
            }
        }
    }

    // ── Start-up ───────────────────────────────────────────────────────────────

    /// Settles once updates.json has been read and the What's-new decision of this launch is made.
    async fn ready(self: &Arc<Self>) {
        let me = Arc::clone(self);
        self.ready.get_or_init(|| me.restore()).await;
    }

    async fn restore(self: Arc<Self>) {
        let (mut data, mut source) = self.deps.store.read();
        for wait in READ_RETRY_MS {
            if source != StoredSource::Unreadable {
                break;
            }
            tokio::time::sleep(Duration::from_millis(wait)).await;
            (data, source) = self.deps.store.read();
        }
        let current = self.deps.current_version.clone();
        let (changed, fetch, auto_check) = {
            let mut inner = self.lock();
            inner.stored = data;
            if source == StoredSource::Unreadable {
                // The file may say that automatic checks are off, and it may be in perfect order. So this
                // run checks nothing by itself and writes nothing over it; the next start reads it again.
                inner.writable = false;
                inner.stored.auto_check = false;
                self.deps.log.warn("updates.json cannot be read: until the next start nothing is checked automatically and nothing is remembered");
            }
            let decision = decide_whats_new(&WhatsNewInput {
                running: &current,
                had_updates_file: self.deps.had_updates_file,
                had_save_file: self.deps.had_save_file,
                stored: &inner.stored,
            });
            inner.stored = decision.stored;
            // The last check of an earlier run may have offered a newer version than this copy. Its
            // time is then held back until a check of this run has answered: with nothing on offer
            // yet, the page would read "checked" as "up to date".
            let newer_known = inner.stored.offered_version.as_deref().is_some_and(|v| is_newer_version(v, &current));
            let event = UpdateEvent::Restored {
                auto_check: inner.stored.auto_check,
                last_checked_at: if newer_known { None } else { inner.stored.last_checked_at },
                whats_new: decision.show.as_ref().map(to_whats_new),
            };
            self.apply(&mut inner, event);
            // Notes are saved just before the installer is started and dropped once that version
            // runs. Still here for a newer version, they mean an earlier run started an installer
            // and the update never arrived: it was cancelled or broke off. Nothing could tell the
            // user at the time, because the app had already closed.
            if self.auto() {
                if let Some(version) = inner.stored.pending_notes.as_ref().map(|p| p.version.clone()) {
                    self.deps.log.warn(&format!("an earlier run started the installer of {version}, and this is still {current}"));
                    inner.unfinished_install = Some(version);
                }
            }
            (decision.changed, decision.fetch, inner.stored.auto_check)
        };
        if changed {
            self.persist();
        }
        if fetch {
            let me = Arc::clone(&self);
            tokio::spawn(async move { me.fill_whats_new(auto_check).await });
        }
    }

    // ── The release list ───────────────────────────────────────────────────────

    /// One request for the release list, shared by everyone who asks while it runs.
    fn fetch_list(self: &Arc<Self>) -> Shared<BoxFuture<'static, ListAnswer>> {
        let mut inner = self.lock();
        if let Some(running) = &inner.list_fetch {
            return running.clone();
        }
        let at = self.now();
        if let Some(until) = inner.stored.rate_limited_until {
            if at < until && until - at <= MAX_RATE_LIMIT_MS {
                return futures_util::future::ready(Err(UpdateErrorKind::RateLimited)).boxed().shared();
            }
        }
        // Repeated "Check for updates" clicks must not turn into repeated requests against GitHub's hourly allowance.
        if let Some((last, answer)) = &inner.last_list {
            if at >= *last && at - last < LIST_REFETCH_MIN_MS {
                return futures_util::future::ready(answer.clone()).boxed().shared();
            }
        }
        let me = Arc::clone(self);
        let run = async move {
            let result = (me.deps.fetch_releases)().await;
            let at = me.now();
            let (answer, write) = {
                let mut inner = me.lock();
                let outcome = match result {
                    ReleaseFetch::Ok(releases) => {
                        inner.stored.rate_limited_until = None;
                        if !releases.is_empty() {
                            inner.stored.cache = Some(StoredCache { fetched_at: at, releases: releases.clone() });
                        }
                        (Ok(releases), true)
                    }
                    ReleaseFetch::RateLimited { retry_at } => {
                        inner.stored.rate_limited_until = Some(retry_at);
                        (Err(UpdateErrorKind::RateLimited), true)
                    }
                    // GitHub having a bad moment looks the same from here as no connection: try again later.
                    ReleaseFetch::Http(status) if status >= 500 => (Err(UpdateErrorKind::Offline), false),
                    ReleaseFetch::Http(404) => (Err(UpdateErrorKind::NotReady), false),
                    ReleaseFetch::Http(_) | ReleaseFetch::TooLarge | ReleaseFetch::NotAList => (Err(UpdateErrorKind::Unknown), false),
                    ReleaseFetch::Network => (Err(UpdateErrorKind::Offline), false),
                };
                inner.list_fetch = None;
                // A request that never reached GitHub cost nothing; the next one may go at once.
                inner.last_list = if outcome.0 == Err(UpdateErrorKind::Offline) { None } else { Some((at, outcome.0.clone())) };
                outcome
            };
            if let Err(kind) = &answer {
                me.deps.log.warn(&format!("release list request failed: {kind:?}"));
            }
            if write {
                me.persist();
            }
            answer
        }
        .boxed()
        .shared();
        inner.list_fetch = Some(run.clone());
        run
    }

    /// The saved release list, when it holds `version`. Asks nobody.
    fn saved_releases_holding(&self, version: &str) -> Option<Vec<GitHubRelease>> {
        let inner = self.lock();
        inner.stored.cache.as_ref().map(|c| c.releases.clone()).filter(|r| holds_version(r, version))
    }

    /// A release list that holds `version`: the saved one when it already does, a fresh one otherwise.
    async fn releases_holding(self: &Arc<Self>, version: &str) -> Option<Vec<GitHubRelease>> {
        if let Some(saved) = self.saved_releases_holding(version) {
            return Some(saved);
        }
        self.fetch_list().await.ok().filter(|r| holds_version(r, version))
    }

    /// Finds the notes of a What's-new record that has none, then shows it either way. Nobody asked
    /// for this, so while automatic checks are off GitHub is not asked. The switch counts as it
    /// stood at start-up.
    async fn fill_whats_new(self: &Arc<Self>, auto_check_at_start: bool) {
        let Some(record) = self.lock().stored.whats_new.clone() else { return };
        let list = if auto_check_at_start { self.releases_holding(&record.version).await } else { self.saved_releases_holding(&record.version) };
        let filled = {
            let mut inner = self.lock();
            // Dismissed while the request was running.
            if inner.stored.whats_new.as_ref() != Some(&record) {
                return;
            }
            let notes = list.map(|l| select_notes(&l, record.from.as_deref(), &record.version, MAX_NOTES)).unwrap_or_default();
            let filled = StoredNotes { notes, ..record };
            inner.stored.whats_new = Some(filled.clone());
            self.apply(&mut inner, UpdateEvent::WhatsNewSet { whats_new: Some(to_whats_new(&filled)) });
            filled
        };
        if !filled.notes.is_empty() {
            self.persist();
        }
    }

    // ── Check ──────────────────────────────────────────────────────────────────

    /// Notes for the step from the running version to `version`: GitHub's, else the ones in
    /// latest.json, else none.
    async fn notes_for(self: &Arc<Self>, version: &str, embedded: Option<&str>) -> Vec<GitHubRelease> {
        let current = self.deps.current_version.clone();
        let notes = self.releases_holding(version).await.map(|list| select_notes(&list, Some(&current), version, MAX_NOTES)).unwrap_or_default();
        if !notes.is_empty() {
            return notes;
        }
        embedded_note(version, embedded).into_iter().collect()
    }

    /// Mode `auto`: the version on offer is the one latest.json names, which can be installed.
    async fn run_manifest_check(self: &Arc<Self>, manual: Arc<AtomicBool>, check: CheckManifest) {
        let current = self.deps.current_version.clone();
        let update = match check().await {
            ManifestCheck::Failed(kind) => {
                self.deps.log.error(&format!("check failed ({kind:?})"));
                let at = self.now();
                let mut inner = self.lock();
                self.apply(&mut inner, UpdateEvent::CheckFailed { manual: manual.load(Ordering::SeqCst), kind, at });
                return;
            }
            // The updater has compared the versions already; a second opinion costs nothing.
            ManifestCheck::Newer(update) if is_newer_version(&update.version, &current) => Some(update),
            ManifestCheck::Newer(_) | ManifestCheck::UpToDate => None,
        };
        let notes = match &update {
            Some(update) => self.notes_for(&update.version, update.notes.as_deref()).await,
            None => Vec::new(),
        };
        let at = self.now();
        {
            let mut inner = self.lock();
            inner.stored.last_checked_at = Some(at);
            match update {
                None => {
                    inner.manifest = None;
                    inner.offer_notes = Vec::new();
                    inner.stored.offered_version = None;
                    self.apply(&mut inner, UpdateEvent::CheckSucceeded { offer: None, at });
                }
                Some(update) => {
                    let version = update.version.clone();
                    self.deps.log.info(&format!("{version} is on offer"));
                    inner.stored.offered_version = Some(version.clone());
                    let offer = to_offer(&version, &notes, &json!(format!("v{version}")), inner.stored.announced_version.as_deref());
                    inner.manifest = Some(update);
                    inner.offer_notes = notes;
                    self.apply(&mut inner, UpdateEvent::CheckSucceeded { offer: Some(offer), at });
                    if inner.unfinished_install.as_deref() == Some(version.as_str()) {
                        // Said once: the next attempt speaks for itself.
                        inner.unfinished_install = None;
                        self.apply(&mut inner, UpdateEvent::InstallUnfinished { version, at });
                    }
                }
            }
        }
        self.persist();
    }

    async fn run_check(self: &Arc<Self>, manual: Arc<AtomicBool>) {
        if let (true, Some(check)) = (self.auto(), self.deps.check_manifest.clone()) {
            return self.run_manifest_check(manual, check).await;
        }
        let answer = self.fetch_list().await;
        let at = self.now();
        let current = self.deps.current_version.clone();
        {
            let mut inner = self.lock();
            let releases = match answer {
                Ok(releases) => releases,
                Err(kind) => {
                    self.deps.log.error(&format!("check failed ({kind:?})"));
                    self.apply(&mut inner, UpdateEvent::CheckFailed { manual: manual.load(Ordering::SeqCst), kind, at });
                    return;
                }
            };
            // Newest first; the newest published release that is no prerelease is the one on offer.
            let Some(newest) = releases.iter().find(|r| !r.prerelease) else {
                // No release yet, or only prereleases: what electron-updater called "no published versions".
                self.deps.log.error("check failed: no published release");
                self.apply(&mut inner, UpdateEvent::CheckFailed { manual: manual.load(Ordering::SeqCst), kind: UpdateErrorKind::NotReady, at });
                return;
            };
            if is_newer_version(&newest.version, &current) {
                let version = newest.version.clone();
                let notes = select_notes(&releases, Some(&current), &version, MAX_NOTES);
                inner.stored.last_checked_at = Some(at);
                inner.stored.offered_version = Some(version.clone());
                let offer = to_offer(&version, &notes, &json!(newest.tag), inner.stored.announced_version.as_deref());
                self.apply(&mut inner, UpdateEvent::CheckSucceeded { offer: Some(offer), at });
            } else {
                inner.stored.last_checked_at = Some(at);
                inner.stored.offered_version = None;
                self.apply(&mut inner, UpdateEvent::CheckSucceeded { offer: None, at });
            }
        }
        self.persist();
    }

    async fn check_as(self: &Arc<Self>, manual: bool) -> UpdateState {
        if self.off() {
            return self.lock().state.clone();
        }
        self.ready().await;
        loop {
            let next = {
                let mut inner = self.lock();
                match inner.check_run.clone() {
                    // A check that already has its answer and is only writing it down cannot be
                    // joined: it will not report again. It is waited out instead.
                    Some(run) if inner.state.phase != UpdatePhase::Checking => Next::WaitOut(run.done),
                    Some(run) => {
                        // Joining a check the app started by itself makes it the user's: its failure is then shown.
                        if manual && !run.manual.swap(true, Ordering::SeqCst) {
                            self.apply(&mut inner, UpdateEvent::CheckStarted { manual: true });
                        }
                        Next::Join(run.done)
                    }
                    None => {
                        // Not while a download or an install is under way.
                        if !matches!(inner.state.phase, UpdatePhase::Idle | UpdatePhase::Available) {
                            return inner.state.clone();
                        }
                        inner.last_attempt_at = Some(self.now());
                        self.apply(&mut inner, UpdateEvent::CheckStarted { manual });
                        let flag = Arc::new(AtomicBool::new(manual));
                        let me = Arc::clone(self);
                        let task_flag = Arc::clone(&flag);
                        let task = tokio::spawn(async move {
                            me.run_check(task_flag).await;
                            me.lock().check_run = None;
                        });
                        let done = async move {
                            let _ = task.await;
                        }
                        .boxed()
                        .shared();
                        inner.check_run = Some(CheckRun { manual: flag, done: done.clone() });
                        Next::Join(done)
                    }
                }
            };
            match next {
                Next::WaitOut(done) => done.await,
                Next::Join(done) => {
                    done.await;
                    return self.lock().state.clone();
                }
            }
        }
    }

    // ── What the page calls ────────────────────────────────────────────────────

    pub async fn state(self: &Arc<Self>) -> UpdateState {
        if !self.off() {
            self.ready().await;
        }
        self.lock().state.clone()
    }

    /// A check the user asked for. Resolves once it has finished; a failed check resolves too, with `error` set.
    pub async fn check(self: &Arc<Self>) -> UpdateState {
        self.check_as(true).await
    }

    // ── Download ───────────────────────────────────────────────────────────────

    fn start_download(self: &Arc<Self>, update: ManifestUpdate) -> DownloadRun {
        let id = self.download_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let stop = Arc::new(Notify::new());
        let too_large = Arc::new(Notify::new());
        let me = Arc::clone(self);
        let (stopped, oversized) = (Arc::clone(&stop), Arc::clone(&too_large));
        let task = tokio::spawn(async move {
            me.deps.log.info(&format!("downloading {}", update.version));
            let started = me.now();
            let reporter = Arc::clone(&me);
            let mut gate = ProgressGate::default();
            let mut transferred: u64 = 0;
            let sink: ProgressSink = Box::new(move |piece, total| {
                transferred = transferred.saturating_add(piece);
                if transferred > MAX_DOWNLOAD_BYTES || total.is_some_and(|t| t > MAX_DOWNLOAD_BYTES) {
                    too_large.notify_one();
                    return;
                }
                let now = reporter.now();
                if gate.pass(now) {
                    let progress = progress_of(transferred, total, (now - started).max(0) as u64);
                    let mut inner = reporter.lock();
                    reporter.apply(&mut inner, UpdateEvent::DownloadProgress { progress });
                }
            });
            // Dropping the download is what stops it.
            let outcome = tokio::select! {
                result = (update.download)(sink) => Some(result),
                _ = stopped.notified() => None,
                _ = oversized.notified() => Some(Err(UpdateErrorKind::Corrupt)),
            };
            let at = me.now();
            let mut inner = me.lock();
            if inner.download_run.as_ref().map(|run| run.id) == Some(id) {
                inner.download_run = None;
            }
            match outcome {
                None => {
                    me.deps.log.info("download cancelled");
                    me.apply(&mut inner, UpdateEvent::DownloadCancelled);
                }
                Some(Ok(installer)) => {
                    me.deps.log.info(&format!("downloaded and verified {}", update.version));
                    inner.installer = Some(installer);
                    me.apply(&mut inner, UpdateEvent::DownloadSucceeded);
                }
                Some(Err(kind)) => {
                    me.deps.log.error(&format!("download failed ({kind:?})"));
                    me.apply(&mut inner, UpdateEvent::DownloadFailed { kind, at });
                }
            }
        });
        let settled = async move {
            let _ = task.await;
        }
        .boxed()
        .shared();
        DownloadRun { id, stop, settled }
    }

    /// Fetches the setup exe of the version on offer and verifies its signature. Resolves once the
    /// download has ended, in whatever way; a second call joins the download that is running.
    pub async fn download(self: &Arc<Self>) -> UpdateState {
        if self.off() {
            return self.lock().state.clone();
        }
        self.ready().await;
        let settled = {
            let mut inner = self.lock();
            // The gate that matters: only an installed copy may fetch the setup. Any other copy
            // would download it and then have nothing it could safely do with it.
            if !self.auto() {
                return inner.state.clone();
            }
            match inner.download_run.clone() {
                Some(run) => run.settled,
                None => {
                    let Some(update) = inner.manifest.clone() else { return inner.state.clone() };
                    let on_offer = inner.state.offer.as_ref().is_some_and(|offer| offer.version == update.version);
                    if inner.state.phase != UpdatePhase::Available || !on_offer {
                        return inner.state.clone();
                    }
                    self.apply(&mut inner, UpdateEvent::DownloadStarted);
                    let run = self.start_download(update);
                    inner.download_run = Some(run.clone());
                    run.settled
                }
            }
        };
        settled.await;
        self.lock().state.clone()
    }

    pub async fn cancel_download(self: &Arc<Self>) -> UpdateState {
        if self.off() {
            return self.lock().state.clone();
        }
        self.ready().await;
        let run = self.lock().download_run.clone();
        if let Some(run) = run {
            run.stop.notify_one();
            let _ = tokio::time::timeout(CANCEL_GRACE, run.settled).await;
        }
        self.lock().state.clone()
    }

    // ── Install ────────────────────────────────────────────────────────────────

    async fn wait_for_saves(&self) {
        let idle = Arc::clone(&self.deps.save_idle);
        let _ = tokio::task::spawn_blocking(move || idle()).await;
    }

    async fn run_install(self: Arc<Self>) -> Result<(), String> {
        // The setup closes a running copy as soon as it starts, and it starts before this app
        // has ended. So everything is put on disk first, in this order.
        self.wait_for_saves().await;
        let (installer, version) = {
            let mut inner = self.lock();
            let (Some(offer), Some(installer)) = (inner.state.offer.clone(), inner.installer.clone()) else {
                inner.install_run = None;
                return Err(NOTHING_TO_INSTALL.to_string());
            };
            inner.stored.pending_notes = Some(StoredNotes { version: offer.version.clone(), from: Some(self.deps.current_version.clone()), notes: inner.offer_notes.clone() });
            (installer, offer.version)
        };
        self.persist();
        {
            let mut inner = self.lock();
            self.apply(&mut inner, UpdateEvent::InstallStarted);
        }
        // A save that slipped in while the notes were being written.
        self.wait_for_saves().await;
        self.deps.log.info(&format!("starting the setup of {version}"));
        // The real one ends the app once Windows has started the setup, and never returns then.
        let outcome = tokio::task::spawn_blocking(move || installer()).await.unwrap_or(Err(UpdateErrorKind::Unknown));
        let at = self.now();
        let result = match outcome {
            Ok(()) => Ok(()),
            Err(kind) => {
                self.deps.log.error(&format!("the setup could not be started ({kind:?})"));
                let mut inner = self.lock();
                inner.installer = None;
                // The notes were saved for a restart that is not going to happen, and the user is
                // told now. Left behind, the next start would take them for an install that failed unseen.
                inner.stored.pending_notes = None;
                self.apply(&mut inner, UpdateEvent::InstallFailed { kind, at });
                Err(INSTALL_NOT_STARTED.to_string())
            }
        };
        self.lock().install_run = None;
        if result.is_err() {
            self.persist();
        }
        result
    }

    /// Starts the downloaded setup, which closes the app, installs the new version over this one
    /// and opens it again. Fails when there is nothing to install or the setup could not be started.
    pub async fn install(self: &Arc<Self>) -> Result<(), String> {
        if self.off() {
            return Err(NOTHING_TO_INSTALL.to_string());
        }
        self.ready().await;
        let run = {
            let mut inner = self.lock();
            match inner.install_run.clone() {
                Some(run) => run,
                None => {
                    let ready = self.auto() && inner.state.phase == UpdatePhase::Ready && inner.state.offer.is_some() && inner.installer.is_some();
                    if !ready {
                        return Err(NOTHING_TO_INSTALL.to_string());
                    }
                    let task = tokio::spawn(Arc::clone(self).run_install());
                    let run = async move { task.await.unwrap_or_else(|_| Err(INSTALL_NOT_STARTED.to_string())) }.boxed().shared();
                    inner.install_run = Some(run.clone());
                    run
                }
            }
        };
        run.await
    }

    /// Fails when the choice could not be written to disk; it then holds until the app closes.
    pub async fn set_auto_check(self: &Arc<Self>, enabled: bool) -> Result<UpdateState, String> {
        if self.off() {
            return Ok(self.lock().state.clone());
        }
        self.ready().await;
        let changed = {
            let mut inner = self.lock();
            let changed = inner.stored.auto_check != enabled;
            if changed {
                inner.stored.auto_check = enabled;
                self.apply(&mut inner, UpdateEvent::AutoCheckSet { enabled });
            }
            changed
        };
        // The one thing in the file the user set by hand, so they are told when it will not be there after a restart.
        if changed && !self.persist() {
            return Err(SETTING_NOT_SAVED.to_string());
        }
        Ok(self.lock().state.clone())
    }

    /// Only the version on offer can be acknowledged; anything else is a stale or made-up call.
    pub async fn mark_announced(self: &Arc<Self>, version: &str) -> UpdateState {
        if self.off() {
            return self.lock().state.clone();
        }
        self.ready().await;
        let changed = {
            let mut inner = self.lock();
            let on_offer = inner.state.offer.as_ref().is_some_and(|o| o.version == version);
            let changed = on_offer && inner.stored.announced_version.as_deref() != Some(version);
            if changed {
                inner.stored.announced_version = Some(version.to_string());
                self.apply(&mut inner, UpdateEvent::Announced { version: version.to_string() });
            }
            changed
        };
        if changed {
            self.persist();
        }
        self.lock().state.clone()
    }

    /// Only what this copy shows: an older copy sharing the folder must not throw away the record of a newer one.
    pub async fn dismiss_whats_new(self: &Arc<Self>) -> UpdateState {
        if self.off() {
            return self.lock().state.clone();
        }
        self.ready().await;
        let changed = {
            let mut inner = self.lock();
            let mine = inner.stored.whats_new.as_ref().is_some_and(|w| w.version == self.deps.current_version);
            if mine {
                inner.stored.whats_new = None;
                self.apply(&mut inner, UpdateEvent::WhatsNewSet { whats_new: None });
            }
            mine
        };
        if changed {
            self.persist();
        }
        self.lock().state.clone()
    }

    // ── Timing ─────────────────────────────────────────────────────────────────

    async fn check_if_due(self: &Arc<Self>) {
        self.ready().await;
        let due = {
            let inner = self.lock();
            is_auto_check_due(inner.state.auto_check, inner.state.phase, inner.last_attempt_at, self.now())
        };
        if due {
            self.check_as(false).await;
        }
    }

    /// Begins the automatic checks: the first about 12 seconds after the page has loaded, then
    /// every six hours while the switch is on. Later calls do nothing.
    pub fn start(self: &Arc<Self>) {
        {
            let mut inner = self.lock();
            if self.off() || inner.started {
                return;
            }
            inner.started = true;
        }
        // The first thing anyone reading the log needs to know: which kind of copy wrote it.
        let mode = match self.deps.mode {
            UpdateMode::Auto => "auto",
            UpdateMode::Manual => "manual",
            UpdateMode::Off => "off",
        };
        self.deps.log.info(&format!("Pelagix {} (Tauri), update mode {mode}", self.deps.current_version));
        let me = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(FIRST_CHECK_DELAY_MS)).await;
            loop {
                me.check_if_due().await;
                tokio::time::sleep(Duration::from_millis(CHECK_POLL_MS)).await;
            }
        });
    }
}

#[cfg(test)]
mod tests;
