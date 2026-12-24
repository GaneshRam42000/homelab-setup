use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::env_manager::{self, EnvAudit, EnvFile};
use crate::host::HostInfo;
use crate::repo_management::{self, ComposeProject, ComposeRepository};
use crate::runner::{self, CommandSpec, RunnerEvent};
use crate::runtime::{self, ComposeFlavor, RuntimeKind, RuntimeStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Services,
    EnvEditor,
    Runtime,
    Host,
    Logs,
}

impl Tab {
    pub const ALL: [Tab; 5] = [
        Tab::Services,
        Tab::EnvEditor,
        Tab::Runtime,
        Tab::Host,
        Tab::Logs,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Services => "1 Services",
            Self::EnvEditor => "2 Env Editor",
            Self::Runtime => "3 Runtime",
            Self::Host => "4 Host",
            Self::Logs => "5 Logs",
        }
    }

    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        let idx = Self::ALL.iter().position(|t| *t == self).unwrap_or(0);
        Self::ALL[(idx + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Debug, Clone)]
pub enum InputPurpose {
    EditEnvValue { key: String },
    AddEnvKey,
    SetBaseDataDir,
}

#[derive(Debug, Clone)]
pub enum Modal {
    Confirm(CommandSpec),
    Input {
        title: String,
        prompt: String,
        buffer: String,
        purpose: InputPurpose,
    },
    ConfirmDiscardQuit,
    Help,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub text: String,
    pub is_stderr: bool,
    pub is_meta: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum ComposeAction {
    Up,
    Stop,
    Restart,
    Down,
    Pull,
    Validate,
    Logs,
}

pub struct App {
    pub tab: Tab,
    pub should_quit: bool,
    pub dry_run: bool,
    pub repo_root: PathBuf,
    pub versions: Vec<String>,
    pub selected_version: usize,
    pub projects: Vec<ComposeProject>,
    pub selected_project: usize,
    pub port_conflicts: BTreeMap<String, Vec<String>>,
    pub env_audits: BTreeMap<String, EnvAudit>,

    pub runtime_statuses: Vec<RuntimeStatus>,
    pub selected_runtime_idx: usize,
    pub active_runtime: Option<RuntimeKind>,
    pub host_info: HostInfo,

    pub env_file: Option<EnvFile>,
    pub env_example: Option<EnvFile>,
    pub env_audit: EnvAudit,
    pub env_selected_row: usize,
    pub env_dirty: bool,
    pub show_secrets: bool,
    pub base_data_dir: String,

    pub logs: Vec<LogLine>,
    pub log_scroll: usize,
    pub log_autoscroll: bool,
    pub running_task: Option<String>,
    pub pending_interactive: Option<CommandSpec>,

    pub modal: Option<Modal>,
    pub status_message: String,

    tx: Sender<RunnerEvent>,
    rx: Receiver<RunnerEvent>,
    pub last_interactive_log: PathBuf,
}

impl App {
    pub fn new(repo_root: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel();
        let runtime_statuses = runtime::detect_all();
        let active_runtime = runtime::default_runtime(&runtime_statuses);
        let host_info = HostInfo::detect();
        let last_interactive_log = std::env::temp_dir().join("homelab-setup-last-interactive.log");

        let mut app = Self {
            tab: Tab::Services,
            should_quit: false,
            dry_run: false,
            repo_root,
            versions: Vec::new(),
            selected_version: 0,
            projects: Vec::new(),
            selected_project: 0,
            port_conflicts: BTreeMap::new(),
            env_audits: BTreeMap::new(),
            runtime_statuses,
            selected_runtime_idx: 0,
            active_runtime,
            host_info,
            env_file: None,
            env_example: None,
            env_audit: EnvAudit::default(),
            env_selected_row: 0,
            env_dirty: false,
            show_secrets: false,
            base_data_dir: "~/Homelab".to_string(),
            logs: Vec::new(),
            log_scroll: 0,
            log_autoscroll: true,
            running_task: None,
            pending_interactive: None,
            modal: None,
            status_message: "Press ? for keybindings.".to_string(),
            tx,
            rx,
            last_interactive_log,
        };
        app.reload_repo();
        app.push_meta_log(format!(
            "Detected host: {} ({})",
            app.host_info.pretty_name,
            app.host_info.family.label()
        ));
        app
    }

    pub fn current_version(&self) -> Option<&str> {
        self.versions.get(self.selected_version).map(String::as_str)
    }

    pub fn current_project(&self) -> Option<&ComposeProject> {
        self.projects.get(self.selected_project)
    }

    pub fn active_runtime_status(&self) -> Option<&RuntimeStatus> {
        let kind = self.active_runtime?;
        self.runtime_statuses.iter().find(|s| s.kind == kind)
    }

    pub fn active_compose_flavor(&self) -> Option<ComposeFlavor> {
        self.active_runtime_status().and_then(|s| s.compose)
    }

    pub fn reload_repo(&mut self) {
        self.versions = repo_management::discover_versions(&self.repo_root).unwrap_or_default();
        if self.selected_version >= self.versions.len() {
            self.selected_version = 0;
        }
        let Some(version) = self.versions.get(self.selected_version).cloned() else {
            self.projects.clear();
            self.port_conflicts.clear();
            self.env_audits.clear();
            self.load_selected_env();
            return;
        };

        let version_dir = self.repo_root.join(&version);
        self.projects = ComposeRepository::new(version_dir)
            .projects()
            .unwrap_or_default();
        if self.selected_project >= self.projects.len() {
            self.selected_project = 0;
        }
        self.port_conflicts = repo_management::find_port_conflicts(&self.projects);
        self.recompute_all_audits();
        self.load_selected_env();
    }

    fn recompute_all_audits(&mut self) {
        self.env_audits.clear();
        for project in &self.projects {
            let ex = project
                .env_example_path
                .as_deref()
                .and_then(|p| EnvFile::load(p).ok());
            if let Some(env_path) = project.env_path.as_deref()
                && let Ok(env) = EnvFile::load(env_path)
            {
                let report = env_manager::audit(&env, ex.as_ref(), &project.referenced_vars);
                self.env_audits.insert(project.name.clone(), report);
            }
        }
    }

    pub fn refresh_all(&mut self) {
        self.runtime_statuses = runtime::detect_all();
        if self.active_runtime.is_none() {
            self.active_runtime = runtime::default_runtime(&self.runtime_statuses);
        }
        self.reload_repo();
        self.status_message = "Refreshed repository and runtime status.".to_string();
    }

    pub fn load_selected_env(&mut self) {
        self.env_dirty = false;
        self.env_selected_row = 0;
        let Some(project) = self.projects.get(self.selected_project).cloned() else {
            self.env_file = None;
            self.env_example = None;
            self.env_audit = EnvAudit::default();
            return;
        };
        self.env_example = project
            .env_example_path
            .as_deref()
            .and_then(|p| EnvFile::load(p).ok());
        self.env_file = project
            .env_path
            .as_deref()
            .and_then(|p| EnvFile::load(p).ok());
        self.env_audit = match &self.env_file {
            Some(env) => env_manager::audit(env, self.env_example.as_ref(), &project.referenced_vars),
            None => EnvAudit::default(),
        };
    }

    pub fn conflicts_for_project(&self, name: &str) -> Vec<String> {
        self.port_conflicts
            .iter()
            .filter(|(_, owners)| owners.iter().any(|o| o == name))
            .map(|(port, owners)| {
                let others: Vec<&str> = owners
                    .iter()
                    .filter(|o| o.as_str() != name)
                    .map(String::as_str)
                    .collect();
                format!("{port} (also {})", others.join(", "))
            })
            .collect()
    }

    pub fn drain_runner_events(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                RunnerEvent::Started { label, command } => {
                    self.running_task = Some(label.clone());
                    self.push_meta_log(format!("==> {label}: $ {command}"));
                }
                RunnerEvent::Line { line, is_stderr } => {
                    self.push_log(LogLine {
                        text: line,
                        is_stderr,
                        is_meta: false,
                    });
                }
                RunnerEvent::Finished { label, result } => {
                    self.running_task = None;
                    match result {
                        Ok(0) => {
                            self.push_meta_log(format!("==> {label} finished (exit 0)"));
                            self.status_message = format!("{label}: succeeded");
                        }
                        Ok(code) => {
                            self.push_meta_log(format!("==> {label} exited with code {code}"));
                            self.status_message = format!("{label}: exited with code {code}");
                        }
                        Err(err) => {
                            self.push_meta_log(format!("==> {label} failed: {err}"));
                            self.status_message = format!("{label}: failed ({err})");
                        }
                    }
                }
            }
        }
    }

    pub fn ingest_interactive_log(&mut self, spec: &CommandSpec, status_text: &str) {
        self.push_meta_log(format!("==> [interactive] {}: $ {}", spec.label, spec.display()));
        if let Ok(raw) = fs::read_to_string(&self.last_interactive_log) {
            let clean = runner::strip_ansi(&raw);
            for line in clean.lines() {
                self.push_log(LogLine {
                    text: line.to_string(),
                    is_stderr: false,
                    is_meta: false,
                });
            }
            let _ = fs::remove_file(&self.last_interactive_log);
        }
        self.push_meta_log(format!("==> [interactive] {} ({status_text})", spec.label));
        self.status_message = format!("{}: {status_text}", spec.label);
    }

    pub fn push_meta_log(&mut self, text: String) {
        self.push_log(LogLine {
            text,
            is_stderr: false,
            is_meta: true,
        });
    }

    fn push_log(&mut self, line: LogLine) {
        const MAX_LOGS: usize = 2000;
        self.logs.push(line);
        if self.logs.len() > MAX_LOGS {
            let drop_n = self.logs.len() - MAX_LOGS;
            self.logs.drain(0..drop_n);
            self.log_scroll = self.log_scroll.saturating_sub(drop_n);
        }
        if self.log_autoscroll {
            self.log_scroll = self.logs.len().saturating_sub(1);
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.request_quit();
            return;
        }

        if self.modal.is_some() {
            self.handle_modal_key(key);
            return;
        }

        match key.code {
            KeyCode::Char('q') => {
                self.request_quit();
                return;
            }
            KeyCode::Char('?') => {
                self.modal = Some(Modal::Help);
                return;
            }
            KeyCode::Char('d') => {
                self.dry_run = !self.dry_run;
                self.status_message = if self.dry_run {
                    "Dry-run mode ON — commands will only be previewed.".to_string()
                } else {
                    "Dry-run mode OFF.".to_string()
                };
                return;
            }
            KeyCode::Char('1') => {
                self.tab = Tab::Services;
                return;
            }
            KeyCode::Char('2') => {
                self.tab = Tab::EnvEditor;
                return;
            }
            KeyCode::Char('3') => {
                self.tab = Tab::Runtime;
                return;
            }
            KeyCode::Char('4') => {
                self.tab = Tab::Host;
                return;
            }
            KeyCode::Char('5') => {
                self.tab = Tab::Logs;
                return;
            }
            KeyCode::Tab => {
                self.tab = self.tab.next();
                return;
            }
            KeyCode::BackTab => {
                self.tab = self.tab.prev();
                return;
            }
            KeyCode::Char('[') => {
                self.cycle_version(false);
                return;
            }
            KeyCode::Char(']') => {
                self.cycle_version(true);
                return;
            }
            KeyCode::Char('b') => {
                self.modal = Some(Modal::Input {
                    title: "Global BASE_DATA_DIR".to_string(),
                    prompt: "Enter base path to replace ~/Homelab prefixes (e.g. /srv/homelab):".to_string(),
                    buffer: self.base_data_dir.clone(),
                    purpose: InputPurpose::SetBaseDataDir,
                });
                return;
            }
            KeyCode::Char('R') => {
                self.refresh_all();
                return;
            }
            _ => {}
        }

        match self.tab {
            Tab::Services => self.handle_services_key(key),
            Tab::EnvEditor => self.handle_env_key(key),
            Tab::Runtime => self.handle_runtime_key(key),
            Tab::Host => {
                if key.code == KeyCode::Enter {
                    self.status_message =
                        "Host maintenance actions arrive in Milestone 2.".to_string();
                }
            }
            Tab::Logs => self.handle_logs_key(key),
        }
    }

    fn request_quit(&mut self) {
        if self.env_dirty {
            self.modal = Some(Modal::ConfirmDiscardQuit);
        } else {
            self.should_quit = true;
        }
    }

    fn cycle_version(&mut self, forward: bool) {
        if self.versions.len() <= 1 {
            return;
        }
        self.selected_version = if forward {
            (self.selected_version + 1) % self.versions.len()
        } else {
            (self.selected_version + self.versions.len() - 1) % self.versions.len()
        };
        self.selected_project = 0;
        self.reload_repo();
        if let Some(v) = self.current_version() {
            self.status_message = format!("Switched to Repository/{v}");
        }
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let modal = self.modal.take();
        match modal {
            Some(Modal::Confirm(spec)) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.execute_command(spec);
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.status_message = "Command cancelled.".to_string();
                }
                _ => self.modal = Some(Modal::Confirm(spec)),
            },
            Some(Modal::ConfirmDiscardQuit) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => self.should_quit = true,
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.status_message = "Quit cancelled — save .env with 'w'.".to_string();
                }
                _ => self.modal = Some(Modal::ConfirmDiscardQuit),
            },
            Some(Modal::Input {
                title,
                prompt,
                mut buffer,
                purpose,
            }) => match key.code {
                KeyCode::Esc => {
                    self.status_message = "Input cancelled.".to_string();
                }
                KeyCode::Enter => self.submit_input(purpose, buffer),
                KeyCode::Backspace => {
                    buffer.pop();
                    self.modal = Some(Modal::Input {
                        title,
                        prompt,
                        buffer,
                        purpose,
                    });
                }
                KeyCode::Char(c) => {
                    buffer.push(c);
                    self.modal = Some(Modal::Input {
                        title,
                        prompt,
                        buffer,
                        purpose,
                    });
                }
                _ => {
                    self.modal = Some(Modal::Input {
                        title,
                        prompt,
                        buffer,
                        purpose,
                    });
                }
            },
            Some(Modal::Help) | Some(Modal::Error(_)) => {}
            None => {}
        }
    }

    fn submit_input(&mut self, purpose: InputPurpose, buffer: String) {
        match purpose {
            InputPurpose::EditEnvValue { key } => {
                if let Some(env) = &mut self.env_file {
                    env.set_value(&key, buffer);
                    self.env_dirty = true;
                    self.refresh_current_audit();
                    self.status_message = format!("Updated {key} (press 'w' to save).");
                }
            }
            InputPurpose::AddEnvKey => {
                let trimmed = buffer.trim();
                if trimmed.is_empty() {
                    return;
                }
                let (key, val) = match trimmed.split_once('=') {
                    Some((k, v)) => (k.trim(), v.to_string()),
                    None => (trimmed, String::new()),
                };
                if key.is_empty() {
                    return;
                }
                if let Some(env) = &mut self.env_file {
                    env.set_value(key, val);
                    self.env_dirty = true;
                    self.refresh_current_audit();
                    self.status_message = format!("Added {key} (press 'w' to save).");
                }
            }
            InputPurpose::SetBaseDataDir => {
                let trimmed = buffer.trim();
                if !trimmed.is_empty() {
                    self.base_data_dir = trimmed.trim_end_matches('/').to_string();
                    self.status_message = format!(
                        "BASE_DATA_DIR set to {} — press 'B' in Env Editor to apply to this service.",
                        self.base_data_dir
                    );
                }
            }
        }
    }

    fn handle_services_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if !self.projects.is_empty() {
                    self.selected_project = (self.selected_project + 1) % self.projects.len();
                    self.load_selected_env();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if !self.projects.is_empty() {
                    self.selected_project =
                        (self.selected_project + self.projects.len() - 1) % self.projects.len();
                    self.load_selected_env();
                }
            }
            KeyCode::Enter => {
                self.tab = Tab::EnvEditor;
            }
            KeyCode::Char('u') => self.trigger_compose(ComposeAction::Up, false),
            KeyCode::Char('x') => self.trigger_compose(ComposeAction::Stop, false),
            KeyCode::Char('r') => self.trigger_compose(ComposeAction::Restart, false),
            KeyCode::Char('p') => self.trigger_compose(ComposeAction::Pull, false),
            KeyCode::Char('v') => self.trigger_compose(ComposeAction::Validate, false),
            KeyCode::Char('l') => self.trigger_compose(ComposeAction::Logs, false),
            KeyCode::Char('D') => self.trigger_compose(ComposeAction::Down, true),
            KeyCode::Char('P') => {
                let Some(kind) = self.active_runtime else {
                    self.modal = Some(Modal::Error("No container runtime detected.".into()));
                    return;
                };
                self.execute_command(runtime::compose::list_containers(kind));
            }
            _ => {}
        }
    }

    fn trigger_compose(&mut self, action: ComposeAction, confirm: bool) {
        let Some(flavor) = self.active_compose_flavor() else {
            self.modal = Some(Modal::Error(
                "No Compose provider detected for the active runtime (install podman-compose or docker compose plugin).".into(),
            ));
            return;
        };
        let Some(project) = self.current_project().cloned() else {
            return;
        };
        let spec = match action {
            ComposeAction::Up => runtime::compose::up_detached(flavor, &project),
            ComposeAction::Stop => runtime::compose::stop(flavor, &project),
            ComposeAction::Restart => runtime::compose::restart(flavor, &project),
            ComposeAction::Down => runtime::compose::down(flavor, &project),
            ComposeAction::Pull => runtime::compose::pull(flavor, &project),
            ComposeAction::Validate => runtime::compose::validate_config(flavor, &project),
            ComposeAction::Logs => runtime::compose::logs_follow(flavor, &project),
        };
        if confirm {
            self.modal = Some(Modal::Confirm(spec));
        } else {
            self.execute_command(spec);
        }
    }

    fn execute_command(&mut self, spec: CommandSpec) {
        if self.dry_run {
            self.push_meta_log(format!("[DRY-RUN] {}: $ {}", spec.label, spec.display()));
            self.status_message = format!("[DRY-RUN] $ {}", spec.display());
            return;
        }
        if spec.interactive {
            self.pending_interactive = Some(spec);
            return;
        }
        if self.running_task.is_some() {
            self.status_message = "Wait for the current background task to finish.".to_string();
            return;
        }
        self.running_task = Some(spec.label.clone());
        runner::spawn_captured(spec, self.tx.clone());
    }

    fn handle_env_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                let len = self.env_entry_count();
                if len > 0 {
                    self.env_selected_row = (self.env_selected_row + 1) % len;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                let len = self.env_entry_count();
                if len > 0 {
                    self.env_selected_row = (self.env_selected_row + len - 1) % len;
                }
            }
            KeyCode::Char('s') => {
                self.show_secrets = !self.show_secrets;
                self.status_message = if self.show_secrets {
                    "Secrets visible.".to_string()
                } else {
                    "Secrets masked.".to_string()
                };
            }
            KeyCode::Char('i') => self.init_current_env(),
            KeyCode::Char('a') => {
                if self.env_file.is_none() {
                    self.status_message = "Initialize .env first with 'i'.".to_string();
                    return;
                }
                self.modal = Some(Modal::Input {
                    title: "Add Env Variable".to_string(),
                    prompt: "Enter KEY=value (or KEY):".to_string(),
                    buffer: String::new(),
                    purpose: InputPurpose::AddEnvKey,
                });
            }
            KeyCode::Enter | KeyCode::Char('e') => {
                if let Some((key_name, value)) = self.selected_env_entry() {
                    self.modal = Some(Modal::Input {
                        title: format!("Edit {key_name}"),
                        prompt: "Enter new value:".to_string(),
                        buffer: value,
                        purpose: InputPurpose::EditEnvValue { key: key_name },
                    });
                }
            }
            KeyCode::Char('x') => {
                if let Some((key_name, _)) = self.selected_env_entry()
                    && let Some(env) = &mut self.env_file
                {
                    env.remove_key(&key_name);
                    self.env_dirty = true;
                    let len = self.env_entry_count();
                    if self.env_selected_row >= len && len > 0 {
                        self.env_selected_row = len - 1;
                    }
                    self.refresh_current_audit();
                    self.status_message = format!("Removed {key_name} (press 'w' to save).");
                }
            }
            KeyCode::Char('B') => {
                let target = self.base_data_dir.clone();
                if let Some(env) = &mut self.env_file {
                    let count = env.apply_base_data_dir(&target);
                    if count > 0 {
                        self.env_dirty = true;
                        self.refresh_current_audit();
                        self.status_message = format!(
                            "Applied BASE_DATA_DIR ({target}) to {count} path(s) — press 'w' to save."
                        );
                    } else {
                        self.status_message = format!("No ~/Homelab prefixes needed rewriting for {target}.");
                    }
                }
            }
            KeyCode::Char('w') => self.save_current_env(),
            _ => {}
        }
    }

    fn init_current_env(&mut self) {
        let Some(project) = self.current_project().cloned() else {
            return;
        };
        if self.env_file.is_some() {
            self.status_message = ".env already exists for this service.".to_string();
            return;
        }
        let target = project.path.join(".env");
        let result = match &project.env_example_path {
            Some(ex) => env_manager::init_from_example(ex, &target),
            None => {
                let env = EnvFile::new(target.clone());
                env.save().map(|()| env)
            }
        };
        match result {
            Ok(_) => {
                self.reload_repo();
                self.status_message = format!("Created {}", target.display());
            }
            Err(err) => {
                self.modal = Some(Modal::Error(format!("Failed to create .env: {err}")));
            }
        }
    }

    fn save_current_env(&mut self) {
        let Some(env) = &self.env_file else {
            return;
        };
        match env.save() {
            Ok(()) => {
                self.env_dirty = false;
                let saved_path = env.path.display().to_string();
                self.recompute_all_audits();
                self.refresh_current_audit();
                self.status_message = format!("Saved {saved_path}");
            }
            Err(err) => {
                self.modal = Some(Modal::Error(format!("Failed to save .env: {err}")));
            }
        }
    }

    fn env_entry_count(&self) -> usize {
        self.env_file.as_ref().map_or(0, |e| e.entries().len())
    }

    fn selected_env_entry(&self) -> Option<(String, String)> {
        let env = self.env_file.as_ref()?;
        let entries = env.entries();
        entries
            .get(self.env_selected_row)
            .map(|(_, k, v)| ((*k).to_string(), (*v).to_string()))
    }

    fn refresh_current_audit(&mut self) {
        if let (Some(project), Some(env)) = (self.current_project(), &self.env_file) {
            self.env_audit =
                env_manager::audit(env, self.env_example.as_ref(), &project.referenced_vars);
        }
    }

    fn handle_runtime_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if !self.runtime_statuses.is_empty() {
                    self.selected_runtime_idx =
                        (self.selected_runtime_idx + 1) % self.runtime_statuses.len();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if !self.runtime_statuses.is_empty() {
                    self.selected_runtime_idx =
                        (self.selected_runtime_idx + self.runtime_statuses.len() - 1)
                            % self.runtime_statuses.len();
                }
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                if let Some(status) = self.runtime_statuses.get(self.selected_runtime_idx) {
                    if status.is_installed() {
                        self.active_runtime = Some(status.kind);
                        self.status_message =
                            format!("Active runtime set to {}.", status.kind.display_name());
                    } else {
                        self.status_message = format!(
                            "{} is not installed (install/update UI arrives in Milestone 2).",
                            status.kind.display_name()
                        );
                    }
                }
            }
            KeyCode::Char('I') | KeyCode::Char('U') => {
                self.status_message =
                    "Runtime install/update arrives in Milestone 2.".to_string();
            }
            _ => {}
        }
    }

    fn handle_logs_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                self.log_autoscroll = false;
                if self.log_scroll + 1 < self.logs.len() {
                    self.log_scroll += 1;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.log_autoscroll = false;
                self.log_scroll = self.log_scroll.saturating_sub(1);
            }
            KeyCode::Char('g') => {
                self.log_autoscroll = false;
                self.log_scroll = 0;
            }
            KeyCode::Char('G') => {
                self.log_autoscroll = true;
                self.log_scroll = self.logs.len().saturating_sub(1);
            }
            KeyCode::Char('f') => {
                self.log_autoscroll = !self.log_autoscroll;
                if self.log_autoscroll {
                    self.log_scroll = self.logs.len().saturating_sub(1);
                }
            }
            KeyCode::Char('c') => {
                self.logs.clear();
                self.log_scroll = 0;
            }
            _ => {}
        }
    }

    pub fn footer_hint(&self) -> &'static str {
        match self.tab {
            Tab::Services => {
                "j/k:move  Enter:env  u:up  x:stop  r:restart  p:pull  l:logs  v:config  D:down  P:ps  b:BASE_DATA_DIR  d:dry-run  q:quit"
            }
            Tab::EnvEditor => {
                "j/k:move  Enter/e:edit  a:add  x:del  i:init  s:secrets  B:apply BASE_DATA_DIR  w:save  q:quit"
            }
            Tab::Runtime => "j/k:select  Space/Enter:use runtime  R:rescan  I/U:(Milestone 2)  q:quit",
            Tab::Host => "Host manager actions arrive in Milestone 2  [ / ]:version  q:quit",
            Tab::Logs => "j/k:scroll  g/G:top/bottom  f:follow  c:clear  q:quit",
        }
    }
}
