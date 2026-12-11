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
