use super::{CommandGate, CommandSpec, Detect, Rule, Tier, command_exists};
use crate::ctx::Ctx;
use crate::scan::{RuleScan, ScanError, ScanService};

pub struct PkgcacheZeroRule;

impl Rule for PkgcacheZeroRule {
    fn id(&self) -> &'static str {
        "pkgcache-zero"
    }
    fn title(&self) -> &'static str {
        "Pacman cache → zero"
    }
    fn category(&self) -> &'static str {
        "pacman cache (zero)"
    }
    fn location(&self, _ctx: &Ctx) -> String {
        "/var/cache/pacman/pkg".to_string()
    }
    fn tier(&self) -> Tier {
        Tier::Destructive
    }
    fn needs_sudo(&self) -> bool {
        true
    }
    fn detect(&self, ctx: &Ctx) -> Detect {
        if !ctx.config.rules.pkgcache_zero.enabled {
            return Detect::NotApplicable {
                reason: "disabled in config".into(),
            };
        }
        if !ctx
            .system
            .pkgman
            .as_deref()
            .is_some_and(|pkgman| pkgman == "pacman")
        {
            return Detect::NotApplicable {
                reason: "pacman package manager not detected".into(),
            };
        }
        Detect::Ready
    }
    fn scan(&self, ctx: &Ctx, _svc: &ScanService) -> Result<RuleScan, ScanError> {
        let root = ctx.var_cache_root.join("pacman/pkg");
        let spec = if command_exists("paccache") {
            CommandSpec {
                program: "paccache".into(),
                args: vec![
                    "-rk0".into(),
                    "--cachedir".into(),
                    root.as_os_str().to_owned(),
                ],
                sudo: true,
                measure: vec![root.clone()],
                gate: CommandGate::None,
            }
        } else {
            CommandSpec {
                program: "pacman".into(),
                args: vec!["-Scc".into(), "--noconfirm".into()],
                sudo: true,
                measure: vec![root.clone()],
                gate: CommandGate::None,
            }
        };
        let note = if spec.program == "paccache" {
            None
        } else {
            Some("paccache unavailable; pacman -Scc removes all package caches".into())
        };
        Ok(RuleScan {
            info: crate::scan::ScanInfo {
                note,
                candidates: vec![root],
                ..Default::default()
            },
            skipped: Default::default(),
        })
    }
}
