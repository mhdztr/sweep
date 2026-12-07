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
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err("plan owner does not match current uid".into());
    }
    let plan: SudoPlan =
        serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
            .map_err(|error| format!("invalid plan schema: {error}"))?;
    Ok(plan)
}

pub fn validate_plan(plan: &SudoPlan, euid: u32, now_unix: u64) -> Result<(), String> {
    if plan.body.v != 1 {
        return Err("unsupported plan schema".into());
    }
    if plan.body.uid != euid {
        return Err("plan uid does not match current uid".into());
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
        if !known_rule_id(&item.id) {
            return Err(format!("unknown system rule id: {}", item.id));
        }
        validate_action(&item.action)?;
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

fn validate_action(action: &SudoAction) -> Result<(), String> {
    match action {
        SudoAction::DeletePaths(paths) | SudoAction::TruncatePaths(paths) => {
            for path in paths {
                validate_path(path)?;
            }
        }
        SudoAction::Command {
            program,
            args: _,
            measure,
        } => {
            if program.is_empty() {
                return Err("empty system command".into());
            }
            for path in measure {
                validate_path(path)?;
            }
        }
        SudoAction::Composite(actions) => {
            for action in actions {
                validate_action(action)?;
            }
        }
    }
    Ok(())
}

fn validate_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!("relative path in plan: {}", path.display()));
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(format!("parent component in plan: {}", path.display()));
    }
    let allowed = path.starts_with("/var/cache/pacman/pkg")
        || path.starts_with("/var/log")
        || path.starts_with("/var/lib/pacman")
        || path.starts_with("/var/lib/flatpak")
        || path.starts_with("/var/run/log/journal")
        || path.starts_with("/run/log/journal")
        || path.starts_with("/var/log/journal");
    if !allowed {
        return Err(format!("path outside system allowlist: {}", path.display()));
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
            purge_typed: true,
            volume_confirmed: false,
            action: SudoAction::DeletePaths(vec![PathBuf::from("/etc/passwd")]),
        }]);
        let body_json = serde_json::to_vec(&plan.body).expect("body json");
        plan.digest = digest(&body_json);
        assert!(validate_plan(&plan, 1000, 100).is_err());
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
