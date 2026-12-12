//! Ported from src/main/update-model.test.ts. Left out: electron-updater's error classification
//! (manifest.rs classifies the Tauri updater's failures). The progress report and the notes of
//! latest.json follow the old toProgress / embeddedNote tests.

use super::*;
use serde_json::json;

const TAG_URL: &str = "https://github.com/HydrosPlays/Pelagix/releases/tag/";

fn release(tag: &str) -> GitHubRelease {
    let version = tag.trim_start_matches('v');
    let version = version.split('+').next().unwrap();
    GitHubRelease {
        tag: tag.to_string(),
        version: version.to_string(),
        name: format!("Pelagix {tag}"),
        published_at: Some("2026-11-01T10:00:00Z".into()),
        body: format!("notes of {tag}"),
        prerelease: tag.contains('-'),
    }
}

fn with_body(tag: &str, body: &str) -> GitHubRelease {
    GitHubRelease { body: body.to_string(), ..release(tag) }
}

// ── detectUpdateMode ─────────────────────────────────────────────────────────

fn mode_of(smoke: bool, packaged: bool, portable: bool, installed: bool, updater_configured: bool) -> UpdateMode {
    detect_update_mode(&ModeInput { smoke, windows: true, packaged, portable, installed, updater_configured })
}

#[test]
fn only_a_copy_the_setup_installed_updates_itself() {
    assert_eq!(mode_of(false, true, false, true, true), UpdateMode::Auto);
    // An exe run from a build folder, or from a copied folder: no uninstaller beside it.
    assert_eq!(mode_of(false, true, false, false, true), UpdateMode::Manual);
    // The portable exe never runs the setup, even if someone puts an uninstall.exe beside it.
    assert_eq!(mode_of(false, true, true, true, true), UpdateMode::Manual);
    assert_eq!(mode_of(false, true, true, false, true), UpdateMode::Manual);
    // No usable update address or key: the release page is the way.
    assert_eq!(mode_of(false, true, false, true, false), UpdateMode::Manual);
}

#[test]
fn development_smoke_runs_and_other_systems_check_nothing() {
    assert_eq!(mode_of(true, true, false, true, true), UpdateMode::Off);
    assert_eq!(mode_of(false, false, false, true, true), UpdateMode::Off);
    assert_eq!(detect_update_mode(&ModeInput { smoke: false, windows: false, packaged: true, portable: false, installed: true, updater_configured: true }), UpdateMode::Off);
}

#[test]
fn finds_the_uninstaller_the_setup_writes() {
    assert_eq!(uninstaller_path(std::path::Path::new("C:\\Users\\u\\AppData\\Local\\Pelagix\\Pelagix.exe")), std::path::PathBuf::from("C:\\Users\\u\\AppData\\Local\\Pelagix\\uninstall.exe"));
}

// ── Download progress ────────────────────────────────────────────────────────

#[test]
fn reports_the_share_the_amount_and_the_speed() {
    assert_eq!(progress_of(394_815, Some(789_630), 500), UpdateProgress { percent: 50.0, transferred: 394_815.0, total: 789_630.0, bytes_per_second: 789_630.0 });
}

#[test]
fn never_reports_more_than_everything_or_a_share_of_an_unknown_size() {
    assert_eq!(progress_of(99, Some(10), 1000).percent, 100.0);
    assert_eq!(progress_of(5000, None, 1000), UpdateProgress { percent: 0.0, transferred: 5000.0, total: 0.0, bytes_per_second: 5000.0 });
    assert_eq!(progress_of(0, Some(0), 0), UpdateProgress { percent: 0.0, transferred: 0.0, total: 0.0, bytes_per_second: 0.0 });
    // Nothing has taken any time yet: no speed rather than an infinite one.
    assert_eq!(progress_of(100, Some(200), 0).bytes_per_second, 0.0);
}

#[test]
fn lets_the_first_report_through_and_then_one_per_interval() {
    let mut gate = ProgressGate::default();
    let passed: Vec<i64> = [0, 10, 100, 249, 250, 260, 499, 500, 2000, 2001].into_iter().filter(|at| gate.pass(1_000_000 + at)).collect();
    assert_eq!(passed, vec![0, 250, 500, 2000]);
}

#[test]
fn the_gate_does_not_jam_when_the_clock_goes_back_and_throttles_a_burst() {
    let mut gate = ProgressGate::default();
    assert!(gate.pass(5000));
    assert!(!gate.pass(5001));
    assert!(gate.pass(100));
    assert!(!gate.pass(120));
    let mut gate = ProgressGate::default();
    let passed = (0..10_000).step_by(3).filter(|at| gate.pass(*at)).count();
    assert!((39..=41).contains(&passed), "{passed}");
}

// ── reduceUpdate ─────────────────────────────────────────────────────────────

fn offer() -> UpdateOffer {
    UpdateOffer { version: "0.3.0".into(), url: format!("{TAG_URL}v0.3.0"), notes: vec![], announced: false }
}

fn run(state: &UpdateState, events: &[UpdateEvent]) -> UpdateState {
    events.iter().fold(state.clone(), |s, e| reduce_update(&s, e).unwrap_or(s))
}

fn idle() -> UpdateState {
    initial_update_state(UpdateMode::Auto, "0.2.0")
}
fn available() -> UpdateState {
    run(&idle(), &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckSucceeded { offer: Some(offer()), at: 1000 }])
}
fn downloading() -> UpdateState {
    run(&available(), &[UpdateEvent::DownloadStarted])
}
fn ready() -> UpdateState {
    run(&downloading(), &[UpdateEvent::DownloadSucceeded])
}
fn installing() -> UpdateState {
    run(&ready(), &[UpdateEvent::InstallStarted])
}
fn every_phase() -> Vec<(UpdatePhase, UpdateState)> {
    vec![
        (UpdatePhase::Idle, idle()),
        (UpdatePhase::Checking, run(&idle(), &[UpdateEvent::CheckStarted { manual: false }])),
        (UpdatePhase::Available, available()),
        (UpdatePhase::Downloading, downloading()),
        (UpdatePhase::Ready, ready()),
        (UpdatePhase::Installing, installing()),
    ]
}

fn failed_check(manual: bool) -> UpdateState {
    run(&idle(), &[UpdateEvent::CheckStarted { manual }, UpdateEvent::CheckFailed { manual, kind: UpdateErrorKind::Offline, at: 7000 }])
}

fn error(kind: UpdateErrorKind, during: During, at: i64) -> Option<UpdateError> {
    Some(UpdateError { kind, during, at })
}

#[test]
fn starts_idle_with_the_switch_on_wherever_checks_can_run() {
    let state = idle();
    assert_eq!(
        serde_json::to_value(&state).unwrap(),
        json!({ "mode": "auto", "currentVersion": "0.2.0", "autoCheck": true, "phase": "idle", "lastCheckedAt": null, "offer": null, "progress": null, "error": null, "whatsNew": null })
    );
    assert!(initial_update_state(UpdateMode::Manual, "0.2.0").auto_check);
    let off = initial_update_state(UpdateMode::Off, "0.2.0");
    assert_eq!((off.mode, off.auto_check, off.phase), (UpdateMode::Off, false, UpdatePhase::Idle));
}

#[test]
fn walks_the_whole_way_from_a_check_to_an_install() {
    let a = available();
    assert_eq!((a.phase, a.offer.clone(), a.last_checked_at, a.progress.clone(), a.error.clone()), (UpdatePhase::Available, Some(offer()), Some(1000), None, None));
    let d = downloading();
    assert_eq!((d.phase, d.progress.clone()), (UpdatePhase::Downloading, Some(ZERO_PROGRESS)));
    let half = UpdateProgress { percent: 50.0, transferred: 5.0, total: 10.0, bytes_per_second: 2.0 };
    assert_eq!(run(&d, &[UpdateEvent::DownloadProgress { progress: half.clone() }]).progress, Some(half));
    assert_eq!((ready().phase, ready().progress), (UpdatePhase::Ready, None));
    assert_eq!((installing().phase, installing().offer), (UpdatePhase::Installing, Some(offer())));
}

#[test]
fn returns_to_idle_and_records_the_time_when_there_is_nothing_newer() {
    let checked = run(&idle(), &[UpdateEvent::CheckStarted { manual: true }, UpdateEvent::CheckSucceeded { offer: None, at: 5000 }]);
    assert_eq!((checked.phase, checked.offer, checked.last_checked_at, checked.error), (UpdatePhase::Idle, None, Some(5000), None));
    // An offer that is gone from GitHub is gone here too.
    let gone = run(&available(), &[UpdateEvent::CheckStarted { manual: true }, UpdateEvent::CheckSucceeded { offer: None, at: 6000 }]);
    assert_eq!((gone.phase, gone.offer), (UpdatePhase::Idle, None));
}

#[test]
fn shows_a_failed_check_the_user_asked_for_and_leaves_last_checked_at_alone() {
    let failed = failed_check(true);
    assert_eq!((failed.phase, failed.last_checked_at, failed.error), (UpdatePhase::Idle, None, error(UpdateErrorKind::Offline, During::Check, 7000)));
}

#[test]
fn keeps_a_failed_check_of_its_own_silent() {
    assert_eq!(failed_check(false), idle());
}

#[test]
fn keeps_the_offer_when_a_later_check_fails() {
    let silent = run(&available(), &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckFailed { manual: false, kind: UpdateErrorKind::NotReady, at: 7000 }]);
    assert_eq!(silent, available());
    let shown = run(&available(), &[UpdateEvent::CheckStarted { manual: true }, UpdateEvent::CheckFailed { manual: true, kind: UpdateErrorKind::RateLimited, at: 7000 }]);
    assert_eq!((shown.phase, shown.offer, shown.last_checked_at, shown.error), (UpdatePhase::Available, Some(offer()), Some(1000), error(UpdateErrorKind::RateLimited, During::Check, 7000)));
}

#[test]
fn clears_the_last_error_when_the_user_starts_the_next_step_not_when_the_app_does() {
    let failed = failed_check(true);
    assert_eq!(run(&failed, &[UpdateEvent::CheckStarted { manual: true }]).error, None);
    assert_eq!(run(&failed, &[UpdateEvent::CheckStarted { manual: false }]).error, error(UpdateErrorKind::Offline, During::Check, 7000));
    // ...but once the app's own check has an answer, "could not check" would be a lie.
    assert_eq!(run(&failed, &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckSucceeded { offer: None, at: 8000 }]).error, None);
}

#[test]
fn lets_the_user_join_a_running_automatic_check() {
    let auto = run(&failed_check(true), &[UpdateEvent::CheckStarted { manual: false }]);
    let joined = run(&auto, &[UpdateEvent::CheckStarted { manual: true }]);
    assert_eq!((joined.phase, joined.error.clone()), (UpdatePhase::Checking, None));
    // Joining with nothing to clear changes nothing, so nothing is pushed.
    assert_eq!(reduce_update(&joined, &UpdateEvent::CheckStarted { manual: true }), None);
    assert_eq!(reduce_update(&joined, &UpdateEvent::CheckStarted { manual: false }), None);
}

#[test]
fn returns_to_available_with_the_offer_after_a_failed_or_cancelled_download() {
    let progress = UpdateProgress { percent: 40.0, transferred: 4.0, total: 10.0, bytes_per_second: 1.0 };
    let failed = run(&downloading(), &[UpdateEvent::DownloadProgress { progress }, UpdateEvent::DownloadFailed { kind: UpdateErrorKind::Corrupt, at: 9000 }]);
    assert_eq!((failed.phase, failed.offer.clone(), failed.progress.clone(), failed.error.clone()), (UpdatePhase::Available, Some(offer()), None, error(UpdateErrorKind::Corrupt, During::Download, 9000)));
    let cancelled = run(&downloading(), &[UpdateEvent::DownloadCancelled]);
    assert_eq!((cancelled.phase, cancelled.progress, cancelled.error), (UpdatePhase::Available, None, None));
    let again = run(&failed, &[UpdateEvent::DownloadStarted]);
    assert_eq!((again.phase, again.error), (UpdatePhase::Downloading, None));
}

#[test]
fn returns_to_available_when_the_installer_could_not_be_started() {
    let failed = run(&installing(), &[UpdateEvent::InstallFailed { kind: UpdateErrorKind::Unknown, at: 9500 }]);
    assert_eq!((failed.phase, failed.offer, failed.error), (UpdatePhase::Available, Some(offer()), error(UpdateErrorKind::Unknown, During::Install, 9500)));
}

#[test]
fn keeps_a_download_error_through_a_successful_automatic_check_of_the_same_version_only() {
    let failed = run(&downloading(), &[UpdateEvent::DownloadFailed { kind: UpdateErrorKind::Disk, at: 9000 }]);
    let rechecked = run(&failed, &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckSucceeded { offer: Some(offer()), at: 9900 }]);
    assert_eq!(rechecked.error, error(UpdateErrorKind::Disk, During::Download, 9000));
    let newer = UpdateOffer { version: "0.3.1".into(), url: format!("{TAG_URL}v0.3.1"), ..offer() };
    let failed_install = run(&installing(), &[UpdateEvent::InstallFailed { kind: UpdateErrorKind::Unknown, at: 9500 }]);
    for failed in [failed, failed_install] {
        let other = run(&failed, &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckSucceeded { offer: Some(newer.clone()), at: 9900 }]);
        assert_eq!((other.phase, other.offer, other.error), (UpdatePhase::Available, Some(newer.clone()), None));
        let none = run(&failed, &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckSucceeded { offer: None, at: 9900 }]);
        assert_eq!((none.phase, none.offer, none.error), (UpdatePhase::Idle, None, None));
    }
}

fn phase_events() -> Vec<UpdateEvent> {
    vec![
        UpdateEvent::CheckStarted { manual: false },
        UpdateEvent::CheckSucceeded { offer: Some(offer()), at: 1 },
        UpdateEvent::CheckSucceeded { offer: None, at: 1 },
        UpdateEvent::CheckFailed { manual: true, kind: UpdateErrorKind::Offline, at: 1 },
        UpdateEvent::DownloadStarted,
        UpdateEvent::DownloadProgress { progress: UpdateProgress { percent: 1.0, transferred: 1.0, total: 100.0, bytes_per_second: 1.0 } },
        UpdateEvent::DownloadSucceeded,
        UpdateEvent::DownloadFailed { kind: UpdateErrorKind::Disk, at: 1 },
        UpdateEvent::DownloadCancelled,
        UpdateEvent::InstallStarted,
        UpdateEvent::InstallFailed { kind: UpdateErrorKind::Unknown, at: 1 },
        UpdateEvent::InstallUnfinished { version: "0.3.0".into(), at: 1 },
    ]
}

#[test]
fn ignores_every_event_that_does_not_fit_the_phase() {
    use UpdatePhase::*;
    let fits = |event: &UpdateEvent| -> Vec<UpdatePhase> {
        match event {
            UpdateEvent::CheckStarted { .. } => vec![Idle, Available],
            UpdateEvent::CheckSucceeded { .. } | UpdateEvent::CheckFailed { .. } => vec![Checking],
            UpdateEvent::DownloadStarted | UpdateEvent::InstallUnfinished { .. } => vec![Available],
            UpdateEvent::DownloadProgress { .. } | UpdateEvent::DownloadSucceeded | UpdateEvent::DownloadFailed { .. } | UpdateEvent::DownloadCancelled => vec![Downloading],
            UpdateEvent::InstallStarted => vec![Ready],
            UpdateEvent::InstallFailed { .. } => vec![Installing],
            _ => unreachable!(),
        }
    };
    for (phase, state) in every_phase() {
        for event in phase_events() {
            let changed = reduce_update(&state, &event).is_some();
            assert_eq!(changed, fits(&event).contains(&phase), "{phase:?} {event:?}");
        }
    }
}

#[test]
fn never_leaves_a_phase_without_what_it_promises() {
    let mut events = phase_events();
    events[0] = UpdateEvent::CheckStarted { manual: true };
    events.push(UpdateEvent::Announced { version: "0.3.0".into() });
    events.push(UpdateEvent::WhatsNewSet { whats_new: None });
    let mut frontier: Vec<UpdateState> = every_phase().into_iter().map(|(_, s)| s).collect();
    for _ in 0..3 {
        frontier = frontier.iter().flat_map(|state| events.iter().map(move |e| reduce_update(state, e).unwrap_or_else(|| state.clone()))).collect();
        for state in &frontier {
            if !matches!(state.phase, UpdatePhase::Idle | UpdatePhase::Checking) {
                assert!(state.offer.is_some());
            }
            assert_eq!(state.progress.is_some(), state.phase == UpdatePhase::Downloading);
            assert_eq!((state.mode, state.current_version.as_str()), (UpdateMode::Auto, "0.2.0"));
        }
    }
}

#[test]
fn reports_an_install_an_earlier_run_started_in_vain_under_the_same_version_only() {
    let told = run(&available(), &[UpdateEvent::InstallUnfinished { version: "0.3.0".into(), at: 4000 }]);
    assert_eq!((told.phase, told.error.clone()), (UpdatePhase::Available, error(UpdateErrorKind::Unknown, During::Install, 4000)));
    assert_eq!(reduce_update(&available(), &UpdateEvent::InstallUnfinished { version: "0.2.9".into(), at: 4000 }), None);
    let later = run(&told, &[UpdateEvent::CheckStarted { manual: false }, UpdateEvent::CheckSucceeded { offer: Some(offer()), at: 5000 }]);
    assert_eq!(later.error.map(|e| e.during), Some(During::Install));
    assert_eq!(run(&told, &[UpdateEvent::DownloadStarted]).error, None);
}

#[test]
fn applies_what_updates_json_held() {
    let whats_new = WhatsNew { version: "0.2.0".into(), from: Some("0.1.0".into()), url: format!("{TAG_URL}v0.2.0"), notes: vec![] };
    let restored = run(&idle(), &[UpdateEvent::Restored { auto_check: false, last_checked_at: Some(123), whats_new: Some(whats_new.clone()) }]);
    assert_eq!((restored.auto_check, restored.last_checked_at, restored.whats_new, restored.phase), (false, Some(123), Some(whats_new), UpdatePhase::Idle));
    assert_eq!(run(&idle(), &[UpdateEvent::Restored { auto_check: true, last_checked_at: Some(123), whats_new: None }]).last_checked_at, Some(123));
    // A file that says what the defaults say changes nothing, so nothing is pushed.
    assert_eq!(reduce_update(&idle(), &UpdateEvent::Restored { auto_check: true, last_checked_at: None, whats_new: None }), None);
}

#[test]
fn switches_the_automatic_check_and_marks_the_offer_as_announced() {
    assert!(!run(&idle(), &[UpdateEvent::AutoCheckSet { enabled: false }]).auto_check);
    assert_eq!(reduce_update(&idle(), &UpdateEvent::AutoCheckSet { enabled: true }), None);
    let announced = run(&available(), &[UpdateEvent::Announced { version: "0.3.0".into() }]);
    assert!(announced.offer.as_ref().unwrap().announced);
    assert_eq!(reduce_update(&available(), &UpdateEvent::Announced { version: "0.4.0".into() }), None);
    assert_eq!(reduce_update(&idle(), &UpdateEvent::Announced { version: "0.3.0".into() }), None);
    assert_eq!(reduce_update(&announced, &UpdateEvent::Announced { version: "0.3.0".into() }), None);
    // The mark survives a download and the way back.
    assert!(run(&announced, &[UpdateEvent::DownloadStarted, UpdateEvent::DownloadCancelled]).offer.unwrap().announced);
}

#[test]
fn sets_and_drops_the_whats_new_notes_in_any_phase() {
    let whats_new = WhatsNew { version: "0.2.0".into(), from: None, url: format!("{TAG_URL}v0.2.0"), notes: vec![] };
    for (_, state) in every_phase() {
        let shown = reduce_update(&state, &UpdateEvent::WhatsNewSet { whats_new: Some(whats_new.clone()) }).unwrap();
        assert_eq!((shown.whats_new.clone(), shown.phase), (Some(whats_new.clone()), state.phase));
        assert_eq!(reduce_update(&shown, &UpdateEvent::WhatsNewSet { whats_new: None }).unwrap().whats_new, None);
        assert_eq!(reduce_update(&state, &UpdateEvent::WhatsNewSet { whats_new: None }), None);
    }
}

// ── isAutoCheckDue ───────────────────────────────────────────────────────────

#[test]
fn decides_when_an_automatic_check_is_due() {
    let now = 1_800_000_000_000;
    let due = |auto, phase, last| is_auto_check_due(auto, phase, last, now);
    // Due at the first look of a launch.
    assert!(due(true, UpdatePhase::Idle, None));
    assert!(due(true, UpdatePhase::Available, None));
    // Never while the switch is off.
    assert!(!due(false, UpdatePhase::Idle, None));
    assert!(!due(false, UpdatePhase::Idle, Some(0)));
    // Six hours after the last check of either kind.
    assert!(!due(true, UpdatePhase::Idle, Some(now)));
    assert!(!due(true, UpdatePhase::Idle, Some(now - CHECK_INTERVAL_MS + 1)));
    assert!(due(true, UpdatePhase::Idle, Some(now - CHECK_INTERVAL_MS)));
    assert!(due(true, UpdatePhase::Idle, Some(now - 3 * CHECK_INTERVAL_MS)));
    // A clock that was set back.
    assert!(due(true, UpdatePhase::Idle, Some(now + 60_000)));
    for phase in [UpdatePhase::Checking, UpdatePhase::Downloading, UpdatePhase::Ready, UpdatePhase::Installing] {
        assert!(!due(true, phase, None));
        assert!(!due(true, phase, Some(0)));
    }
}

// ── selectNotes ──────────────────────────────────────────────────────────────

fn notes_list() -> Vec<GitHubRelease> {
    // GitHub lists releases by the date of the tagged commit, not by version.
    vec![release("v0.2.1"), release("v0.4.0-beta.1"), release("v0.3.0"), GitHubRelease { name: "duplicate".into(), ..release("0.3.0") }, release("v0.2.0"), release("v0.1.0")]
}

fn tags(notes: &[GitHubRelease]) -> Vec<String> {
    notes.iter().map(|r| r.tag.clone()).collect()
}

#[test]
fn selects_every_stable_release_after_the_old_version_up_to_the_new_one() {
    let list = notes_list();
    assert_eq!(tags(&select_notes(&list, Some("0.1.0"), "0.3.0", MAX_NOTES)), vec!["v0.3.0", "v0.2.1", "v0.2.0"]);
    assert_eq!(tags(&select_notes(&list, Some("0.2.0"), "0.2.1", MAX_NOTES)), vec!["v0.2.1"]);
    let reversed: Vec<_> = list.iter().rev().cloned().collect();
    assert_eq!(tags(&select_notes(&reversed, Some("v0.1.0"), "v0.2.1", MAX_NOTES)), vec!["v0.2.1", "v0.2.0"]);
    // Only the target when the old version is not known.
    assert_eq!(tags(&select_notes(&list, None, "0.3.0", MAX_NOTES)), vec!["v0.3.0"]);
}

#[test]
fn selects_nothing_for_an_empty_backwards_or_garbage_range_or_a_list_without_the_target() {
    let list = notes_list();
    assert!(select_notes(&list, Some("0.3.0"), "0.3.0", MAX_NOTES).is_empty());
    assert!(select_notes(&list, Some("0.3.0"), "0.2.0", MAX_NOTES).is_empty());
    assert!(select_notes(&list, Some("dev"), "0.3.0", MAX_NOTES).is_empty());
    assert!(select_notes(&list, Some("0.1.0"), "latest", MAX_NOTES).is_empty());
    assert!(select_notes(&[], Some("0.1.0"), "0.3.0", MAX_NOTES).is_empty());
    // 0.5.0 is out but the saved list is older: 0.3.0's notes alone would pass for 0.5.0's.
    assert!(select_notes(&list, Some("0.2.0"), "0.5.0", MAX_NOTES).is_empty());
    assert!(select_notes(&list, None, "0.5.0", MAX_NOTES).is_empty());
}

#[test]
fn selects_prereleases_only_when_the_target_is_one() {
    let list = notes_list();
    assert_eq!(tags(&select_notes(&list, Some("0.3.0"), "0.4.0-beta.1", MAX_NOTES)), vec!["v0.4.0-beta.1"]);
    let mut with_stable = list.clone();
    with_stable.push(release("v0.4.0"));
    assert_eq!(tags(&select_notes(&with_stable, Some("0.2.1"), "0.4.0", MAX_NOTES)), vec!["v0.4.0", "v0.3.0"]);
    let mut with_beta = list.clone();
    with_beta.push(release("v0.4.0-beta.2"));
    assert_eq!(tags(&select_notes(&with_beta, Some("0.2.1"), "0.4.0-beta.2", MAX_NOTES)), vec!["v0.4.0-beta.2", "v0.4.0-beta.1", "v0.3.0"]);
    // GitHub's prerelease flag on a stable tag does not hide the target.
    let flagged = vec![GitHubRelease { prerelease: true, ..release("v0.3.0") }, release("v0.2.0")];
    assert_eq!(tags(&select_notes(&flagged, Some("0.1.0"), "0.3.0", MAX_NOTES)), vec!["v0.3.0", "v0.2.0"]);
}

#[test]
fn honours_the_limit_and_knows_whether_a_list_holds_a_version() {
    let many: Vec<_> = (1..=50).map(|i| release(&format!("v0.{i}.0"))).collect();
    assert_eq!(tags(&select_notes(&many, Some("0.0.1"), "0.50.0", 3)), vec!["v0.50.0", "v0.49.0", "v0.48.0"]);
    assert_eq!(select_notes(&many, Some("0.0.1"), "0.50.0", MAX_NOTES).len(), MAX_NOTES);
    assert!(holds_version(&notes_list(), "0.3.0"));
    assert!(!holds_version(&notes_list(), "0.5.0"));
    assert!(!holds_version(&[], "0.3.0"));
}

// ── what the page is given ───────────────────────────────────────────────────

#[test]
fn builds_every_release_url_itself() {
    assert_eq!(
        serde_json::to_value(to_release_note(&release("v0.3.0"))).unwrap(),
        json!({ "version": "0.3.0", "name": "Pelagix v0.3.0", "publishedAt": "2026-11-01T10:00:00Z", "url": format!("{TAG_URL}v0.3.0"), "body": "notes of v0.3.0" })
    );
    assert_eq!(to_release_note(&release("0.3.0")).url, format!("{TAG_URL}0.3.0"));
    assert_eq!(version_page_url("0.3.0", &[release("0.3.0")]), format!("{TAG_URL}0.3.0"));
    assert_eq!(version_page_url("0.3.0", &[release("v0.2.0")]), format!("{TAG_URL}v0.3.0"));
    assert_eq!(version_page_url("0.3.0", &[]), format!("{TAG_URL}v0.3.0"));
}

#[test]
fn builds_an_offer_from_the_notes_the_tag_and_the_announced_version() {
    let notes = vec![release("v0.3.0"), release("v0.2.1")];
    let offer = to_offer("0.3.0", &notes, &json!("v0.3.0"), None);
    assert_eq!(offer, UpdateOffer { version: "0.3.0".into(), url: format!("{TAG_URL}v0.3.0"), notes: notes.iter().map(to_release_note).collect(), announced: false });
    assert!(to_offer("0.3.0", &notes, &Value::Null, Some("0.3.0")).announced);
    assert!(!to_offer("0.3.0", &notes, &Value::Null, Some("0.2.1")).announced);
    assert_eq!(to_offer("0.3.0", &[], &json!("0.3.0"), None).url, format!("{TAG_URL}0.3.0"));
    for hint in [json!("v9.9.9"), json!("../../../evil"), json!("https://evil.example/"), json!("v0.3.0/../../x"), json!(" v0.3.0"), json!(42), Value::Null, json!({}), json!("javascript:alert(1)")] {
        assert_eq!(to_offer("0.3.0", &[], &hint, None).url, format!("{TAG_URL}v0.3.0"), "{hint}");
    }
}

#[test]
fn turns_a_stored_record_into_the_whats_new_notes() {
    let record = StoredNotes { version: "0.3.0".into(), from: Some("0.2.0".into()), notes: vec![release("0.3.0")] };
    assert_eq!(to_whats_new(&record), WhatsNew { version: "0.3.0".into(), from: Some("0.2.0".into()), url: format!("{TAG_URL}0.3.0"), notes: vec![to_release_note(&release("0.3.0"))] });
    let bare = StoredNotes { version: "0.3.0".into(), from: None, notes: vec![] };
    assert_eq!(to_whats_new(&bare), WhatsNew { version: "0.3.0".into(), from: None, url: format!("{TAG_URL}v0.3.0"), notes: vec![] });
}

// ── updates.json ─────────────────────────────────────────────────────────────

fn full() -> StoredUpdates {
    StoredUpdates {
        auto_check: false,
        last_checked_at: Some(1_800_000_000_000),
        offered_version: Some("0.3.0".into()),
        last_run_version: Some("0.2.0".into()),
        announced_version: Some("0.3.0".into()),
        rate_limited_until: Some(1_800_000_600_000),
        whats_new: Some(StoredNotes { version: "0.2.0".into(), from: Some("0.1.0".into()), notes: vec![release("v0.2.0")] }),
        pending_notes: Some(StoredNotes { version: "0.3.0".into(), from: Some("0.2.0".into()), notes: vec![release("v0.3.0"), release("v0.2.1")] }),
        cache: Some(StoredCache { fetched_at: 1_800_000_000_000, releases: vec![release("v0.3.0"), release("v0.2.1"), release("v0.2.0"), release("v0.1.0")] }),
    }
}

fn reparse(data: &StoredUpdates) -> StoredUpdates {
    parse_stored_updates(&serde_json::from_str(&serialize_stored_updates(data)).unwrap())
}

#[test]
fn round_trips_everything_it_holds() {
    assert_eq!(reparse(&full()), full());
    assert_eq!(reparse(&StoredUpdates::default()), StoredUpdates::default());
}

#[test]
fn writes_the_documented_shape() {
    assert_eq!(
        serialize_stored_updates(&StoredUpdates::default()),
        r#"{"v":1,"autoCheck":true,"lastCheckedAt":null,"offeredVersion":null,"lastRunVersion":null,"announcedVersion":null,"rateLimitedUntil":null,"whatsNew":null,"pendingNotes":null,"cache":null}"#
    );
    let written: Value = serde_json::from_str(&serialize_stored_updates(&full())).unwrap();
    let keys: Vec<&str> = written.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["v", "autoCheck", "lastCheckedAt", "offeredVersion", "lastRunVersion", "announcedVersion", "rateLimitedUntil", "whatsNew", "pendingNotes", "cache"]);
    assert_eq!(
        written["whatsNew"]["notes"][0],
        json!({ "tag": "v0.2.0", "version": "0.2.0", "name": "Pelagix v0.2.0", "publishedAt": "2026-11-01T10:00:00Z", "body": "notes of v0.2.0", "prerelease": false })
    );
}

#[test]
fn falls_back_to_the_defaults_and_keeps_the_good_fields() {
    for bad in [Value::Null, json!(42), json!("text"), json!(true), json!([]), json!({})] {
        assert_eq!(parse_stored_updates(&bad), StoredUpdates::default());
    }
    let mut mixed: Value = serde_json::from_str(&serialize_stored_updates(&full())).unwrap();
    mixed["lastCheckedAt"] = json!("yesterday");
    mixed["offeredVersion"] = json!("newest");
    mixed["announcedVersion"] = json!(3);
    mixed["whatsNew"] = json!("soon");
    mixed["cache"] = json!({ "fetchedAt": "x", "releases": "none" });
    assert_eq!(parse_stored_updates(&mixed), StoredUpdates { last_checked_at: None, offered_version: None, announced_version: None, whats_new: None, cache: None, ..full() });
    // A newer or older app's file is read field by field, whatever version it claims.
    assert_eq!(
        parse_stored_updates(&json!({ "v": 99, "autoCheck": false, "lastRunVersion": "9.0.0", "somethingNew": { "deep": true } })),
        StoredUpdates { auto_check: false, last_run_version: Some("9.0.0".into()), ..StoredUpdates::default() }
    );
    let polluted: Value = serde_json::from_str(r#"{"__proto__": {"autoCheck": false}, "constructor": {"prototype": {"x": 1}}}"#).unwrap();
    assert_eq!(parse_stored_updates(&polluted), StoredUpdates::default());
}

#[test]
fn only_accepts_real_booleans_versions_and_timestamps() {
    let hostile = json!({ "autoCheck": "false", "lastCheckedAt": -1, "lastRunVersion": "0.2", "announcedVersion": "<script>alert(1)</script>", "rateLimitedUntil": 1e308 });
    assert_eq!(parse_stored_updates(&hostile), StoredUpdates::default());
    assert!(parse_stored_updates(&json!({ "autoCheck": 0 })).auto_check);
    assert!(parse_stored_updates(&json!({ "autoCheck": null })).auto_check);
    for at in [json!(1.5), json!("1800000000000"), json!(9_007_199_254_740_993_u64), json!({}), json!([1])] {
        let parsed = parse_stored_updates(&json!({ "lastCheckedAt": at, "rateLimitedUntil": at }));
        assert_eq!((parsed.last_checked_at, parsed.rate_limited_until), (None, None), "{at}");
    }
    assert_eq!(parse_stored_updates(&json!({ "lastCheckedAt": 0 })).last_checked_at, Some(0));
    let plain = parse_stored_updates(&json!({ "lastRunVersion": "v0.2.0", "announcedVersion": " 0.3.0+build.5 ", "offeredVersion": "V0.3.0" }));
    assert_eq!((plain.last_run_version.as_deref(), plain.announced_version.as_deref(), plain.offered_version.as_deref()), (Some("0.2.0"), Some("0.3.0"), Some("0.3.0")));
}

#[test]
fn rescues_a_switched_off_automatic_check_from_a_file_that_no_longer_parses() {
    let off = StoredUpdates { auto_check: false, ..full() };
    let written = serialize_stored_updates(&off);
    let off_default = StoredUpdates { auto_check: false, ..StoredUpdates::default() };
    assert_eq!(rescue_stored_updates(&written[..written.len() - 3]), off_default);
    assert_eq!(rescue_stored_updates(&written[..40]), off_default);
    assert!(!rescue_stored_updates("{\r\n  \"v\": 1,\r\n  \"autoCheck\" : false,\r\n  \"lastCheckedAt\": nul").auto_check);
    let on = serialize_stored_updates(&full()).replace("\"autoCheck\":false", "\"autoCheck\":true");
    assert_eq!(rescue_stored_updates(&on[..on.len() - 3]), StoredUpdates::default());
    for nothing in ["", "not json", "{\"autoCheck\": fal", "{\"autoCheck\":\"false\"}", "{\"autoCheck\":falsey"] {
        assert_eq!(rescue_stored_updates(nothing), StoredUpdates::default(), "{nothing}");
    }
    // Only the start of the file is searched.
    assert!(rescue_stored_updates(&format!("{}\"autoCheck\":false", " ".repeat(RESCUE_SCAN_LENGTH))).auto_check);
}

#[test]
fn holds_stored_releases_to_the_same_rules_as_a_github_response() {
    let stored = json!({ "cache": { "fetchedAt": 5, "releases": [
        { "tag": "v0.3.0", "version": "9.9.9", "name": "n".repeat(500), "publishedAt": "never", "body": "x".repeat(200_000), "prerelease": "yes", "url": "https://evil.example/" },
        { "tag": "../../etc/passwd", "body": "x" },
        { "tag": "v0.2.0", "name": 7, "body": null },
        { "tag": "v0.2.0", "name": "same version again" },
        "v0.1.0", null, 42, ["v0.1.0"]
    ] } });
    let cache = parse_stored_updates(&stored).cache.unwrap();
    assert_eq!(cache.fetched_at, 5);
    assert_eq!(
        cache.releases,
        vec![
            GitHubRelease { tag: "v0.3.0".into(), version: "0.3.0".into(), name: String::new(), published_at: None, body: "x".repeat(125_000), prerelease: false },
            GitHubRelease { tag: "v0.2.0".into(), version: "0.2.0".into(), name: String::new(), published_at: None, body: String::new(), prerelease: false },
        ]
    );
    // Sorted and capped.
    let many: Vec<Value> = (0..500).map(|i| json!({ "tag": format!("v0.{i}.0") })).collect();
    assert_eq!(parse_stored_updates(&json!({ "cache": { "fetchedAt": 1, "releases": many.clone() } })).cache.unwrap().releases.len(), 100);
    let notes = parse_stored_updates(&json!({ "whatsNew": { "version": "1.0.0", "notes": many } })).whats_new.unwrap().notes;
    assert_eq!((notes.len(), notes[0].tag.as_str()), (MAX_NOTES, "v0.19.0"));
}

#[test]
fn drops_an_empty_cache_and_a_notes_record_without_a_version() {
    assert_eq!(parse_stored_updates(&json!({ "cache": { "fetchedAt": 1, "releases": [] } })).cache, None);
    assert_eq!(parse_stored_updates(&json!({ "cache": { "fetchedAt": 1, "releases": [{ "tag": "nightly" }] } })).cache, None);
    assert_eq!(parse_stored_updates(&json!({ "whatsNew": { "version": "latest", "notes": [] } })).whats_new, None);
    assert_eq!(parse_stored_updates(&json!({ "pendingNotes": { "notes": [{ "tag": "v0.3.0" }] } })).pending_notes, None);
    let odd = parse_stored_updates(&json!({ "whatsNew": [], "pendingNotes": 3 }));
    assert_eq!((odd.whats_new, odd.pending_notes), (None, None));
    // A record whose notes or old version are unusable is kept.
    assert_eq!(
        parse_stored_updates(&json!({ "whatsNew": { "version": "v0.3.0", "from": "earlier", "notes": "none" } })).whats_new,
        Some(StoredNotes { version: "0.3.0".into(), from: None, notes: vec![] })
    );
    assert_eq!(parse_stored_updates(&json!({ "whatsNew": { "version": "0.3.0", "from": "0.3.0" } })).whats_new.unwrap().from, None);
    assert_eq!(parse_stored_updates(&json!({ "whatsNew": { "version": "0.3.0", "from": "0.4.0" } })).whats_new.unwrap().from, None);
}

#[test]
fn never_writes_more_than_the_size_cap_the_cache_goes_first_then_the_notes() {
    let big = |tag: &str| with_body(tag, &"é".repeat(120_000)); // 240 kB each in UTF-8
    let big_cache = StoredUpdates { cache: Some(StoredCache { fetched_at: 1, releases: (0..12).map(|i| big(&format!("v1.{i}.0"))).collect() }), ..full() };
    let without_cache = serialize_stored_updates(&big_cache);
    assert!(without_cache.len() <= MAX_UPDATES_BYTES);
    assert_eq!(reparse(&big_cache), StoredUpdates { cache: None, ..full() });

    let big_notes = StoredUpdates {
        whats_new: Some(StoredNotes { version: "1.11.0".into(), from: Some("0.2.0".into()), notes: (0..12).map(|i| big(&format!("v1.{i}.0"))).collect() }),
        ..big_cache
    };
    let bare = serialize_stored_updates(&big_notes);
    assert!(bare.len() < 1000);
    assert_eq!(
        reparse(&big_notes),
        StoredUpdates {
            cache: None,
            whats_new: Some(StoredNotes { version: "1.11.0".into(), from: Some("0.2.0".into()), notes: vec![] }),
            pending_notes: Some(StoredNotes { version: "0.3.0".into(), from: Some("0.2.0".into()), notes: vec![] }),
            ..full()
        }
    );
    // A realistic cache fits.
    let realistic = StoredUpdates { cache: Some(StoredCache { fetched_at: 1, releases: (0..20).map(|i| with_body(&format!("v0.{i}.0"), &"x".repeat(3500))).collect() }), ..full() };
    let text = serialize_stored_updates(&realistic);
    assert!(text.len() < 100_000);
    assert_eq!(reparse(&realistic).cache.unwrap().releases.len(), 20);
}

// ── decideWhatsNew ───────────────────────────────────────────────────────────

fn stored(change: impl FnOnce(&mut StoredUpdates)) -> StoredUpdates {
    let mut s = StoredUpdates::default();
    change(&mut s);
    s
}

fn decide(running: &str, had_updates_file: bool, had_save_file: bool, stored: &StoredUpdates) -> WhatsNewDecision {
    decide_whats_new(&WhatsNewInput { running, had_updates_file, had_save_file, stored })
}

fn notes_record(version: &str, from: Option<&str>, notes: Vec<GitHubRelease>) -> Option<StoredNotes> {
    Some(StoredNotes { version: version.into(), from: from.map(Into::into), notes })
}

fn some_notes() -> Vec<GitHubRelease> {
    vec![release("v0.3.0")]
}

#[test]
fn fresh_install_records_only_the_version() {
    let d = decide("0.2.0", false, false, &stored(|_| {}));
    assert_eq!(d, WhatsNewDecision { stored: stored(|s| s.last_run_version = Some("0.2.0".into())), changed: true, show: None, fetch: false });
}

#[test]
fn upgrade_from_0_1_0_fetches_the_notes() {
    let d = decide("0.2.0", false, true, &stored(|_| {}));
    let expected = stored(|s| {
        s.last_run_version = Some("0.2.0".into());
        s.whats_new = notes_record("0.2.0", Some("0.1.0"), vec![]);
    });
    assert_eq!(d, WhatsNewDecision { stored: expected, changed: true, show: None, fetch: true });
    let same = decide("0.1.0", false, true, &stored(|_| {}));
    assert_eq!((same.changed, same.show, same.fetch, same.stored), (true, None, false, stored(|s| s.last_run_version = Some("0.1.0".into()))));
}

#[test]
fn same_version_as_last_time_changes_nothing() {
    let before = stored(|s| s.last_run_version = Some("0.2.0".into()));
    assert_eq!(decide("0.2.0", true, true, &before), WhatsNewDecision { stored: before.clone(), changed: false, show: None, fetch: false });
}

#[test]
fn updated_in_the_app_shows_the_saved_notes_at_once_or_fetches_them() {
    let before = stored(|s| {
        s.last_run_version = Some("0.2.0".into());
        s.pending_notes = notes_record("0.3.0", Some("0.2.0"), some_notes());
    });
    let d = decide("0.3.0", true, true, &before);
    assert_eq!((d.show.clone(), d.fetch, d.changed), (notes_record("0.3.0", Some("0.2.0"), some_notes()), false, true));
    assert_eq!(
        d.stored,
        stored(|s| {
            s.last_run_version = Some("0.3.0".into());
            s.whats_new = notes_record("0.3.0", Some("0.2.0"), some_notes());
        })
    );
    let empty = stored(|s| {
        s.last_run_version = Some("0.2.0".into());
        s.pending_notes = notes_record("0.3.0", Some("0.2.0"), vec![]);
    });
    let d = decide("0.3.0", true, true, &empty);
    assert_eq!((d.show.clone(), d.fetch, d.changed), (None, true, true));
    assert_eq!((d.stored.whats_new, d.stored.pending_notes), (notes_record("0.3.0", Some("0.2.0"), vec![]), None));
}

#[test]
fn updated_by_hand_fetches_the_notes_and_drops_stale_saved_ones() {
    let d = decide("0.3.0", true, true, &stored(|s| s.last_run_version = Some("0.2.0".into())));
    let expected = stored(|s| {
        s.last_run_version = Some("0.3.0".into());
        s.whats_new = notes_record("0.3.0", Some("0.2.0"), vec![]);
    });
    assert_eq!(d, WhatsNewDecision { stored: expected, changed: true, show: None, fetch: true });
    let before = stored(|s| {
        s.last_run_version = Some("0.2.0".into());
        s.pending_notes = notes_record("0.3.0", Some("0.2.0"), some_notes());
    });
    let past = decide("0.4.0", true, true, &before);
    assert_eq!((past.stored.pending_notes, past.stored.whats_new, past.show, past.fetch), (None, notes_record("0.4.0", Some("0.2.0"), vec![]), None, true));
    // An install that did not happen: the saved notes wait for the version they belong to.
    assert_eq!(decide("0.2.0", true, true, &before), WhatsNewDecision { stored: before.clone(), changed: false, show: None, fetch: false });
}

#[test]
fn shows_a_record_until_it_is_dismissed_and_retries_a_missing_fetch() {
    let before = stored(|s| {
        s.last_run_version = Some("0.3.0".into());
        s.whats_new = notes_record("0.3.0", Some("0.2.0"), some_notes());
    });
    assert_eq!(decide("0.3.0", true, true, &before), WhatsNewDecision { stored: before.clone(), changed: false, show: notes_record("0.3.0", Some("0.2.0"), some_notes()), fetch: false });
    let empty = stored(|s| {
        s.last_run_version = Some("0.3.0".into());
        s.whats_new = notes_record("0.3.0", Some("0.2.0"), vec![]);
    });
    assert_eq!(decide("0.3.0", true, true, &empty), WhatsNewDecision { stored: empty.clone(), changed: false, show: None, fetch: true });
    // Updated again before reading it: replaced.
    let again = decide("0.4.0", true, true, &before);
    assert_eq!((again.stored.whats_new, again.fetch), (notes_record("0.4.0", Some("0.3.0"), vec![]), true));
}

#[test]
fn an_older_copy_sharing_the_folder_changes_nothing_and_old_records_go() {
    let before = stored(|s| {
        s.last_run_version = Some("0.4.0".into());
        s.whats_new = notes_record("0.4.0", Some("0.3.0"), some_notes());
        s.pending_notes = notes_record("0.5.0", Some("0.4.0"), some_notes());
    });
    assert_eq!(decide("0.3.0", true, true, &before), WhatsNewDecision { stored: before.clone(), changed: false, show: None, fetch: false });
    let left_behind = stored(|s| {
        s.last_run_version = Some("0.4.0".into());
        s.whats_new = notes_record("0.3.0", Some("0.2.0"), some_notes());
    });
    let d = decide("0.4.0", true, true, &left_behind);
    assert_eq!((d.changed, d.show, d.fetch, d.stored.whats_new), (true, None, false, None));
}

#[test]
fn handles_unreadable_files_prereleases_v_prefixes_and_garbage_versions() {
    // The file existed, so an updater-era version ran before; which one is not known.
    assert_eq!(decide("0.3.0", true, true, &stored(|_| {})), WhatsNewDecision { stored: stored(|s| s.last_run_version = Some("0.3.0".into())), changed: true, show: None, fetch: false });
    let pre = decide("0.3.0", true, true, &stored(|s| s.last_run_version = Some("0.3.0-beta.1".into())));
    assert_eq!(pre.stored.whats_new, notes_record("0.3.0", Some("0.3.0-beta.1"), vec![]));
    let v = decide("v0.2.0", false, true, &stored(|_| {}));
    assert_eq!((v.stored.last_run_version.as_deref(), v.stored.whats_new.map(|w| w.version)), (Some("0.2.0"), Some("0.2.0".to_string())));
    let before = stored(|s| {
        s.last_run_version = Some("0.2.0".into());
        s.pending_notes = notes_record("0.3.0", Some("0.2.0"), some_notes());
    });
    assert_eq!(decide("dev", true, true, &before), WhatsNewDecision { stored: before.clone(), changed: false, show: None, fetch: false });
}

#[test]
fn is_settled_after_one_launch() {
    let inputs = [
        stored(|_| {}),
        stored(|s| s.last_run_version = Some("0.2.0".into())),
        stored(|s| {
            s.last_run_version = Some("0.2.0".into());
            s.pending_notes = notes_record("0.3.0", Some("0.2.0"), some_notes());
        }),
        stored(|s| {
            s.last_run_version = Some("0.9.0".into());
            s.whats_new = notes_record("0.9.0", None, some_notes());
        }),
    ];
    for before in &inputs {
        for (had_updates_file, had_save_file) in [(false, false), (false, true), (true, true)] {
            let first = decide("0.3.0", had_updates_file, had_save_file, before);
            let second = decide("0.3.0", true, true, &first.stored);
            assert!(!second.changed);
            assert_eq!(second.stored, first.stored);
        }
    }
}

// ── The notes of latest.json ─────────────────────────────────────────────────

#[test]
fn uses_the_markdown_the_release_build_wrote_into_latest_json() {
    let md = "## What is new in 1.0.1\r\n\r\n- **Bold** item\r\n";
    let note = embedded_note("1.0.1", Some(md)).unwrap();
    assert_eq!((note.tag.as_str(), note.version.as_str(), note.name.as_str(), note.body.as_str(), note.prerelease), ("v1.0.1", "1.0.1", "", md, false));
    assert_eq!(note.published_at, None);
}

#[test]
fn never_uses_html_an_empty_text_or_no_text() {
    for html in ["<ul>\n<li>New: thing</li></ul>", "<p>Hello</p>", "  \n<h2>Title</h2>", "<!-- generated -->\n## Notes"] {
        assert_eq!(embedded_note("1.0.1", Some(html)), None, "{html}");
    }
    assert_eq!(embedded_note("1.0.1", Some("  \r\n ")), None);
    assert_eq!(embedded_note("1.0.1", None), None);
    // Not a version: nothing to file it under.
    assert_eq!(embedded_note("latest", Some("notes")), None);
}

#[test]
fn caps_the_embedded_text_like_a_release_body() {
    let long = "x".repeat(crate::updates::releases::MAX_BODY_LENGTH + 10);
    assert_eq!(embedded_note("1.0.1", Some(&long)).unwrap().body.len(), crate::updates::releases::MAX_BODY_LENGTH);
}
