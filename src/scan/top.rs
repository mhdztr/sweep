//! Bounded disk-usage walker for `sweep top`.
//! Spec: `docs/CLI-UX.md` §2.3 / §12.2, `docs/JSON-SCHEMAS.md` §13.2.

use crate::scan::ScanError;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TopMode {
    Dirs,
    Files,
}

impl TopMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dirs => "dirs",
            Self::Files => "files",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TopOptions {
    pub root: PathBuf,
    pub mode: TopMode,
    pub depth: u8,
    pub min_size: u64,
    pub limit: usize,
    pub follow_mounts: bool,
    pub exclude_paths: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopEntry {
    pub path: PathBuf,
    pub bytes: u64,
    pub files: Option<u64>,
    pub depth: Option<u8>,
}

#[derive(Debug, Clone)]
pub struct TopScanResult {
    pub roots: Vec<PathBuf>,
    pub mode: TopMode,
    pub depth: u8,
    pub min_size: u64,
    pub follow_mounts: bool,
    pub entries: Vec<TopEntry>,
    pub scan_ms: u64,
}

/// Resolve `~` and `~/...` against `home`; never reads `$HOME` directly.
pub fn resolve_top_root(home: &Path, raw: &str) -> PathBuf {
    if raw == "~" {
        home.to_path_buf()
    } else if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(raw)
    }
}

/// Parse a human size such as `100M`, `2G`, `512KiB`, or plain byte counts.
pub fn parse_size(input: &str) -> Result<u64, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("size cannot be empty".into());
    }
    let split = trimmed
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(trimmed.len());
    let num_str = &trimmed[..split];
    if num_str.is_empty() || num_str.starts_with('-') {
        return Err(format!("invalid numeric size '{input}'"));
    }
    let number: f64 = num_str
        .parse()
        .map_err(|_| format!("invalid numeric size '{input}'"))?;
    if !number.is_finite() || number < 0.0 {
        return Err(format!("invalid numeric size '{input}'"));
    }

    let suffix = trimmed[split..].trim();
    let unit = suffix
        .strip_suffix("iB")
        .or_else(|| suffix.strip_suffix("IB"))
        .or_else(|| suffix.strip_suffix('B'))
        .or_else(|| suffix.strip_suffix('b'))
        .unwrap_or(suffix)
        .to_ascii_uppercase();
    let power = match unit.as_str() {
        "" => 0,
        "K" => 1,
        "M" => 2,
        "G" => 3,
        "T" => 4,
        "P" => 5,
        _ => return Err(format!("unknown size unit '{suffix}'")),
    };
    let bytes = number * 1024_f64.powi(power);
    if !bytes.is_finite() || bytes > u64::MAX as f64 {
        return Err(format!("size '{input}' overflows u64"));
    }
    Ok(bytes.round() as u64)
}

pub fn scan_top(opts: &TopOptions) -> Result<TopScanResult, ScanError> {
    let started = Instant::now();
    let meta = std::fs::symlink_metadata(&opts.root).map_err(|source| {
        if source.kind() == std::io::ErrorKind::NotFound {
            ScanError::Missing(opts.root.clone())
        } else {
            ScanError::Io {
                path: opts.root.clone(),
                source,
            }
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(ScanError::Io {
            path: opts.root.clone(),
            source: std::io::Error::other("refusing to follow symlink root"),
        });
    }
    if !meta.is_dir() {
        return Err(ScanError::Io {
            path: opts.root.clone(),
            source: std::io::Error::other("not a directory"),
        });
    }

    let root_dev = meta.dev();
    let mut entries = Vec::new();
    let (root_bytes, root_files) = walk_dir(&opts.root, 0, root_dev, opts, &mut entries);
    if opts.mode == TopMode::Dirs && opts.depth == 0 && root_bytes >= opts.min_size {
        entries.push(TopEntry {
            path: opts.root.clone(),
            bytes: root_bytes,
            files: Some(root_files),
            depth: Some(0),
        });
    }

    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    if opts.limit > 0 {
        entries.truncate(opts.limit);
    }

    Ok(TopScanResult {
        roots: vec![opts.root.clone()],
        mode: opts.mode,
        depth: opts.depth,
        min_size: opts.min_size,
        follow_mounts: opts.follow_mounts,
        entries,
        scan_ms: started.elapsed().as_millis() as u64,
    })
}

fn is_excluded(path: &Path, exclude_paths: &[PathBuf]) -> bool {
    exclude_paths
        .iter()
        .any(|excluded| path == excluded || path.starts_with(excluded))
}

fn walk_dir(
    dir: &Path,
    depth: u8,
    root_dev: u64,
    opts: &TopOptions,
    entries: &mut Vec<TopEntry>,
) -> (u64, u64) {
    if is_excluded(dir, &opts.exclude_paths) {
        return (0, 0);
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    let mut children: Vec<PathBuf> = rd.flatten().map(|entry| entry.path()).collect();
    children.sort();

    let mut total_bytes: u64 = 0;
    let mut total_files: u64 = 0;
    for path in children {
        if is_excluded(&path, &opts.exclude_paths) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        let ft = meta.file_type();
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if !opts.follow_mounts && meta.dev() != root_dev {
                continue;
            }
            let child_depth = depth.saturating_add(1);
            let (sub_bytes, sub_files) = walk_dir(&path, child_depth, root_dev, opts, entries);
            total_bytes = total_bytes.saturating_add(sub_bytes);
            total_files = total_files.saturating_add(sub_files);
            if opts.mode == TopMode::Dirs && child_depth <= opts.depth && sub_bytes >= opts.min_size
            {
                entries.push(TopEntry {
                    path,
                    bytes: sub_bytes,
                    files: Some(sub_files),
                    depth: Some(child_depth),
                });
            }
        } else if ft.is_file() {
            let len = meta.len();
            total_bytes = total_bytes.saturating_add(len);
            total_files = total_files.saturating_add(1);
            if opts.mode == TopMode::Files && len >= opts.min_size {
                entries.push(TopEntry {
                    path,
                    bytes: len,
                    files: None,
                    depth: None,
                });
            }
        }
    }
    (total_bytes, total_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_parser_supports_kib_units_and_rejects_invalid() {
        assert_eq!(parse_size("0").expect("0"), 0);
        assert_eq!(parse_size("512B").expect("512B"), 512);
        assert_eq!(parse_size("10K").expect("10K"), 10 * 1024);
        assert_eq!(parse_size("100M").expect("100M"), 100 * 1024 * 1024);
        assert_eq!(
            parse_size("1.5G").expect("1.5G"),
            (1.5 * 1024.0 * 1024.0 * 1024.0) as u64
        );
        assert!(parse_size("").is_err());
        assert!(parse_size("-10M").is_err());
        assert!(parse_size("10Z").is_err());
    }
}
