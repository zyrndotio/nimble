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
cargo install --path crates/nimble-cli   # then: nimble check examples/hello.nimble
```

`nimble check` parses, resolves names and type checks. `nimble ir` prints
validated typed IR. `nimble bytecode` prints verified bytecode, and `nimble run`
executes it in the Nimble VM. The ownership pass enforces the current Copy/move
rules, tracks partial moves of named struct fields, and checks lexical
shared/exclusive loans with control-flow-aware last-use expiration and lexical
escape checks. Its limitations are documented in
[Phase 5 ownership](docs/phase5-ownership.md).
The VM caps accumulated `console.write` output at 1 MiB by default; embedders can
set `vm::Config::max_output_bytes`. This does not bound heap allocation or make
the VM a general-purpose sandbox; see [Phase 4](docs/phase4-bytecode.md).
Use `nimble help` or `nimble --help` to list implemented commands, `nimble --version`
to print the CLI version, and `nimble tokens examples/hello.nimble` to inspect
the token stream.
Mutable struct fields and list/array elements can be assigned through the
validated IR, bytecode, and VM pipeline. Map index assignment remains rejected.
The Phase 6 ROP foundation adds module-level `state` and `derive` declarations,
explicit `depends (...)` lists, lazy derived-value caching, and transitive cache
invalidation via `update`. Phase 7 allows derivations to call user functions
only when the compiler and independent IR/bytecode verifiers prove them pure.
Run `examples/rop.nimble` and `examples/rop_helpers.nimble` to see both paths.
Automatic dependency inference and asynchronous execution remain future work.
See [the Phase 6/7 design and limitations](docs/phase6-rop.md) and
[Phase 4 architecture](docs/phase4-bytecode.md) for VM scope.
The current implementation audit and Phase 5.4 status are in
[the project audit](docs/NIMBLE_PROJECT_AUDIT.md); the prior Phase 5.4 report is
retained as a historical snapshot. See the [changelog](CHANGELOG.md) for the
current unreleased work and the [first-release roadmap](docs/roadmap.md) for
sequenced implementation and verification gates.
Type and conversion rules:
`docs/phase2-semantics.md`.

Layout: `crates/nimble-compiler` (lexer, parser, AST,
semantic analysis, diagnostics) and
`crates/nimble-cli` (the `nimble` binary). Grammar rules: `docs/phase1-grammar.md`.
