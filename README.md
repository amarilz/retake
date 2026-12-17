# Retake Studio

An offline desktop recorder for scripted narration. See the [specification](docs/SPECIFICATION.md), [architecture](docs/ARCHITECTURE.md) and [roadmap](docs/ROADMAP.md).

## Rust workspace

Use Rust 2024 edition with Cargo. The recording domain lives in `crates/retake-core`. The desktop entry point lives in `src-tauri`. Run the following from the repository root.

```sh
cargo test --locked -p retake-core
cargo tree --locked -p retake-core
```

The core test target builds independently of Tauri, Node.js and microphone hardware.
