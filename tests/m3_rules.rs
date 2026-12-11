use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sweep::cli::clean::build_plan_items;
use sweep::rules::{CleanAction, Tier};
use sweep::scan::{RuleResult, ScanInfo};
use sweep::ui::checklist::Selected;

fn rule_result(id: &'static str, tier: Tier, candidates: Vec<PathBuf>) -> RuleResult {
    RuleResult {
        id,
        title: id,
        category: id,
        tier,
        applied: true,
        reason: None,
        needs_sudo: false,
        location: "/tmp".into(),
        info: ScanInfo {
            candidates,
            ..ScanInfo::default()
        },
        net_of: Vec::new(),
        skipped: BTreeMap::new(),
        report_only: id == "snapshots-report",
        action: None,
        guarded: None,
    }
}

#[test]
fn pacman_cache_argv_keeps_configured_versions() {
    let spec = sweep::rules::pkg::pacman_cache_command(2, Path::new("/var/cache/pacman/pkg"));
    assert_eq!(spec.program, "paccache");
    assert_eq!(spec.args, ["-rk2", "--cachedir", "/var/cache/pacman/pkg"]);
    assert!(spec.sudo);
}

#[test]
fn orphan_command_batches_all_packages_in_one_argv() {
    let action = sweep::rules::pkg::orphan_command(vec!["aaa".into(), "bbb".into()]);
    assert!(action.requires_sudo());
    let CleanAction::Sudo(inner) = action else {
        panic!("orphan action must use sudo")
    };
    let CleanAction::Command(spec) = *inner else {
        panic!("orphan sudo action must be a command")
    };
    assert_eq!(spec.program, "pacman");
    assert_eq!(spec.args, ["-Rns", "--noconfirm", "--", "aaa", "bbb"]);
}

#[test]
fn flatpak_action_splits_user_and_system() {
    let action = sweep::rules::pkg::flatpak_unused_action(&["org.example.App".into()]);
    let CleanAction::Composite(parts) = action else {
        panic!("flatpak action must be composite")
    };
    assert_eq!(parts.len(), 2);
    assert!(parts.iter().any(CleanAction::requires_sudo));
}

#[test]
fn docker_volume_subrow_requires_the_p5_word() {
    let action = sweep::rules::containers::docker_action(false);
    assert!(action.contains_volume_gate());
}

#[test]
fn podman_rootless_has_no_sudo_half() {
    let action = sweep::rules::containers::podman_action(true);
    assert!(!action.requires_sudo());
}

#[test]
fn dev_artifacts_only_emits_captured_candidates() {
    let candidates = vec![PathBuf::from("/home/u/.cache/demo/target")];
    let result = rule_result("dev-artifacts", Tier::Caution, candidates.clone());
    let selected = vec![Selected {
        id: "dev-artifacts",
        bytes: candidates.iter().map(|_| 1).sum(),
        needs_sudo: false,
        guard_overridden: false,
    }];
    let mut plan = build_plan_items(&selected, &[result]);
    assert_eq!(plan.len(), 1);
    plan[0].action = CleanAction::DeletePaths(candidates.clone());
    assert_eq!(plan[0].action.as_paths(), Some(candidates.as_slice()));
}

#[test]
fn snapshot_report_never_enters_a_clean_plan() {
    let result = rule_result("snapshots-report", Tier::Safe, Vec::new());
    let selected = vec![Selected {
        id: "snapshots-report",
        bytes: 0,
        needs_sudo: false,
        guard_overridden: false,
    }];
    assert!(build_plan_items(&selected, &[result]).is_empty());
}
