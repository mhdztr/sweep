use assert_cmd::Command;

fn sweep() -> Command {
    Command::cargo_bin("sweep").expect("cargo_bin")
}

fn sandbox<'a>(command: &'a mut Command, home: &std::path::Path) -> &'a mut Command {
    command.env("SWEEP_HOME", home).env("SWEEP_TEST_GUARD", "1")
}

#[test]
fn config_path_and_init_use_sandbox_location_and_mode_0600() {
    use std::os::unix::fs::PermissionsExt as _;

    let home = tempfile::tempdir().expect("home");
    let path = home.path().join(".config/sweep/config.toml");
    sandbox(&mut sweep(), home.path())
        .args(["config", "path"])
        .assert()
        .success()
        .stdout(predicates::str::contains(path.display().to_string()));

    sandbox(&mut sweep(), home.path())
        .args(["config", "init"])
        .assert()
        .success();
    let metadata = std::fs::metadata(&path).expect("created config");
    assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    sweep::config::load_from(Some(&path)).expect("generated template parses");

    sandbox(&mut sweep(), home.path())
        .args(["config", "init"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("use --force"));
    sandbox(&mut sweep(), home.path())
        .args(["config", "init", "--force"])
        .assert()
        .success();
}

#[test]
fn config_edit_without_editor_prints_resolved_path() {
    let home = tempfile::tempdir().expect("home");
    let expected = home.path().join(".config/sweep/config.toml");
    sandbox(&mut sweep(), home.path())
        .env_remove("EDITOR")
        .args(["config", "edit"])
        .assert()
        .success()
        .stdout(predicates::str::contains(expected.display().to_string()));
}

#[test]
fn config_init_force_refuses_symlink_targets() {
    let home = tempfile::tempdir().expect("home");
    let config_dir = home.path().join(".config/sweep");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    let target = home.path().join("important.txt");
    std::fs::write(&target, b"preserve").expect("target");
    std::os::unix::fs::symlink(&target, config_dir.join("config.toml")).expect("config symlink");
    sandbox(&mut sweep(), home.path())
        .args(["config", "init", "--force"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("not a regular file"));
    assert_eq!(
        std::fs::read(&target).expect("target contents"),
        b"preserve"
    );
}

#[test]
fn config_edit_passes_editor_arguments_without_a_shell() {
    let home = tempfile::tempdir().expect("home");
    let editor = home.path().join("fake-editor");
    let args_file = home.path().join("editor-args");
    std::fs::write(
        &editor,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$EDITOR_ARGS_FILE\"\n",
    )
    .expect("editor script");
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&editor, std::fs::Permissions::from_mode(0o700))
        .expect("editor executable");

    let editor_command = format!("{} --wait", editor.display());
    sandbox(&mut sweep(), home.path())
        .env("EDITOR", editor_command)
        .env("EDITOR_ARGS_FILE", &args_file)
        .args(["config", "edit"])
        .assert()
        .success();
    let args = std::fs::read_to_string(args_file).expect("editor argv");
    assert!(args.starts_with("--wait\n"));
    assert!(args.contains(".config/sweep/config.toml"));
}

#[test]
fn scan_excludes_and_rule_toggles_are_honored_end_to_end() {
    let home = tempfile::tempdir().expect("home");
    let config_path = home.path().join(".config/sweep/config.toml");
    std::fs::create_dir_all(config_path.parent().expect("config dir")).expect("mkdir");
    std::fs::create_dir_all(home.path().join(".cache/keep-dir")).expect("keep dir");
    std::fs::create_dir_all(home.path().join(".cache/drop-dir")).expect("drop dir");
    std::fs::create_dir_all(home.path().join("Downloads")).expect("downloads");
    std::fs::write(home.path().join(".cache/keep-dir/a.bin"), vec![0u8; 1024]).expect("a");
    std::fs::write(home.path().join(".cache/drop-dir/b.bin"), vec![0u8; 2048]).expect("b");
    std::fs::write(home.path().join("Downloads/old.iso"), vec![0u8; 512]).expect("iso");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 86_400);
    for path in [
        home.path().join(".cache/keep-dir"),
        home.path().join(".cache/keep-dir/a.bin"),
        home.path().join(".cache/drop-dir"),
        home.path().join(".cache/drop-dir/b.bin"),
        home.path().join("Downloads/old.iso"),
    ] {
        std::fs::File::open(&path)
            .expect("open")
            .set_times(std::fs::FileTimes::new().set_modified(old))
            .expect("mtime");
    }

    std::fs::write(
        &config_path,
        r#"
[general]
preset = "safe"
keep_days = 5

[scan]
exclude_paths = ["~/.cache/keep-dir"]

[rules.downloads]
enabled = false

[rules.apt-cache-clean]
enabled = false
"#,
    )
    .expect("write config");

    let output = sandbox(&mut sweep(), home.path())
        .args(["scan", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&output).expect("scan json");
    assert_eq!(json["config"]["preset"], "safe");
    assert_eq!(json["config"]["keep_days"], 5);

    let rules = json["rules"].as_array().expect("rules");
    let user_cache = rules
        .iter()
        .find(|rule| rule["id"] == "user-cache")
        .expect("user-cache");
    assert_eq!(
        user_cache["bytes"], 2048,
        "~/.cache/keep-dir must be excluded by [scan].exclude_paths"
    );

    let downloads = rules
        .iter()
        .find(|rule| rule["id"] == "downloads")
        .expect("downloads");
    assert_eq!(downloads["applied"], false);
    assert_eq!(downloads["reason"], "disabled in config");

    let apt = rules
        .iter()
        .find(|rule| rule["id"] == "apt-cache-clean")
        .expect("apt-cache-clean");
    assert_eq!(apt["applied"], false);
    assert_eq!(apt["reason"], "disabled in config");
}

#[test]
fn cli_precedence_flag_over_env_over_config() {
    let home = tempfile::tempdir().expect("home");
    let config_path = home.path().join(".config/sweep/config.toml");
    std::fs::create_dir_all(config_path.parent().expect("config dir")).expect("mkdir");
    std::fs::write(
        &config_path,
        "[general]\npreset = \"safe\"\nkeep_days = 9\n",
    )
    .expect("write config");

    // Env overrides config.
    let out = sandbox(&mut sweep(), home.path())
        .env("SWEEP_PRESET", "full")
        .env("SWEEP_KEEP_DAYS", "4")
        .args(["scan", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&out).expect("json");
    assert_eq!(json["config"]["preset"], "full");
    assert_eq!(json["config"]["keep_days"], 4);

    // Flag overrides env and config.
    let out = sandbox(&mut sweep(), home.path())
        .env("SWEEP_PRESET", "full")
        .env("SWEEP_KEEP_DAYS", "4")
        .args(["--preset", "regular", "--keep-days", "2", "scan", "--json"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&out).expect("json");
    assert_eq!(json["config"]["preset"], "regular");
    assert_eq!(json["config"]["keep_days"], 2);
}

#[test]
fn unknown_rule_suggestions_and_error_catalog_strings_match_spec() {
    assert_eq!(sweep::rules::closest_rule("trsh"), Some("trash"));
    assert_eq!(sweep::rules::closest_rule("pacman"), Some("pacman-cache"));
    assert_eq!(sweep::rules::closest_rule("zzzzzzzz"), None);

    let home = tempfile::tempdir().expect("home");
    sandbox(&mut sweep(), home.path())
        .args(["clean", "--only", "trsh", "--yes"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicates::str::contains(
            "error: unknown rule 'trsh'; did you mean 'trash'?",
        ));

    sandbox(&mut sweep(), home.path())
        .args(["clean", "--only", "tmp,,trash", "--yes"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicates::str::contains(
            "error: --only expects comma-separated rule ids",
        ));

    sandbox(&mut sweep(), home.path())
        .env("SWEEP_KEEP_DAYS", "abc")
        .args(["scan"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicates::str::contains(
            "error: invalid SWEEP_KEEP_DAYS 'abc' (expected a non-negative integer)",
        ));

    sandbox(&mut sweep(), home.path())
        .env("SWEEP_PRESET", "mega")
        .args(["scan"])
        .assert()
        .failure()
        .code(1)
        .stderr(predicates::str::contains(
            "error: invalid preset 'mega' (expected: safe, regular, full)",
        ));

    // Verify every CLI-UX §5 diagnostic pattern exists in the source tree.
    let cli_ux = include_str!("../docs/CLI-UX.md");
    assert!(cli_ux.contains("## 5. Error catalog"));
    let sources = concat!(
        include_str!("../src/cli/clean.rs"),
        include_str!("../src/ctx.rs"),
        include_str!("../src/config.rs"),
        include_str!("../src/state.rs"),
        include_str!("../src/exec/mod.rs"),
        include_str!("../src/exec/sudo.rs"),
        include_str!("../src/scan/mod.rs"),
    );
    for required in [
        "error: interactive mode requires a TTY; use --preset/--only with --yes",
        "error: unknown rule '",
        "did you mean '",
        "invalid preset '",
        "(expected: safe, regular, full)",
        "invalid SWEEP_KEEP_DAYS '",
        "(expected a non-negative integer)",
        "invalid tier '",
        "(expected safe/caution/destructive)",
        "unknown rule section [rules.",
        "another sweep is running (pid ",
        "warning: sudo unavailable; ",
        "system rules skipped",
        "(rule degraded)",
        "warning: cannot write history: ",
        "error: --only expects comma-separated rule ids",
        "error: --json requires --yes/--only/--preset non-interactive flow",
    ] {
        assert!(
            sources.contains(required),
            "missing CLI-UX §5 copy fragment: {required}"
        );
    }
}
