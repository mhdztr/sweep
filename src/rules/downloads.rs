use super::{Detect, Rule, Tier, scan_targets};
use crate::ctx::Ctx;
use crate::scan::{RuleScan, ScanError, ScanService};

pub struct DownloadsRule;

fn downloads_root(ctx: &Ctx) -> std::path::PathBuf {
    if !ctx.commands_enabled {
        return ctx.home.join("Downloads");
    }
    dirs::download_dir()
        .filter(|root| {
            ctx.home == std::env::home_dir().unwrap_or_else(|| ctx.home.clone())
                || root.starts_with(&ctx.home)
        })
        .unwrap_or_else(|| ctx.home.join("Downloads"))
}

impl Rule for DownloadsRule {
    fn id(&self) -> &'static str {
        "downloads"
    }
    fn title(&self) -> &'static str {
        "Entire ~/Downloads"
    }
    fn category(&self) -> &'static str {
        "downloads"
    }
    fn location(&self, ctx: &Ctx) -> String {
        super::display_path(&ctx.home, &ctx.home.join("Downloads"))
    }
    fn tier(&self) -> Tier {
        Tier::Destructive
    }
    fn needs_sudo(&self) -> bool {
        false
    }
    fn detect(&self, ctx: &Ctx) -> Detect {
        if !ctx.config.rules.downloads.enabled {
            return Detect::NotApplicable {
                reason: "disabled in config".into(),
            };
        }
        let root = downloads_root(ctx);
        if std::fs::symlink_metadata(&root).is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Detect::Guarded {
                reason: "Downloads is a symlink; refusing".into(),
            };
        }
        if !root.is_dir() {
            return Detect::NotApplicable {
                reason: "Downloads directory not found".into(),
            };
        }
        Detect::Ready
    }
    fn scan(&self, ctx: &Ctx, svc: &ScanService) -> Result<RuleScan, ScanError> {
        let root = downloads_root(ctx);
        let keep_days = ctx
            .flags
            .keep_days
            .or(ctx.config.rules.downloads.keep_days)
            .unwrap_or(ctx.config.general.keep_days);
        let age =
            (keep_days > 0).then(|| std::time::Duration::from_secs(u64::from(keep_days) * 86_400));
        let mut result = scan_targets(vec![root.clone()], svc, None, age)?;
        let survivors = result.skipped.values().sum::<u64>();
        if keep_days > 0 {
            result.info.note = Some(format!(
                "{survivors} files newer than {keep_days} days preserved"
            ));
        }
        Ok(result)
    }
}
