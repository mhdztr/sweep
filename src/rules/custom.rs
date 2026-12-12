//! User-defined, path-only TOML rules.

use super::{Detect, Rule, Tier};
use crate::config::CustomRuleConfig;
use crate::ctx::Ctx;
use crate::scan::walker::{self, GateFn, WalkOptions};
use crate::scan::{RuleScan, ScanError, ScanInfo, ScanService};
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub struct CustomRule {
    id: &'static str,
    title: &'static str,
    config: CustomRuleConfig,
}

impl CustomRule {
    pub fn new(config: CustomRuleConfig) -> Self {
        let id = intern(&config.id);
        let title = intern(&config.title);
        Self { id, title, config }
    }

    fn roots(&self, ctx: &Ctx) -> Vec<PathBuf> {
        self.config
            .paths
            .iter()
            .map(|path| expand_path(path, &ctx.home))
            .collect()
    }
}

impl Rule for CustomRule {
    fn id(&self) -> &'static str {
        self.id
    }

    fn title(&self) -> &'static str {
        self.title
    }

    fn category(&self) -> &'static str {
        self.id
    }

    fn location(&self, ctx: &Ctx) -> String {
        self.roots(ctx)
            .iter()
            .map(|path| super::display_path(&ctx.home, path))
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn tier(&self) -> Tier {
        match self.config.tier.as_str() {
            "safe" => Tier::Safe,
            "destructive" => Tier::Destructive,
            _ => Tier::Caution,
        }
    }

    fn needs_sudo(&self) -> bool {
        self.config.sudo
    }

    fn detect(&self, ctx: &Ctx) -> Detect {
        for root in self.roots(ctx) {
            if has_symlink_component(&root) {
                return Detect::Guarded {
                    reason: format!(
                        "custom path is a symlink: {}",
                        super::display_path(&ctx.home, &root)
                    ),
                };
            }
            if !root.exists() {
                return Detect::NotApplicable {
                    reason: format!(
                        "custom path not found: {}",
                        super::display_path(&ctx.home, &root)
                    ),
                };
            }
        }
        Detect::Ready
    }

    fn scan(&self, ctx: &Ctx, svc: &ScanService) -> Result<RuleScan, ScanError> {
        let pattern = glob::Pattern::new(&self.config.glob).map_err(|error| ScanError::Io {
            path: PathBuf::from(format!("custom rule {} glob", self.id)),
            source: std::io::Error::other(error.to_string()),
        })?;
        let now = svc.now;
        let min_age = Duration::from_secs(u64::from(self.config.older_than_days) * 86_400);
        let gate: Arc<GateFn> = Arc::new(move |_path, info| {
            if !info.is_dir() {
                let name = info.name.to_string_lossy();
                if !pattern.matches(&name) {
                    return Err(crate::scan::walker::SkipKind::Protected);
                }
                if !info
                    .mtime
                    .is_some_and(|mtime| now.duration_since(mtime).is_ok_and(|age| age >= min_age))
                {
                    return Err(crate::scan::walker::SkipKind::KeptNewer);
                }
            }
            Ok(())
        });

        let mut info = ScanInfo::default();
        let mut skipped = BTreeMap::new();
        for root in self.roots(ctx) {
            let options = WalkOptions {
                max_samples: 20,
                capture_candidates: svc.capture_candidates,
                exclude_paths: svc.exclude_paths.clone(),
                follow_mounts: svc.follow_mounts,
                cancel: svc.cancel.clone(),
                progress: svc.events.clone(),
                prune: None,
                gate: Some(gate.clone()),
                now,
                root_dev: None,
                pool: svc.pool.clone(),
            };
            match walker::walk(&root, &options) {
                Ok(stats) => {
                    info.merge(ScanInfo {
                        bytes: stats.bytes,
                        files: stats.files,
                        dirs: stats.dirs,
                        newest_age: stats
                            .newest
                            .and_then(|mtime| now.duration_since(mtime).ok()),
                        samples: stats.samples,
                        candidates: stats.candidates,
                        note: None,
                    });
                    for (kind, count) in stats.skipped {
                        *skipped.entry(kind).or_insert(0) += count;
                    }
                }
                Err(ScanError::Missing(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(RuleScan { info, skipped })
    }
}

fn expand_path(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        home.to_path_buf()
    } else if let Some(relative) = value.strip_prefix("~/") {
        home.join(relative)
    } else {
        PathBuf::from(value)
    }
}

fn has_symlink_component(path: &Path) -> bool {
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        if std::fs::symlink_metadata(&current)
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return true;
        }
    }
    false
}

fn intern(value: &str) -> &'static str {
    static INTERNED: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let values = INTERNED.get_or_init(|| Mutex::new(HashMap::new()));
    let mut values = values
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    values
        .entry(value.to_string())
        .or_insert_with(|| Box::leak(value.to_string().into_boxed_str()))
}
