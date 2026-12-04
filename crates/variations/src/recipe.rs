//! The environment recipe: how to prepare and run a project (decisions 0006 and 0035).
//!
//! Most of it is discovered from the project itself: its package manager and its framework. A
//! `senta.json` file in the project can replace what discovery found. Commands are lists of words,
//! never a line for a shell, so nothing depends on which shell a machine has.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use crate::platform;
use crate::processes::Spec;

/// The file a project may commit to describe or adjust its recipe.
pub const RECIPE_FILE: &str = "senta.json";
const RECIPE_VERSION: u32 = 1;
/// Replaced in a service's command by the port the service should listen on.
pub const PORT_PLACEHOLDER: &str = "{port}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framework {
    Vite,
    NextJs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    pub command: Vec<String>,
    /// Where the command runs, relative to the project.
    pub dir: PathBuf,
    /// The page that answers once the service is ready.
    pub ready_path: String,
    /// Environment values the service always needs, set by the tool, never secrets.
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    /// What discovery recognised, if anything.
    pub framework: Option<Framework>,
    /// How to install dependencies, or nothing if the project needs no install step.
    pub install: Option<Vec<String>>,
    pub services: BTreeMap<String, Service>,
}

#[derive(Debug)]
pub enum RecipeError {
    Io(PathBuf, std::io::Error),
    /// The recipe file could not be read as a recipe.
    InvalidFile(String),
    /// The project uses a package manager that is not supported, and its recipe file does not say
    /// how to install instead.
    UnsupportedPackageManager(String),
    /// Nothing tells the tool how to run the project.
    NoServices,
    ProgramNotFound(String),
    NoSuchService(String),
    EmptyCommand,
}

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(path, error) => write!(f, "could not read {}: {error}", path.display()),
            Self::InvalidFile(message) => write!(f, "{RECIPE_FILE}: {message}"),
            Self::UnsupportedPackageManager(found) => write!(
                f,
                "this project uses {found}, which is not supported yet. Only pnpm is. Describe how to install it in {RECIPE_FILE}."
            ),
            Self::NoServices => write!(
                f,
                "the project is not a recognised Vite or Next.js project, and {RECIPE_FILE} names no services to run"
            ),
            Self::ProgramNotFound(name) => write!(f, "{name} was not found on the search path"),
            Self::NoSuchService(name) => write!(f, "the recipe has no service named {name}"),
            Self::EmptyCommand => write!(f, "a command in the recipe is empty"),
        }
    }
}

/// The recipe file as written. Unknown fields are refused, so a misspelt field is reported rather
/// than silently ignored.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct RecipeFile {
    version: u32,
    #[serde(rename = "$schema", default)]
    _schema: Option<String>,
    #[serde(default)]
    install: InstallField,
    #[serde(default)]
    services: Option<BTreeMap<String, ServiceFile>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ServiceFile {
    command: Vec<String>,
    #[serde(default)]
    dir: Option<PathBuf>,
    #[serde(default)]
    ready_path: Option<String>,
}

/// The recipe file's install field: absent leaves discovery's choice, null means no install step.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
enum InstallField {
    #[default]
    Absent,
    None,
    Command(Vec<String>),
}

impl<'de> Deserialize<'de> for InstallField {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Option::<Vec<String>>::deserialize(deserializer)?.map_or(Self::None, Self::Command))
    }
}

impl Recipe {
    /// Discovers the recipe for the project in `dir`, then applies its recipe file, if any.
    ///
    /// # Errors
    /// If the project's files cannot be read, its recipe file is invalid, or nothing says how to
    /// install or run it.
    pub fn discover(dir: &Path) -> Result<Self, RecipeError> {
        let package = read_json(&dir.join("package.json"))?;
        let file = read_recipe_file(&dir.join(RECIPE_FILE))?;

        let framework = package.as_ref().and_then(framework_of);
        let mut recipe = Self {
            framework,
            install: None,
            services: framework.map_or_else(BTreeMap::new, default_services),
        };

        let install = file
            .as_ref()
            .map_or(InstallField::Absent, |file| file.install.clone());
        recipe.install = match install {
            InstallField::Command(command) => Some(command),
            InstallField::Absent if package.is_some() => {
                Some(default_install(dir, package.as_ref())?)
            }
            InstallField::None | InstallField::Absent => None,
        };
        if let Some(services) = file.and_then(|file| file.services) {
            recipe.services = services
                .into_iter()
                .map(|(name, service)| {
                    let service = Service {
                        command: service.command,
                        dir: service.dir.unwrap_or_else(|| PathBuf::from(".")),
                        ready_path: service.ready_path.unwrap_or_else(|| "/".into()),
                        env: Vec::new(),
                    };
                    (name, service)
                })
                .collect();
        }
        if recipe.services.is_empty() {
            return Err(RecipeError::NoServices);
        }
        Ok(recipe)
    }

    /// The install step for the project at `project`, ready to run.
    ///
    /// # Errors
    /// If the install command's program cannot be found.
    pub fn install_spec(&self, project: &Path) -> Result<Option<Spec>, RecipeError> {
        self.install
            .as_ref()
            .map(|command| spec(command, project.to_path_buf(), None))
            .transpose()
    }

    /// The named service for the project at `project`, told to listen on `port`.
    ///
    /// # Errors
    /// If there is no such service or its program cannot be found.
    pub fn service_spec(&self, name: &str, project: &Path, port: u16) -> Result<Spec, RecipeError> {
        let service = self
            .services
            .get(name)
            .ok_or_else(|| RecipeError::NoSuchService(name.to_owned()))?;
        let mut spec = spec(&service.command, project.join(&service.dir), Some(port))?;
        spec.env = service
            .env
            .iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();
        Ok(spec)
    }
}

/// What to run for `command`, a program and its arguments, in `dir`. The program is found on the
/// search path without a shell, as for a recipe's commands, unless it is a path.
///
/// # Errors
/// If the command is empty or its program cannot be found.
pub fn command_spec(command: &[String], dir: PathBuf) -> Result<Spec, RecipeError> {
    spec(command, dir, None)
}

fn spec(command: &[String], dir: PathBuf, port: Option<u16>) -> Result<Spec, RecipeError> {
    let (program, args) = command.split_first().ok_or(RecipeError::EmptyCommand)?;
    let fill = |word: &String| match port {
        Some(port) => word.replace(PORT_PLACEHOLDER, &port.to_string()),
        None => word.clone(),
    };
    let resolved = if Path::new(program).components().count() > 1 {
        // A path such as node_modules/.bin/tool runs from the project, not the search path.
        platform::Resolved {
            program: dir.join(program),
            prefix: vec![],
        }
    } else {
        platform::resolve_program(program)
            .ok_or_else(|| RecipeError::ProgramNotFound(program.clone()))?
    };
    let mut all_args = resolved.prefix;
    all_args.extend(args.iter().map(|word| OsString::from(fill(word))));
    Ok(Spec {
        program: resolved.program,
        args: all_args,
        dir,
        env: vec![],
    })
}

fn read_json(path: &Path) -> Result<Option<Value>, RecipeError> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|error| RecipeError::InvalidFile(format!("{}: {error}", path.display()))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(RecipeError::Io(path.to_path_buf(), error)),
    }
}

fn read_recipe_file(path: &Path) -> Result<Option<RecipeFile>, RecipeError> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(RecipeError::Io(path.to_path_buf(), error)),
    };
    let file: RecipeFile =
        serde_json::from_str(&text).map_err(|error| RecipeError::InvalidFile(error.to_string()))?;
    if file.version != RECIPE_VERSION {
        return Err(RecipeError::InvalidFile(format!(
            "version {} is not supported; this version of the tool reads version {RECIPE_VERSION}",
            file.version
        )));
    }
    Ok(Some(file))
}

fn depends_on(package: &Value, name: &str) -> bool {
    ["dependencies", "devDependencies"]
        .iter()
        .any(|field| package.get(field).and_then(|deps| deps.get(name)).is_some())
}

fn framework_of(package: &Value) -> Option<Framework> {
    if depends_on(package, "next") {
        Some(Framework::NextJs)
    } else if depends_on(package, "vite") {
        Some(Framework::Vite)
    } else {
        None
    }
}

/// The development server, run with Node directly rather than through a package manager's script
/// shim, so it starts the same way on every platform.
fn default_services(framework: Framework) -> BTreeMap<String, Service> {
    let words: &[&str] = match framework {
        Framework::Vite => &[
            "node",
            "node_modules/vite/bin/vite.js",
            "--host",
            "127.0.0.1",
            "--port",
            PORT_PLACEHOLDER,
            "--strictPort",
        ],
        Framework::NextJs => &[
            "node",
            "node_modules/next/dist/bin/next",
            "dev",
            "--hostname",
            "127.0.0.1",
            "--port",
            PORT_PLACEHOLDER,
        ],
    };
    // Many variations run at once, so Next.js is asked not to send usage data from each of them.
    // That also stops it starting a detached uploader when it shuts down (decision 0034).
    let env = match framework {
        Framework::Vite => vec![],
        Framework::NextJs => vec![("NEXT_TELEMETRY_DISABLED".to_owned(), "1".to_owned())],
    };
    let service = Service {
        command: words.iter().map(|word| (*word).to_owned()).collect(),
        dir: PathBuf::from("."),
        ready_path: "/".into(),
        env,
    };
    BTreeMap::from([("web".to_owned(), service)])
}

fn default_install(dir: &Path, package: Option<&Value>) -> Result<Vec<String>, RecipeError> {
    let declared = package
        .and_then(|package| package.get("packageManager"))
        .and_then(Value::as_str)
        .and_then(|spec| spec.split('@').next())
        .map(str::to_owned);
    let found = declared.or_else(|| {
        [
            ("pnpm-lock.yaml", "pnpm"),
            ("package-lock.json", "npm"),
            ("yarn.lock", "yarn"),
            ("bun.lock", "bun"),
            ("bun.lockb", "bun"),
        ]
        .iter()
        .find(|(lockfile, _)| dir.join(lockfile).is_file())
        .map(|(_, manager)| (*manager).to_owned())
    });
    match found.as_deref() {
        Some("pnpm") => Ok(["pnpm", "install", "--frozen-lockfile"]
            .map(str::to_owned)
            .to_vec()),
        Some(other) => Err(RecipeError::UnsupportedPackageManager(other.to_owned())),
        None => Err(RecipeError::UnsupportedPackageManager(
            "no lockfile".to_owned(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(name)
    }

    fn project(name: &str, files: &[(&str, &str)]) -> TempDir {
        let dir = TempDir::new(name);
        for (file, text) in files {
            std::fs::write(dir.path().join(file), text).unwrap();
        }
        dir
    }

    const VITE_PACKAGE: &str = r#"{ "devDependencies": { "vite": "8.4.0" } }"#;

    #[test]
    fn the_vite_fixture_is_discovered() {
        let recipe = Recipe::discover(&fixture("vite-react")).unwrap();
        assert_eq!(recipe.framework, Some(Framework::Vite));
        assert_eq!(
            recipe.install.unwrap(),
            ["pnpm", "install", "--frozen-lockfile"]
        );
        assert_eq!(
            recipe.services["web"].command[1],
            "node_modules/vite/bin/vite.js"
        );
    }

    #[test]
    fn the_next_fixture_is_discovered() {
        let recipe = Recipe::discover(&fixture("next-app")).unwrap();
        assert_eq!(recipe.framework, Some(Framework::NextJs));
        assert_eq!(
            recipe.services["web"].command[1],
            "node_modules/next/dist/bin/next"
        );
        let spec = recipe.service_spec("web", &fixture("next-app"), 1).unwrap();
        assert!(
            spec.env
                .contains(&("NEXT_TELEMETRY_DISABLED".into(), "1".into()))
        );
    }

    #[test]
    fn a_service_spec_fills_in_the_port_and_finds_its_program() {
        let recipe = Recipe::discover(&fixture("vite-react")).unwrap();
        let project = fixture("vite-react");
        let spec = recipe.service_spec("web", &project, 41234).unwrap();
        assert!(
            spec.program.is_file(),
            "node was resolved to a real file: {}",
            spec.program.display()
        );
        assert!(spec.args.iter().any(|arg| arg == "41234"));
        assert!(
            !spec
                .args
                .iter()
                .any(|arg| arg.to_string_lossy().contains(PORT_PLACEHOLDER))
        );
        assert_eq!(spec.dir, project.join("."));
        assert!(matches!(
            recipe.service_spec("api", &project, 1),
            Err(RecipeError::NoSuchService(_))
        ));
    }

    #[test]
    fn other_package_managers_are_named_in_the_error() {
        let dir = project(
            "recipe-npm",
            &[("package.json", VITE_PACKAGE), ("package-lock.json", "{}")],
        );
        let error = Recipe::discover(dir.path()).unwrap_err();
        assert!(
            matches!(&error, RecipeError::UnsupportedPackageManager(found) if found == "npm"),
            "{error}"
        );
        let declared = project(
            "recipe-declared",
            &[(
                "package.json",
                r#"{ "packageManager": "yarn@4.0.0", "devDependencies": { "vite": "8" } }"#,
            )],
        );
        assert!(
            matches!(Recipe::discover(declared.path()), Err(RecipeError::UnsupportedPackageManager(found)) if found == "yarn")
        );
    }

    #[test]
    fn an_unrecognised_project_without_a_recipe_file_is_refused() {
        let dir = project(
            "recipe-unknown",
            &[("package.json", "{}"), ("pnpm-lock.yaml", "")],
        );
        assert!(matches!(
            Recipe::discover(dir.path()),
            Err(RecipeError::NoServices)
        ));
    }

    #[test]
    fn the_recipe_file_replaces_install_and_services() {
        let dir = project(
            "recipe-override",
            &[
                ("package.json", r#"{ "devDependencies": { "vite": "8" } }"#),
                ("package-lock.json", "{}"),
                (
                    RECIPE_FILE,
                    r#"{ "version": 1, "install": null,
                         "services": { "api": { "command": ["node", "server.js", "{port}"], "dir": "server", "readyPath": "/health" } } }"#,
                ),
            ],
        );
        let recipe = Recipe::discover(dir.path()).unwrap();
        assert_eq!(
            recipe.install, None,
            "null means no install step, so npm is not a problem"
        );
        assert_eq!(recipe.services.keys().collect::<Vec<_>>(), ["api"]);
        assert_eq!(recipe.services["api"].dir, PathBuf::from("server"));
        assert_eq!(recipe.services["api"].ready_path, "/health");
    }

    #[test]
    fn a_recipe_file_alone_is_enough() {
        let dir = project(
            "recipe-only",
            &[(
                RECIPE_FILE,
                r#"{ "version": 1, "services": { "web": { "command": ["node", "serve.js"] } } }"#,
            )],
        );
        let recipe = Recipe::discover(dir.path()).unwrap();
        assert_eq!(recipe.framework, None);
        assert_eq!(recipe.install, None);
        assert_eq!(recipe.services["web"].ready_path, "/");
    }

    #[test]
    fn mistakes_in_the_recipe_file_are_reported() {
        let typo = project(
            "recipe-typo",
            &[(RECIPE_FILE, r#"{ "version": 1, "service": {} }"#)],
        );
        assert!(
            matches!(Recipe::discover(typo.path()), Err(RecipeError::InvalidFile(message)) if message.contains("service"))
        );
        let newer = project("recipe-newer", &[(RECIPE_FILE, r#"{ "version": 2 }"#)]);
        assert!(
            matches!(Recipe::discover(newer.path()), Err(RecipeError::InvalidFile(message)) if message.contains("version 2"))
        );
        let empty = project(
            "recipe-empty",
            &[(
                RECIPE_FILE,
                r#"{ "version": 1, "services": { "web": { "command": [] } } }"#,
            )],
        );
        let recipe = Recipe::discover(empty.path()).unwrap();
        assert!(matches!(
            recipe.service_spec("web", empty.path(), 1),
            Err(RecipeError::EmptyCommand)
        ));
    }

    #[test]
    fn windows_shims_are_followed_to_their_real_program() {
        let dir = TempDir::new("recipe-shims");
        let bin = dir.path().to_path_buf();
        let shim = |target: &str| {
            format!(
                "@ECHO off\r\nGOTO start\r\n:start\r\nSETLOCAL\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\{target}\" %*\r\n"
            )
        };
        std::fs::write(bin.join("pnpm.cmd"), shim("node_modules\\pnpm\\pnpm.exe")).unwrap();
        let resolved = platform::resolve_in(std::slice::from_ref(&bin), "pnpm", true).unwrap();
        assert_eq!(
            resolved.program,
            bin.join("node_modules").join("pnpm").join("pnpm.exe")
        );
        assert_eq!(resolved.prefix, Vec::<OsString>::new());

        std::fs::write(
            bin.join("tool.cmd"),
            shim("node_modules\\tool\\bin\\tool.cjs"),
        )
        .unwrap();
        let resolved = platform::resolve_in(std::slice::from_ref(&bin), "tool", true).unwrap();
        assert_eq!(resolved.program, PathBuf::from("node.exe"));
        assert_eq!(
            resolved.prefix,
            [bin.join("node_modules")
                .join("tool")
                .join("bin")
                .join("tool.cjs")
                .into_os_string()]
        );

        std::fs::write(bin.join("fast.exe"), "").unwrap();
        std::fs::write(bin.join("fast.cmd"), shim("ignored.cjs")).unwrap();
        assert_eq!(
            platform::resolve_in(std::slice::from_ref(&bin), "fast", true)
                .unwrap()
                .program,
            bin.join("fast.exe")
        );
        assert_eq!(
            platform::resolve_in(std::slice::from_ref(&bin), "missing", true),
            None
        );
    }

    #[test]
    fn on_other_platforms_the_program_is_found_by_name() {
        let dir = TempDir::new("recipe-unix-path");
        std::fs::write(dir.path().join("pnpm"), "").unwrap();
        let dirs = [dir.path().join("empty"), dir.path().to_path_buf()];
        assert_eq!(
            platform::resolve_in(&dirs, "pnpm", false).unwrap().program,
            dir.path().join("pnpm")
        );
        assert_eq!(platform::resolve_in(&dirs, "pnpm.cmd", false), None);
    }
}
