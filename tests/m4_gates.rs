use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime};

use sweep::ctx::Ctx;
use sweep::rules::{Detect, Rule};
use sweep::scan::ScanService;

fn scan_service(capture_candidates: bool) -> ScanService {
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
        capture_candidates,
        exclude_paths: Vec::new(),
        follow_mounts: false,
        walk_cache: Default::default(),
    }
}

#[test]
fn downloads_keep_days_rescues_newer_files() {
    let temp = tempfile::tempdir().expect("home");
    let downloads = temp.path().join("Downloads");
    std::fs::create_dir_all(&downloads).expect("downloads");
    std::fs::write(downloads.join("old.txt"), b"old").expect("old");
    std::fs::write(downloads.join("new.txt"), b"new").expect("new");

    let old = std::fs::File::options()
        .write(true)
        .open(downloads.join("old.txt"))
        .expect("old file");
    let times =
        std::fs::FileTimes::new().set_modified(SystemTime::now() - Duration::from_secs(4 * 86_400));
    old.set_times(times).expect("set old time");

    let mut ctx = Ctx::for_test(temp.path().to_path_buf());
    ctx.flags.keep_days = Some(2);
    let service = scan_service(true);
    let result = sweep::rules::downloads::DownloadsRule
        .scan(&ctx, &service)
        .expect("downloads scan");
    assert_eq!(result.info.candidates.len(), 1);
    assert!(result.info.candidates.contains(&downloads.join("old.txt")));
    assert!(
        result
            .info
            .note
            .as_deref()
            .is_some_and(|note| note.contains("preserved"))
    );
}

#[test]
fn downloads_symlink_is_guarded() {
    let temp = tempfile::tempdir().expect("home");
    let target = temp.path().join("target");
    let link = temp.path().join("Downloads");
    std::fs::create_dir_all(&target).expect("target");
    std::os::unix::fs::symlink(&target, &link).expect("download symlink");
    let ctx = Ctx::for_test(temp.path().to_path_buf());
    assert!(matches!(
        sweep::rules::downloads::DownloadsRule.detect(&ctx),
        Detect::Guarded { .. }
    ));
}

#[test]
fn cache_deep_uses_top_level_children_not_whitelist() {
    let temp = tempfile::tempdir().expect("home");
    let cache = temp.path().join(".cache");
    let firefox = cache.join("mozilla");
    let custom = cache.join("custom-tool");
    std::fs::create_dir_all(&firefox).expect("firefox");
    std::fs::create_dir_all(&custom).expect("custom");
    std::fs::write(firefox.join("disk.bin"), b"x").expect("firefox file");
    std::fs::write(custom.join("disk.bin"), b"y").expect("custom file");
    let ctx = Ctx::for_test(temp.path().to_path_buf());
    let result = sweep::rules::cache_deep::CacheDeepRule
        .scan(&ctx, &scan_service(true))
        .expect("cache deep scan");
    assert_eq!(result.info.candidates.len(), 2);
    assert!(result.info.candidates.contains(&firefox));
    assert!(result.info.candidates.contains(&custom));
}

#[test]
fn tmp_full_scans_both_sandbox_roots_and_skips_protected_entries() {
    let temp = tempfile::tempdir().expect("home");
    let ctx = Ctx::for_test(temp.path().to_path_buf());
    for root in &ctx.tmp_roots {
        std::fs::create_dir_all(root).expect("tmp root");
        std::fs::write(root.join("leftover.txt"), b"leftover").expect("tmp file");
    }
    let protected_dir = ctx.tmp_roots[0].join("systemd-private-unit");
    std::fs::create_dir_all(&protected_dir).expect("protected dir");
    std::fs::write(protected_dir.join("secret"), b"keep-me").expect("protected file");

    let result = sweep::rules::tmp_full::TmpFullRule
        .scan(&ctx, &scan_service(true))
        .expect("tmp full scan");
    assert_eq!(result.info.files, 2);
    assert!(
        result
            .info
            .candidates
            .iter()
            .all(|path| !path.starts_with(&protected_dir)),
        "protected entries must never be candidates: {:?}",
        result.info.candidates
    );
}

#[test]
fn purge_logs_partitions_live_and_archives() {
    let temp = tempfile::tempdir().expect("home");
    let ctx = Ctx::for_test(temp.path().to_path_buf());
    let mut ctx = ctx;
    ctx.var_log_root = temp.path().join("var-log");
    let live = ctx.var_log_root.join("app.log");
    let archive = ctx.var_log_root.join("app.log.1.gz");
    std::fs::create_dir_all(&ctx.var_log_root).expect("var log");
    std::fs::write(&live, b"live").expect("live log");
    std::fs::write(&archive, b"archive").expect("archive log");
    let result = sweep::rules::purge_logs::PurgeLogsRule
        .scan(&ctx, &scan_service(true))
        .expect("purge logs scan");
    assert_eq!(result.info.files, 2);
    assert_eq!(result.info.candidates, vec![archive]);
    assert_eq!(result.info.samples, vec![live]);
}

#[test]
fn p3_and_p5_render_exact_typed_copy() {
    let theme = sweep::ui::Theme {
        color: false,
        unicode: false,
    };
    let p3 = sweep::ui::confirm::RuleConfirmItem {
        id: "downloads",
        title: "Entire ~/Downloads",
        bytes: 1024,
        files: 2,
        note: None,
        samples: vec!["/tmp/x".into()],
        needs_sudo: false,
    };
    let p3_text = sweep::ui::confirm::render_p3(&p3, &theme);
    assert!(p3_text.contains("warn DESTRUCTIVE: downloads"));
    assert!(p3_text.contains("Type PURGE to confirm"));

    let p5 = sweep::ui::confirm::ConfirmItem {
        id: "docker",
        bytes: 2048,
        needs_sudo: false,
        trash: false,
    };
    let p5_text = sweep::ui::confirm::render_p5(&p5, &theme);
    assert!(p5_text.contains("warn VOLUMES"));
    assert!(p5_text.contains("Type volumes to confirm"));
}

#[test]
fn destructive_plan_requires_purge_ack() {
    use std::collections::BTreeMap;
    use sweep::exec::{GateAck, Plan, PlanItem};
    use sweep::rules::{CleanAction, Tier};

    let plan = Plan {
        selected: vec![PlanItem {
            id: "downloads",
            needs_sudo: false,
            tier: Tier::Destructive,
            action: CleanAction::DeletePaths(vec!["/tmp/x".into()]),
            paths: vec!["/tmp/x".into()],
            purge_ack: false,
            volume_confirmed: false,
            guard_overridden: false,
        }],
        gate_ack: BTreeMap::new(),
        keep_days: Some(1),
        dry_run: true,
        trash: false,
        schema: sweep::SCHEMA_VERSION,
    };
    assert!(plan.validate().is_err());

    let mut acknowledged = plan;
    acknowledged.gate_ack.insert(
        "downloads".into(),
        GateAck {
            purge_typed: true,
            caution_confirmed: false,
            volume_confirmed: false,
            at: std::time::SystemTime::now(),
        },
    );
    assert!(acknowledged.validate().is_ok());
}

#[test]
fn truncate_action_preserves_inode() {
    use std::os::unix::fs::MetadataExt as _;
    use sweep::exec::PlanItem;
    use sweep::rules::{CleanAction, Tier};

    let temp = tempfile::tempdir().expect("home");
    let log = temp.path().join("app.log");
    std::fs::write(&log, b"live log contents").expect("log");
    let before = std::fs::metadata(&log).expect("before").ino();
    let ctx = Ctx::for_test(temp.path().to_path_buf());
    let item = PlanItem {
        id: "purge-logs",
        needs_sudo: false,
        tier: Tier::Destructive,
        action: CleanAction::TruncatePaths(vec![log.clone()]),
        paths: vec![log.clone()],
        purge_ack: false,
        volume_confirmed: false,
        guard_overridden: false,
    };
    let report = sweep::exec::del::remove_items(&ctx, &item, false, None).expect("truncate");
    assert!(report.errors.is_empty());
    assert_eq!(std::fs::metadata(&log).expect("after").ino(), before);
    assert_eq!(std::fs::read(&log).expect("truncated").len(), 0);
}

#[test]
fn history_reader_is_newest_first_and_skips_malformed_lines() {
    let temp = tempfile::tempdir().expect("state");
    let state_dir = temp.path();
    for (ts, preset) in [
        ("2026-12-07T10:00:00Z", "regular"),
        ("2026-12-07T12:00:00Z", "full"),
    ] {
        let record = sweep::state::HistoryRecord {
            v: 1,
            ts: ts.into(),
            preset: preset.into(),
            mode: "interactive".into(),
            items: Vec::new(),
            freed_total: 1024,
            duration_ms: 10,
            dry_run: false,
            trash: false,
        };
        sweep::state::append_history(state_dir, &record).expect("append history");
    }
    std::fs::write(
        state_dir.join("history.jsonl"),
        format!(
            "{}\nnot-json\n",
            std::fs::read_to_string(state_dir.join("history.jsonl")).expect("history")
        ),
    )
    .expect("append malformed");

    let (records, malformed) = sweep::state::read_history(state_dir).expect("read history");
    assert_eq!(malformed, 1);
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].ts, "2026-12-07T12:00:00Z");
    assert_eq!(records[1].ts, "2026-12-07T10:00:00Z");
}

#[test]
fn history_report_schema_is_history_kind() {
    let report = sweep::report::HistoryReport::new(Vec::new());
    let json = serde_json::to_value(report).expect("history json");
    assert_eq!(json["version"], 1);
    assert_eq!(json["kind"], "history");
    assert_eq!(json["runs"].as_array().expect("runs").len(), 0);
}

#[test]
fn history_logs_render_audit_files() {
    let temp = tempfile::tempdir().expect("state");
    let logs = state_logs_dir(temp.path());
    std::fs::create_dir_all(&logs).expect("logs dir");
    std::fs::write(logs.join("20261207T120000.log"), b"audit").expect("audit log");
    let text = sweep::cli::history::render_logs(temp.path());
    assert!(text.contains("20261207T120000.log"));
}

fn state_logs_dir(state_dir: &std::path::Path) -> std::path::PathBuf {
    sweep::state::logs_dir_path(state_dir)
}

#[test]
fn destructive_actions_are_available_in_rule_results() {
    let temp = tempfile::tempdir().expect("home");
    let mut ctx = Ctx::for_test(temp.path().to_path_buf());
    ctx.tmp_roots = vec![temp.path().join("tmp")];
    ctx.var_log_root = temp.path().join("var-log");
    ctx.var_cache_root = temp.path().join("var-cache");
    std::fs::create_dir_all(&ctx.tmp_roots[0]).expect("tmp");
    std::fs::create_dir_all(&ctx.var_log_root).expect("var log");
    std::fs::create_dir_all(ctx.var_cache_root.join("pacman/pkg")).expect("pkg cache");
    let out = sweep::scan::run_with_candidates(&ctx, Arc::new(AtomicBool::new(false)), None, true);
    for id in [
        "downloads",
        "cache-deep",
        "tmp-full",
        "pkgcache-zero",
        "purge-logs",
    ] {
        assert!(
            out.results.iter().any(|result| result.id == id),
            "missing {id}"
        );
    }
}
