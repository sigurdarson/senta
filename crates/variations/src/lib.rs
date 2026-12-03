//! The isolated working copies the daemon owns, the process trees it runs in them, and the state that
//! records both (decisions 0033 and 0034).
//!
//! Every copy is recorded before it is made and before it is removed, so a crash at any point leaves
//! enough in the database to finish or undo the work on the next start. Nothing is left behind.

mod copies;
mod git;
mod id;
mod platform;
mod processes;
mod store;
#[cfg(test)]
mod testing;

pub use copies::{Copies, CopyError, Recovery};
pub use processes::{ProcessError, Processes, Running, Spec, Stopped};
pub use store::{CopyRecord, CopyState, ProcessRecord, Store, StoreError};
