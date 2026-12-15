# Built-in modules in this preview

Compiled through `runtime/prelude.rs`:

| Module | Implemented surface |
| --- | --- |
| `core` | Globally callable `print`, `assert`, `panic`; namespaced `to_string`, `parse_int`, `box`, `drop` |
| `math` | `PI`, `sqrt`, `sin`, `cos`, `tan`, `floor`, `ceil`, `round`, `abs`, `pow` |
| `string` | `len` (Unicode scalar count), `contains`, `find` (first zero-based scalar index or `None`), `slice` (half-open scalar range, returning `None` for invalid ranges), `upper`, `lower`, `replace`; `..` concatenation is an operator |
| `collections` | `vec`, `push`, `pop`, `len` (slice length), `map`, `map_insert`, `map_get`, `set`, `set_insert`, `set_contains`; types `Vec<T>`, `Map<K,V>`, `Set<T>` |
| `io` | `read_file`, `write_file`, `read_line`; errors returned as strings in `Result` |

This is not a complete standard library. I/O accepts UTF-8 strings and uses the launched process's filesystem privileges. No package sandbox, networking, concurrency, synchronization, OS interface, or FFI module is provided.
