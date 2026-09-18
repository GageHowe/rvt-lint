# rvt-lint

A Rust-based CLI linter for the RVT language, using Tree-sitter.

## Setup

1.  **Grammar**: Ensure you have the `tree-sitter-rvt` grammar available. If it's part of the `zed-rvt` repository, you may need to link it in `Cargo.toml`.
2.  **Build**:
    ```bash
    cargo build --release
    ```
3.  **Run**:
    ```bash
    ./target/release/rvt-lint path/to/file.rvt
    ```

## Development

- **Lints**: This project uses strict Clippy lints. Run `cargo clippy` to check.
- **Adding Rules**: Lint rules can be implemented by running Tree-sitter queries against the parsed syntax tree.

## References

- [zed-rvt](https://github.com/GageHowe/zed-rvt)
- [ReachVariantEditor](https://github.com/DavidJCobb/ReachVariantEditor)
