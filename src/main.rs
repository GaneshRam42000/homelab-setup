mod docker_interface;
mod repo_management;

use std::path::PathBuf;

use repo_management::ComposeRepository;

fn main() -> std::io::Result<()> {
    let repo = ComposeRepository::new(PathBuf::from("Repository/0.0.1"));
    for project in repo.projects()? {
        println!("{}: {}", project.name, project.file_path.display());
    }
    Ok(())
}
