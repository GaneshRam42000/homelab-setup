use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};

fn ensure_success(status: ExitStatus, action: &str) -> io::Result<()> {
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "container command '{action}' exited with status {status}"
        )))
    }
}

#[allow(dead_code)]
pub struct List;

#[allow(dead_code)]
impl List {
    pub fn run(&self) -> io::Result<()> {
        let status = Command::new("docker").args(["container", "ls"]).status()?;
        ensure_success(status, "container ls")
    }
}

#[allow(dead_code)]
pub struct ComposeStart<'a> {
    pub compose_file_path: &'a Path,
    pub compose_env_path: Option<&'a Path>,
}

#[allow(dead_code)]
impl ComposeStart<'_> {
    pub fn run(&self) -> io::Result<()> {
        let mut cmd = Command::new("docker");
        cmd.args(["compose", "-f"]).arg(self.compose_file_path);
        if let Some(env_path) = self.compose_env_path {
            cmd.arg("--env-file").arg(env_path);
        }
        let status = cmd.args(["up", "-d"]).status()?;
        ensure_success(status, "compose up -d")
    }
}

#[allow(dead_code)]
pub struct ComposeStop<'a> {
    pub compose_file_path: &'a Path,
}

#[allow(dead_code)]
impl ComposeStop<'_> {
    pub fn run(&self) -> io::Result<()> {
        let status = Command::new("docker")
            .args(["compose", "-f"])
            .arg(self.compose_file_path)
            .arg("stop")
            .status()?;
        ensure_success(status, "compose stop")
    }
}

#[allow(dead_code)]
pub struct ComposeRestart<'a> {
    pub compose_file_path: &'a Path,
}

#[allow(dead_code)]
impl ComposeRestart<'_> {
    pub fn run(&self) -> io::Result<()> {
        let status = Command::new("docker")
            .args(["compose", "-f"])
            .arg(self.compose_file_path)
            .arg("restart")
            .status()?;
        ensure_success(status, "compose restart")
    }
}

#[allow(dead_code)]
pub struct ComposePrune<'a> {
    pub compose_file_path: &'a Path,
}

#[allow(dead_code)]
impl ComposePrune<'_> {
    pub fn run(&self) -> io::Result<()> {
        let status = Command::new("docker")
            .args(["compose", "-f"])
            .arg(self.compose_file_path)
            .arg("down")
            .status()?;
        ensure_success(status, "compose down")
    }
}
