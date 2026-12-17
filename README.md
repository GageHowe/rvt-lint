# rvt-lint

A Rust-based CLI linter for the RVT (Reach Variant Tool) scripting language using Tree-sitter.

## Features

- Syntax error reporting with source snippets
- Semantic checks (basic type/operator checks, duplicate event blocks, function arg checks)
- Best-practice warnings (raw index access, magic numbers, naming, unused aliases/decls)
- `--show-ast` for debugging parsed structure
- `--fix` to apply formatter fixes (where supported)

## Install / Build

### Linux / macOS

Prerequisites:
- Rust toolchain (`cargo`)
- C toolchain for building the Tree-sitter grammar (`cc`/clang/gcc via system toolchain)
- `npm` (only needed if regenerating the grammar with `make grammar`)

Build:

```bash
cargo build --release
```

Install (optional):

```bash
make install
```

### Windows

Prerequisites:
- Rust toolchain (`cargo`) via <https://rustup.rs/>
- **Microsoft C++ Build Tools** (Visual Studio Build Tools) with a C/C++ toolchain installed (required to compile the Tree-sitter C parser)
- `npm` (optional, only for grammar regeneration)

Build/install with PowerShell:

```powershell
.\install.ps1
```

Build-only alternative:

```powershell
.\scripts\build.ps1
```

Or build manually:

```powershell
cargo build --release
```

Notes:
- `make` targets are primarily for Unix-like environments. On Windows, prefer `install.ps1`, `scripts/build.ps1`, or direct `cargo` commands.
- If the build fails with native/C compiler errors, install/repair Visual Studio C++ Build Tools and reopen your terminal so `cl.exe`/MSVC tools are on `PATH`.

## Usage

Lint one or more files:

```bash
rvt-lint path/to/file.rvt
```

Lint a directory recursively (all `*.rvt` files):

```bash
rvt-lint path/to/scripts
```

Use globs:

```bash
rvt-lint "test-scripts/**/*.rvt"
```

Show the AST:

```bash
rvt-lint --show-ast path/to/file.rvt
```

Apply formatter fixes:

```bash
rvt-lint --fix path/to/file.rvt
```

Formatter options (used with `--fix`):

```bash
rvt-lint --fix --indent-style spaces --indent-width 2 path/to/file.rvt
```

## Development

```bash
cargo test
```

## References

- [zed-rvt](https://github.com/GageHowe/zed-rvt)
- [ReachVariantEditor](https://github.com/DavidJCobb/ReachVariantEditor)
