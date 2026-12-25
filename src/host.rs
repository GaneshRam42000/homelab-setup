use std::fs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DistroFamily {
    Debian,
    Fedora,
    Arch,
    Unknown(String),
}

impl DistroFamily {
    pub fn label(&self) -> &str {
        match self {
            Self::Debian => "Debian/APT",
            Self::Fedora => "Fedora/DNF",
            Self::Arch => "Arch/Pacman",
            Self::Unknown(id) => id.as_str(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HostInfo {
    pub pretty_name: String,
    #[allow(dead_code)]
    pub id: String,
    pub family: DistroFamily,
}

impl HostInfo {
    pub fn detect() -> Self {
        let content = fs::read_to_string("/etc/os-release").unwrap_or_default();
        parse_os_release(&content)
    }
}

pub fn parse_os_release(content: &str) -> HostInfo {
    let mut id = String::new();
    let mut id_like = String::new();
    let mut pretty_name = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(val) = trimmed.strip_prefix("ID=") {
            id = unquote(val).to_ascii_lowercase();
        } else if let Some(val) = trimmed.strip_prefix("ID_LIKE=") {
            id_like = unquote(val).to_ascii_lowercase();
        } else if let Some(val) = trimmed.strip_prefix("PRETTY_NAME=") {
            pretty_name = unquote(val);
        }
    }

    if pretty_name.is_empty() {
        pretty_name = if id.is_empty() {
            "Unknown Linux".to_string()
        } else {
            id.clone()
        };
    }

    let family = classify_distro(&id, &id_like);
    HostInfo {
        pretty_name,
        id,
        family,
    }
}

fn classify_distro(id: &str, id_like: &str) -> DistroFamily {
    let tokens = std::iter::once(id).chain(id_like.split_whitespace());
    for token in tokens {
        match token {
            "debian" | "ubuntu" | "raspbian" => return DistroFamily::Debian,
            "fedora" | "rhel" | "centos" | "rocky" | "almalinux" => return DistroFamily::Fedora,
            "arch" | "manjaro" | "endeavouros" => return DistroFamily::Arch,
            _ => {}
        }
    }
    DistroFamily::Unknown(if id.is_empty() {
        "unknown".to_string()
    } else {
        id.to_string()
    })
}

fn unquote(val: &str) -> String {
    val.trim().trim_matches('"').trim_matches('\'').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fedora_os_release() {
        let info = parse_os_release("NAME=\"Fedora Linux\"\nID=fedora\nPRETTY_NAME=\"Fedora Linux 45\"\n");
        assert_eq!(info.family, DistroFamily::Fedora);
        assert_eq!(info.pretty_name, "Fedora Linux 45");
    }

    #[test]
    fn parses_raspbian_via_id_like() {
        let info = parse_os_release("ID=raspbian\nID_LIKE=debian\nPRETTY_NAME=\"Raspbian GNU/Linux\"\n");
        assert_eq!(info.family, DistroFamily::Debian);
    }

    #[test]
    fn parses_arch_and_unknown() {
        let arch = parse_os_release("ID=arch\nPRETTY_NAME=\"Arch Linux\"\n");
        assert_eq!(arch.family, DistroFamily::Arch);

        let unk = parse_os_release("ID=nixos\nPRETTY_NAME=\"NixOS\"\n");
        assert_eq!(unk.family, DistroFamily::Unknown("nixos".into()));
    }
}
