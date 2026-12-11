//! Tamper-checked plan protocol for the M5 batched sudo pass.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

pub const PLAN_TTL_SECONDS: u64 = 300;
const MAX_ITEMS: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SudoItem {
    pub id: String,
    #[serde(default)]
    pub custom_rule: bool,
    pub tier: String,
    pub caution_confirmed: bool,
    pub purge_typed: bool,
    pub volume_confirmed: bool,
    pub action: SudoAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum SudoAction {
    DeletePaths(Vec<PathBuf>),
    TruncatePaths(Vec<PathBuf>),
    Command {
        program: String,
        args: Vec<std::ffi::OsString>,
        measure: Vec<PathBuf>,
    },
    Composite(Vec<SudoAction>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SudoPlanBody {
    pub v: u32,
    pub run_id: String,
    pub uid: u32,
    pub created_unix: u64,
    pub items: Vec<SudoItem>,
}

pub fn convert_action(action: &crate::rules::CleanAction) -> SudoAction {
    match action {
        crate::rules::CleanAction::DeletePaths(paths) => SudoAction::DeletePaths(paths.clone()),
        crate::rules::CleanAction::TruncatePaths(paths) => SudoAction::TruncatePaths(paths.clone()),
        crate::rules::CleanAction::Command(spec) => SudoAction::Command {
            program: spec.program.clone(),
            args: spec.args.clone(),
            measure: spec.measure.clone(),
        },
        crate::rules::CleanAction::Composite(actions) => {
            SudoAction::Composite(actions.iter().map(convert_action).collect())
        }
        crate::rules::CleanAction::Sudo(action) => convert_action(action),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SudoPlan {
    #[serde(flatten)]
    pub body: SudoPlanBody,
    pub digest: String,
}

pub fn digest(body_json: &[u8]) -> String {
    let hash = Sha256::digest(body_json);
    format!("{hash:x}")
}

pub fn write_plan(
    state_dir: &Path,
    run_id: &str,
    uid: u32,
    created_unix: u64,
    items: Vec<SudoItem>,
) -> io::Result<PathBuf> {
    fs::create_dir_all(state_dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(state_dir, fs::Permissions::from_mode(0o700))?;
    }
    let body = SudoPlanBody {
        v: 1,
        run_id: run_id.to_string(),
        uid,
        created_unix,
        items,
    };
    let body_json = serde_json::to_vec(&body).map_err(io::Error::other)?;
    let plan = SudoPlan {
        body,
        digest: digest(&body_json),
    };
    let path = state_dir.join(format!("system-pass-{}.json", plan.body.run_id));
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)?;
    serde_json::to_writer(&mut file, &plan).map_err(io::Error::other)?;
    file.sync_all()?;
    Ok(path)
}

pub fn read_plan(path: &Path) -> Result<SudoPlan, String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|error| format!("cannot stat plan: {error}"))?;
    if !metadata.file_type().is_file() {
        return Err("plan is not a regular file".into());
    }
    if metadata.mode() & 0o777 != 0o600 {
        return Err("plan mode must be 0600".into());
    }
    let plan: SudoPlan =
        serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
            .map_err(|error| format!("invalid plan schema: {error}"))?;
    if metadata.uid() != invoking_uid() {
        return Err("plan owner does not match invoking uid".into());
    }
    Ok(plan)
}

pub fn invoking_uid() -> u32 {
    std::env::var("SUDO_UID")
        .or_else(|_| std::env::var("PKEXEC_UID"))
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| unsafe { libc::geteuid() })
}

pub fn validate_plan(plan: &SudoPlan, invoking_uid: u32, now_unix: u64) -> Result<(), String> {
    if plan.body.v != 1 {
        return Err("unsupported plan schema".into());
    }
    if plan.body.uid != invoking_uid {
        return Err("plan uid does not match invoking uid".into());
    }
    if now_unix < plan.body.created_unix
        || now_unix.saturating_sub(plan.body.created_unix) > PLAN_TTL_SECONDS
    {
        return Err("plan has expired".into());
    }
    if plan.body.items.len() > MAX_ITEMS {
        return Err("plan has too many items".into());
    }
    let body_json = serde_json::to_vec(&plan.body).map_err(|error| error.to_string())?;
    if plan.digest != digest(&body_json) {
        return Err("plan digest mismatch".into());
    }

    for item in &plan.body.items {
        if !(item.custom_rule || known_rule_id(&item.id)) {
            return Err(format!("unknown system rule id: {}", item.id));
        }
        if item.custom_rule
            && !(item.id.len() >= 3
                && item
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'))
        {
            return Err(format!("invalid custom system rule id: {}", item.id));
        }
        validate_item(item)?;
    }
    Ok(())
}

fn known_rule_id(id: &str) -> bool {
    matches!(
        id,
        "pacman-cache"
            | "journal-system"
            | "orphans"
            | "flatpak-unused"
            | "docker"
            | "podman"
            | "pkgcache-zero"
            | "purge-logs"
            | "apt-cache-clean"
            | "dnf-cache-clean"
            | "zypper-cache-clean"
    )
}

fn validate_item(item: &SudoItem) -> Result<(), String> {
    if item.custom_rule {
        if !matches!(
            item.action,
            SudoAction::DeletePaths(_) | SudoAction::TruncatePaths(_)
        ) {
            return Err("custom sudo rules may only delete or truncate paths".into());
        }
        if item.tier == "destructive" && !item.purge_typed {
            return Err("custom destructive rule requires PURGE confirmation".into());
        }
        return validate_action(&item.id, true, &item.action);
    }

    let expected_tier =
        expected_tier(&item.id).ok_or_else(|| format!("unknown system rule id: {}", item.id))?;
    if item.tier != expected_tier {
        return Err(format!("tier mismatch for system rule {}", item.id));
    }
    if expected_tier == "caution" && !item.caution_confirmed {
        return Err(format!("{} requires caution confirmation", item.id));
    }
    if expected_tier == "destructive" && !item.purge_typed {
        return Err(format!("{} requires PURGE confirmation", item.id));
    }
    if item.id == "docker" && contains_docker_volume_action(&item.action) && !item.volume_confirmed
    {
        return Err("docker volume action requires volume confirmation".into());
    }
    validate_action(&item.id, false, &item.action)
}

fn expected_tier(id: &str) -> Option<&'static str> {
    match id {
        "pkgcache-zero" | "purge-logs" => Some("destructive"),
        "pacman-cache" | "journal-system" | "orphans" | "flatpak-unused" | "docker" | "podman"
        | "apt-cache-clean" | "dnf-cache-clean" | "zypper-cache-clean" => Some("caution"),
        _ => None,
    }
}

fn contains_docker_volume_action(action: &SudoAction) -> bool {
    match action {
        SudoAction::Command { program, args, .. } => {
            program == "docker" && args.len() >= 2 && args[0] == "volume" && args[1] == "prune"
        }
        SudoAction::Composite(actions) => actions.iter().any(contains_docker_volume_action),
        _ => false,
    }
}

fn validate_action(rule_id: &str, custom_rule: bool, action: &SudoAction) -> Result<(), String> {
    match action {
        SudoAction::DeletePaths(paths) | SudoAction::TruncatePaths(paths) => {
            for path in paths {
                validate_path(rule_id, custom_rule, path)?;
            }
        }
        SudoAction::Command {
            program,
            args,
            measure,
        } => {
            if !allowed_command(rule_id, custom_rule, program, args) {
                return Err(format!("command not allowed for system rule {rule_id}"));
            }
            for path in measure {
                validate_path(rule_id, custom_rule, path)?;
            }
        }
        SudoAction::Composite(actions) => {
            for action in actions {
                validate_action(rule_id, custom_rule, action)?;
            }
        }
    }
    Ok(())
}

fn allowed_command(
    rule_id: &str,
    custom_rule: bool,
    program: &str,
    args: &[std::ffi::OsString],
) -> bool {
    if custom_rule {
        return false;
    }
    let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    let exact = |name: &str, expected: &[&str]| {
        program == name
            && args
                .iter()
                .map(|arg| arg.as_ref())
                .eq(expected.iter().copied())
    };
    match rule_id {
        "pacman-cache" => {
            program == "paccache"
                && args.len() == 3
                && args[0].starts_with("-rk")
                && args[0][3..].bytes().all(|byte| byte.is_ascii_digit())
                && args[1] == "--cachedir"
                && args[2].starts_with("/var/cache/pacman/pkg")
        }
        "journal-system" | "purge-logs" => {
            program == "journalctl"
                && args.len() == 1
                && (args[0] == "--vacuum-size=0"
                    || (rule_id == "journal-system"
                        && args[0]
                            .strip_prefix("--vacuum-size=")
                            .and_then(crate::rules::parse_human_size)
                            .is_some()))
        }
        "orphans" => {
            program == "pacman"
                && args.len() >= 3
                && args[0] == "-Rns"
                && args[1] == "--noconfirm"
                && args[2] == "--"
                && args[3..].iter().all(|name| {
                    !name.is_empty()
                        && name.bytes().all(|byte| {
                            byte.is_ascii_alphanumeric()
                                || matches!(byte, b'@' | b'+' | b'_' | b'.' | b'-')
                        })
                })
        }
        "pkgcache-zero" => {
            (program == "paccache"
                && args.len() == 3
                && args[0] == "-rk0"
                && args[1] == "--cachedir"
                && args[2].starts_with("/var/cache/pacman/pkg"))
                || exact("pacman", &["-Scc", "--noconfirm"])
        }
        "flatpak-unused" => exact("flatpak", &["uninstall", "--system", "--unused", "-y"]),
        "docker" => {
            program == "docker"
                && args.len() >= 3
                && matches!(
                    args[0].as_ref(),
                    "image" | "builder" | "container" | "volume"
                )
                && args[1] == "prune"
                && args[2..]
                    .iter()
                    .all(|arg| matches!(arg.as_ref(), "-f" | "-af"))
        }
        "podman" => {
            program == "podman"
                && args.len() >= 3
                && matches!(args[0].as_ref(), "image" | "builder" | "container")
                && args[1] == "prune"
                && args[2..]
                    .iter()
                    .all(|arg| matches!(arg.as_ref(), "-f" | "-af"))
        }
        "apt-cache-clean" => exact("apt", &["clean"]) || exact("apt", &["autoclean"]),
        "dnf-cache-clean" => exact("dnf", &["clean", "all"]),
        "zypper-cache-clean" => exact("zypper", &["clean", "--all"]),
        _ => false,
    }
}

fn validate_path(rule_id: &str, custom_rule: bool, path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("relative path in plan: {}", path.display()));
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!("parent component in plan: {}", path.display()));
    }
    let allowed_roots: &[&str] = match rule_id {
        "pacman-cache" | "pkgcache-zero" | "orphans" => {
            &["/var/cache/pacman/pkg", "/var/lib/pacman"]
        }
        "journal-system" | "purge-logs" => {
            &["/var/log", "/run/log/journal", "/var/run/log/journal"]
        }
        "flatpak-unused" => &["/var/lib/flatpak"],
        "apt-cache-clean" => &["/var/cache/apt"],
        "dnf-cache-clean" => &["/var/cache/dnf"],
        "zypper-cache-clean" => &["/var/cache/zypp"],
        _ => &[],
    };
    let allowed = if custom_rule {
        path.starts_with("/var/cache") || path.starts_with("/var/log")
    } else {
        allowed_roots.iter().any(|root| path.starts_with(root))
    };
    if !allowed {
        return Err(format!("path outside system allowlist: {}", path.display()));
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        if std::fs::symlink_metadata(&current)
            .is_ok_and(|metadata| metadata.file_type().is_symlink())
        {
            return Err(format!("symlink in system path: {}", path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(items: Vec<SudoItem>) -> SudoPlan {
        let body = SudoPlanBody {
            v: 1,
            run_id: "20261207T120000".into(),
            uid: 1000,
            created_unix: 100,
            items,
        };
        let body_json = serde_json::to_vec(&body).expect("body json");
        SudoPlan {
            digest: digest(&body_json),
            body,
        }
    }

    #[test]
    fn digest_changes_when_an_item_changes() {
        let first = body(Vec::new());
        let second = body(vec![SudoItem {
            id: "pacman-cache".into(),
            custom_rule: false,
            tier: "caution".into(),
            caution_confirmed: true,
            purge_typed: false,
            volume_confirmed: false,
            action: SudoAction::Command {
                program: "paccache".into(),
                args: vec!["-rk2".into()],
                measure: vec![PathBuf::from("/var/cache/pacman/pkg")],
            },
        }]);
        assert_ne!(first.digest, second.digest);
    }

    #[test]
    fn child_rejects_foreign_uid_and_expired_plan() {
        let plan = body(Vec::new());
        assert!(validate_plan(&plan, 1001, 100).is_err());
        let plan = body(Vec::new());
        assert!(validate_plan(&plan, 1000, 401).is_err());
    }

    #[test]
    fn child_rejects_path_outside_allowlist() {
        let mut plan = body(vec![SudoItem {
            id: "pkgcache-zero".into(),
            custom_rule: false,
            tier: "destructive".into(),
            caution_confirmed: false,
            purge_typed: true,
            volume_confirmed: false,
            action: SudoAction::DeletePaths(vec![PathBuf::from("/etc/passwd")]),
        }]);
        let body_json = serde_json::to_vec(&plan.body).expect("body json");
        plan.digest = digest(&body_json);
        assert!(validate_plan(&plan, 1000, 100).is_err());
    }

    #[test]
    fn child_rejects_unapproved_command_for_system_rule() {
        let mut plan = body(vec![SudoItem {
            id: "pacman-cache".into(),
            custom_rule: false,
            tier: "caution".into(),
            caution_confirmed: true,
            purge_typed: false,
            volume_confirmed: false,
            action: SudoAction::Command {
                program: "sh".into(),
                args: vec!["-c".into(), "touch /tmp/pwned".into()],
                measure: Vec::new(),
            },
        }]);
        let bytes = serde_json::to_vec(&plan.body).expect("body json");
        plan.digest = digest(&bytes);
        assert!(
            validate_plan(&plan, 1000, 100)
                .expect_err("shell command must be rejected")
                .contains("command not allowed")
        );
    }

    #[test]
    fn child_requires_purge_ack_for_destructive_system_rule() {
        let mut plan = body(vec![SudoItem {
            id: "pkgcache-zero".into(),
            custom_rule: false,
            tier: "destructive".into(),
            caution_confirmed: false,
            purge_typed: false,
            volume_confirmed: false,
            action: SudoAction::Command {
                program: "pacman".into(),
                args: vec!["-Scc".into(), "--noconfirm".into()],
                measure: vec![PathBuf::from("/var/cache/pacman/pkg")],
            },
        }]);
        let bytes = serde_json::to_vec(&plan.body).expect("body json");
        plan.digest = digest(&bytes);
        assert!(
            validate_plan(&plan, 1000, 100)
                .expect_err("missing PURGE ack must be rejected")
                .contains("PURGE")
        );
    }

    #[test]
    fn custom_system_paths_are_limited_to_cache_and_log_roots() {
        let allowed = body(vec![SudoItem {
            id: "custom-archive".into(),
            custom_rule: true,
            tier: "caution".into(),
            caution_confirmed: true,
            purge_typed: false,
            volume_confirmed: false,
            action: SudoAction::DeletePaths(vec![PathBuf::from("/var/cache/custom/item")]),
        }]);
        assert!(validate_plan(&allowed, 1000, 100).is_ok());

        let mut forbidden = body(vec![SudoItem {
            id: "custom-archive".into(),
            custom_rule: true,
            tier: "caution".into(),
            caution_confirmed: true,
            purge_typed: false,
            volume_confirmed: false,
            action: SudoAction::DeletePaths(vec![PathBuf::from("/etc/passwd")]),
        }]);
        forbidden.digest = digest(&serde_json::to_vec(&forbidden.body).expect("body json"));
        assert!(validate_plan(&forbidden, 1000, 100).is_err());
    }

    #[test]
    fn write_plan_creates_mode_0600_regular_file() {
        let temp = tempfile::tempdir().expect("state");
        let path =
            write_plan(temp.path(), "20261207T120000", 1000, 100, Vec::new()).expect("write plan");
        let metadata = std::fs::metadata(&path).expect("metadata");
        assert!(metadata.is_file());
        assert_eq!(metadata.mode() & 0o777, 0o600);
    }
}
