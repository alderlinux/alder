use crate::engine::error::EngineError;
use crate::engine::host::{FlatpakMode, gather_host};
use crate::engine::paths::Paths;
use crate::engine::scripts::{install_init_binary, install_scripts, scripts_dir};
use crate::podman::{Client, ExecSpec, HostInfo};
use groves_core::curated::supports_groves_init;
use groves_core::definition::{Definition, LABEL_MANAGER, MANAGER_DISTROBOX};
use groves_core::entry::{EntryRefusal, decide_namespace_outcome, verify_explicit_folder};
use groves_core::init::SETUP_COMPLETE_MARKER;
use groves_core::jobs::Pin;
use groves_core::spec::{
    DISTROBOX_VERSION, GROVES_INIT_VERSION, HostContext, InitKind, LABEL_INIT,
    container_spec_with_init, grove_home,
};
use groves_core::wire::{ContainerStats, ImageSummary, KeepId, PullProgress};
use groves_kernel::GroveName;
use groves_model::reconcile::{Reconciled, reconcile};
use groves_model::update::{PackageManager, progress_text};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The marker `distrobox-init` and `groves-init` print when first-start setup
/// is done (the same line `distrobox-enter` waits for). Matched as a whole
/// line: `distrobox-init`'s `set -x` trace also contains the word.
const SETUP_COMPLETE: &str = SETUP_COMPLETE_MARKER;
const SETUP_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// How long `wait_running` waits for Podman to report a started container as running.
const RUNNING_TIMEOUT: Duration = Duration::from_secs(10);

/// Extract known local image sizes by image ID, omitting images whose `Size` was absent or
/// `null` so cards and detail views never invent a zero byte size or share ratio (#1019).
#[must_use]
pub fn image_sizes_of(images: &[ImageSummary]) -> Vec<(String, u64)> {
    images
        .iter()
        .filter_map(|i| i.size.map(|size| (i.id.clone(), size)))
        .collect()
}

/// What Podman reports, reconciled with the definitions.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// Observations.
    pub reconciled: Reconciled,
    /// Local image sizes, by image ID (only images with a reported `Size`).
    pub image_sizes: Vec<(String, u64)>,
    /// Every local image.
    pub images: Vec<ImageSummary>,
}

/// Carries out the lifecycle's commands.
#[derive(Clone, Debug)]
pub struct Engine {
    /// The Podman client.
    pub client: Client,
    /// Directories.
    pub paths: Paths,
    /// Host facts for the specification.
    pub host: HostContext,
    /// Podman host facts.
    pub info: HostInfo,
    /// Sandbox or not.
    pub mode: FlatpakMode,
}

/// The turn to make or start a container: the lock is released when this is dropped (the file
/// is closed).
struct Turn(#[expect(dead_code, reason = "held for its Drop")] std::fs::File);

impl Engine {
    /// Connect to the user's Podman. Nothing is written: the bundled scripts are installed
    /// when a container is about to be made or started, so reading has no side effect.
    ///
    /// # Errors
    ///
    /// Podman, filesystem or environment errors.
    pub fn connect(paths: Paths, socket: Option<std::path::PathBuf>) -> Result<Self, EngineError> {
        let socket = socket
            .or_else(Client::default_socket)
            .ok_or_else(|| EngineError::Launch("XDG_RUNTIME_DIR is not set".into()))?;
        let client = Client::connect(&socket)?;
        let info = client.host_info()?;
        let scripts = scripts_dir(&paths);
        let mode = FlatpakMode::detect();
        // `Client::connect` has already refused a version that does not parse.
        let keep_id = KeepId::for_podman_text(&client.version().version)
            .ok_or_else(|| EngineError::Launch("could not read Podman's version".into()))?;
        let host = gather_host(&paths, &scripts, &info.oci_runtime, mode, keep_id)
            .ok_or_else(|| EngineError::Launch("could not read the user's details".into()))?;
        Ok(Self {
            client,
            paths,
            host,
            info,
            mode,
        })
    }

    /// Install the bundled scripts a grove's container mounts, before it is made or started.
    ///
    /// # Errors
    ///
    /// [`EngineError::Io`] when they cannot be written.
    pub fn prepare_scripts(&self) -> Result<(), EngineError> {
        install_scripts(&self.paths).map(|_| ())
    }

    /// Choose and stage the container init for `def`.
    ///
    /// Curated non-Alpine images use `groves-init` when the binary is installed
    /// (skipping Distrobox script staging); arbitrary images, Alpine, adopted
    /// boxes, and hosts without `/usr/libexec/alder/groves-init` fall back
    /// cleanly to bundled Distrobox scripts.
    ///
    /// # Errors
    ///
    /// [`EngineError::Io`] when staging the binary or scripts fails.
    pub fn prepare_init_for(&self, def: &Definition) -> Result<InitKind, EngineError> {
        if !def.adopted
            && supports_groves_init(&def.image)
            && let Some(binary_path) = install_init_binary(&self.paths)?
        {
            return Ok(InitKind::GrovesInit {
                version: GROVES_INIT_VERSION.to_owned(),
                binary_path,
            });
        }
        self.prepare_scripts()?;
        Ok(InitKind::DistroboxScripts {
            version: DISTROBOX_VERSION.to_owned(),
            scripts_dir: scripts_dir(&self.paths),
        })
    }

    /// Whether an existing container was created with `groves-init`.
    fn uses_groves_init(&self, name: &str) -> bool {
        self.client
            .inspect_container(name)
            .ok()
            .and_then(|c| c.config.labels)
            .is_some_and(|l| l.contains_key(LABEL_INIT))
    }

    /// List the Distrobox-labelled containers and reconcile.
    ///
    /// # Errors
    ///
    /// Podman errors.
    pub fn snapshot(&self, defs: &[Definition]) -> Result<Snapshot, EngineError> {
        let label = format!("{LABEL_MANAGER}={MANAGER_DISTROBOX}");
        let containers = self.client.list_containers(&label)?;
        let images = self.client.list_images()?;
        Ok(Snapshot {
            reconciled: reconcile(defs, &containers),
            image_sizes: image_sizes_of(&images),
            images,
        })
    }

    /// Create a grove: prepare its home, pull the image if absent, create the
    /// container, start it and wait for Distrobox's first-start setup. On
    /// failure or cancellation the half-made container is removed; an
    /// existing home is never touched.
    ///
    /// # Errors
    ///
    /// [`EngineError::Cancelled`] when `cancel` was set, otherwise the failure.
    pub fn create(
        &self,
        def: &Definition,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(String, String),
    ) -> Result<(), EngineError> {
        let name = def.name.as_str();
        let short = def.image.short().to_owned();
        if def.options.own_home && !def.adopted {
            let home = grove_home(def, &self.host);
            std::fs::create_dir_all(&home)
                .map_err(|e| EngineError::io(format!("creating {home}"), e))?;
            if def.options.share_projects {
                let projects = format!("{}/Projects", self.host.home);
                std::fs::create_dir_all(&projects)
                    .map_err(|e| EngineError::io(format!("creating {projects}"), e))?;
            }
        }
        // A container that is already there is somebody's (a Distrobox box, another
        // tool's): never ours to remove, not even as clean-up after a failure.
        match self.client.inspect_container(name) {
            Ok(_) => return Err(EngineError::NameTaken(name.to_owned())),
            Err(e) if e.is_not_found() => {}
            Err(e) => return Err(e.into()),
        }
        let made = std::cell::Cell::new(false);
        let result = self.create_steps(def, name, &short, cancel, progress, &made);
        if result.is_err() && made.get() {
            // Remove only what this attempt made; the home stays.
            if let Err(cleanup) = self.client.remove_container(name, true) {
                tracing::warn!("could not remove the half-made container {name}: {cleanup}");
            }
        }
        result
    }

    fn create_steps(
        &self,
        def: &Definition,
        name: &str,
        short: &str,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(String, String),
        made: &std::cell::Cell<bool>,
    ) -> Result<(), EngineError> {
        let check = || {
            if cancel.load(Ordering::Relaxed) {
                Err(EngineError::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        if !self.client.image_exists(def.image.as_str())? {
            progress(
                format!("Downloading {short}"),
                "Contacting the registry".into(),
            );
            let mut layers = 0u32;
            let pulled = self.client.pull_image(def.image.as_str(), |p| {
                match p {
                    PullProgress::Blob { short: blob } => {
                        layers = layers.saturating_add(1);
                        progress(
                            format!("Downloading {short}"),
                            format!("layer {layers}: {blob}"),
                        );
                    }
                    PullProgress::Step(text) => {
                        progress(format!("Downloading {short}"), text.clone())
                    }
                    PullProgress::Done(_) | PullProgress::Failed(_) => {}
                }
                !cancel.load(Ordering::Relaxed)
            });
            match pulled {
                Ok(_) => {}
                Err(crate::podman::Error::Stopped) => return Err(EngineError::Cancelled),
                Err(e) => return Err(e.into()),
            }
        }
        check()?;
        let init = self.prepare_init_for(def)?;
        // The making and the first start are one turn; the long wait for the setup is not.
        let turn = self.one_at_a_time()?;
        progress(format!("Creating {name}"), "Making the container".into());
        self.client
            .create_container(&container_spec_with_init(def, &self.host, &init))?;
        made.set(true);
        check()?;
        progress(format!("Starting {name}"), "First start".into());
        self.client.start_container(name)?;
        drop(turn);
        self.wait_ready(name, cancel, progress)
    }

    /// Wait for the turn to make or start a container. Podman 5.7 fails a container made or
    /// started with a user namespace (`keep-id`) while another is: "container uses ID mappings
    /// ... but doesn't map UID 0" (3 of 6 runs of four groves made at once, through the engine).
    /// The turn is a file lock in the user's runtime directory, so it holds between threads,
    /// between engines and between programs (the app and `groves run`), as Podman's user is
    /// one. It is held for the Podman calls only, not for the wait for the setup.
    fn one_at_a_time(&self) -> Result<Turn, EngineError> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
        let path = dir.join(format!("groves-make-{}.lock", self.host.uid));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| EngineError::Launch(format!("could not open {}: {e}", path.display())))?;
        file.lock()
            .map_err(|e| EngineError::Launch(format!("could not take the turn: {e}")))?;
        Ok(Turn(file))
    }

    fn wait_ready(
        &self,
        name: &str,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(String, String),
    ) -> Result<(), EngineError> {
        let local_stop = AtomicBool::new(false);
        let deadline = Instant::now() + SETUP_TIMEOUT;
        let mut ready = false;
        let mut tail = String::new();
        let mut pending = String::new();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !local_stop.load(Ordering::Relaxed) {
                    if cancel.load(Ordering::Relaxed) || Instant::now() > deadline {
                        local_stop.store(true, Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
            });
            let result = self.client.watch_logs(name, &local_stop, |text| {
                pending.push_str(text);
                while let Some(pos) = pending.find('\n') {
                    let line: String = pending.drain(..=pos).collect();
                    let line = line.trim();
                    if line.is_empty() {
                        continue;
                    }
                    tail = line.to_owned();
                    if line == SETUP_COMPLETE {
                        ready = true;
                        return false;
                    }
                    let detail = match line.strip_prefix("groves-init: phase=") {
                        Some("pty") => "Preparing terminal".to_owned(),
                        Some("mounts") => "Mounting host environment".to_owned(),
                        Some("user") => "Setting up user account".to_owned(),
                        Some("profile") => "Configuring shell and package manager".to_owned(),
                        Some("ready") => "Finishing setup".to_owned(),
                        _ => line.to_owned(),
                    };
                    progress(format!("Setting up {name}"), detail);
                }
                true
            });
            local_stop.store(true, Ordering::Relaxed);
            result
        })?;
        if ready {
            return Ok(());
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::Cancelled);
        }
        let state = self.client.inspect_container(name)?.state;
        Err(EngineError::SetupFailed(if state.running {
            "timed out waiting for the setup to finish".to_owned()
        } else {
            format!("the container stopped; last output: {tail}")
        }))
    }

    /// Start.
    ///
    /// # Errors
    ///
    /// Podman errors.
    pub fn start(&self, name: &str) -> Result<(), EngineError> {
        if !self.uses_groves_init(name) {
            self.prepare_scripts()?;
        }
        let turn = self.one_at_a_time()?;
        self.client.start_container(name)?;
        drop(turn);
        self.wait_running(name);
        self.seed_shell_profile(name);
        Ok(())
    }

    /// Wait (a few seconds at most) until Podman reports the container running. A start
    /// can return before the state says so, and an exec in that gap is refused with "can
    /// only create exec sessions on running containers" (#581). A container that never
    /// gets there (it exited at once) is left to the caller's next call to report.
    pub fn wait_running(&self, name: &str) {
        let deadline = Instant::now() + RUNNING_TIMEOUT;
        loop {
            match self.client.inspect_container(name) {
                Ok(c) if c.state.running => return,
                Ok(_) | Err(_) => {}
            }
            if Instant::now() > deadline {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Link Alder's shell profile into a grove Groves made (never an adopted
    /// box), so its prompt says which grove it is. Best effort: a grove that
    /// cannot take it is still a working grove. See [`groves_model::profile`].
    pub fn seed_shell_profile(&self, name: &str) {
        let ours = self
            .client
            .inspect_container(name)
            .ok()
            .and_then(|c| c.config.labels)
            .is_some_and(|l| l.contains_key(groves_core::definition::LABEL_ID));
        if !ours {
            return;
        }
        let mut spec = ExecSpec::new(groves_model::profile::seed_command());
        spec.user = Some("root".into());
        // Nothing to show or to fail on: the grove opens either way.
        drop(self.client.exec(name, &spec, |_, _| {}));
    }

    /// Stop.
    ///
    /// # Errors
    ///
    /// Podman errors.
    pub fn stop(&self, name: &str) -> Result<(), EngineError> {
        Ok(self.client.stop_container(name, 10)?)
    }

    /// Remove the container (stopping it first). Home and Projects are
    /// never touched here; moving a home to the Trash is the caller's, after
    /// the user's second confirmation.
    ///
    /// # Errors
    ///
    /// Podman errors; a container that is already gone is success.
    pub fn remove(&self, name: &str) -> Result<(), EngineError> {
        // Only a Distrobox-labelled container (a grove or an adopted box) is ours to remove.
        match self.client.inspect_container(name) {
            Ok(c) => {
                let labelled = c
                    .config
                    .labels
                    .as_ref()
                    .and_then(|l| l.get(LABEL_MANAGER))
                    .is_some_and(|v| v == MANAGER_DISTROBOX);
                if !labelled {
                    return Err(EngineError::NameTaken(name.to_owned()));
                }
            }
            Err(e) if e.is_not_found() => return Ok(()),
            Err(e) => return Err(e.into()),
        }
        match self.client.remove_container(name, true) {
            Ok(()) => Ok(()),
            Err(e) if e.is_not_found() => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    /// Rebuild the container from its image, keeping home and Projects.
    ///
    /// # Errors
    ///
    /// As [`Self::create`].
    pub fn rebuild(
        &self,
        def: &Definition,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(String, String),
    ) -> Result<(), EngineError> {
        if def.adopted {
            return Err(EngineError::Launch(
                "an adopted Distrobox box is never rebuilt".into(),
            ));
        }
        self.remove(def.name.as_str())?;
        self.create(def, cancel, progress)
    }

    fn detect_manager(&self, name: &str) -> Result<Option<PackageManager>, EngineError> {
        let probe: String = PackageManager::ALL
            .iter()
            .map(|(_, bin)| format!("command -v {bin} >/dev/null 2>&1 && echo {bin} && exit 0;"))
            .collect();
        let mut spec = ExecSpec::new(vec!["sh".into(), "-c".into(), probe]);
        spec.user = Some("root".into());
        let out = self.client.exec(name, &spec, |_, _| {})?;
        let found = String::from_utf8_lossy(&out.stdout);
        Ok(PackageManager::ALL
            .iter()
            .find(|(_, bin)| found.trim() == *bin)
            .map(|(pm, _)| *pm))
    }

    /// How many packages could be updated, by asking the package manager in
    /// a running grove. `None` when the manager is not one Groves knows.
    ///
    /// # Errors
    ///
    /// Podman errors (including a grove that is not running).
    pub fn check_updates(&self, name: &str) -> Result<Option<u32>, EngineError> {
        let Some(pm) = self.detect_manager(name)? else {
            return Ok(None);
        };
        let mut spec = ExecSpec::new(vec!["sh".into(), "-c".into(), pm.check_script().into()]);
        spec.user = Some("root".into());
        let out = self.client.exec(name, &spec, |_, _| {})?;
        Ok(Some(
            pm.count_available(&String::from_utf8_lossy(&out.stdout)),
        ))
    }

    /// Update the grove's packages with the distribution's own upgrade,
    /// reporting progress per package. Returns how many were updated and the
    /// package manager's full output.
    ///
    /// # Errors
    ///
    /// [`EngineError::SetupFailed`] when the upgrade exits non-zero (with the
    /// output's tail), or Podman errors.
    pub fn update(
        &self,
        name: &str,
        progress: &mut dyn FnMut(String, String),
        log: &mut dyn FnMut(&str),
    ) -> Result<u32, EngineError> {
        let Some(pm) = self.detect_manager(name)? else {
            return Err(EngineError::SetupFailed(
                "this grove's package manager is not one Groves can update yet".into(),
            ));
        };
        progress(
            "Updating packages".into(),
            "Checking what can be updated".into(),
        );
        let total = self.check_updates(name)?.filter(|n| *n > 0);
        let mut done = 0u32;
        let mut pending = String::new();
        let mut spec = ExecSpec::new(vec!["sh".into(), "-c".into(), pm.upgrade_script().into()]);
        spec.user = Some("root".into());
        let out = self.client.exec(name, &spec, |_, bytes| {
            let text = String::from_utf8_lossy(bytes);
            log(&text);
            pending.push_str(&text);
            while let Some(pos) = pending.find('\n') {
                let line: String = pending.drain(..=pos).collect();
                if let Some(pkg) = pm.package_done(&line) {
                    done = done.saturating_add(1);
                    let (a, b) = progress_text(total, done, &pkg);
                    progress(a, b);
                }
            }
        })?;
        if out.exit_code != 0 {
            let text = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = text.lines().rev().take(3).collect();
            return Err(EngineError::SetupFailed(format!(
                "the package manager exited with {}: {}",
                out.exit_code,
                tail.into_iter().rev().collect::<Vec<_>>().join(" ")
            )));
        }
        Ok(done)
    }

    /// Change the limits of a grove that exists (running or not). `None` is no
    /// limit. Refused for an adopted box, which is never changed, and on a
    /// Podman without the update endpoint.
    ///
    /// # Errors
    ///
    /// [`EngineError::Launch`] with the reason, or Podman errors.
    pub fn change_limits(
        &self,
        def: &Definition,
        cpu: Option<u32>,
        memory: Option<u64>,
    ) -> Result<(), EngineError> {
        if def.adopted {
            return Err(EngineError::Launch(
                "an adopted Distrobox box is never changed".into(),
            ));
        }
        if !groves_model::limits::can_update(self.client.podman_semver()) {
            return Err(EngineError::Launch(
                "this Podman cannot change limits of an existing grove (it needs Podman 5.0)"
                    .into(),
            ));
        }
        groves_model::limits::validate(cpu, memory, self.info.cpus, self.info.mem_total)
            .map_err(|e| EngineError::Launch(e.to_string()))?;
        Ok(self.client.update_container(
            def.name.as_str(),
            &groves_model::limits::update_body(cpu, memory, self.info.cpus),
        )?)
    }

    /// The grove's home: the `HOME` its container was made with (its own
    /// directory, or the user's home for an adopted box).
    #[must_use]
    pub fn grove_home_of(&self, name: &str) -> String {
        self.client
            .inspect_container(name)
            .ok()
            .and_then(|i| i.config.env)
            .and_then(|env| {
                env.into_iter()
                    .find_map(|e| e.strip_prefix("HOME=").map(str::to_owned))
            })
            .unwrap_or_else(|| self.host.home.clone())
    }

    /// What to run to "enter" a grove: the user's login shell (or `command`),
    /// as the host user, in `~/Projects` when it exists in the grove's home,
    /// otherwise the home. TERM and a few other variables come from this process, `VTE_VERSION`
    /// among them: the grove's bash profile (#757) sends VTE's terminal properties only under VTE.
    #[must_use]
    pub fn enter_spec(&self, name: &str, command: Option<Vec<String>>) -> ExecSpec {
        entry_spec(
            &self.client,
            &self.host.user_name,
            &self.host.home,
            name,
            command,
        )
    }

    /// One stats sample for the named, running containers.
    ///
    /// # Errors
    ///
    /// Podman errors.
    pub fn stats(&self, names: &[String]) -> Result<Vec<ContainerStats>, EngineError> {
        Ok(self.client.stats_once(names)?)
    }

    /// The container's inspection, for its cgroup and the limits Podman holds (#349).
    ///
    /// # Errors
    ///
    /// Podman errors.
    pub fn inspect(&self, name: &str) -> Result<groves_core::wire::ContainerInspect, EngineError> {
        Ok(self.client.inspect_container(name)?)
    }

    /// The memory a running grove holds against its limit, in bytes: `memory.current` of its
    /// cgroup, read inside it through the Podman API. This is what the kernel compares with
    /// `memory.max`, page cache included, so it is the figure a new limit must be judged
    /// against (Podman's stats figure leaves some of that out, #681).
    ///
    /// # Errors
    ///
    /// Podman errors, or the file could not be read or parsed.
    pub fn memory_in_use(&self, name: &str) -> Result<u64, EngineError> {
        let spec = ExecSpec::new(vec!["cat".into(), "/sys/fs/cgroup/memory.current".into()]);
        let out = self.client.exec(name, &spec, |_, _| {})?;
        if out.exit_code != 0 {
            return Err(EngineError::Launch(format!(
                "could not read memory.current: exit {}",
                out.exit_code
            )));
        }
        groves_model::limits::parse_memory_current(&String::from_utf8_lossy(&out.stdout))
            .ok_or_else(|| EngineError::Launch("memory.current is not a number".into()))
    }
}

/// A grove's own `HOME` as its container says, or `fallback` when it cannot be read.
fn grove_home_in(client: &Client, container: &str, fallback: &str) -> String {
    client
        .inspect_container(container)
        .ok()
        .and_then(|i| i.config.env)
        .and_then(|env| {
            env.into_iter()
                .find_map(|e| e.strip_prefix("HOME=").map(str::to_owned))
        })
        .unwrap_or_else(|| fallback.to_owned())
}

/// Build an [`ExecSpec`] for entering a container with an already-chosen working directory and
/// home. Never interpolates paths into shell strings.
fn build_exec_spec(
    user_name: &str,
    home: &str,
    workdir: &str,
    command: Option<Vec<String>>,
) -> ExecSpec {
    let cmd = command.filter(|c| !c.is_empty()).unwrap_or_else(|| {
        vec![
            "sh".into(),
            "-c".into(),
            "exec \"$(getent passwd \"$(id -un)\" | cut -d: -f7)\" -l".into(),
        ]
    });
    let mut spec = ExecSpec::new(cmd);
    spec.user = Some(user_name.to_owned());
    spec.working_dir = Some(workdir.to_owned());
    spec.env.push(format!("HOME={home}"));
    for key in [
        "TERM",
        "COLORTERM",
        "VTE_VERSION",
        "LANG",
        "WAYLAND_DISPLAY",
        "DISPLAY",
    ] {
        if let Ok(val) = std::env::var(key) {
            spec.env.push(format!("{key}={val}"));
        }
    }
    spec
}

/// What to run to enter `container` (a name or a full id) as `user_name`.
fn entry_spec(
    client: &Client,
    user_name: &str,
    fallback_home: &str,
    container: &str,
    command: Option<Vec<String>>,
) -> ExecSpec {
    let home = grove_home_in(client, container, fallback_home);
    let projects = format!("{home}/Projects");
    let workdir = if Path::new(&projects).is_dir() {
        projects
    } else {
        home.clone()
    };
    build_exec_spec(user_name, &home, &workdir, command)
}

/// An [`ExecSpec`] resolved for entering a grove, plus an optional stderr notice when an explicit
/// in-scope folder was missing and fell back to the same grove's verified home (#1008).
#[derive(Clone, Debug)]
pub struct ResolvedExecSpec {
    /// The exec specification with `WorkingDir` set as structured data.
    pub spec: ExecSpec,
    /// Optional visible notice for stderr when falling back inside the same grove.
    pub notice: Option<String>,
}

/// The exec side of the engine and nothing else (#960): what `groves enter` and `groves run` use
/// once the service says a grove is ready. It connects to Podman's socket and writes nothing:
/// no scripts are installed and no container is started or inspected for a start.
#[derive(Debug)]
pub struct Exec {
    /// The Podman client.
    pub client: Client,
    user_name: String,
    home: String,
}

impl Exec {
    /// Connect to the user's Podman.
    ///
    /// # Errors
    ///
    /// Podman or environment errors.
    pub fn connect(paths: &Paths, socket: Option<std::path::PathBuf>) -> Result<Self, EngineError> {
        let socket = socket
            .or_else(Client::default_socket)
            .ok_or_else(|| EngineError::Launch("XDG_RUNTIME_DIR is not set".into()))?;
        let client = Client::connect(&socket)?;
        let user_name = crate::engine::host::user_name()
            .ok_or_else(|| EngineError::Launch("could not read the user's details".into()))?;
        let home = paths
            .home
            .to_str()
            .ok_or_else(|| EngineError::Launch("the home directory is not text".into()))?
            .to_owned();
        Ok(Self {
            client,
            user_name,
            home,
        })
    }

    /// The version Podman reported.
    #[must_use]
    pub fn podman_version(&self) -> &str {
        &self.client.version().version
    }

    /// [`Engine::enter_spec`], for the container with this full id.
    #[must_use]
    pub fn spec(&self, container: &str, command: Option<Vec<String>>) -> ExecSpec {
        entry_spec(
            &self.client,
            &self.user_name,
            &self.home,
            container,
            command,
        )
    }

    /// Resolve an entry spec for `expected` (pinned full container ID), validating any explicit
    /// `--folder PATH` against the container's inspected identity, actual `HOME`, bind mounts,
    /// and target mount namespace (#1008).
    ///
    /// - When `folder` is `None`, preserves plain entry (`Projects` if present, else `HOME`).
    /// - When `folder` is `Some`, never assumes the host home on failed inspection, refuses
    ///   unverifiable identity, out-of-scope paths, traversal, unexpected mounts, link escapes,
    ///   non-directories, and permission errors; only a genuinely missing in-scope folder falls
    ///   back to the same grove's verified home with a visible notice.
    ///
    /// # Errors
    ///
    /// [`EntryRefusal`] when entry must be refused rather than opening another directory.
    pub fn resolve_spec(
        &self,
        expected: &Pin,
        grove: &GroveName,
        folder: Option<&Path>,
        command: Option<Vec<String>>,
    ) -> Result<ResolvedExecSpec, EntryRefusal> {
        let Some(requested) = folder else {
            return Ok(ResolvedExecSpec {
                spec: self.spec(&expected.container, command),
                notice: None,
            });
        };
        let inspect = self
            .client
            .inspect_container(&expected.container)
            .map_err(|_| EntryRefusal::UnverifiableIdentity)?;
        let verified = verify_explicit_folder(&inspect, expected, requested)?;
        let mut probe = ExecSpec::new(verified.probe_argv());
        probe.user = Some(self.user_name.clone());
        probe.working_dir = Some("/".to_owned());
        probe.env.push(format!("HOME={}", verified.home));
        let out = self
            .client
            .exec(&expected.container, &probe, |_, _| {})
            .map_err(|_| EntryRefusal::ProbeFailed)?;
        let resolved = decide_namespace_outcome(grove, &verified, out.exit_code, &out.stdout)?;
        let spec = build_exec_spec(&self.user_name, &verified.home, resolved.dir(), command);
        Ok(ResolvedExecSpec {
            spec,
            notice: resolved.notice().map(str::to_owned),
        })
    }
}

#[cfg(test)]
mod image_size_tests {
    use super::*;

    #[test]
    fn image_sizes_of_omits_absent_and_preserves_zero_and_positive() {
        let images = [
            ImageSummary {
                id: "missing".into(),
                size: None,
                ..ImageSummary::default()
            },
            ImageSummary {
                id: "zero".into(),
                size: Some(0),
                ..ImageSummary::default()
            },
            ImageSummary {
                id: "positive".into(),
                size: Some(4096),
                ..ImageSummary::default()
            },
        ];
        assert_eq!(
            image_sizes_of(&images),
            vec![("zero".into(), 0), ("positive".into(), 4096)]
        );
    }
}
