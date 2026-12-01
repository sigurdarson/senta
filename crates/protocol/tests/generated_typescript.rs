//! The committed TypeScript types must match the Rust definitions exactly.

const COMMITTED: &str = include_str!("../../../packages/protocol/src/generated.ts");

#[test]
fn generated_typescript_is_up_to_date() {
    assert!(
        protocol::typescript() == COMMITTED,
        "packages/protocol/src/generated.ts is out of date. Run `pnpm run generate` and commit the result."
    );
}
