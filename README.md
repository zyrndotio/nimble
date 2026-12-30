# Nimble

Nimble is a statically typed language built around Relationship-Oriented
Programming. The repository contains a compiler front end, semantic analysis,
an initial static ownership and borrowing pass, typed intermediate
representation, deterministic in-memory bytecode generation, and an initial
bytecode virtual machine. Requires Rust 1.75+; no third-party crates.

```bash
cargo test
cargo run -p nimble-cli -- check examples/hello.nimble
cargo run -p nimble-cli -- ir examples/hello.nimble
cargo run -p nimble-cli -- bytecode examples/hello.nimble
cargo run -p nimble-cli -- run examples/hello.nimble
cargo install --path crates/nimble-cli   # then: nimble check hello.nimble
```

`nimble check` parses, resolves names and type checks. `nimble ir` prints
validated typed IR. `nimble bytecode` prints verified bytecode, and `nimble run`
executes it in the Nimble VM. The ownership pass enforces the current Copy/move
rules, tracks partial moves of named struct fields, and checks lexical
shared/exclusive loans with control-flow-aware last-use expiration and lexical
escape checks. Its limitations are documented in
[Phase 5 ownership](docs/phase5-ownership.md).
Mutable struct fields and list/array elements can be assigned through the
validated IR, bytecode, and VM pipeline. Map index assignment remains rejected.
Relationship behavior and asynchronous execution are not implemented. See
[Phase 4 architecture](docs/phase4-bytecode.md) for VM scope and limitations.
The current implementation audit and Phase 5.4 status are in
[the project audit](docs/project-audit-phase5.4.md).
Type and conversion rules:
`docs/phase2-semantics.md`.

Layout: `crates/nimble-compiler` (lexer, parser, AST,
semantic analysis, diagnostics) and
`crates/nimble-cli` (the `nimble` binary). Grammar rules: `docs/phase1-grammar.md`.
