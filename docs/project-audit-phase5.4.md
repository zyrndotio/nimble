# Nimble project audit and Phase 5.4 status — historical snapshot

> This audit records the repository at `99587e9` and is retained for history.
> Its statements that Phase 5.4 is unverified and Phase 6 is not implemented
> have been superseded. The current source, tests, and release-readiness review
> are tracked in [the current project audit](NIMBLE_PROJECT_AUDIT.md).

## Current status

Nimble has a working compiler pipeline in the repository: source is lexed, parsed, semantically checked, checked for ownership, lowered to typed IR, translated to verified bytecode, and executed by a custom VM. The current implementation is a useful language prototype, not yet a complete general-purpose language. Relationship-Oriented Programming remains a stated goal; dependency tracking and reactive recomputation are not implemented.

The repository has substantial Phase 5 ownership work, including moves, partial struct-field moves, lexical loans, liveness analysis, branch joins, and `while` back-edge analysis. Phase 5.4 is not declared complete here. The user requested that tests and publication be skipped, so this update was not compiled or tested. A new each-loop fixed-point path and global-projection borrow checks need normal verification before Phase 5 can be closed.

The audit started from `main` at `99587e9` (`Update: projected mutation and storage support`). The working copy began clean. No commit or push was made.

## Architecture

The workspace is a small Cargo workspace with `nimble-compiler` and `nimble-cli` (`Cargo.toml`). The CLI in `crates/nimble-cli/src/main.rs` supports `tokens`, `ast`, `check`, `ir`, `bytecode`, `run`, and `--version`. It returns distinct status codes for program errors and usage or I/O errors.

The compiler crate separates the lexer, parser, AST, semantic analysis, ownership analysis, IR, bytecode, and VM into modules under `crates/nimble-compiler/src/`. Semantic analysis returns resolved identifiers, expression types, function signatures, globals, and type shapes. It invokes `ownership::analyze` only after semantic errors are absent (`src/semantic/mod.rs`). IR lowering consumes that analysis snapshot. The IR and bytecode layers each validate their own structural and type invariants. `src/vm.rs` executes the bytecode.

Tests are organized as frontend, semantic, IR, phase 4, ownership, and CLI integration suites under `crates/*/tests/`. Examples cover arithmetic, control flow, recursion, IR, ownership, references, and projected mutation. This audit read those files but did not execute the suites.

## Phase status

| Area | Source-inspected status |
|---|---|
| Phases 1–2 | Lexer, parser, AST, name resolution, and static type checking exist. Grammar and semantic rules are documented. The language supports functions, generics, structs, enums, collections, references, interpolation, branches, and loops in the documented subset. |
| Phase 3 | Typed IR, lowering, validation, and control-flow checks exist. Recent code supports projected mutation through typed `StorePlace` operations. The phase 3 documentation was stale about field/index assignment and has been corrected in this update. |
| Phase 4 | Deterministic in-memory bytecode generation and verification exist. The VM supports recursive calls, runtime values, branches, collection iteration, configurable instruction fuel, maximum call depth, and source-located runtime errors. There is no persisted bytecode format or native backend. |
| Phase 5.1–5.3 | The ownership pass implements Copy/move rules, partial struct-field moves, mutable/shared loans, reinitialization, lexical escape checks, reference-return summaries, branch joins, and liveness-based loan expiration. Existing documentation describes important unsupported cases. |
| Phase 5.4 | The repository has no explicit Phase 5.4 checklist or completion record. This update addresses two source-inspected gaps, but does not establish completion because verification was skipped and the full edge-case matrix remains to be checked. |
| Phase 6 | Not implemented. The VM documentation explicitly assigns the Relationship-Oriented Programming runtime to Phase 6. |

## Phase 5.4 findings and changes

`crates/nimble-compiler/src/ownership.rs` is the central ownership implementation. Branches clone and join state. Both loop forms evaluate state transfers to a fixed point, and reference liveness is computed backward over branches and loops. Partial moves are tracked for named struct fields; dynamic collection indexes remain collection-wide ownership places.

Two gaps were addressed in this update:

1. `Stmt::Each` previously analyzed its body once and joined with the zero-iteration state. A move or loan from one iteration could therefore be absent when checking the next iteration. The checker now repeats the transfer over a back edge until state convergence, while retaining the zero-iteration path. A body that always returns does not contribute a back edge. Regression cases were added to `tests/ownership.rs`.
2. Borrowing a global was rejected when the operand was a direct global name, but the field/index projection path could bypass that rejection. A helper now walks projected places to their root and rejects shared or mutable borrows rooted in a global. Regression cases cover projected shared and mutable borrows.

These code changes and their tests remain unverified because test execution was explicitly skipped. The current suite should be run before declaring Phase 5 complete. The repository already contains broad ownership tests for moves, loans, returns, branch joins, loops, partial fields, and mutation, but there is no single Phase 5.4 acceptance checklist tying those behaviors to completion.

## Current limitations and technical debt

The project documents deliberate ownership boundaries in `docs/phase5-ownership.md`: references cannot be stored in aggregates, collections, or globals; direct reference-return summaries cover one identifiable reference parameter; enum payloads and dynamic indexes do not support partial moves; map index assignment is rejected; locals require initializers; and Nimble-level destructors or deterministic cleanup are not specified. The VM does not implement borrow checking and should only receive source that passed the compiler pipeline.

The language specification is still provisional. `docs/phase1-grammar.md` lists unresolved questions such as range endpoint behavior, module-level mutable values, and import conventions. `docs/phase2-semantics.md` describes a single-source-file compiler with only `standard.console` as a standard module. There is no package/dependency manager, mature standard library, multi-file module system, native backend, bytecode loader, optimizer, or relationship runtime. The public-release objective therefore remains future work.

The README describes ROP as Nimble's foundation, while also stating that relationship behavior is not implemented. Documentation should continue to distinguish the design goal from shipped behavior.

## Phase 6 design requirements

Phase 6 should begin with a language and runtime design document before syntax or runtime changes. It should specify what values are nodes in the dependency graph, how relationships are created and owned, when dependencies are registered, what counts as a change, how invalidation propagates, and when recomputation occurs. It should define observable behavior for cycles, errors, side effects, and repeated updates.

The execution model must be deterministic and integrate with typed IR, bytecode verification, and the VM. The design needs rules for stale-value prevention, recomputation caching, graph mutation, cleanup, and interactions with the ownership model. Syntax should be selected only after reviewing the existing grammar and AST. Relationship-Oriented Programming should have semantics beyond renaming callbacks or observers.

## Recommended sequence

1. Run `cargo fmt --all -- --check`, `cargo test`, `cargo clippy --workspace --all-targets -- -D warnings`, and `git diff --check`. Fix any resulting issue and run the example CLI pipeline listed in the project brief.
2. Review the added each-loop and projected-global regression cases. Expand coverage for nested loop exits, loans created or reassigned across iterations, early returns, and field/index projections rooted in globals.
3. Record Phase 5.4 acceptance criteria in `docs/phase5-ownership.md`. Close Phase 5 only after the suite and examples pass and all documented unsupported cases are diagnosed consistently.
4. Write a Phase 6 design specification covering graph representation, relationship lifetime, change detection, invalidation, recomputation, cycle behavior, determinism, and ownership interactions.
5. Implement the Phase 6 runtime incrementally through IR, bytecode, verifier, and VM changes. Add tests and examples at each layer before designing public syntax around the established semantics.
6. After the core language and runtime stabilize, prioritize multi-file modules, standard-library growth, package management, user-facing diagnostics, installation, and release packaging.
