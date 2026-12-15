# LuaR 0.1.0 — engineering preview

Lua-inspired source with strict typing by default, owned values and checked references, and native code generation. The Rust compiler supplies semantic verification and native LLVM code generation; LuaR lowers its own AST into Rust source. This preview passes the eight specification demonstrations, but **does not meet the full ten-milestone specification**.

```sh
cargo build --release
target/release/luar run examples/01_hello.luar
target/release/luar check examples/03_strict.fail.luar  # intentionally fails
cargo test
tools/verify.sh
```

Use Rust 1.75 or newer with Cargo, its LLVM-enabled native backend, and a host linker. The packaged binary is for Linux x86-64 with glibc, and still invokes an installed `rustc` to compile programs. The LSP requires Python 3.8+; the full verifier also uses Bash, `realpath`, and `readelf`. See [installation](docs/getting_started.md), [supported syntax](docs/language_specification.md), [implementation status](docs/IMPLEMENTATION_STATUS.md), and [engineering handoff](docs/HANDOFF.md).

For the bundled Visual Studio Code extension and setup steps, see [getting started](docs/getting_started.md#visual-studio-code).

The Windows x64 MSVC path is a candidate, not a verified native release. The [install guide](docs/getting_started.md) documents the native workflow; [implementation status](docs/IMPLEMENTATION_STATUS.md) distinguishes platform and language gaps.
