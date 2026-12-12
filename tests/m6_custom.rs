use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use sweep::config::CustomRuleConfig;
use sweep::ctx::Ctx;
use sweep::rules::{Rule, custom::CustomRule};
use sweep::scan::ScanService;

fn service() -> ScanService {
    ScanService {
        cancel: Arc::new(AtomicBool::new(false)),
        events: None,
        pool: Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .expect("thread pool"),
        ),
        now: SystemTime::now(),
        capture_candidates: true,
        exclude_paths: Vec::new(),
        follow_mounts: false,
        walk_cache: Default::default(),
    }
}

fn config() -> CustomRuleConfig {
    CustomRuleConfig {
        id: "old-downloads".into(),
        title: "Old downloads".into(),
        paths: vec!["~/Downloads".into()],
        glob: "*.log".into(),
        older_than_days: 7,
        tier: "caution".into(),
        sudo: false,
    }
}

#[test]
fn custom_rule_scans_only_glob_matches_older_than_cutoff() {
    let home = tempfile::tempdir().expect("home");
    let downloads = home.path().join("Downloads");
    std::fs::create_dir_all(&downloads).expect("downloads");
    let old_log = downloads.join("old.log");
    let new_log = downloads.join("new.log");
    let ignored = downloads.join("old.txt");
    std::fs::write(&old_log, b"old log").expect("old log");
    std::fs::write(&new_log, b"new log").expect("new log");
    std::fs::write(&ignored, b"ignored").expect("ignored");
    let old = std::fs::File::options()
        .write(true)
        .open(&old_log)
        .expect("old file");
    old.set_times(
        std::fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(8 * 86_400)),
    )
    .expect("old timestamp");

    let rule = CustomRule::new(config());
    let ctx = Ctx::for_test(home.path().to_path_buf());
    let result = rule.scan(&ctx, &service()).expect("custom scan");
    assert_eq!(result.info.candidates, vec![old_log]);
    assert_eq!(result.info.files, 1);
}

#[test]
fn custom_rules_are_added_to_both_registries() {
    let config = config();
    assert!(
        sweep::rules::registry_with_custom(std::slice::from_ref(&config))
            .iter()
            .any(|rule| rule.id() == "old-downloads")
    );
    assert!(
        sweep::rules::scan_registry_with_custom(&[config])
            .iter()
            .any(|rule| rule.id() == "old-downloads")
    );
}

#[test]
fn custom_rule_guards_symlink_roots() {
    let home = tempfile::tempdir().expect("home");
    let target = home.path().join("real");
    std::fs::create_dir_all(&target).expect("target");
    std::os::unix::fs::symlink(&target, home.path().join("alias")).expect("alias");
    let mut config = config();
    config.paths = vec!["~/alias".into()];
    let rule = CustomRule::new(config);
    let ctx = Ctx::for_test(home.path().to_path_buf());
    assert!(matches!(
        rule.detect(&ctx),
        sweep::rules::Detect::Guarded { .. }
    ));
}

#[test]
fn custom_clean_plan_carries_captured_paths() {
    let home = tempfile::tempdir().expect("home");
    let path = home.path().join("candidate.log");
    std::fs::write(&path, b"old").expect("candidate");
    std::fs::File::options()
        .write(true)
        .open(&path)
        .expect("candidate file")
        .set_times(
            std::fs::FileTimes::new()
                .set_modified(SystemTime::now() - Duration::from_secs(8 * 86_400)),
        )
        .expect("old timestamp");
    let mut config = config();
    config.paths = vec![home.path().to_string_lossy().into_owned()];
    let mut ctx = Ctx::for_test(home.path().to_path_buf());
    ctx.config.custom = vec![config];
    let output =
        sweep::scan::run_with_candidates(&ctx, Arc::new(AtomicBool::new(false)), None, true);
    let result = output
        .results
        .iter()
        .find(|result| result.id == "old-downloads")
        .expect("custom result");
    assert_eq!(result.info.candidates, vec![path]);
}

#[test]
fn configured_custom_rule_cleans_its_captured_file() {
    use std::collections::BTreeMap;
    use sweep::exec::{GateAck, Plan};
    use sweep::ui::checklist::Selected;

    let home = tempfile::tempdir().expect("home");
    let root = home.path().join("Archives");
    std::fs::create_dir_all(&root).expect("archive root");
    let candidate = root.join("old.log");
    std::fs::write(&candidate, b"old").expect("candidate");
    std::fs::File::options()
        .write(true)
        .open(&candidate)
        .expect("candidate file")
        .set_times(
            std::fs::FileTimes::new()
                .set_modified(SystemTime::now() - Duration::from_secs(8 * 86_400)),
        )
        .expect("old timestamp");

    let mut rule = config();
    rule.paths = vec!["~/Archives".into()];
    let mut ctx = Ctx::for_test(home.path().to_path_buf());
    ctx.config.custom = vec![rule];
    let output =
        sweep::scan::run_with_candidates(&ctx, Arc::new(AtomicBool::new(false)), None, true);
    let result = output
        .results
        .iter()
        .find(|result| result.id == "old-downloads")
        .expect("custom result");
    let selected = [Selected {
        id: result.id,
        bytes: result.info.bytes,
        needs_sudo: result.needs_sudo,
        guard_overridden: false,
    }];
    let plan = Plan {
        selected: sweep::cli::clean::build_plan_items(&selected, &output.results),
        gate_ack: BTreeMap::from([(
            "old-downloads".to_string(),
            GateAck {
                purge_typed: false,
                caution_confirmed: true,
                volume_confirmed: false,
                at: SystemTime::now(),
            },
        )]),
        keep_days: Some(1),
        dry_run: false,
        trash: false,
        schema: sweep::SCHEMA_VERSION,
    };
    let report = sweep::exec::execute(&ctx, &plan).expect("custom cleanup");
    assert_eq!(report.exit_hint, sweep::exec::ExitCode::Ok);
    assert!(!candidate.exists());
}
