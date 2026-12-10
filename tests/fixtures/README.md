# Test fixtures

- `xstore_upstream.rs`: `crates/larp-hle/src/modules/xstore.rs` from larp (larpcity/larp), unmodified.
- `xstore_patched_crlf.rs`: the same file with the add-on fix applied by hand, saved with Windows (CRLF) line endings.

Both come from larp, which is licensed under GPL-3.0-or-later. They are only used by `cargo test`.
