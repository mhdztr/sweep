mod common;

use assert_cmd::Command;
use std::path::PathBuf;
use std::time::Duration;
use sweep::exec::{ExitCode, ItemReport, RunReport, SudoPassReport};
use sweep::report::{CleanReport, HistoryReport, TopReport};
use sweep::scan::top::{TopEntry, TopMode, TopScanResult};
use sweep::state::{HistoryItem, HistoryRecord};

fn sweep() -> Command {
    Command::cargo_bin("sweep").expect("cargo_bin")
}

#[test]
fn clean_top_and_history_reports_match_golden_snapshots() {
    let clean_report = CleanReport::from_run(&RunReport {
        items: vec![
            ItemReport {
                id: "tmp",
                freed: 1_288_490_188,
                removed: 4_100,
                staged: 0,
                skipped: vec!["open fd".into()],
                errors: Vec::new(),
            },
            ItemReport {
                id: "browser-cache",
                freed: 0,
                removed: 0,
                staged: 0,
                skipped: vec!["firefox running".into()],
                errors: Vec::new(),
            },
        ],
        freed_total: 1_288_490_188,
        duration: Duration::from_millis(9211),
        dry_run: false,
        trash: false,
        aborted: false,
        exit_hint: ExitCode::Ok,
        sudo_pass: SudoPassReport {
            declined: false,
            failed: false,
            items: Vec::new(),
        },
    });
    insta::assert_snapshot!(
        "clean_report_json",
        serde_json::to_string_pretty(&clean_report).expect("clean json")
    );

    let top_report = TopReport::from_scan(&TopScanResult {
        roots: vec![PathBuf::from("/home/u")],
        mode: TopMode::Dirs,
        depth: 3,
        min_size: 100 * 1024 * 1024,
        follow_mounts: false,
        entries: vec![TopEntry {
            path: PathBuf::from("/home/u/Projects/legacy-game/target"),
            bytes: 159_123_456_789,
            files: Some(41_233),
            depth: Some(3),
        }],
        scan_ms: 6200,
    });
    insta::assert_snapshot!(
        "top_report_json",
        serde_json::to_string_pretty(&top_report).expect("top json")
    );

    let history_report = HistoryReport::new(vec![HistoryRecord {
        v: 1,
        ts: "2026-10-19T14:03:11Z".into(),
        preset: "regular".into(),
        mode: "interactive".into(),
        items: vec![HistoryItem {
            id: "tmp".into(),
            freed: 1_288_490_188,
            removed: 4_100,
            skipped: Vec::new(),
        }],
        freed_total: 60_123_456_789,
        duration_ms: 9211,
        dry_run: false,
        trash: false,
    }]);
    insta::assert_snapshot!(
        "history_report_json",
        serde_json::to_string_pretty(&history_report).expect("history json")
    );
}

#[test]
fn cli_json_commands_emit_single_document_on_stdout() {
    let home = tempfile::tempdir().expect("home");
    common::scan_fixture(home.path());

    // 1. clean --only user-cache,thumbnails,trash --yes --json (sandboxed mutation, creates history/logs)
    let clean_out = sweep()
        .args([
            "clean",
            "--only",
            "user-cache,thumbnails,trash",
            "--yes",
            "--json",
        ])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let clean_json: serde_json::Value =
        serde_json::from_slice(&clean_out).expect("single clean json");
    assert_eq!(clean_json["version"], 1);
    assert_eq!(clean_json["kind"], "clean");
    assert_eq!(clean_json["run"]["dry_run"], false);
    assert!(clean_json["run"]["freed_bytes"].as_u64().is_some());

    // 2. clean --preset safe --yes --dry-run --json
    let dry_out = sweep()
        .args([
            "clean",
            "--only",
            "user-cache,thumbnails,trash",
            "--yes",
            "--dry-run",
            "--json",
        ])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let dry_json: serde_json::Value =
        serde_json::from_slice(&dry_out).expect("single dry-run json");
    assert_eq!(dry_json["kind"], "clean");
    assert_eq!(dry_json["run"]["dry_run"], true);

    // 3. history --json --logs must not append human log table to stdout
    let hist_out = sweep()
        .args(["history", "--json", "--logs"])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let hist_json: serde_json::Value =
        serde_json::from_slice(&hist_out).expect("single history json");
    assert_eq!(hist_json["version"], 1);
    assert_eq!(hist_json["kind"], "history");
    assert!(!hist_json["runs"].as_array().expect("runs").is_empty());

    // 4. top --json
    let top_out = sweep()
        .args(["top", "--min-size", "1B", "--json"])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let top_json: serde_json::Value = serde_json::from_slice(&top_out).expect("single top json");
    assert_eq!(top_json["version"], 1);
    assert_eq!(top_json["kind"], "top");
}
