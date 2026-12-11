//! Configuration file management commands.

use crate::cli::{ConfigCommand, Root};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::process::Command;

const TEMPLATE: &str = include_str!("../../assets/config.toml");

pub fn run(_root: Root, command: ConfigCommand) -> i32 {
    let home = match crate::env::resolve_home() {
        Ok(home) => home,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let path = crate::config::resolved_path(&home);
    match command {
        ConfigCommand::Path => {
            println!("{}", path.display());
            0
        }
        ConfigCommand::Init { force } => init(&path, force),
        ConfigCommand::Edit => edit(&path),
    }
}

fn init(path: &PathBuf, force: bool) -> i32 {
    let existing = std::fs::symlink_metadata(path).ok();
    if existing
        .as_ref()
        .is_some_and(|metadata| !metadata.file_type().is_file())
    {
        eprintln!(
            "error: config path is not a regular file: {}",
            path.display()
        );
        return 1;
    }
    if existing.is_some() && !force {
        eprintln!(
            "error: config already exists: {} (use --force to overwrite)",
            path.display()
        );
        return 1;
    }
    if let Some(parent) = path.parent()
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!(
            "error: cannot create config directory {}: {error}",
            parent.display()
        );
        return 1;
    }
    let mut options = std::fs::OpenOptions::new();
    options
        .write(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW);
    if force {
        options.truncate(true);
    } else {
        options.create_new(true);
    }
    match options
        .open(path)
        .and_then(|mut file| file.write_all(TEMPLATE.as_bytes()))
    {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                if let Err(error) =
                    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                {
                    eprintln!("error: cannot set config permissions: {error}");
                    return 1;
                }
            }
            println!("wrote {}", path.display());
            0
        }
        Err(error) => {
            eprintln!("error: cannot write config {}: {error}", path.display());
            1
        }
    }
}

fn edit(path: &PathBuf) -> i32 {
    let Some(editor) = std::env::var_os("EDITOR") else {
        println!("{}", path.display());
        return 0;
    };
    let editor = editor.to_string_lossy();
    let mut words = editor.split_whitespace().map(str::to_string);
    let Some(program) = words.next() else {
        println!("{}", path.display());
        return 0;
    };
    match Command::new(program).args(words).arg(path).status() {
        Ok(status) if status.success() => 0,
        Ok(status) => status.code().unwrap_or(1),
        Err(error) => {
            eprintln!("error: cannot run editor: {error}");
            1
        }
    }
}
