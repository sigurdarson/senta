//! One action from a project to a running variation, and one to tear it down again (decision 0039).
//!
//! Launching makes an isolated copy, copies the local environment files into it, reads the recipe,
//! installs, starts the first service on a free port, and waits until it answers on the variation's
//! own address. If any step fails, everything made so far is removed again. The same serving steps
//! run on their own in a copy that already exists, such as an agent session's, as a preview.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::address;
use crate::copies::{Copies, CopyError};
use crate::env::{EnvError, copy_env};
use crate::processes::{ProcessError, Processes, Running, Stopped};
use crate::recipe::{Recipe, RecipeError};
use crate::store::{CopyRecord, Store};

/// How long each step may take before the launch is abandoned.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub install: Duration,
    pub ready: Duration,
    pub stop_grace: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            install: Duration::from_secs(600),
            ready: Duration::from_secs(180),
            stop_grace: Duration::from_secs(5),
        }
    }
}

/// How long each step of a launch took.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Timings {
    pub copy: Duration,
    pub env: Duration,
    pub install: Duration,
    pub ready: Duration,
}

/// A variation that is running.
#[derive(Debug)]
pub struct Variation {
    pub copy: CopyRecord,
    /// The project folder inside the copy.
    pub project: PathBuf,
    pub service: String,
    pub port: u16,
    pub url: String,
    pub timings: Timings,
    running: Running,
}

impl Variation {
    #[must_use]
    pub fn id(&self) -> &str {
        &self.copy.id
    }

    /// The running service, for measuring or observing it.
    #[must_use]
    pub fn running(&mut self) -> &mut Running {
        &mut self.running
    }
}

#[derive(Debug)]
pub enum LaunchError {
    Copy(CopyError),
    Env(EnvError),
    Recipe(RecipeError),
    Process(ProcessError),
    InstallFailed(Option<i32>),
    InstallTimedOut,
    NotReady(String),
    Port(std::io::Error),
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Copy(error) => write!(f, "could not make the copy: {error}"),
            Self::Env(error) => write!(f, "{error}"),
            Self::Recipe(error) => write!(f, "{error}"),
            Self::Process(error) => write!(f, "{error}"),
            Self::InstallFailed(Some(code)) => write!(f, "installing failed with exit code {code}"),
            Self::InstallFailed(None) => write!(f, "installing failed"),
            Self::InstallTimedOut => write!(f, "installing took too long and was stopped"),
            Self::NotReady(reason) => write!(f, "{reason}"),
            Self::Port(error) => write!(f, "could not find a free port: {error}"),
        }
    }
}

/// Launches a variation of the project at `project` inside `repo`, from `base`.
///
/// # Errors
/// If any step fails. Whatever was made by then is removed again.
pub fn launch(
    store: &Store,
    copies_dir: &Path,
    repo: &Path,
    project: &Path,
    base: &str,
    limits: Limits,
) -> Result<Variation, LaunchError> {
    let copies = Copies::new(store, copies_dir.to_path_buf());
    let mut timings = Timings::default();
    let started = Instant::now();
    let copy = copies.create(repo, base).map_err(LaunchError::Copy)?;
    timings.copy = started.elapsed();
    let undo = |error: LaunchError| {
        let _ = copies.remove(&copy.id);
        error
    };
    let in_copy = copy.path.join(project);
    let served = serve(store, &copy.id, &repo.join(project), &in_copy, limits).map_err(&undo)?;
    timings.env = served.timings.env;
    timings.install = served.timings.install;
    timings.ready = served.timings.ready;
    Ok(Variation {
        url: served.url,
        copy,
        project: in_copy,
        service: served.service,
        port: served.port,
        timings,
        running: served.running,
    })
}

/// The project's first service, running in a copy and answering on the copy's own address.
#[derive(Debug)]
pub struct Served {
    pub service: String,
    pub port: u16,
    pub url: String,
    /// How long copying environment files, installing and becoming ready took. `copy` is zero.
    pub timings: Timings,
    pub running: Running,
}

/// Runs the project in `in_copy`, a folder of the copy `copy_id`: copies the local environment files
/// from `source` that are not there yet, installs, starts the first service on a free port, and
/// waits until it answers. The copy is left as it is if this fails, apart from the environment files
/// and installed dependencies, which the project ignores.
///
/// # Errors
/// If any step fails. A service that started is stopped again.
pub fn serve(
    store: &Store,
    copy_id: &str,
    source: &Path,
    in_copy: &Path,
    limits: Limits,
) -> Result<Served, LaunchError> {
    let mut timings = Timings::default();
    let started = Instant::now();
    copy_env(source, in_copy).map_err(LaunchError::Env)?;
    timings.env = started.elapsed();

    let recipe = Recipe::discover(in_copy).map_err(LaunchError::Recipe)?;
    let processes = Processes::new(store);
    let started = Instant::now();
    if let Some(install) = recipe.install_spec(in_copy).map_err(LaunchError::Recipe)? {
        match processes
            .run(&install, limits.install)
            .map_err(LaunchError::Process)?
        {
            Some(status) if status.success() => {}
            Some(status) => return Err(LaunchError::InstallFailed(status.code())),
            None => return Err(LaunchError::InstallTimedOut),
        }
    }
    timings.install = started.elapsed();

    let service = recipe
        .services
        .keys()
        .next()
        .cloned()
        .ok_or(LaunchError::Recipe(RecipeError::NoServices))?;
    let port = address::free_port().map_err(LaunchError::Port)?;
    let spec = recipe
        .service_spec(&service, in_copy, port)
        .map_err(LaunchError::Recipe)?;
    let ready_path = recipe.services[&service].ready_path.clone();
    let mut running = processes.start(&spec).map_err(LaunchError::Process)?;
    let started = Instant::now();
    let ready = address::wait_until_ready(copy_id, port, &ready_path, limits.ready, || {
        running.observe();
        !running.has_exited()
    });
    if let Err(not_ready) = ready {
        let _ = processes.stop(running, limits.stop_grace);
        return Err(LaunchError::NotReady(not_ready.to_string()));
    }
    timings.ready = started.elapsed();
    Ok(Served {
        url: address::url(copy_id, port, &ready_path),
        service,
        port,
        timings,
        running,
    })
}

/// What tearing a variation down found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Teardown {
    pub stopped: Stopped,
    pub took: Duration,
}

/// Stops a variation's processes and removes its copy.
///
/// # Errors
/// If the copy cannot be removed. The processes are stopped first regardless.
pub fn teardown(
    store: &Store,
    copies_dir: &Path,
    mut variation: Variation,
    grace: Duration,
) -> Result<Teardown, LaunchError> {
    let started = Instant::now();
    variation.running.observe();
    let stopped = Processes::new(store)
        .stop(variation.running, grace)
        .map_err(LaunchError::Process)?;
    Copies::new(store, copies_dir.to_path_buf())
        .remove(&variation.copy.id)
        .map_err(LaunchError::Copy)?;
    Ok(Teardown {
        stopped,
        took: started.elapsed(),
    })
}
