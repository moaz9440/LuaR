# LuaR 0.1.0 — implementation status

This is a tested engineering preview, not an accepted release against `MASTER_SPEC.txt`. Milestones are assessed against the uploaded specification, not against the smaller preview scope.

| Milestone | Verified scope and remaining gaps |
|---|---|
| 1. Foundation | Cargo package, modular sources, toolchain checks, documentation and a CI recipe. The same commands ran locally; hosted CI was not run. |
| 2. Frontend | Lexer, AST, precedence parser, source excerpts, major declarations and control flow. Bounded top-level recovery, token positions and Lua-style local functions. Expression spans now feed compiler diagnostics; broader recovery, declaration spans and some grammar remain missing. |
| 3. Static typing | Strict checking, primitive annotations, local inference, selected named-function inference, generic support. No complete independent constraint system. |
| 4. Adaptive typing | Selected scalar/string retyping and branch-safe tagged storage. No flow-sensitive static evolution, inferred union stages, general dynamic values, or record retyping. |
| 5. Ownership | rustc enforces moves, conflicting borrows, ordinary lifetimes, and cleanup; tested positive and negative paths. Heap `Box` supported. No independent LuaR ownership pass, arenas/custom allocators, shared ownership API, raw pointers, or unsafe blocks. |
| 6. LLVM backend | Verified native executables, LLVM IR and native object artifacts, two profiles, debug metadata, native CPU and explicit host target. Rust-source lowering delegates HIR/MIR, LLVM and ownership to rustc. Direct LLVM bindings, LuaR debug source locations and non-host cross compilation not verified/implemented. |
| 7. Language features | Structs, structural records, enums, exhaustiveness, closures, arrays, some generics, sibling modules, Option and Result, and lexical `local function` closures. Missing methods, explicit layouts/access controls, full module/package system, and other advanced features. |
| 8. Runtime and standard library | Tested core, math, UTF-8 strings, vectors, maps/sets, and file I/O. Not the full required API; no networking, concurrency, synchronization, OS module, or C FFI. |
| 9. Developer tools | Listed CLI commands plus lint/LSP work within the documented subset. Formatting is indentation-focused; linting is limited; the LSP is same-document and lexical for symbols, with no rename or compiler-backed hover types. |
| 10. Stabilization and archive | All eight required demonstrations checked using expected native output or expected negative diagnostics. Further acceptance work remains because not all specified subsystems exist. This is a preview archive with a handoff. |

## Changes made after the original handoff

- The original verifier remains in place and now exercises qualified local/imported enum patterns, module boundaries, parser recovery, deep malformed input, and rejection of currently unsupported unsafe syntax. Lexer token ranges have exclusive end columns. Recovery is bounded and best-effort at top-level statement boundaries; full lexer recovery and per-node IR spans remain open.
- Adaptive storage now uses selected top-level named function return types to detect retyping. Tagged equality borrows ordinary string operands rather than moving them. This does not implement flow-sensitive unions, aggregate retyping, or independent ownership analysis.
- The package includes a VSIX with `.luar` syntax highlighting and a client for `luar lsp`. LSP protocol tests now also cover multiple parser diagnostics and temporary-file cleanup. Semantic rename and compiler-inferred hover are still open.

## 2026-12-14 checkpoint

- **Verified on Linux x86-64:** `cargo fmt --check`, eight Rust unit tests, release build, `tools/verify.sh` (21 language fixtures and all eight demo scenarios), and `python3 tools/verify_native.py`. The portable verifier also exercises Unicode/space paths, linked build/clean guards, output replacement, both profiles returning `671627`, and default/explicit Python LSP configurations. The freshly packaged VSIX passed activation, compiler diagnostics, and completion in a real desktop VS Code 1.99.3 extension host under Xvfb.
- **Windows x64 MSVC candidate:** `cargo check --locked --target x86_64-pc-windows-msvc` passed from Linux. Native linking, execution, Windows junction handling at runtime, and the Windows-local VSIX remain pending. The Windows CI recipe and native test instructions are included; do not infer native support from the target check.
- **Performance:** `tools/benchmark.py` compares checked optimized LuaR and Rust on identical arithmetic and checks every result. One Linux workload was measured; no general speed claim. See `docs/VERIFICATION.log`.
- **Design limits:** Named local functions are lexical closure sugar, not dynamic Lua functions or recursive local definitions. The Rust backend still supplies the authoritative type, ownership, runtime checks and native LLVM lowering. Independent typed HIR/MIR, complete inference, semantic editor features, complete standard library, and v1 acceptance are not done.

## 2026-12-15 checkpoint

- Compiler diagnostics select expression/member source ranges when mapped and retain statement fallbacks. Closure body diagnostics no longer point only at the enclosing declaration. The LSP converts reported columns and range widths to UTF-16 for editor clients. This is diagnostic mapping, not LuaR debugger source metadata or a typed IR.
- Preliminary inference now respects lexical shadowing when collecting direct call evidence, including in branch, loop and match scopes. Explicitly typed local closures can inform direct-call return prediction; inference remains conservative and not flow-sensitive.
- `string.find` and `string.slice` use zero-based Unicode scalar offsets and return `Option`. The original fixtures were preserved; three additional language fixtures exercise diagnostics, shadowing, and Unicode boundary cases.
- Linux x86-64 verification passed: the original eight demos, all 24 language fixtures, the Rust tests, native and LSP smoke suites, and installed VSIX smoke in desktop VS Code 1.99.3. The Windows MSVC target check passed from Linux; native Windows and hosted CI were not run.
