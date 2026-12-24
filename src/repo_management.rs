use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ComposeProject {
    pub name: String,
    pub path: PathBuf,
    pub file_path: PathBuf,
    pub env_path: Option<PathBuf>,
    pub env_example_path: Option<PathBuf>,
    pub referenced_vars: Vec<String>,
    pub host_ports: Vec<String>,
}

pub struct ComposeRepository {
    pub path: PathBuf,
}

/// Lists available version subdirectories under `repo_root` (e.g., `["0.0.1"]`).
pub fn discover_versions(repo_root: &Path) -> io::Result<Vec<String>> {
    if !repo_root.is_dir() {
        return Ok(Vec::new());
    }
    let mut versions = Vec::new();
    for entry in fs::read_dir(repo_root)? {
        let entry = entry?;
        if entry.path().is_dir() {
            versions.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    versions.sort();
    Ok(versions)
}

impl ComposeRepository {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn projects(&self) -> io::Result<Vec<ComposeProject>> {
        let mut projects = Vec::new();
        if !self.path.is_dir() {
            return Ok(projects);
        }
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            let project_path = entry.path();
            if !project_path.is_dir() {
                continue;
            }
            let compose_file = project_path.join("docker-compose.yaml");
            if !compose_file.is_file() {
                continue;
            }
            let env_candidate = project_path.join(".env");
            let env_path = env_candidate.is_file().then_some(env_candidate);
            let example_candidate = project_path.join(".env.example");
            let env_example_path = example_candidate.is_file().then_some(example_candidate);

            let raw = fs::read_to_string(&compose_file).unwrap_or_default();
            let referenced_vars = extract_env_refs(&raw);
            let host_ports = extract_host_ports(&raw);

            let name = entry.file_name().to_string_lossy().into_owned();
            projects.push(ComposeProject {
                name,
                path: project_path,
                file_path: compose_file,
                env_path,
                env_example_path,
                referenced_vars,
                host_ports,
            });
        }
        projects.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(projects)
    }
}

/// Extracts `${VAR}` and `$VAR` names from non-comment lines of a compose file.
pub fn extract_env_refs(content: &str) -> Vec<String> {
    let mut vars = BTreeSet::new();
    for line in content.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        let code = strip_inline_comment(trimmed);
        let bytes = code.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'$' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'{' {
                    let start = i + 2;
                    let mut end = start;
                    while end < bytes.len() && is_ident_char(bytes[end], end == start) {
                        end += 1;
                    }
                    if end > start {
                        vars.insert(code[start..end].to_string());
                    }
                    i = end;
                    continue;
                } else if i + 1 < bytes.len() && is_ident_char(bytes[i + 1], true) {
                    let start = i + 1;
                    let mut end = start;
                    while end < bytes.len() && is_ident_char(bytes[end], end == start) {
                        end += 1;
                    }
                    vars.insert(code[start..end].to_string());
                    i = end;
                    continue;
                }
            }
            i += 1;
        }
    }
    vars.into_iter().collect()
}

/// Extracts default host port bindings (e.g., `"8080/tcp"`, `"51820/udp"`) from `ports:` blocks.
pub fn extract_host_ports(content: &str) -> Vec<String> {
    let mut ports = Vec::new();
    let mut in_ports = false;
    let mut ports_indent = 0usize;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        if trimmed == "ports:" {
            in_ports = true;
            ports_indent = indent;
            continue;
        }
        if in_ports {
            if indent <= ports_indent && !trimmed.starts_with('-') {
                in_ports = false;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix('-') {
                let raw_item = strip_inline_comment(rest.trim())
                    .trim()
                    .trim_matches('"')
                    .trim_matches('\'');
                if let Some(binding) = parse_host_port(raw_item) {
                    ports.push(binding);
                }
            }
        }
    }
    ports
}

/// Returns host ports claimed by more than one project in the repository snapshot.
pub fn find_port_conflicts(projects: &[ComposeProject]) -> BTreeMap<String, Vec<String>> {
    let mut by_port: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for project in projects {
        let unique: BTreeSet<&String> = project.host_ports.iter().collect();
        for port in unique {
            by_port
                .entry(port.clone())
                .or_default()
                .push(project.name.clone());
        }
    }
    by_port.retain(|_, owners| owners.len() > 1);
    by_port
}

fn parse_host_port(spec: &str) -> Option<String> {
    let resolved = resolve_default_substitutions(spec);
    let parts: Vec<&str> = resolved.split(':').collect();
    let (host, container) = match parts.as_slice() {
        [host, container] => (*host, *container),
        [_ip, host, container] => (*host, *container),
        _ => return None,
    };
    if host.is_empty() || host.contains('-') || host.contains('$') {
        return None;
    }
    let proto = if container.ends_with("/udp") {
        "udp"
    } else {
        "tcp"
    };
    Some(format!("{host}/{proto}"))
}

fn resolve_default_substitutions(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find('}') {
            let expr = &after[..end];
            if let Some((_, default)) = expr.split_once(":-") {
                out.push_str(default);
            } else {
                out.push_str(&rest[start..start + 2 + end + 1]);
            }
            rest = &after[end + 1..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
        }
    }
    out.push_str(rest);
    out
}

fn strip_inline_comment(s: &str) -> &str {
    s.find(" #").map_or(s, |idx| &s[..idx])
}

fn is_ident_char(b: u8, first: bool) -> bool {
    if first {
        b.is_ascii_alphabetic() || b == b'_'
    } else {
        b.is_ascii_alphanumeric() || b == b'_'
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("homelab_repo_{label}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn extracts_env_refs_and_ignores_comments() {
        let yaml = r#"
services:
  app:
    environment:
      # IGNORED: ${COMMENTED_VAR}
      TZ: ${TZ:-UTC}
      TOKEN: $API_TOKEN
      HOST: ${ALLOWED_HOSTS} # inline ${INLINE_IGNORED}
"#;
        let refs = extract_env_refs(yaml);
        assert_eq!(refs, vec!["ALLOWED_HOSTS", "API_TOKEN", "TZ"]);
    }

    #[test]
    fn detects_port_conflicts_with_defaults() {
        let p1 = ComposeProject {
            name: "Filezilla".into(),
            path: PathBuf::new(),
            file_path: PathBuf::new(),
            env_path: None,
            env_example_path: None,
            referenced_vars: vec![],
            host_ports: extract_host_ports(
                "    ports:\n      - \"${HTTP_PORT:-3000}:3000\"\n      - \"3001:3001\"\n",
            ),
        };
        let p2 = ComposeProject {
            name: "Homepage".into(),
            path: PathBuf::new(),
            file_path: PathBuf::new(),
            env_path: None,
            env_example_path: None,
            referenced_vars: vec![],
            host_ports: extract_host_ports("    ports:\n      - \"${PORT:-3000}:3000\"\n"),
        };
        let conflicts = find_port_conflicts(&[p1, p2]);
        assert_eq!(conflicts.get("3000/tcp"), Some(&vec!["Filezilla".into(), "Homepage".into()]));
        assert!(!conflicts.contains_key("3001/tcp"));
    }

    #[test]
    fn discovers_versions_and_sorts_projects_ignoring_env_only_dirs() {
        let root = make_temp_dir("versions");
        let v1 = root.join("0.0.1");
        let v2 = root.join("0.0.2");
        fs::create_dir_all(v1.join("zeta")).unwrap();
        fs::create_dir_all(v1.join("alpha")).unwrap();
        fs::create_dir_all(v1.join("env-only")).unwrap();
        fs::create_dir_all(&v2).unwrap();

        fs::write(v1.join("zeta/docker-compose.yaml"), "services:\n  z: {}\n").unwrap();
        fs::write(v1.join("alpha/docker-compose.yaml"), "services:\n  a: {}\n").unwrap();
        fs::write(v1.join("alpha/.env.example"), "TZ=UTC\n").unwrap();
        fs::write(v1.join("env-only/.env"), "ONLY=1\n").unwrap();

        assert_eq!(discover_versions(&root).unwrap(), vec!["0.0.1", "0.0.2"]);
        let projects = ComposeRepository::new(v1).projects().unwrap();
        let names: Vec<_> = projects.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["alpha", "zeta"]);
        assert!(projects[0].env_example_path.is_some());
        assert!(projects[0].env_path.is_none());

        let _ = fs::remove_dir_all(&root);
    }
}
