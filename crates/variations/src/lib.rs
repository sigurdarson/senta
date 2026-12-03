//! The isolated working copies the daemon owns, and the state that records them (decision 0033).
//!
//! Every copy is recorded before it is made and before it is removed, so a crash at any point leaves
//! enough in the database to finish or undo the work on the next start. Nothing is left behind.

mod copies;
mod git;
mod store;
#[cfg(test)]
mod testing;

pub use copies::{Copies, CopyError, Recovery};
pub use store::{CopyRecord, CopyState, Store, StoreError};
