pub mod compose;

use std::process::{Command, Stdio};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeKind {
    Podman,
    Docker,
}

impl RuntimeKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Podman => "podman",
            Self::Docker => "docker",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Podman => "Podman",
            Self::Docker => "Docker",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposeFlavor {
    PodmanPlugin,
    PodmanStandalone,
    DockerPlugin,
    DockerStandalone,
}

impl ComposeFlavor {
    pub fn label(self) -> &'static str {
        match self {
            Self::PodmanPlugin => "podman compose",
            Self::PodmanStandalone => "podman-compose",
            Self::DockerPlugin => "docker compose",
            Self::DockerStandalone => "docker-compose",
        }
    }

    pub fn program_and_prefix(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::PodmanPlugin => ("podman", &["compose"]),
            Self::PodmanStandalone => ("podman-compose", &[]),
            Self::DockerPlugin => ("docker", &["compose"]),
            Self::DockerStandalone => ("docker-compose", &[]),
        }
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeStatus {
    pub kind: RuntimeKind,
    pub version: Option<String>,
    pub compose: Option<ComposeFlavor>,
}

impl RuntimeStatus {
    pub fn is_installed(&self) -> bool {
        self.version.is_some()
    }
}

pub fn detect_all() -> Vec<RuntimeStatus> {
    vec![detect_podman(), detect_docker()]
}

pub fn default_runtime(statuses: &[RuntimeStatus]) -> Option<RuntimeKind> {
    if statuses
        .iter()
        .any(|s| s.kind == RuntimeKind::Podman && s.is_installed() && s.compose.is_some())
    {
        return Some(RuntimeKind::Podman);
    }
    if statuses
        .iter()
        .any(|s| s.kind == RuntimeKind::Docker && s.is_installed() && s.compose.is_some())
    {
        return Some(RuntimeKind::Docker);
    }
    statuses
        .iter()
        .find(|s| s.is_installed())
        .map(|s| s.kind)
}

fn detect_podman() -> RuntimeStatus {
    let version = probe_version("podman", &["--version"]);
    let compose = if probe_ok("podman", &["compose", "version"]) {
        Some(ComposeFlavor::PodmanPlugin)
    } else if probe_ok("podman-compose", &["--version"]) {
        Some(ComposeFlavor::PodmanStandalone)
    } else {
        None
    };
    RuntimeStatus {
        kind: RuntimeKind::Podman,
        version,
        compose,
    }
}

fn detect_docker() -> RuntimeStatus {
    let version = probe_version("docker", &["--version"]);
    let compose = if probe_ok("docker", &["compose", "version"]) {
        Some(ComposeFlavor::DockerPlugin)
    } else if probe_ok("docker-compose", &["--version"]) {
        Some(ComposeFlavor::DockerStandalone)
    } else {
        None
    };
    RuntimeStatus {
        kind: RuntimeKind::Docker,
        version,
        compose,
    }
}

fn probe_version(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program)
        .args(args)
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn probe_ok(program: &str, args: &[&str]) -> bool {
    Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
