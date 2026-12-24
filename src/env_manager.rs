use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvLine {
    Blank,
    Comment(String),
    Entry {
        key: String,
        value: String,
    },
}

#[derive(Debug, Clone)]
pub struct EnvFile {
    pub path: PathBuf,
    pub lines: Vec<EnvLine>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnvAudit {
    pub missing_from_env: Vec<String>,
    pub extra_in_env: Vec<String>,
    pub placeholders: Vec<String>,
}

impl EnvAudit {
    pub fn issue_count(&self) -> usize {
        self.missing_from_env.len() + self.placeholders.len()
    }
}

impl EnvFile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lines: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> io::Result<Self> {
        let content = fs::read_to_string(path)?;
        Ok(Self::parse(path.to_path_buf(), &content))
    }

    pub fn parse(path: PathBuf, content: &str) -> Self {
        let mut lines = Vec::new();
        for raw in content.lines() {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                lines.push(EnvLine::Blank);
            } else if trimmed.starts_with('#') {
                lines.push(EnvLine::Comment(raw.to_string()));
            } else if let Some((k, v)) = raw.split_once('=') {
                lines.push(EnvLine::Entry {
                    key: k.trim().to_string(),
                    value: v.to_string(),
                });
            } else {
                lines.push(EnvLine::Comment(format!("# {raw}")));
            }
        }
        Self { path, lines }
    }

    pub fn to_text(&self) -> String {
        if self.lines.is_empty() {
            return String::new();
        }
        let mut out = String::new();
        for line in &self.lines {
            match line {
                EnvLine::Blank => out.push('\n'),
                EnvLine::Comment(text) => {
                    out.push_str(text);
                    out.push('\n');
                }
                EnvLine::Entry { key, value } => {
                    out.push_str(key);
                    out.push('=');
                    out.push_str(value);
                    out.push('\n');
                }
            }
        }
        out
    }

    /// Writes atomically via a temp file in the same directory so a crash never truncates `.env`.
    pub fn save(&self) -> io::Result<()> {
        let parent = self.path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent)?;
        let tmp_name = format!(
            ".{}.tmp.{}",
            self.path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("env"),
            std::process::id()
        );
        let tmp_path = parent.join(tmp_name);
        fs::write(&tmp_path, self.to_text())?;
        fs::rename(&tmp_path, &self.path)
    }

    pub fn entries(&self) -> Vec<(usize, &str, &str)> {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(idx, line)| match line {
                EnvLine::Entry { key, value } => Some((idx, key.as_str(), value.as_str())),
                _ => None,
            })
            .collect()
    }

    pub fn keys(&self) -> BTreeSet<String> {
        self.entries()
            .into_iter()
            .map(|(_, key, _)| key.to_string())
            .collect()
    }

    pub fn set_value(&mut self, key: &str, value: String) {
        for line in &mut self.lines {
            if let EnvLine::Entry { key: k, value: v } = line
                && k == key
            {
                *v = value;
                return;
            }
        }
        self.lines.push(EnvLine::Entry {
            key: key.to_string(),
            value,
        });
    }

    pub fn remove_key(&mut self, key: &str) -> bool {
        let before = self.lines.len();
        self.lines
            .retain(|line| !matches!(line, EnvLine::Entry { key: k, .. } if k == key));
        self.lines.len() != before
    }

    /// Replaces leading `~/Homelab`, `$HOME/Homelab`, or `/Homelab` prefixes with `new_base`.
    /// Returns the number of entries updated.
    pub fn apply_base_data_dir(&mut self, new_base: &str) -> usize {
        let trimmed = new_base.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return 0;
        }
        let mut changed = 0;
        for line in &mut self.lines {
            if let EnvLine::Entry { value, .. } = line
                && let Some(updated) = rewrite_base_dir(value, trimmed)
                && updated != *value
            {
                *value = updated;
                changed += 1;
            }
        }
        changed
    }
}

pub fn rewrite_base_dir(value: &str, new_base: &str) -> Option<String> {
    for prefix in ["~/Homelab", "$HOME/Homelab", "/Homelab"] {
        if let Some(rest) = value.strip_prefix(prefix)
            && (rest.is_empty() || rest.starts_with('/'))
        {
            return Some(format!("{new_base}{rest}"));
        }
    }
    None
}

pub fn init_from_example(example_path: &Path, env_path: &Path) -> io::Result<EnvFile> {
    let content = fs::read_to_string(example_path)?;
    let env = EnvFile::parse(env_path.to_path_buf(), &content);
    env.save()?;
    Ok(env)
}

pub fn audit(env: &EnvFile, example: Option<&EnvFile>, compose_refs: &[String]) -> EnvAudit {
    let env_keys = env.keys();
    let mut expected: BTreeSet<String> = compose_refs.iter().cloned().collect();
    if let Some(ex) = example {
        expected.extend(ex.keys());
    }

    let missing_from_env = expected.difference(&env_keys).cloned().collect();
    let extra_in_env = if let Some(ex) = example {
        let ex_keys = ex.keys();
        env_keys
            .into_iter()
            .filter(|k| !ex_keys.contains(k) && !compose_refs.contains(k))
            .collect()
    } else {
        Vec::new()
    };

    let placeholders = env
        .entries()
        .into_iter()
        .filter(|(_, _, val)| val.trim().is_empty() || val.trim() == "CHANGE_ME")
        .map(|(_, key, _)| key.to_string())
        .collect();

    EnvAudit {
        missing_from_env,
        extra_in_env,
        placeholders,
    }
}

pub fn is_secret_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    ["PASSWORD", "PASSWD", "TOKEN", "SECRET", "API_KEY", "PWD"]
        .iter()
        .any(|needle| upper.contains(needle))
}

pub fn mask_value(value: &str) -> String {
    if value.is_empty() {
        String::new()
    } else {
        "••••••••".to_string()
    }
}

pub fn podman_docker_hint(key: &str, value: &str) -> Option<&'static str> {
    match key {
        "PUID" | "PGID" if value.trim() == "0" => {
            Some("Rootless Podman mode (use 1000 for typical Docker host mapping)")
        }
        "PUID" | "PGID" if value.trim() == "1000" => {
            Some("Standard Docker UID/GID (set 0 for rootless Podman)")
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parse_and_roundtrip_preserves_comments_blanks_and_equals() {
        let input = "# Header comment\n\nTOKEN=abc=def==\nTZ=Asia/Kolkata\n";
        let env = EnvFile::parse(PathBuf::from(".env"), input);
        assert_eq!(env.to_text(), input);
        assert_eq!(env.entries().len(), 2);
        assert_eq!(env.entries()[0].2, "abc=def==");
    }

    #[test]
    fn audit_reports_missing_extra_and_placeholders() {
        let example = EnvFile::parse(
            PathBuf::from(".env.example"),
            "TZ=Asia/Kolkata\nTOKEN=CHANGE_ME\nPORT=8080\n",
        );
        let env = EnvFile::parse(
            PathBuf::from(".env"),
            "TZ=Asia/Kolkata\nTOKEN=CHANGE_ME\nOLD_VAR=1\n",
        );
        let refs = vec!["TZ".into(), "TOKEN".into(), "PORT".into()];
        let report = audit(&env, Some(&example), &refs);
        assert_eq!(report.missing_from_env, vec!["PORT"]);
        assert_eq!(report.extra_in_env, vec!["OLD_VAR"]);
        assert_eq!(report.placeholders, vec!["TOKEN"]);
    }

    #[test]
    fn secret_detection_and_masking() {
        assert!(is_secret_key("CLOUDFLARE_TUNNEL_TOKEN"));
        assert!(is_secret_key("MYSQL_ROOT_PASSWORD"));
        assert!(is_secret_key("CODE_SERVER_SUDO_PASSWORD"));
        assert!(!is_secret_key("PORT"));
        assert!(!is_secret_key("CONFIG_DIR"));
        assert_eq!(mask_value("secret"), "••••••••");
        assert_eq!(mask_value(""), "");
    }

    #[test]
    fn rewrite_base_data_dir_updates_homelab_prefixes_only() {
        let mut env = EnvFile::parse(
            PathBuf::from(".env"),
            "CONFIG_DIR=~/Homelab/Files/AppData/Config/PiHole\nPORT=8800\n",
        );
        let changed = env.apply_base_data_dir("/srv/homelab");
        assert_eq!(changed, 1);
        assert_eq!(
            env.entries()[0].2,
            "/srv/homelab/Files/AppData/Config/PiHole"
        );
        assert_eq!(env.entries()[1].2, "8800");
    }

    #[test]
    fn save_writes_atomically_without_leaving_temp_files() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("homelab_env_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".env");
        let mut env = EnvFile::new(path.clone());
        env.set_value("TZ", "UTC".into());
        env.save().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "TZ=UTC\n");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
