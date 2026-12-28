# Nimble

Phase 1: compiler front end. Requires Rust 1.75+; no third-party crates.

```bash
cargo test
cargo run -p nimble-cli -- check examples/hello.nimble
cargo install --path crates/nimble-cli   # then: nimble check hello.nimble
```

`nimble check` lexes, parses and rejects duplicate declaration names.
It does **not** resolve names or check types, so `let x: Integer = "hi"` passes.

Layout: `crates/nimble-compiler` (lexer, parser, AST, diagnostics) and
`crates/nimble-cli` (the `nimble` binary). Grammar rules: `docs/phase1-grammar.md`.
