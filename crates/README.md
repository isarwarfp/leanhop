# Rust package

The root [Cargo package](../Cargo.toml) builds the `leanhop` library and CLI. The public entry point is [src/lib.rs](../src/lib.rs). Provider adapters, storage, replay and report rendering are modules in the same crate. Individual crates can be extracted once a second application needs independent releases.

The [tests](../tests/README.md) include both direct library calls and full CLI invocations.
