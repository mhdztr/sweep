//! Batched system pass (M5).

use crate::ctx::Ctx;
use crate::exec::sudo_plan::{SudoAction, SudoItem, SudoPlan, convert_action, write_plan};
use crate::exec::{ItemReport, Plan, SudoPassReport};
use crate::ui::Theme;
use crate::ui::confirm::{ConfirmItem, ConfirmOutcome};
use serde::{Deserialize, Serialize};
use std::fs;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SudoJsonItem {
    pub id: String,
    pub freed: u64,
    pub removed: u64,
    pub staged: u64,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SudoResult {
    pub v: u32,
    pub ok: bool,
    pub items: Vec<SudoJsonItem>,
    pub message: Option<String>,
}

struct PlanGuard(std::path::PathBuf);

impl Drop for PlanGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn run_system_pass(ctx: &Ctx, plan: &Plan) -> SudoPassReport {
    let sudo_items: Vec<&crate::exec::PlanItem> = plan
        .selected
        .iter()
        .filter(|item| item.needs_sudo)
        .collect();
    if sudo_items.is_empty() || plan.dry_run {
        return SudoPassReport {
            declined: false,
            failed: false,
            items: Vec::new(),
        };
    }

    if !ctx.flags.yes {
        let theme = Theme {
            color: ctx.flags.color,
            unicode: ctx.flags.unicode,
        };
        let items: Vec<ConfirmItem> = sudo_items
            .iter()
            .map(|item| ConfirmItem {
                id: item.id,
                bytes: 0,
                needs_sudo: true,
                trash: plan.trash,
            })
            .collect();
        match crate::ui::confirm::confirm_p4(&items, &theme) {
            Ok(ConfirmOutcome::Proceed) => {}
            Ok(ConfirmOutcome::Abort) => {
                return SudoPassReport {
                    declined: true,
                    failed: false,
                    items: sudo_items
                        .iter()
                        .map(|item| skipped_report(item.id, "sudo declined"))
                        .collect(),
                };
            }
            Err(error) => {
                return SudoPassReport {
                    declined: true,
                    failed: false,
                    items: sudo_items
                        .iter()
                        .map(|item| skipped_report(item.id, &format!("sudo unavailable: {error}")))
                        .collect(),
                };
            }
        }
    }

    let uid = unsafe { libc::geteuid() };
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let items: Vec<SudoItem> = sudo_items
        .iter()
        .map(|item| {
            let ack = plan.gate_ack.get(item.id);
            SudoItem {
                id: item.id.to_string(),
                custom_rule: ctx.config.custom.iter().any(|rule| rule.id == item.id),
                tier: item.tier.as_str().to_string(),
                caution_confirmed: ack.is_some_and(|ack| ack.caution_confirmed),
                purge_typed: ack.is_some_and(|ack| ack.purge_typed),
                volume_confirmed: ack.is_some_and(|ack| ack.volume_confirmed),
                action: convert_action(&item.action),
            }
        })
        .collect();

    let state_dir = crate::state::state_dir(&ctx.home);
    let path = match write_plan(&state_dir, &ctx.run_id, uid, now, items) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("warning: cannot write sudo plan: {error}");
            return SudoPassReport {
                declined: false,
                failed: true,
                items: sudo_items
                    .iter()
                    .map(|item| failed_report(item.id, "cannot write sudo plan"))
                    .collect(),
            };
        }
    };
    let _guard = PlanGuard(path.clone());

    let executable = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("warning: cannot locate sweep executable: {error}");
            return SudoPassReport {
                declined: false,
                failed: true,
                items: sudo_items
                    .iter()
                    .map(|item| failed_report(item.id, "cannot locate sweep executable"))
                    .collect(),
            };
        }
    };

    let elevation = if find_executable("sudo").is_some() {
        Command::new("sudo")
            .arg("--")
            .arg(&executable)
            .arg("internal-system-pass")
            .arg(&path)
            .stdin(Stdio::null())
            .output()
    } else if find_executable("pkexec").is_some() {
        Command::new("pkexec")
            .arg(&executable)
            .arg("internal-system-pass")
            .arg(&path)
            .stdin(Stdio::null())
            .output()
    } else {
        eprintln!(
            "warning: sudo unavailable; {} system rules skipped",
            sudo_items.len()
        );
        return SudoPassReport {
            declined: true,
            failed: false,
            items: sudo_items
                .iter()
                .map(|item| skipped_report(item.id, "sudo unavailable"))
                .collect(),
        };
    };

    match elevation {
        Ok(output) if output.status.success() => {
            match serde_json::from_slice::<SudoResult>(&output.stdout) {
                Ok(result) if result.v == 1 && result.ok => SudoPassReport {
                    declined: false,
                    failed: false,
                    items: json_items_to_reports(result.items),
                },
                Ok(result) => SudoPassReport {
                    declined: false,
                    failed: true,
                    items: json_items_to_reports(result.items),
                },
                Err(error) => SudoPassReport {
                    declined: false,
                    failed: true,
                    items: sudo_items
                        .iter()
                        .map(|item| {
                            failed_report(item.id, &format!("invalid sudo result: {error}"))
                        })
                        .collect(),
                },
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.trim().is_empty() {
                SudoPassReport {
                    declined: true,
                    failed: false,
                    items: sudo_items
                        .iter()
                        .map(|item| skipped_report(item.id, "sudo declined"))
                        .collect(),
                }
            } else {
                SudoPassReport {
                    declined: true,
                    failed: false,
                    items: sudo_items
                        .iter()
                        .map(|item| {
                            skipped_report(item.id, &format!("sudo declined: {}", stderr.trim()))
                        })
                        .collect(),
                }
            }
        }
        Err(error) => SudoPassReport {
            declined: false,
            failed: true,
            items: sudo_items
                .iter()
                .map(|item| failed_report(item.id, &format!("sudo invocation failed: {error}")))
                .collect(),
        },
    }
}

fn find_executable(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|candidate| candidate.is_file())
    })
}

fn skipped_report(id: &'static str, reason: &str) -> ItemReport {
    ItemReport {
        id,
        freed: 0,
        removed: 0,
        staged: 0,
        skipped: vec![reason.to_string()],
        errors: Vec::new(),
    }
}

fn failed_report(id: &'static str, reason: &str) -> ItemReport {
    ItemReport {
        id,
        freed: 0,
        removed: 0,
        staged: 0,
        skipped: Vec::new(),
        errors: vec![reason.to_string()],
    }
}

pub fn execute_sudo_plan(plan: &SudoPlan) -> Vec<SudoJsonItem> {
    plan.body
        .items
        .iter()
        .map(|item| {
            let report = execute_sudo_action(item);
            SudoJsonItem {
                id: report.id.to_string(),
                freed: report.freed,
                removed: report.removed,
                staged: report.staged,
                skipped: report.skipped,
                errors: report.errors,
            }
        })
        .collect()
}

fn execute_sudo_action(item: &SudoItem) -> ItemReport {
    let mut report = ItemReport {
        id: if item.custom_rule {
            Box::leak(item.id.clone().into_boxed_str())
        } else {
            leaked_id(&item.id)
        },
        freed: 0,
        removed: 0,
        staged: 0,
        skipped: Vec::new(),
        errors: Vec::new(),
    };
    execute_action(&item.action, &mut report);
    report
}

fn execute_action(action: &SudoAction, report: &mut ItemReport) {
    match action {
        SudoAction::Composite(actions) => {
            for action in actions {
                execute_action(action, report);
            }
        }
        SudoAction::DeletePaths(paths) => {
            for path in paths {
                let result = if path.is_dir() {
                    fs::remove_dir_all(path)
                } else {
                    fs::remove_file(path)
                };
                match result {
                    Ok(()) => report.removed = report.removed.saturating_add(1),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => report.errors.push(format!("{}: {error}", path.display())),
                }
            }
        }
        SudoAction::TruncatePaths(paths) => {
            for path in paths {
                match fs::OpenOptions::new().write(true).truncate(true).open(path) {
                    Ok(_) => report.removed = report.removed.saturating_add(1),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => report.errors.push(format!("{}: {error}", path.display())),
                }
            }
        }
        SudoAction::Command {
            program,
            args,
            measure: _,
        } => {
            match Command::new(program)
                .args(args)
                .stdin(Stdio::null())
                .output()
            {
                Ok(output) if output.status.success() => {
                    report.removed = report.removed.saturating_add(1)
                }
                Ok(output) => report.errors.push(format!(
                    "{} failed: {}",
                    program,
                    String::from_utf8_lossy(&output.stderr).trim()
                )),
                Err(error) => report.errors.push(format!("cannot run {program}: {error}")),
            }
        }
    }
}

fn json_items_to_reports(items: Vec<SudoJsonItem>) -> Vec<ItemReport> {
    items
        .into_iter()
        .map(|item| ItemReport {
            id: leaked_id(&item.id),
            freed: item.freed,
            removed: item.removed,
            staged: item.staged,
            skipped: item.skipped,
            errors: item.errors,
        })
        .collect()
}

fn leaked_id(id: &str) -> &'static str {
    match id {
        "pacman-cache" => "pacman-cache",
        "journal-system" => "journal-system",
        "orphans" => "orphans",
        "flatpak-unused" => "flatpak-unused",
        "docker" => "docker",
        "podman" => "podman",
        "pkgcache-zero" => "pkgcache-zero",
        "purge-logs" => "purge-logs",
        "apt-cache-clean" => "apt-cache-clean",
        "dnf-cache-clean" => "dnf-cache-clean",
        "zypper-cache-clean" => "zypper-cache-clean",
        _ => Box::leak(id.to_string().into_boxed_str()),
    }
}
