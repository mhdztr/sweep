use super::{Detect, Rule, Tier};
use crate::ctx::Ctx;
use crate::scan::{RuleScan, ScanError, ScanService};

pub struct TmpFullRule;

impl Rule for TmpFullRule {
    fn id(&self) -> &'static str {
        "tmp-full"
    }
    fn title(&self) -> &'static str {
        "Full /tmp + /var/tmp"
    }
    fn category(&self) -> &'static str {
        "tmp (full)"
    }
    fn location(&self, _ctx: &Ctx) -> String {
        "/tmp".to_string()
    }
    fn tier(&self) -> Tier {
        Tier::Destructive
    }
    fn needs_sudo(&self) -> bool {
        false
    }
    fn detect(&self, ctx: &Ctx) -> Detect {
        if !ctx.config.rules.tmp_full.enabled {
            return Detect::NotApplicable {
                reason: "disabled in config".into(),
            };
        }
        if ctx.tmp_roots.iter().any(|root| root.is_dir()) {
            Detect::Ready
        } else {
            Detect::NotApplicable {
                reason: "/tmp and /var/tmp not found".into(),
            }
        }
    }
    fn scan(&self, ctx: &Ctx, svc: &ScanService) -> Result<RuleScan, ScanError> {
        super::tmp::scan_tmp(ctx, svc, None)
    }
}
