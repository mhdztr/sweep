use super::{Detect, Rule, Tier};
use crate::ctx::Ctx;
use crate::scan::{RuleScan, ScanError, ScanService};
use std::path::{Path, PathBuf};

pub struct PurgeLogsRule;

fn collect_log_paths(root: &Path, live: &mut Vec<PathBuf>, archives: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_dir() {
            collect_log_paths(&path, live, archives);
        } else if metadata.file_type().is_file() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if name.ends_with(".log") || !name.contains('.') {
                live.push(path);
            } else {
                archives.push(path);
            }
        }
    }
}

impl Rule for PurgeLogsRule {
    fn id(&self) -> &'static str {
        "purge-logs"
    }
    fn title(&self) -> &'static str {
        "All logs"
    }
    fn category(&self) -> &'static str {
        "logs (purge)"
    }
    fn location(&self, _ctx: &Ctx) -> String {
        "/var/log".to_string()
    }
    fn tier(&self) -> Tier {
        Tier::Destructive
    }
    fn needs_sudo(&self) -> bool {
        true
    }
    fn detect(&self, ctx: &Ctx) -> Detect {
        if !ctx.config.rules.purge_logs.enabled {
            return Detect::NotApplicable {
                reason: "disabled in config".into(),
            };
        }
        if ctx.var_log_root.is_dir() {
            Detect::Ready
        } else {
            Detect::NotApplicable {
                reason: "/var/log not found".into(),
            }
        }
    }
    fn scan(&self, ctx: &Ctx, _svc: &ScanService) -> Result<RuleScan, ScanError> {
        let mut live = Vec::new();
        let mut archives = Vec::new();
        collect_log_paths(&ctx.var_log_root, &mut live, &mut archives);
        live.sort();
        archives.sort();
        let live_len = live.len();
        let archive_len = archives.len();
        Ok(RuleScan {
            info: crate::scan::ScanInfo {
                files: (live_len.saturating_add(archive_len)) as u64,
                candidates: archives.clone(),
                samples: live.clone(),
                note: Some(format!(
                    "{live_len} live logs truncate; {archive_len} archives delete"
                )),
                ..Default::default()
            },
            skipped: Default::default(),
        })
    }
}
