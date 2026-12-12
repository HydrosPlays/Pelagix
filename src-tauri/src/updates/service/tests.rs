//! The update service, as src/main/update-service.test.ts tested it: restoring updates.json,
//! checks, notes, the switch, acknowledgements and mode `off`; and for mode `auto`, the check of
//! the signed manifest, download with progress, cancel, install and What's new after the update,
//! with a stand-in for the Tauri updater.

use super::*;
use crate::updates::releases::GitHubRelease;
use crate::updates::store::{UpdateLog, UpdateStore};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicUsize};

const NOW: i64 = 1_800_000_000_000;

fn release(tag: &str) -> GitHubRelease {
    let version = tag.trim_start_matches('v').to_string();
    GitHubRelease {
        tag: tag.to_string(),
        prerelease: version.contains('-'),
        version,
        name: format!("Pelagix {tag}"),
        published_at: Some("2026-11-01T10:00:00Z".into()),
        body: format!("notes of {tag}"),
    }
}

fn list(tags: &[&str]) -> ReleaseFetch {
    ReleaseFetch::Ok(crate::updates::releases::sort_releases(&tags.iter().map(|t| release(t)).collect::<Vec<_>>()))
}

struct Harness {
    dir: tempfile::TempDir,
    states: Arc<Mutex<Vec<UpdateState>>>,
    requests: Arc<AtomicUsize>,
    answers: Arc<Mutex<VecDeque<ReleaseFetch>>>,
    clock: Arc<AtomicI64>,
}

impl Harness {
    fn new() -> Self {
        Harness {
            dir: tempfile::tempdir().unwrap(),
            states: Arc::new(Mutex::new(Vec::new())),
            requests: Arc::new(AtomicUsize::new(0)),
            answers: Arc::new(Mutex::new(VecDeque::new())),
            clock: Arc::new(AtomicI64::new(NOW)),
        }
    }

    fn answer(&self, fetch: ReleaseFetch) -> &Self {
        self.answers.lock().unwrap().push_back(fetch);
        self
    }

    fn file(&self) -> std::path::PathBuf {
        self.dir.path().join("updates.json")
    }

    fn write_file(&self, data: &StoredUpdates) {
        std::fs::write(self.file(), serialize_stored_updates(data)).unwrap();
    }

    fn saved(&self) -> StoredUpdates {
        parse_stored_updates(&serde_json::from_str(&std::fs::read_to_string(self.file()).unwrap()).unwrap())
    }

    fn service(&self, mode: UpdateMode, version: &str, had_save_file: bool) -> Arc<UpdateService> {
        self.service_with(mode, version, had_save_file, None)
    }

    fn service_with(&self, mode: UpdateMode, version: &str, had_save_file: bool, check_manifest: Option<CheckManifest>) -> Arc<UpdateService> {
        let states = Arc::clone(&self.states);
        let requests = Arc::clone(&self.requests);
        let answers = Arc::clone(&self.answers);
        let clock = Arc::clone(&self.clock);
        UpdateService::new(ServiceDeps {
            mode,
            current_version: version.into(),
            had_updates_file: self.file().exists(),
            had_save_file,
            store: UpdateStore::new(self.dir.path()),
            log: UpdateLog::new(&self.dir.path().join("updates.log")),
            fetch_releases: Arc::new(move || {
                requests.fetch_add(1, Ordering::SeqCst);
                let next = answers.lock().unwrap().pop_front().unwrap_or(ReleaseFetch::Network);
                async move {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                    next
                }
                .boxed()
            }),
            check_manifest,
            save_idle: Arc::new(|| {}),
            on_state: Arc::new(move |state| states.lock().unwrap().push(state.clone())),
            now: Arc::new(move || clock.load(Ordering::SeqCst)),
        })
    }

    fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }
}

fn exists(dir: &Path, name: &str) -> bool {
    dir.join(name).exists()
}

#[tokio::test]
async fn mode_off_answers_every_call_and_touches_nothing() {
    let h = Harness::new();
    let service = h.service(UpdateMode::Off, "0.2.0", true);
    service.start();
    let initial = initial_update_state(UpdateMode::Off, "0.2.0");
    assert_eq!(service.state().await, initial);
    assert_eq!(service.check().await, initial);
    assert_eq!(service.download().await, initial);
    assert_eq!(service.cancel_download().await, initial);
    assert_eq!(service.set_auto_check(true).await.unwrap(), initial);
    assert_eq!(service.mark_announced("0.3.0").await, initial);
    assert_eq!(service.dismiss_whats_new().await, initial);
    assert_eq!(service.install().await.unwrap_err(), NOTHING_TO_INSTALL);
    assert_eq!(h.requests(), 0);
    assert!(h.states.lock().unwrap().is_empty());
    assert!(std::fs::read_dir(h.dir.path()).unwrap().next().is_none());
}

#[tokio::test]
async fn reports_what_updates_json_held() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { auto_check: false, last_checked_at: Some(123), last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() });
    let state = h.service(UpdateMode::Manual, "0.2.0", true).state().await;
    assert_eq!((state.mode, state.auto_check, state.last_checked_at, state.phase), (UpdateMode::Manual, false, Some(123), UpdatePhase::Idle));
}

#[tokio::test]
async fn does_not_report_the_time_of_a_check_that_offered_a_newer_version() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { last_checked_at: Some(123), offered_version: Some("0.3.0".into()), last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() });
    assert_eq!(h.service(UpdateMode::Manual, "0.2.0", true).state().await.last_checked_at, None);
}

#[tokio::test]
async fn fresh_install_records_the_version_and_shows_nothing() {
    let h = Harness::new();
    let state = h.service(UpdateMode::Manual, "0.2.0", false).state().await;
    assert_eq!(state.whats_new, None);
    assert_eq!(h.saved().last_run_version.as_deref(), Some("0.2.0"));
    assert_eq!(h.requests(), 0);
}

#[tokio::test]
async fn after_an_update_by_hand_fetches_the_notes_and_then_shows_them() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() });
    h.answer(list(&["v0.3.0", "v0.2.1", "v0.2.0"]));
    let service = h.service(UpdateMode::Manual, "0.3.0", true);
    service.state().await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let state = service.state().await;
    let whats_new = state.whats_new.unwrap();
    assert_eq!((whats_new.version.as_str(), whats_new.from.as_deref()), ("0.3.0", Some("0.2.0")));
    assert_eq!(whats_new.notes.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), vec!["0.3.0", "0.2.1"]);
    assert_eq!(h.requests(), 1);
    assert_eq!(h.saved().whats_new.unwrap().notes.len(), 2);

    // Dismissed: gone, and remembered.
    assert_eq!(service.dismiss_whats_new().await.whats_new, None);
    assert_eq!(h.saved().whats_new, None);
}

#[tokio::test]
async fn with_the_checks_off_the_notes_are_not_fetched_but_the_window_still_comes() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { auto_check: false, last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() });
    let service = h.service(UpdateMode::Manual, "0.3.0", true);
    service.state().await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let whats_new = service.state().await.whats_new.unwrap();
    assert_eq!((whats_new.version.as_str(), whats_new.notes.len()), ("0.3.0", 0));
    assert_eq!(whats_new.url, "https://github.com/HydrosPlays/Pelagix/releases/tag/v0.3.0");
    assert_eq!(h.requests(), 0);
}

#[tokio::test]
async fn checks_nothing_by_itself_and_writes_nothing_over_a_file_it_could_not_read() {
    let h = Harness::new();
    std::fs::create_dir(h.file()).unwrap();
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    let state = service.state().await;
    assert!(!state.auto_check);
    assert!(h.file().is_dir());
    // The choice holds for this run, but the user is told it will not be there after a restart.
    assert_eq!(service.set_auto_check(true).await.unwrap_err(), "The setting could not be saved.");
    assert!(service.state().await.auto_check);
}

#[tokio::test]
async fn up_to_date_goes_back_to_idle_with_the_time_recorded_and_saved() {
    let h = Harness::new();
    h.answer(list(&["v0.2.0", "v0.1.0"]));
    // A fresh install: nothing to show after an update, so the only snapshots are the check's.
    let service = h.service(UpdateMode::Manual, "0.2.0", false);
    let state = service.check().await;
    assert_eq!((state.phase, state.offer.clone(), state.last_checked_at, state.error.clone()), (UpdatePhase::Idle, None, Some(NOW), None));
    let phases: Vec<UpdatePhase> = h.states.lock().unwrap().iter().map(|s| s.phase).collect();
    assert_eq!(phases, vec![UpdatePhase::Checking, UpdatePhase::Idle]);
    let saved = h.saved();
    assert_eq!((saved.last_checked_at, saved.offered_version), (Some(NOW), None));
    assert_eq!(saved.cache.unwrap().releases.len(), 2);
}

#[tokio::test]
async fn an_update_is_offered_with_every_release_in_between_newest_first() {
    let h = Harness::new();
    h.answer(list(&["v0.2.0", "v0.4.0-beta.1", "v0.3.0", "v0.2.1", "v0.1.0"]));
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    let state = service.check().await;
    let offer = state.offer.unwrap();
    assert_eq!(state.phase, UpdatePhase::Available);
    // A prerelease is never offered.
    assert_eq!(offer.version, "0.3.0");
    assert_eq!(offer.url, "https://github.com/HydrosPlays/Pelagix/releases/tag/v0.3.0");
    assert_eq!(offer.notes.iter().map(|n| n.version.as_str()).collect::<Vec<_>>(), vec!["0.3.0", "0.2.1"]);
    assert!(!offer.announced);
    assert_eq!(h.saved().offered_version.as_deref(), Some("0.3.0"));
}

#[tokio::test]
async fn only_prereleases_or_no_release_at_all_is_not_ready() {
    let h = Harness::new();
    h.answer(list(&["v0.3.0-beta.1"])).answer(ReleaseFetch::Ok(vec![]));
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    let state = service.check().await;
    assert_eq!(state.error.map(|e| (e.kind, e.during)), Some((UpdateErrorKind::NotReady, During::Check)));
    h.clock.fetch_add(LIST_REFETCH_MIN_MS, Ordering::SeqCst);
    let state = service.check().await;
    assert_eq!(state.error.map(|e| e.kind), Some(UpdateErrorKind::NotReady));
    assert_eq!(h.requests(), 2);
}

#[tokio::test]
async fn a_failed_check_the_user_asked_for_shows_its_kind_and_keeps_the_offer() {
    let h = Harness::new();
    h.answer(list(&["v0.3.0", "v0.2.0"]));
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    assert_eq!(service.check().await.phase, UpdatePhase::Available);
    // Ten minutes later GitHub cannot be reached.
    h.clock.fetch_add(LIST_REFETCH_MIN_MS, Ordering::SeqCst);
    h.answer(ReleaseFetch::Network);
    let state = service.check().await;
    assert_eq!(state.phase, UpdatePhase::Available);
    assert_eq!(state.offer.unwrap().version, "0.3.0");
    assert_eq!(state.error.map(|e| e.kind), Some(UpdateErrorKind::Offline));
    assert_eq!(state.last_checked_at, Some(NOW));
}

#[tokio::test]
async fn does_not_turn_repeated_checks_into_repeated_requests() {
    let h = Harness::new();
    h.answer(list(&["v0.2.0"]));
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    service.check().await;
    h.clock.fetch_add(60_000, Ordering::SeqCst);
    let state = service.check().await;
    assert_eq!((state.phase, state.last_checked_at), (UpdatePhase::Idle, Some(NOW + 60_000)));
    assert_eq!(h.requests(), 1);
    // A request that never reached GitHub is no reason to wait.
    let offline = Harness::new();
    let service = offline.service(UpdateMode::Manual, "0.2.0", true);
    service.check().await;
    service.check().await;
    assert_eq!(offline.requests(), 2);
}

#[tokio::test]
async fn remembers_a_rate_limit_and_stays_away_until_it_is_over() {
    let h = Harness::new();
    h.answer(ReleaseFetch::RateLimited { retry_at: NOW + 30 * 60_000 });
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    assert_eq!(service.check().await.error.map(|e| e.kind), Some(UpdateErrorKind::RateLimited));
    assert_eq!(h.saved().rate_limited_until, Some(NOW + 30 * 60_000));
    // A restart does not forget it.
    let again = h.service(UpdateMode::Manual, "0.2.0", true);
    assert_eq!(again.check().await.error.map(|e| e.kind), Some(UpdateErrorKind::RateLimited));
    assert_eq!(h.requests(), 1);
    // Once it is over, the next check asks again and the limit is forgotten.
    h.clock.fetch_add(31 * 60_000, Ordering::SeqCst);
    h.answer(list(&["v0.2.0"]));
    let after = h.service(UpdateMode::Manual, "0.2.0", true);
    assert_eq!(after.check().await.error, None);
    assert_eq!(h.saved().rate_limited_until, None);
}

#[tokio::test]
async fn does_not_believe_a_stored_rate_limit_that_lies_absurdly_far_ahead() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { rate_limited_until: Some(NOW + 400 * 24 * 3_600_000), last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() });
    h.answer(list(&["v0.2.0"]));
    assert_eq!(h.service(UpdateMode::Manual, "0.2.0", true).check().await.error, None);
    assert_eq!(h.requests(), 1);
}

#[tokio::test]
async fn two_checks_at_once_run_one_check_and_joining_makes_it_the_users() {
    let h = Harness::new();
    h.answer(ReleaseFetch::Network);
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    let automatic = {
        let service = Arc::clone(&service);
        tokio::spawn(async move { service.check_as(false).await })
    };
    tokio::time::sleep(Duration::from_millis(5)).await;
    let joined = service.check().await;
    automatic.await.unwrap();
    assert_eq!(h.requests(), 1);
    // The user joined, so the failure is shown.
    assert_eq!(joined.error.map(|e| e.kind), Some(UpdateErrorKind::Offline));
}

#[tokio::test]
async fn a_check_of_its_own_that_fails_stays_silent() {
    let h = Harness::new();
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    let state = service.check_as(false).await;
    assert_eq!((state.phase, state.error), (UpdatePhase::Idle, None));
}

#[tokio::test]
async fn marks_the_offer_as_announced_remembers_it_and_only_for_the_version_on_offer() {
    let h = Harness::new();
    h.answer(list(&["v0.3.0", "v0.2.0"]));
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    assert!(service.mark_announced("0.3.0").await.offer.is_none());
    service.check().await;
    assert!(!service.mark_announced("0.4.0").await.offer.unwrap().announced);
    assert!(service.mark_announced("0.3.0").await.offer.unwrap().announced);
    assert_eq!(h.saved().announced_version.as_deref(), Some("0.3.0"));
    // The next launch's offer of the same version is already announced.
    h.clock.fetch_add(LIST_REFETCH_MIN_MS, Ordering::SeqCst);
    h.answer(list(&["v0.3.0", "v0.2.0"]));
    assert!(h.service(UpdateMode::Manual, "0.2.0", true).check().await.offer.unwrap().announced);
}

#[tokio::test]
async fn saves_the_automatic_check_switch_and_never_downloads_or_installs() {
    let h = Harness::new();
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    assert!(!service.set_auto_check(false).await.unwrap().auto_check);
    assert!(!h.saved().auto_check);
    assert!(!h.service(UpdateMode::Manual, "0.2.0", true).state().await.auto_check);
    let before = service.state().await;
    assert_eq!(service.download().await, before);
    assert_eq!(service.cancel_download().await, before);
    assert_eq!(service.install().await.unwrap_err(), NOTHING_TO_INSTALL);
}

#[tokio::test]
async fn sends_whole_snapshots_one_per_change_and_none_when_nothing_changed() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() });
    let service = h.service(UpdateMode::Manual, "0.2.0", true);
    service.state().await;
    service.set_auto_check(true).await.unwrap();
    service.dismiss_whats_new().await;
    assert!(h.states.lock().unwrap().is_empty());
    service.set_auto_check(false).await.unwrap();
    let states = h.states.lock().unwrap();
    assert_eq!(states.len(), 1);
    assert_eq!(states[0], UpdateState { auto_check: false, ..initial_update_state(UpdateMode::Manual, "0.2.0") });
    assert!(!exists(h.dir.path(), "updates.log") || std::fs::read_to_string(h.dir.path().join("updates.log")).unwrap().lines().count() < 3);
}

// ── Mode auto: the signed manifest and the Tauri updater ─────────────────────

#[derive(Clone, Copy)]
enum Latest {
    UpToDate,
    Newer(&'static str),
    Failed(UpdateErrorKind),
}

/// A stand-in for the Tauri updater: what latest.json says, how the download goes and whether the
/// setup starts. Counts what is asked of it.
struct FakeUpdater {
    latest: Mutex<Latest>,
    notes: Mutex<Option<String>>,
    /// The download delivers these pieces, with a pause before each, then ends this way.
    pieces: Mutex<Vec<u64>>,
    total: Mutex<Option<u64>>,
    pause: Mutex<Duration>,
    download_ends: Mutex<Result<(), UpdateErrorKind>>,
    install_ends: Mutex<Result<(), UpdateErrorKind>>,
    /// Moved on by this much before each piece, when set.
    clock: Mutex<Option<(Arc<AtomicI64>, i64)>>,
    checks: AtomicUsize,
    downloads: AtomicUsize,
    installs: AtomicUsize,
}

impl FakeUpdater {
    fn new(latest: Latest) -> Arc<Self> {
        Arc::new(FakeUpdater {
            latest: Mutex::new(latest),
            notes: Mutex::new(None),
            pieces: Mutex::new(vec![400, 400, 200]),
            total: Mutex::new(Some(1000)),
            pause: Mutex::new(Duration::from_millis(5)),
            download_ends: Mutex::new(Ok(())),
            install_ends: Mutex::new(Ok(())),
            clock: Mutex::new(None),
            checks: AtomicUsize::new(0),
            downloads: AtomicUsize::new(0),
            installs: AtomicUsize::new(0),
        })
    }

    fn checker(self: &Arc<Self>) -> CheckManifest {
        let me = Arc::clone(self);
        Arc::new(move || {
            me.checks.fetch_add(1, Ordering::SeqCst);
            let latest = *me.latest.lock().unwrap();
            let notes = me.notes.lock().unwrap().clone();
            let download = me.downloader();
            async move {
                match latest {
                    Latest::UpToDate => ManifestCheck::UpToDate,
                    Latest::Failed(kind) => ManifestCheck::Failed(kind),
                    Latest::Newer(version) => ManifestCheck::Newer(ManifestUpdate { version: version.into(), notes, download }),
                }
            }
            .boxed()
        })
    }

    fn downloader(self: &Arc<Self>) -> DownloadFn {
        let me = Arc::clone(self);
        Arc::new(move |mut sink: ProgressSink| {
            let me = Arc::clone(&me);
            me.downloads.fetch_add(1, Ordering::SeqCst);
            async move {
                let pieces = me.pieces.lock().unwrap().clone();
                let total = *me.total.lock().unwrap();
                let pause = *me.pause.lock().unwrap();
                let clock = me.clock.lock().unwrap().clone();
                for piece in pieces {
                    tokio::time::sleep(pause).await;
                    if let Some((clock, step)) = &clock {
                        clock.fetch_add(*step, Ordering::SeqCst);
                    }
                    sink(piece, total);
                }
                (*me.download_ends.lock().unwrap())?;
                let installer = Arc::clone(&me);
                let start: InstallFn = Arc::new(move || {
                    installer.installs.fetch_add(1, Ordering::SeqCst);
                    *installer.install_ends.lock().unwrap()
                });
                Ok(start)
            }
            .boxed()
        })
    }

    fn count(counter: &AtomicUsize) -> usize {
        counter.load(Ordering::SeqCst)
    }
}

impl Harness {
    fn auto(&self, version: &str, updater: &Arc<FakeUpdater>) -> Arc<UpdateService> {
        self.service_with(UpdateMode::Auto, version, true, Some(updater.checker()))
    }

    fn phases(&self) -> Vec<UpdatePhase> {
        let mut phases: Vec<UpdatePhase> = Vec::new();
        for state in self.states.lock().unwrap().iter() {
            if phases.last() != Some(&state.phase) {
                phases.push(state.phase);
            }
        }
        phases
    }
}

fn versions(notes: &[ReleaseNote]) -> Vec<&str> {
    notes.iter().map(|n| n.version.as_str()).collect()
}

#[tokio::test]
async fn auto_offers_the_version_latest_json_names_with_githubs_notes() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { last_run_version: Some("1.0.0".into()), ..StoredUpdates::default() });
    h.answer(list(&["v1.0.1", "v1.0.0", "v0.11.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    let state = h.auto("1.0.0", &updater).check().await;
    assert_eq!((state.mode, state.phase, state.error), (UpdateMode::Auto, UpdatePhase::Available, None));
    let offer = state.offer.unwrap();
    assert_eq!((offer.version.as_str(), offer.url.as_str()), ("1.0.1", "https://github.com/HydrosPlays/Pelagix/releases/tag/v1.0.1"));
    assert_eq!(versions(&offer.notes), vec!["1.0.1"]);
    assert_eq!((FakeUpdater::count(&updater.checks), h.requests()), (1, 1));
    assert_eq!(h.saved().offered_version.as_deref(), Some("1.0.1"));
    // Nothing is fetched before the user asks.
    assert_eq!(FakeUpdater::count(&updater.downloads), 0);
}

#[tokio::test]
async fn auto_up_to_date_asks_github_for_nothing() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { last_run_version: Some("1.0.0".into()), ..StoredUpdates::default() });
    let updater = FakeUpdater::new(Latest::UpToDate);
    let state = h.auto("1.0.0", &updater).check().await;
    assert_eq!((state.phase, state.offer, state.last_checked_at), (UpdatePhase::Idle, None, Some(NOW)));
    assert_eq!(h.requests(), 0);
}

#[tokio::test]
async fn auto_does_not_offer_a_version_that_is_not_newer_whatever_the_updater_says() {
    let h = Harness::new();
    let updater = FakeUpdater::new(Latest::Newer("1.0.0"));
    assert_eq!(h.auto("1.0.0", &updater).check().await.offer, None);
}

#[tokio::test]
async fn auto_falls_back_on_the_notes_in_latest_json() {
    let h = Harness::new();
    // GitHub's list does not hold the new version (yet).
    h.answer(list(&["v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    *updater.notes.lock().unwrap() = Some("## Pelagix 1.0.1\n- Fixed a thing".into());
    let offer = h.auto("1.0.0", &updater).check().await.offer.unwrap();
    assert_eq!(versions(&offer.notes), vec!["1.0.1"]);
    assert_eq!(offer.notes[0].body, "## Pelagix 1.0.1\n- Fixed a thing");
}

#[tokio::test]
async fn auto_a_failed_manifest_check_shows_its_kind_when_the_user_asked() {
    let h = Harness::new();
    let updater = FakeUpdater::new(Latest::Failed(UpdateErrorKind::NotReady));
    let service = h.auto("1.0.0", &updater);
    let state = service.check().await;
    assert_eq!(state.error.map(|e| (e.kind, e.during)), Some((UpdateErrorKind::NotReady, During::Check)));
    assert_eq!(state.last_checked_at, None);
    *updater.latest.lock().unwrap() = Latest::Failed(UpdateErrorKind::Offline);
    assert_eq!(service.check_as(false).await.error.map(|e| e.kind), Some(UpdateErrorKind::NotReady), "a check of its own leaves the last one's error alone");
}

#[tokio::test]
async fn downloads_with_progress_then_installs_and_shows_whats_new_after_the_restart() {
    let h = Harness::new();
    h.write_file(&StoredUpdates { last_run_version: Some("1.0.0".into()), ..StoredUpdates::default() });
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    *updater.clock.lock().unwrap() = Some((Arc::clone(&h.clock), 100));
    *updater.pieces.lock().unwrap() = vec![100; 10];
    let service = h.auto("1.0.0", &updater);
    service.check().await;

    let state = service.download().await;
    assert_eq!((state.phase, state.progress.clone(), state.error.clone()), (UpdatePhase::Ready, None, None));
    // One report per 250 ms of the (fake) clock, which moves 100 ms a piece.
    let reports: Vec<UpdateProgress> = h.states.lock().unwrap().iter().filter(|s| s.phase == UpdatePhase::Downloading).filter_map(|s| s.progress.clone()).collect();
    let shares: Vec<f64> = reports.iter().map(|p| p.percent).collect();
    assert_eq!(shares, vec![0.0, 10.0, 40.0, 70.0, 100.0]);
    let last = reports.last().unwrap();
    assert_eq!((last.transferred, last.total, last.bytes_per_second), (1000.0, 1000.0, 1000.0));

    service.install().await.unwrap();
    assert_eq!(FakeUpdater::count(&updater.installs), 1);
    assert_eq!(service.state().await.phase, UpdatePhase::Installing);
    assert_eq!(h.phases(), vec![UpdatePhase::Checking, UpdatePhase::Available, UpdatePhase::Downloading, UpdatePhase::Ready, UpdatePhase::Installing]);
    let pending = h.saved().pending_notes.unwrap();
    assert_eq!((pending.version.as_str(), pending.from.as_deref(), pending.notes.len()), ("1.0.1", Some("1.0.0"), 1));

    // The setup has run and opened the new version.
    let after = Harness { dir: h.dir, ..Harness::new() };
    let whats_new = after.auto("1.0.1", &FakeUpdater::new(Latest::UpToDate)).state().await.whats_new.unwrap();
    assert_eq!((whats_new.version.as_str(), whats_new.from.as_deref()), ("1.0.1", Some("1.0.0")));
    assert_eq!(versions(&whats_new.notes), vec!["1.0.1"]);
    assert_eq!(after.requests(), 0, "the notes came along, nothing is fetched");
    let saved = after.saved();
    assert_eq!((saved.pending_notes, saved.last_run_version.as_deref()), (None, Some("1.0.1")));
}

#[tokio::test]
async fn cancel_stops_a_download_and_it_can_start_again() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    *updater.pieces.lock().unwrap() = vec![10; 200];
    *updater.total.lock().unwrap() = Some(2000);
    *updater.pause.lock().unwrap() = Duration::from_millis(20);
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    let running = {
        let service = Arc::clone(&service);
        tokio::spawn(async move { service.download().await })
    };
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(service.state().await.phase, UpdatePhase::Downloading);
    let state = service.cancel_download().await;
    assert_eq!((state.phase, state.progress, state.error), (UpdatePhase::Available, None, None));
    // The download that was asked for has ended too, and nothing can be installed.
    assert_eq!(running.await.unwrap().phase, UpdatePhase::Available);
    assert_eq!(service.install().await.unwrap_err(), NOTHING_TO_INSTALL);

    *updater.pieces.lock().unwrap() = vec![1000];
    *updater.pause.lock().unwrap() = Duration::from_millis(1);
    assert_eq!(service.download().await.phase, UpdatePhase::Ready);
    assert_eq!(FakeUpdater::count(&updater.downloads), 2);
    // Cancelling when nothing runs changes nothing.
    assert_eq!(service.cancel_download().await.phase, UpdatePhase::Ready);
}

#[tokio::test]
async fn two_downloads_asked_for_at_once_are_one() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    let (a, b) = tokio::join!(service.download(), service.download());
    assert_eq!((a.phase, b.phase), (UpdatePhase::Ready, UpdatePhase::Ready));
    assert_eq!(FakeUpdater::count(&updater.downloads), 1);
}

#[tokio::test]
async fn a_failed_download_is_reported_and_leaves_nothing_to_install() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    *updater.download_ends.lock().unwrap() = Err(UpdateErrorKind::Corrupt);
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    let state = service.download().await;
    assert_eq!((state.phase, state.progress), (UpdatePhase::Available, None));
    assert_eq!(state.error.map(|e| (e.kind, e.during)), Some((UpdateErrorKind::Corrupt, During::Download)));
    assert_eq!(service.install().await.unwrap_err(), NOTHING_TO_INSTALL);
    // Trying again clears it.
    *updater.download_ends.lock().unwrap() = Ok(());
    let state = service.download().await;
    assert_eq!((state.phase, state.error), (UpdatePhase::Ready, None));
}

#[tokio::test]
async fn a_download_far_larger_than_a_setup_is_stopped() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    *updater.total.lock().unwrap() = Some(MAX_DOWNLOAD_BYTES + 1);
    *updater.pieces.lock().unwrap() = vec![10; 100];
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    let state = service.download().await;
    assert_eq!(state.error.map(|e| (e.kind, e.during)), Some((UpdateErrorKind::Corrupt, During::Download)));
    // Also when the server announced nothing and simply keeps sending.
    *updater.total.lock().unwrap() = None;
    *updater.pieces.lock().unwrap() = vec![MAX_DOWNLOAD_BYTES / 2, MAX_DOWNLOAD_BYTES / 2, 10, 10];
    let state = service.download().await;
    assert_eq!(state.error.map(|e| e.kind), Some(UpdateErrorKind::Corrupt));
}

#[tokio::test]
async fn a_setup_that_cannot_be_started_is_reported_and_its_notes_dropped() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    *updater.install_ends.lock().unwrap() = Err(UpdateErrorKind::Unknown);
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    service.download().await;
    assert_eq!(service.install().await.unwrap_err(), INSTALL_NOT_STARTED);
    let state = service.state().await;
    assert_eq!(state.phase, UpdatePhase::Available);
    assert_eq!(state.error.map(|e| (e.kind, e.during)), Some((UpdateErrorKind::Unknown, During::Install)));
    assert_eq!(h.saved().pending_notes, None);
    // It is downloaded and verified again before the next attempt.
    assert_eq!(service.install().await.unwrap_err(), NOTHING_TO_INSTALL);
}

#[tokio::test]
async fn two_clicks_start_the_setup_once() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    service.download().await;
    let (a, b) = tokio::join!(service.install(), service.install());
    assert_eq!((a, b), (Ok(()), Ok(())));
    assert_eq!(FakeUpdater::count(&updater.installs), 1);
}

#[tokio::test]
async fn nothing_is_downloaded_or_installed_without_an_offer() {
    let h = Harness::new();
    let updater = FakeUpdater::new(Latest::UpToDate);
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    assert_eq!(service.download().await.phase, UpdatePhase::Idle);
    assert_eq!(service.install().await.unwrap_err(), NOTHING_TO_INSTALL);
    assert_eq!(FakeUpdater::count(&updater.downloads), 0);
}

#[tokio::test]
async fn no_check_runs_while_a_download_is_ready_to_install() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    let service = h.auto("1.0.0", &updater);
    service.check().await;
    service.download().await;
    assert_eq!(service.check().await.phase, UpdatePhase::Ready);
    assert_eq!(FakeUpdater::count(&updater.checks), 1);
}

#[tokio::test]
async fn an_earlier_install_that_never_arrived_is_said_once() {
    let h = Harness::new();
    h.write_file(&StoredUpdates {
        last_run_version: Some("1.0.0".into()),
        pending_notes: Some(StoredNotes { version: "1.0.1".into(), from: Some("1.0.0".into()), notes: vec![] }),
        ..StoredUpdates::default()
    });
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    let service = h.auto("1.0.0", &updater);
    let state = service.check().await;
    assert_eq!(state.phase, UpdatePhase::Available);
    assert_eq!(state.error.map(|e| (e.kind, e.during)), Some((UpdateErrorKind::Unknown, During::Install)));
    assert_eq!(service.check().await.error, None);
}

#[tokio::test]
async fn a_manual_copy_never_asks_the_updater_even_if_it_has_one() {
    let h = Harness::new();
    h.answer(list(&["v1.0.1", "v1.0.0"]));
    let updater = FakeUpdater::new(Latest::Newer("1.0.1"));
    let service = h.service_with(UpdateMode::Manual, "1.0.0", true, Some(updater.checker()));
    let state = service.check().await;
    assert_eq!(state.offer.unwrap().version, "1.0.1");
    assert_eq!(service.download().await.phase, UpdatePhase::Available);
    assert_eq!((FakeUpdater::count(&updater.checks), FakeUpdater::count(&updater.downloads)), (0, 0));
}
