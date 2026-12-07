//! Distribution parsing and family classification.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DistroFamily {
    Arch,
    Debian,
    Fedora,
    Suse,
    Other,
}

impl DistroFamily {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Arch => "arch",
            Self::Debian => "debian",
            Self::Fedora => "fedora",
            Self::Suse => "suse",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsRelease {
    pub id: String,
    pub name: String,
    pub id_like: String,
}

pub fn parse_os_release(text: &str) -> OsRelease {
    OsRelease {
        id: os_release_key(text, "ID").unwrap_or_else(|| "unknown".into()),
        name: os_release_key(text, "NAME").unwrap_or_else(|| "unknown".into()),
        id_like: os_release_key(text, "ID_LIKE").unwrap_or_default(),
    }
}

pub fn family_from(id: &str, id_like: &str) -> DistroFamily {
    classify(id, id_like)
}

fn os_release_key(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(key)
            && let Some(value) = rest.strip_prefix('=')
        {
            let unquoted = value
                .trim_start_matches('"')
                .trim_end_matches('"')
                .trim_start_matches('\'')
                .trim_end_matches('\'');
            return Some(unquoted.to_string());
        }
    }
    None
}

fn classify(id: &str, id_like: &str) -> DistroFamily {
    for token in id_like
        .split_whitespace()
        .chain(id.split_whitespace())
        .flat_map(|value| value.split(|c: char| c == ' '))
    {
        match token {
            "arch" | "archlinux" | "manjaro" | "endeavouros" | "artix" | "cachyos" | "garuda" => {
                return DistroFamily::Arch;
            }
            "debian" | "ubuntu" | "linuxmint" | "pop" | "raspbian" | "kali" => {
                return DistroFamily::Debian;
            }
            "fedora" | "rhel" | "centos" | "rocky" | "almalinux" | "nobara" => {
                return DistroFamily::Fedora;
            }
            "suse" | "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" | "sles" | "sled" => {
                return DistroFamily::Suse;
            }
            _ => {}
        }
    }
    DistroFamily::Other
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_distribution_families() {
        assert_eq!(
            parse_os_release("ID=ubuntu\nID_LIKE=debian").family(),
            DistroFamily::Debian
        );
        assert_eq!(family_from("fedora", ""), DistroFamily::Fedora);
        assert_eq!(
            family_from("opensuse-tumbleweed", "suse opensuse"),
            DistroFamily::Suse
        );
        assert_eq!(family_from("cachyos", "arch"), DistroFamily::Arch);
    }
}

impl OsRelease {
    pub fn family(&self) -> DistroFamily {
        family_from(&self.id, &self.id_like)
    }
}
