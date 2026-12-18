//! The isolated working copies the daemon owns, the recipe that says how to prepare and run a project
//! in them, the process trees it runs, and the state that records them (decisions 0033 to 0035).
//!
//! Every copy is recorded before it is made and before it is removed, so a crash at any point leaves
//! enough in the database to finish or undo the work on the next start. Nothing is left behind.

mod address;
mod copies;
mod env;
mod git;
mod id;
mod platform;
mod processes;
mod promote;
mod recipe;
mod resources;
mod snapshots;
mod store;
mod terminals;
#[cfg(test)]
mod testing;
mod variation;

pub use address::{LISTEN_HOST, NotReady, free_port, hostname, url, wait_until_ready};
pub use copies::{Copies, CopyError, Recovery};
pub use env::{EnvCopy, EnvError, copy_env};
pub use processes::{Pipes, ProcessError, Processes, Running, Spec, Stopped};
pub use promote::{
    Promotion, base_branch, forget_branch, github_login, make_branch, open_pull_request, push, slug,
};
pub use recipe::{
    Framework, PORT_PLACEHOLDER, RECIPE_FILE, Recipe, RecipeError, Service, command_spec,
};
pub use resources::{Machine, ResourceError, estimate, tree_memory};
pub use snapshots::{ChangeKind, FileChange, MAX_PATCH_LINES, Snapshot, Snapshots, project_gone};
pub use store::{
    CopyRecord, CopyState, KeptPoint, ProcessRecord, SessionRecord, Store, StoreError,
};
pub use terminals::{Terminal, TerminalIo};
pub use variation::{
    LaunchError, Limits, Served, Teardown, Timings, Variation, launch, serve, teardown,
};
