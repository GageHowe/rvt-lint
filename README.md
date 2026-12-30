# rvt-lint

A Rust-based CLI linter for the RVT (Reach Variant Tool) scripting language using Tree-sitter.

## Features

- Syntax error reporting with source snippets
- Semantic checks (basic type/operator checks, duplicate event blocks, function arg checks)
- Best-practice warnings (raw index access, magic numbers, naming, unused aliases/decls)
- `--show-ast` for debugging parsed structure
- `--fix` to apply formatter fixes (where supported)
- `--errors-only` to suppress warnings and print only errors

How to use

- Install rust from https://rustup.rs/
- run `cargo build --release`
- copy the generated executable to your project or PATH

## References

- [zed-rvt](https://github.com/GageHowe/zed-rvt)
- [ReachVariantEditor](https://github.com/DavidJCobb/ReachVariantEditor)
