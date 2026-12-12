use assert_cmd::Command;
use std::path::PathBuf;
use sweep::cli::top::render_top_table;
use sweep::scan::top::{TopEntry, TopMode, TopOptions, TopScanResult, scan_top};
use sweep::ui::Theme;

fn sweep() -> Command {
    Command::cargo_bin("sweep").expect("cargo_bin")
}

#[test]
fn top_dirs_and_files_respect_depth_min_size_limit_and_symlinks() {
    let home = tempfile::tempdir().expect("home");
    let big_dir = home.path().join("alpha/nested/deep/too-deep");
    let medium_dir = home.path().join("beta");
    let excluded_dir = home.path().join("ignored");
    std::fs::create_dir_all(&big_dir).expect("big dir");
    std::fs::create_dir_all(&medium_dir).expect("medium dir");
    std::fs::create_dir_all(&excluded_dir).expect("excluded dir");

    std::fs::write(home.path().join("alpha/nested/a.bin"), vec![0u8; 400]).expect("a");
    std::fs::write(big_dir.join("deep.bin"), vec![0u8; 300]).expect("deep");
    std::fs::write(medium_dir.join("b.bin"), vec![0u8; 500]).expect("b");
    std::fs::write(excluded_dir.join("c.bin"), vec![0u8; 999]).expect("c");

    // Symlink target outside/inside must never be followed.
    let target_dir = home.path().join("symlink-target");
    std::fs::create_dir_all(&target_dir).expect("target");
    std::fs::write(target_dir.join("huge.bin"), vec![0u8; 2_000]).expect("huge");
    std::os::unix::fs::symlink(&target_dir, home.path().join("alpha/linked")).expect("symlink");

    // Dirs mode with depth 2, min_size 300, excluding ignored + symlink-target.
    let dirs = scan_top(&TopOptions {
        root: home.path().to_path_buf(),
        mode: TopMode::Dirs,
        depth: 2,
        min_size: 300,
        limit: 10,
        follow_mounts: false,
        exclude_paths: vec![excluded_dir.clone(), target_dir.clone()],
    })
    .expect("scan_top dirs");
    assert!(
        dirs.entries
            .iter()
            .all(|entry| !entry.path.starts_with(&excluded_dir))
    );
    assert!(
        dirs.entries
            .iter()
            .all(|entry| entry.depth.is_some_and(|d| d <= 2))
    );
    assert_eq!(dirs.entries[0].path, home.path().join("alpha"));
    assert_eq!(dirs.entries[0].bytes, 700);
    assert_eq!(dirs.entries[0].files, Some(2));
    assert_eq!(dirs.entries[0].depth, Some(1));

    // Files mode with limit 1.
    let files = scan_top(&TopOptions {
        root: home.path().to_path_buf(),
        mode: TopMode::Files,
        depth: 3,
        min_size: 350,
        limit: 1,
        follow_mounts: false,
        exclude_paths: vec![excluded_dir, target_dir],
    })
    .expect("scan_top files");
    assert_eq!(files.entries.len(), 1);
    assert_eq!(files.entries[0].path, medium_dir.join("b.bin"));
    assert_eq!(files.entries[0].bytes, 500);
    assert_eq!(files.entries[0].files, None);
    assert_eq!(files.entries[0].depth, None);
}

#[test]
fn top_empty_result_exits_zero_with_expected_copy() {
    let home = tempfile::tempdir().expect("home");
    std::fs::write(home.path().join("tiny.txt"), b"tiny").expect("tiny");
    sweep()
        .args(["top", "--min-size", "100M"])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .stdout(predicates::str::contains("nothing ≥ 100 MiB found"));

    sweep()
        .args(["--no-unicode", "top", "--min-size", "100M"])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .stdout(predicates::str::contains("nothing >= 100 MiB found"));
}

#[test]
fn top_cli_json_and_file_mode() {
    let home = tempfile::tempdir().expect("home");
    std::fs::create_dir_all(home.path().join("sub")).expect("sub");
    std::fs::write(home.path().join("sub/data.bin"), vec![0u8; 2048]).expect("data");

    let out = sweep()
        .args([
            "top",
            "--file",
            "--min-size",
            "1K",
            "--limit",
            "5",
            "--json",
        ])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&out).expect("top json");
    assert_eq!(json["version"], 1);
    assert_eq!(json["kind"], "top");
    assert_eq!(json["mode"], "files");
    let entries = json["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["bytes"], 2048);
    assert!(entries[0].get("files").is_none());
    assert!(entries[0].get("depth").is_none());
}

#[test]
fn top_table_snapshot_matches_golden() {
    let home = PathBuf::from("/home/u");
    let result = TopScanResult {
        roots: vec![home.clone()],
        mode: TopMode::Dirs,
        depth: 3,
        min_size: 100 * 1024 * 1024,
        follow_mounts: false,
        entries: vec![
            TopEntry {
                path: home.join("Projects/legacy-game/target"),
                bytes: 159_128_530_125,
                files: Some(41_233),
                depth: Some(3),
            },
            TopEntry {
                path: home.join(".cache/paru/clone/linux-zen-git/src"),
                bytes: 67_001_489_817,
                files: Some(18_100),
                depth: Some(4),
            },
            TopEntry {
                path: home.join("Downloads"),
                bytes: 44_345_537_331,
                files: Some(1_204),
                depth: Some(1),
            },
        ],
        scan_ms: 6200,
    };
    let rendered = render_top_table(
        &result,
        &home,
        &Theme {
            color: false,
            unicode: true,
        },
    );
    insta::assert_snapshot!(rendered);
}
