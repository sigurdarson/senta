//! Writes the generated TypeScript protocol types into the client package.

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let target =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/protocol/src/generated.ts");
    match std::fs::write(&target, protocol::typescript()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("could not write {}: {error}", target.display());
            ExitCode::FAILURE
        }
    }
}
