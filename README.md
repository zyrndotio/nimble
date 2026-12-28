# Nimble

Phases 1 and 2: compiler front end and semantic analysis. Requires Rust 1.75+; no third-party crates.

```bash
cargo test
cargo run -p nimble-cli -- check examples/hello.nimble
cargo install --path crates/nimble-cli   # then: nimble check hello.nimble
```

`nimble check` parses, resolves names and type checks. It does not yet check
ownership or borrowing. Type and conversion rules: `docs/phase2-semantics.md`.

Layout: `crates/nimble-compiler` (lexer, parser, AST,
semantic analysis, diagnostics) and
`crates/nimble-cli` (the `nimble` binary). Grammar rules: `docs/phase1-grammar.md`.
