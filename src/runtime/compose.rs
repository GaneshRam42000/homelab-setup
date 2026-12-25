use crate::repo_management::ComposeProject;
use crate::runner::CommandSpec;
use crate::runtime::{ComposeFlavor, RuntimeKind};

fn compose_base(flavor: ComposeFlavor, project: &ComposeProject) -> (String, Vec<String>) {
    let (program, prefix) = flavor.program_and_prefix();
    let mut args: Vec<String> = prefix.iter().map(|s| (*s).to_string()).collect();
    args.push("-f".to_string());
    args.push(project.file_path.display().to_string());
    if let Some(env_path) = &project.env_path {
        args.push("--env-file".to_string());
        args.push(env_path.display().to_string());
    }
    (program.to_string(), args)
}

pub fn up_detached(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.extend(["up".to_string(), "-d".to_string()]);
    CommandSpec::new(format!("Start {}", project.name), program, args)
}

pub fn stop(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.push("stop".to_string());
    CommandSpec::new(format!("Stop {}", project.name), program, args)
}

pub fn restart(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.push("restart".to_string());
    CommandSpec::new(format!("Restart {}", project.name), program, args)
}

pub fn down(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.push("down".to_string());
    CommandSpec::new(format!("Down {}", project.name), program, args)
}

pub fn pull(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.push("pull".to_string());
    CommandSpec::new(format!("Pull {}", project.name), program, args)
}

pub fn validate_config(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.push("config".to_string());
    CommandSpec::new(format!("Validate {}", project.name), program, args)
}

pub fn logs_follow(flavor: ComposeFlavor, project: &ComposeProject) -> CommandSpec {
    let (program, mut args) = compose_base(flavor, project);
    args.extend(["logs".to_string(), "-f".to_string(), "--tail".to_string(), "100".to_string()]);
    CommandSpec::new(format!("Logs {}", project.name), program, args).with_interactive(true)
}

pub fn list_containers(kind: RuntimeKind) -> CommandSpec {
    CommandSpec::new(
        format!("List {} containers", kind.display_name()),
        kind.name(),
        vec!["ps".to_string(), "-a".to_string()],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn sample_project(with_env: bool) -> ComposeProject {
        ComposeProject {
            name: "PiHole".into(),
            path: PathBuf::from("Repository/0.0.1/PiHole"),
            file_path: PathBuf::from("Repository/0.0.1/PiHole/docker-compose.yaml"),
            env_path: with_env.then(|| PathBuf::from("Repository/0.0.1/PiHole/.env")),
            env_example_path: Some(PathBuf::from("Repository/0.0.1/PiHole/.env.example")),
            referenced_vars: vec![],
            host_ports: vec![],
        }
    }

    #[test]
    fn podman_plugin_up_detached_includes_env_file() {
        let spec = up_detached(ComposeFlavor::PodmanPlugin, &sample_project(true));
        assert_eq!(spec.program, "podman");
        assert_eq!(
            spec.args,
            vec![
                "compose",
                "-f",
                "Repository/0.0.1/PiHole/docker-compose.yaml",
                "--env-file",
                "Repository/0.0.1/PiHole/.env",
                "up",
                "-d",
            ]
        );
    }

    #[test]
    fn podman_standalone_omits_env_file_when_missing() {
        let spec = stop(ComposeFlavor::PodmanStandalone, &sample_project(false));
        assert_eq!(spec.program, "podman-compose");
        assert_eq!(
            spec.args,
            vec![
                "-f",
                "Repository/0.0.1/PiHole/docker-compose.yaml",
                "stop",
            ]
        );
    }

    #[test]
    fn docker_plugin_validate_and_logs_flags() {
        let p = sample_project(true);
        let cfg = validate_config(ComposeFlavor::DockerPlugin, &p);
        assert_eq!(cfg.program, "docker");
        assert_eq!(cfg.args.last().map(String::as_str), Some("config"));
        assert!(!cfg.interactive);

        let logs = logs_follow(ComposeFlavor::DockerStandalone, &p);
        assert_eq!(logs.program, "docker-compose");
        assert!(logs.interactive);
    }
}
