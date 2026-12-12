//! JSON report models, `sweep scan --json`, schema v1. Spec: plan §2.13,
//! `docs/CLI-UX.md` §9, `docs/ARCHITECTURE.md` §12.

use crate::SCHEMA_VERSION;
use crate::ctx::Ctx;
use crate::exec::{ItemReport, RunReport};
use crate::scan::ScanOutput;
use crate::scan::top::TopScanResult;
use crate::state::HistoryRecord;

#[derive(serde::Serialize)]
pub struct ScanReport {
    pub version: u32,
    pub kind: &'static str,
    pub host: HostInfo,
    pub rules: Vec<RuleJson>,
    pub totals: TotalsJson,
    pub config: ConfigJson,
}

#[derive(serde::Serialize)]
pub struct HostInfo {
    pub distro: String,
    pub family: String,
    /// `null` on Other, key always present.
    pub pkgman: Option<String>,
    pub fstype: String,
    /// Only with `-v` (omitted otherwise).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
}

#[derive(serde::Serialize)]
pub struct RuleJson {
    pub id: &'static str,
    pub title: &'static str,
    pub tier: &'static str,
    pub applied: bool,
    /// `null` when applied.
    pub reason: Option<String>,
    pub needs_sudo: bool,
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    /// `null` when the rule counted no entries ("never").
    pub newest_age_secs: Option<u64>,
    pub net_of: Vec<&'static str>,
    /// Only with `-v`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<Vec<String>>,
}

#[derive(serde::Serialize)]
pub struct TotalsJson {
    pub reclaimable_bytes: u64,
    pub regular_bytes: u64,
    pub scan_ms: u64,
}

#[derive(serde::Serialize)]
pub struct CleanReport {
    pub version: u32,
    pub kind: &'static str,
    pub run: CleanRunJson,
}

#[derive(serde::Serialize)]
pub struct CleanRunJson {
    pub freed_bytes: u64,
    pub removed: u64,
    pub duration_ms: u64,
    pub dry_run: bool,
    pub trash: bool,
    pub items: Vec<CleanItemJson>,
    pub skipped: Vec<CleanSkipJson>,
    pub errors: Vec<CleanErrorJson>,
    pub sudo_pass: SudoPassJson,
}

#[derive(serde::Serialize)]
pub struct CleanItemJson {
    pub id: &'static str,
    pub freed: u64,
    pub removed: u64,
    pub skipped: Vec<String>,
}

#[derive(serde::Serialize)]
pub struct CleanSkipJson {
    pub id: &'static str,
    pub reason: String,
}

#[derive(serde::Serialize)]
pub struct CleanErrorJson {
    pub id: &'static str,
    pub message: String,
}

#[derive(serde::Serialize)]
pub struct SudoPassJson {
    pub declined: bool,
    pub failed: bool,
    pub items: Vec<CleanItemJson>,
}

impl From<&ItemReport> for CleanItemJson {
    fn from(item: &ItemReport) -> Self {
        Self {
            id: item.id,
            freed: item.freed,
            removed: item.removed,
            skipped: item.skipped.clone(),
        }
    }
}

impl CleanReport {
    pub fn from_run(report: &RunReport) -> Self {
        let removed = report
            .items
            .iter()
            .map(|item| item.removed)
            .fold(0_u64, u64::saturating_add);
        let items = report.items.iter().map(CleanItemJson::from).collect();
        let skipped = report
            .items
            .iter()
            .flat_map(|item| {
                item.skipped.iter().map(move |reason| CleanSkipJson {
                    id: item.id,
                    reason: reason.clone(),
                })
            })
            .collect();
        let errors = report
            .items
            .iter()
            .flat_map(|item| {
                item.errors.iter().map(move |message| CleanErrorJson {
                    id: item.id,
                    message: message.clone(),
                })
            })
            .collect();
        let sudo_items = report
            .sudo_pass
            .items
            .iter()
            .map(CleanItemJson::from)
            .collect();
        Self {
            version: SCHEMA_VERSION,
            kind: "clean",
            run: CleanRunJson {
                freed_bytes: report.freed_total,
                removed,
                duration_ms: report.duration.as_millis() as u64,
                dry_run: report.dry_run,
                trash: report.trash,
                items,
                skipped,
                errors,
                sudo_pass: SudoPassJson {
                    declined: report.sudo_pass.declined,
                    failed: report.sudo_pass.failed,
                    items: sudo_items,
                },
            },
        }
    }

    pub fn empty(dry_run: bool, trash: bool) -> Self {
        Self {
            version: SCHEMA_VERSION,
            kind: "clean",
            run: CleanRunJson {
                freed_bytes: 0,
                removed: 0,
                duration_ms: 0,
                dry_run,
                trash,
                items: Vec::new(),
                skipped: Vec::new(),
                errors: Vec::new(),
                sudo_pass: SudoPassJson {
                    declined: false,
                    failed: false,
                    items: Vec::new(),
                },
            },
        }
    }
}

#[derive(serde::Serialize)]
pub struct TopReport {
    pub version: u32,
    pub kind: &'static str,
    pub roots: Vec<String>,
    pub mode: &'static str,
    pub entries: Vec<TopEntryJson>,
    pub scan_ms: u64,
}

#[derive(serde::Serialize)]
pub struct TopEntryJson {
    pub path: String,
    pub bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth: Option<u8>,
}

impl TopReport {
    pub fn from_scan(result: &TopScanResult) -> Self {
        Self {
            version: SCHEMA_VERSION,
            kind: "top",
            roots: result
                .roots
                .iter()
                .map(|root| root.display().to_string())
                .collect(),
            mode: result.mode.as_str(),
            entries: result
                .entries
                .iter()
                .map(|entry| TopEntryJson {
                    path: entry.path.display().to_string(),
                    bytes: entry.bytes,
                    files: entry.files,
                    depth: entry.depth,
                })
                .collect(),
            scan_ms: result.scan_ms,
        }
    }
}

#[derive(serde::Serialize)]
pub struct HistoryReport {
    pub version: u32,
    pub kind: &'static str,
    pub runs: Vec<HistoryRecord>,
}

#[derive(serde::Serialize)]
pub struct ConfigJson {
    pub preset: &'static str,
    pub keep_days: u32,
}

impl HistoryReport {
    pub fn new(runs: Vec<HistoryRecord>) -> Self {
        Self {
            version: crate::SCHEMA_VERSION,
            kind: "history",
            runs,
        }
    }
}

impl ScanReport {
    /// Field order above = serialization order (serde preserves declaration
    /// order). Per-rule exactly the 11 spec keys (+ `samples` only when
    /// verbose), no extra keys (D-7). `host.hostname` / `samples` omitted
    /// unless verbose (ARCHITECTURE §12).
    pub fn from_scan(ctx: &Ctx, out: &ScanOutput, verbose: bool) -> ScanReport {
        ScanReport {
            version: SCHEMA_VERSION,
            kind: "scan",
            host: HostInfo {
                distro: ctx.system.distro_id.clone(),
                family: ctx.system.family.as_str().to_string(),
                pkgman: ctx.system.pkgman.clone(),
                fstype: ctx.system.fstype.clone(),
                hostname: verbose.then(|| ctx.system.hostname.clone()),
            },
            rules: out
                .results
                .iter()
                .map(|r| RuleJson {
                    id: r.id,
                    title: r.title,
                    tier: r.tier.as_str(),
                    applied: r.applied,
                    reason: r.reason.clone(),
                    needs_sudo: r.needs_sudo,
                    bytes: r.info.bytes,
                    files: r.info.files,
                    dirs: r.info.dirs,
                    newest_age_secs: r.info.newest_age.map(|a| a.as_secs()),
                    net_of: r.net_of.clone(),
                    samples: verbose.then(|| {
                        r.info
                            .samples
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect()
                    }),
                })
                .collect(),
            totals: TotalsJson {
                reclaimable_bytes: out.totals.reclaimable_bytes,
                regular_bytes: out.totals.regular_bytes,
                scan_ms: out.totals.scan_ms,
            },
            config: ConfigJson {
                preset: ctx.preset_name(),
                keep_days: ctx.keep_days(),
            },
        }
    }
}
