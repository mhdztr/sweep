//! Deletion primitives with safety checks.

use crate::ctx::Ctx;
use crate::exec::{ExecError, ItemReport, PlanItem};
use crate::rules::CleanAction;
use crate::scan::walker::EntryKind;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

fn entry_kind(file_type: &std::fs::FileType) -> EntryKind {
    if file_type.is_symlink() {
        EntryKind::Symlink
    } else if file_type.is_dir() {
        EntryKind::Dir
    } else if file_type.is_file() {
        EntryKind::File
    } else if file_type.is_socket() {
        EntryKind::Socket
    } else if file_type.is_fifo() {
        EntryKind::Fifo
    } else if file_type.is_char_device() {
        EntryKind::CharDevice
    } else {
        EntryKind::Other
    }
}

fn is_protected_path(p: &Path, kind: EntryKind) -> bool {
    p.components()
        .any(|component| crate::rules::tmp::is_protected(component.as_os_str(), kind))
}

fn never_touch_home_roots(ctx: &Ctx) -> [PathBuf; 7] {
    [
        ctx.home.join("Documents"),
        ctx.home.join("Pictures"),
        ctx.home.join("Videos"),
        ctx.home.join("Music"),
        ctx.home.join("Projects"),
        ctx.home.join("Desktop"),
        ctx.home.join("Downloads"),
    ]
}

fn is_never_touch_home_path(home: &Path, roots: &[PathBuf; 7], p: &Path) -> bool {
    p == home || roots.iter().any(|root| p.starts_with(root))
}

fn has_parent_component(p: &Path) -> bool {
    p.components()
        .any(|component| component == Component::ParentDir)
}

fn has_symlink_ancestor(p: &Path) -> bool {
    let mut cache = HashMap::new();
    has_symlink_ancestor_cached(p, &mut cache)
}

fn has_symlink_ancestor_cached(p: &Path, cache: &mut HashMap<PathBuf, bool>) -> bool {
    let mut current = PathBuf::new();
    let mut components = p.components().peekable();
    while let Some(component) = components.next() {
        if components.peek().is_none() {
            break;
        }
        current.push(component.as_os_str());
        let is_symlink = if let Some(&cached) = cache.get(&current) {
            cached
        } else {
            let sym =
                fs::symlink_metadata(&current).is_ok_and(|meta| meta.file_type().is_symlink());
            cache.insert(current.clone(), sym);
            sym
        };
        if is_symlink {
            return true;
        }
    }
    false
}

fn check_prefix_allowed(home: &Path, never_touch: &[PathBuf; 7], p: &Path) -> bool {
    let tmp = Path::new("/tmp");
    let var_tmp = Path::new("/var/tmp");
    if is_never_touch_home_path(home, never_touch, p) {
        return false;
    }
    if p.starts_with(home) || p.starts_with(tmp) || p.starts_with(var_tmp) {
        return true;
    }
    p.starts_with(Path::new("/var/cache")) || p.starts_with(Path::new("/var/log"))
}

pub fn remove_items(
    ctx: &Ctx,
    item: &PlanItem,
    trash: bool,
    keep_days: Option<u32>,
) -> Result<ItemReport, ExecError> {
    let mut freed: u64 = 0;
    let mut removed: u64 = 0;
    let mut staged: u64 = 0;
    let mut skipped: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let process_guard = match item.id {
        "browser-cache" => Some(crate::system::proc::BROWSERS),
        "editor-cache" => Some(crate::system::proc::EDITORS),
        "app-caches" => Some(crate::system::proc::APP_CACHES),
        "cache-deep" => Some(&["firefox", "code", "chromium", "chrome", "steam"][..]),
        "steam-shader" => Some(crate::system::proc::STEAM),
        _ => None,
    };
    if let Some(names) = process_guard {
        match ctx
            .proc_root
            .as_deref()
            .ok_or_else(|| std::io::Error::other("process state unavailable"))
            .and_then(crate::system::proc::processes)
        {
            Ok(processes) => {
                if let Some(name) = crate::system::proc::matching_process(&processes, names)
                    && !item.guard_overridden
                {
                    return Ok(ItemReport {
                        id: item.id,
                        freed: 0,
                        removed: 0,
                        staged: 0,
                        skipped: vec![format!("{name} running (guard re-check)")],
                        errors,
                    });
                }
            }
            Err(error) => {
                return Ok(ItemReport {
                    id: item.id,
                    freed: 0,
                    removed: 0,
                    staged: 0,
                    skipped: vec![format!("process state unavailable: {error}")],
                    errors,
                });
            }
        }
    }
    if item.id == "aur-builds" {
        let process_result = ctx
            .proc_root
            .as_deref()
            .ok_or_else(|| std::io::Error::other("process state unavailable"))
            .and_then(|proc_root| {
                crate::system::proc::matching_process_under(
                    proc_root,
                    &["makepkg", "git"],
                    &[
                        ctx.home.join(".cache/paru/clone"),
                        ctx.home.join(".cache/yay"),
                    ],
                )
            });
        match process_result {
            Ok(Some(name)) => {
                return Ok(ItemReport {
                    id: item.id,
                    freed: 0,
                    removed: 0,
                    staged: 0,
                    skipped: vec![format!(
                        "{name} running in an AUR checkout (guard re-check)"
                    )],
                    errors,
                });
            }
            Ok(None) => {}
            Err(error) => {
                return Ok(ItemReport {
                    id: item.id,
                    freed: 0,
                    removed: 0,
                    staged: 0,
                    skipped: vec![format!("process state unavailable: {error}")],
                    errors,
                });
            }
        }
    }
    let home = ctx.home.as_path();
    let never_touch = never_touch_home_roots(ctx);
    let now = SystemTime::now();
    if let CleanAction::TruncatePaths(paths) = &item.action {
        for path in paths {
            if !check_prefix_allowed(home, &never_touch, path) || has_symlink_ancestor(path) {
                errors.push(format!("refusing unsafe truncate: {}", path.display()));
                continue;
            }
            match fs::OpenOptions::new().write(true).truncate(true).open(path) {
                Ok(_) => {
                    removed = removed.saturating_add(1);
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => errors.push(format!("{}: {error}", path.display())),
            }
        }
        return Ok(ItemReport {
            id: item.id,
            freed,
            removed,
            staged,
            skipped,
            errors,
        });
    }
    let Some(paths) = item.action.as_paths() else {
        return Err(ExecError::Other("action is not path-based".to_string()));
    };
    let open_files: Option<HashSet<PathBuf>> = if paths.is_empty() {
        None
    } else if item.id == "tmp" {
        ctx.proc_root
            .as_deref()
            .map(crate::system::proc::open_files)
            .transpose()
            .map_err(ExecError::Io)?
            .map(|files| files.into_iter().collect())
    } else {
        ctx.proc_root
            .as_deref()
            .and_then(|root| crate::system::proc::open_files(root).ok())
            .map(|files| files.into_iter().collect())
    };
    let open_skip_label = if item.id == "tmp" {
        "open file"
    } else {
        "skipped (open fd)"
    };
    let mut symlink_cache: HashMap<PathBuf, bool> = HashMap::new();
    for (index, path) in paths.iter().enumerate() {
        if index & 0xff == 0 && crate::ui::signal::interrupted() {
            break;
        }
        if path.as_os_str().is_empty() {
            continue;
        }
        if path == Path::new("/") {
            errors.push("refusing to delete /".to_string());
            continue;
        }
        if !path.is_absolute() || has_parent_component(path) {
            errors.push(format!("refusing non-normalized path: {}", path.display()));
            continue;
        }
        if !check_prefix_allowed(home, &never_touch, path) {
            errors.push(format!("outside allowed prefix: {}", path.display()));
            continue;
        }
        if open_files
            .as_ref()
            .is_some_and(|files| files.contains(path))
        {
            skipped.push(format!("{open_skip_label}: {}", path.display()));
            continue;
        }
        if has_symlink_ancestor_cached(path, &mut symlink_cache) {
            skipped.push(format!("symlink ancestor: {}", path.display()));
            continue;
        }
        match fs::symlink_metadata(path) {
            Ok(meta) => {
                let kind = entry_kind(&meta.file_type());
                if kind == EntryKind::Symlink {
                    skipped.push(format!("skipped (symlink): {}", path.display()));
                    continue;
                }
                if is_protected_path(path, kind) {
                    skipped.push(format!("protected: {}", path.display()));
                    continue;
                }
                if matches!(
                    kind,
                    EntryKind::Socket | EntryKind::Fifo | EntryKind::CharDevice
                ) {
                    skipped.push(format!("special: {}", path.display()));
                    continue;
                }
                if let Some(reason) = age_skip_reason(item.id, keep_days, meta.modified(), now) {
                    skipped.push(format!("{reason}: {}", path.display()));
                    continue;
                }
                if kind == EntryKind::Dir {
                    errors.push(format!(
                        "refusing to recursively delete directory: {}",
                        path.display()
                    ));
                    continue;
                } else if kind == EntryKind::File {
                    let sz = meta.size();
                    let result = if trash {
                        super::trash::to_trash(&ctx.home, path, &ctx.run_id, removed as usize)
                    } else {
                        fs::remove_file(path)
                    };
                    match result {
                        Ok(()) => {
                            removed += 1;
                            if trash {
                                staged += 1;
                            } else {
                                freed += sz;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(e) => errors.push(format!("{}: {}", path.display(), e)),
                    }
                    continue;
                } else {
                    skipped.push(format!("special: {}", path.display()));
                    continue;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                errors.push(format!("{}: {}", path.display(), e));
                continue;
            }
        }
    }

    Ok(ItemReport {
        id: item.id,
        freed,
        removed,
        staged,
        skipped,
        errors,
    })
}

fn age_skip_reason(
    id: &str,
    keep_days: Option<u32>,
    modified: std::io::Result<SystemTime>,
    now: SystemTime,
) -> Option<&'static str> {
    let (age, reason) = match id {
        "tmp" => {
            let days = keep_days.unwrap_or(1);
            if days == 0 {
                return None;
            }
            (
                Duration::from_secs(u64::from(days) * 86_400),
                "newer than keep-days",
            )
        }
        "user-cache" | "browser-cache" | "editor-cache" | "tool-caches" | "app-caches" => {
            (Duration::from_secs(300), "hot write")
        }
        "log-rotate" | "xdg-state-coredumps" => {
            (Duration::from_secs(86_400), "younger than one day")
        }
        _ => return None,
    };
    modified
        .ok()
        .and_then(|modified| now.duration_since(modified).ok())
        .is_none_or(|elapsed| elapsed < age)
        .then_some(reason)
}
