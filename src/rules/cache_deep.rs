use super::{Detect, Rule, Tier, scan_targets};
use crate::ctx::Ctx;
use crate::scan::{RuleScan, ScanError, ScanService};

pub struct CacheDeepRule;

impl Rule for CacheDeepRule {
    fn id(&self) -> &'static str {
        "cache-deep"
    }
    fn title(&self) -> &'static str {
        "Full ~/.cache wipe"
    }
    fn category(&self) -> &'static str {
        "cache (deep)"
    }
    fn location(&self, _ctx: &Ctx) -> String {
        "~/.cache".to_string()
    }
    fn tier(&self) -> Tier {
        Tier::Destructive
    }
    fn needs_sudo(&self) -> bool {
        false
    }
    fn detect(&self, ctx: &Ctx) -> Detect {
        if !ctx.config.rules.cache_deep.enabled {
            return Detect::NotApplicable {
                reason: "disabled in config".into(),
            };
        }
        if ctx.home.join(".cache").is_dir() {
            Detect::Ready
        } else {
            Detect::NotApplicable {
                reason: "~/.cache not found".into(),
            }
        }
    }
    fn scan(&self, ctx: &Ctx, svc: &ScanService) -> Result<RuleScan, ScanError> {
        let root = ctx.home.join(".cache");
        let mut children = std::fs::read_dir(&root)
            .map_err(|source| ScanError::Io {
                path: root.clone(),
                source,
            })?
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                (!std::fs::symlink_metadata(&path)
                    .is_ok_and(|metadata| metadata.file_type().is_symlink())
                    && !svc
                        .exclude_paths
                        .iter()
                        .any(|excluded| path == *excluded || path.starts_with(excluded)))
                .then_some(path)
            })
            .collect::<Vec<_>>();
        children.sort();
        let mut result = scan_targets(children.clone(), svc, None, None)?;
        result.info.candidates = children;
        result.info.note = Some("top-level ~/.cache entries; user-cache whitelist ignored".into());
        Ok(result)
    }
}
