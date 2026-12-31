//! CLI surface smoke tests: parsing, help/version, exit codes, stubs.
//! Spec: docs/CLI-UX.md, messages here are copy-locked.
//!
//! Env-mutating tests live in `env_guard.rs` / `sandbox.rs` (own processes);
//! this file only spawns child processes and must stay env-clean, `.env(...)`
//! below sets variables on the *child* only, which is the sanctioned pattern
//! for CLI tests (plan §4).

mod common;

use assert_cmd::Command;

fn sweep() -> Command {
    Command::cargo_bin("sweep").expect("cargo_bin")
}

#[test]
fn version_reports_package_version() {
    sweep()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicates::str::contains(concat!(
            "sweep ",
            env!("CARGO_PKG_VERSION")
        )));
}

#[test]
fn help_lists_every_documented_command() {
    let out = String::from_utf8(
        sweep()
            .arg("--help")
            .assert()
            .success()
            .get_output()
            .stdout
            .clone(),
    )
    .expect("utf8");

    for cmd in [
        "scan",
        "clean",
        "top",
        "history",
        "doctor",
        "rules",
        "config",
        "completion",
    ] {
        assert!(out.contains(cmd), "help must document `{cmd}`:\n{out}");
    }
    for flag in [
        "--dry-run",
        "--json",
        "--keep-days",
        "--trash",
        "--yes",
        "--preset",
    ] {
        assert!(out.contains(flag), "help must document `{flag}`:\n{out}");
    }
}

#[test]
fn no_args_in_a_pipe_requires_a_tty() {
    // No args dispatches to `clean` (CLI-UX section 1); assert_cmd gives the child
    // pipes, not a pty, so the no-TTY preflight fires: exit 1 + the copy.
    let dir = tempfile::tempdir().expect("tempdir");
    sweep()
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .failure()
        .code(1)
        .stdout(predicates::str::is_empty())
        .stderr(predicates::str::contains("interactive mode requires a TTY"));
}

#[test]
fn clean_without_tty_errors_and_exits_1() {
    // CLI-UX section 1/section 5: never hang, never enter raw mode, no partial frame.
    let dir = tempfile::tempdir().expect("tempdir");
    sweep()
        .arg("clean")
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .failure()
        .code(1)
        .stdout(predicates::str::is_empty())
        .stderr(predicates::str::contains(
            "error: interactive mode requires a TTY; use --preset/--only with --yes",
        ));
}

#[test]
fn clean_json_without_tty_is_refused() {
    // Ordering is pinned: the TTY preflight runs BEFORE the --json refusal.
    let dir = tempfile::tempdir().expect("tempdir");
    sweep()
        .args(["clean", "--json"])
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .failure()
        .code(1)
        .stdout(predicates::str::is_empty())
        .stderr(predicates::str::contains("interactive mode requires a TTY"));
}

#[test]
fn config_and_top_commands_are_implemented() {
    let home = tempfile::tempdir().expect("home");
    sweep()
        .args(["config", "path"])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .stdout(predicates::str::contains(".config/sweep/config.toml"));

    sweep()
        .args(["top", "--min-size", "100M"])
        .env("SWEEP_HOME", home.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .stdout(predicates::str::contains("nothing"));
}

#[test]
fn completion_renders_bash_script() {
    sweep()
        .args(["completion", "bash"])
        .assert()
        .success()
        .stdout(predicates::str::contains("sweep"));
}

#[test]
fn hidden_internal_pass_flag_is_hidden_but_parses() {
    let help = String::from_utf8(
        sweep()
            .arg("--help")
            .assert()
            .success()
            .get_output()
            .stdout
            .clone(),
    )
    .expect("utf8");
    assert!(!help.contains("internal-system-pass"), "must stay hidden");

    sweep()
        .args(["internal-system-pass", "/tmp/nonexistent-plan.json"])
        .assert()
        .failure()
        .code(3)
        .stdout(predicates::str::contains("\"ok\":false"))
        .stderr(predicates::str::contains("system pass refused"));
}

#[test]
fn hidden_internal_man_page_renders_troff_and_stays_hidden() {
    let help = String::from_utf8(
        sweep()
            .arg("--help")
            .assert()
            .success()
            .get_output()
            .stdout
            .clone(),
    )
    .expect("utf8");
    assert!(!help.contains("internal-man-page"), "must stay hidden");

    let dir = tempfile::tempdir().expect("tempdir");
    let man_path = dir.path().join("man/sweep.1");
    sweep()
        .args(["internal-man-page", man_path.to_str().expect("utf8 path")])
        .assert()
        .success();
    let contents = std::fs::read_to_string(&man_path).expect("man page written");
    assert!(contents.contains(".TH sweep 1"), "troff header missing");
}

#[test]
fn destructive_bypass_flag_parses_and_is_hidden() {
    let help = String::from_utf8(
        sweep()
            .arg("--help")
            .assert()
            .success()
            .get_output()
            .stdout
            .clone(),
    )
    .expect("utf8");
    assert!(!help.contains("--i-know-what-im-doing"));

    // Parses globally even after a subcommand. `scan` ignores both flags
    // (read-only, M1) and exits 0 against a sandboxed fixture home.
    let dir = tempfile::tempdir().expect("tempdir");
    common::scan_fixture(dir.path());
    sweep()
        .args(["scan", "--i-know-what-im-doing", "--dry-run"])
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success();
}

#[test]
fn doctor_command_is_implemented() {
    sweep()
        .args(["doctor"])
        .assert()
        .success()
        .stdout(predicates::str::contains("host:"));
}

#[test]
fn history_command_is_implemented() {
    sweep().args(["history"]).assert().success();
}

#[test]
fn scan_exits_zero_on_fixture() {
    let dir = tempfile::tempdir().expect("tempdir");
    common::scan_fixture(dir.path());
    sweep()
        .arg("scan")
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .stdout(predicates::str::contains("reclaimable:"));
}

#[test]
fn rules_list_no_unicode_outputs_only_ascii() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = sweep()
        .args(["--no-unicode", "rules", "list"])
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    assert!(
        output.is_ascii(),
        "rules list --no-unicode output must be ASCII: {:?}",
        String::from_utf8_lossy(&output)
    );
}

#[test]
fn rules_list_json_matches_catalog() {
    let dir = tempfile::tempdir().expect("tempdir");
    let output = sweep()
        .args(["--json", "rules", "list"])
        .env("SWEEP_HOME", dir.path())
        .env("SWEEP_TEST_GUARD", "1")
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let actual: serde_json::Value = serde_json::from_slice(&output).expect("rules JSON");
    let actual = actual["rules"].as_array().expect("rules array");
    let expected: Vec<_> = include_str!("../docs/RULES-CATALOG.md")
        .lines()
        .filter_map(|line| {
            let cells: Vec<_> = line
                .trim()
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect();
            if cells.len() != 5 || !cells[0].chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let id = cells[1].trim_matches('`');
            let tier = match cells[2] {
                "+" => "safe",
                "!" => "caution",
                "#" => "destructive",
                "~" => "report",
                _ => return None,
            };
            let needs_sudo = match cells[3] {
                "sudo" => Some(true),
                "sudo*" => None,
                _ => Some(false),
            };
            Some((id.to_owned(), tier, needs_sudo))
        })
        .collect();

    assert_eq!(actual.len(), expected.len(), "catalog rule count");
    for (entry, (id, tier, needs_sudo)) in actual.iter().zip(expected) {
        assert_eq!(entry["id"], id);
        assert_eq!(entry["tier"], tier);
        if let Some(needs_sudo) = needs_sudo {
            assert_eq!(entry["needs_sudo"], needs_sudo, "rule {id}");
        }
        assert!(entry["state"].is_string());
    }
}
