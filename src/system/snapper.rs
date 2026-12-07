//! Read-only snapper sizing/count helpers.

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SnapperReport {
    pub configs: usize,
    pub snapshots: usize,
}

pub fn detect() -> Option<SnapperReport> {
    let config_output = std::process::Command::new("snapper")
        .args(["--csvout", "list-configs"])
        .output()
        .ok()?;
    if !config_output.status.success() {
        return None;
    }
    let configs = parse_configs(&String::from_utf8_lossy(&config_output.stdout));

    let snapshot_output = std::process::Command::new("snapper")
        .args(["--csvout", "list"])
        .output()
        .ok()?;
    if !snapshot_output.status.success() {
        return None;
    }
    let snapshots = parse_snapshots(&String::from_utf8_lossy(&snapshot_output.stdout));
    Some(SnapperReport { configs, snapshots })
}

pub fn parse_configs(output: &str) -> usize {
    output
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .filter(|line| !line.starts_with('#'))
        .count()
}

pub fn parse_snapshots(output: &str) -> usize {
    output
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .filter(|line| !line.starts_with('#'))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_empty_and_populated_snapper_csv() {
        assert_eq!(parse_configs("config,subvolume\n"), 0);
        assert_eq!(parse_configs("config,subvolume\nroot,/\nhome,/home\n"), 2);
        assert_eq!(parse_snapshots("# Type | ...\n"), 0);
        assert_eq!(
            parse_snapshots("# Header\n0,single,current\n1,single,pre\n"),
            2
        );
    }
}
