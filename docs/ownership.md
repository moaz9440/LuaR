# Ownership and borrowing

Numbers, booleans, characters, shared references, and eligible built-in tuples/arrays copy. Strings, user-declared aggregates and collection owners move when used by value. Formatting via `print` uses shared borrowing. Values are cleaned up by Rust drop semantics, without a tracing collector or implicit reference counting. `core.box(value)` creates an owned heap allocation, and `core.drop(value)` consumes and releases the owner.

The generated safe Rust binds mutable locals with `let mut` and immutable locals with `let`. Rust enforces moves, partial moves, exclusive mutation, aliasing, use after move, and reference lifetime rules. Lexical block scope, non-lexical borrows, and reborrowing follow Rust rules enforced on the generated program. Labeled lifetimes like `fn choose(a: &[a] string, b: &string) -> &[a] string` disambiguate which input a returned borrow can reference. Try `examples/06_ownership.fail.luar`, `examples/07_borrowing.fail.luar`, and `tests/lifetime.fail.luar` for negative examples.

This implementation emits `#![forbid(unsafe_code)]`; it deliberately provides no raw pointer operations, `unsafe` escape, arena/custom allocator implementation, or C FFI. This repository provides regression evidence, not a proof of compiler correctness or an independent runtime security audit.
