//! Hidden child entry for the M5 privileged system pass.

use crate::exec::sudo::{SudoResult, execute_sudo_plan};
use crate::exec::sudo_plan;
use std::path::Path;

pub fn run(path: &Path) -> i32 {
    let plan = match sudo_plan::read_plan(path) {
        Ok(plan) => plan,
        Err(reason) => {
            eprintln!("system pass refused: {reason}");
            print_failure(&reason);
            return 3;
        }
    };
    let invoking_uid = sudo_plan::invoking_uid();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    if let Err(reason) = sudo_plan::validate_plan(&plan, invoking_uid, now) {
        eprintln!("system pass refused: {reason}");
        print_failure(&reason);
        return 3;
    }
    let items = execute_sudo_plan(&plan);
    let failed = items.iter().any(|item| !item.errors.is_empty());
    let result = SudoResult {
        v: 1,
        ok: !failed,
        items,
        message: failed.then(|| "one or more system actions failed".to_string()),
    };
    if serde_json::to_writer(std::io::stdout(), &result).is_err() {
        eprintln!("system pass: failed to serialize result");
        return 3;
    }
    if failed { 3 } else { 0 }
}

fn print_failure(reason: &str) {
    let result = SudoResult {
        v: 1,
        ok: false,
        items: Vec::new(),
        message: Some(reason.to_string()),
    };
    let _ = serde_json::to_writer(std::io::stdout(), &result);
}
