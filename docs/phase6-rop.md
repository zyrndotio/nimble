# Phase 6: Relationship-Oriented Programming foundation

## Purpose and status

Phase 6 introduces a small, statically declared relationship graph into Nimble itself. A graph-managed source cell owns mutable source data; a derived cell owns a cached value computed from declared graph dependencies. Source changes invalidate derived cells transitively, and dirty cells are recomputed synchronously and lazily on read.

This is an incremental language/runtime foundation, not the complete future of ROP. The first version deliberately uses **explicit dependencies only**. It does not infer dependencies from runtime reads. This keeps dependencies visible to the programmer and checkable by the compiler and bytecode verifier while preserving deterministic graph identity and avoiding hidden runtime edge changes.

At the uploaded archive's baseline, Nimble had no ROP syntax, graph metadata, dependency tracking, cache invalidation, or relationship runtime. This document records the implemented Phase 6 foundation and Phase 7 pure-helper extension, grounded in the existing lexer/parser, semantic checker, typed IR, bytecode verifier, VM, and Phase 5 ownership restrictions.

## Core concepts

- **Source cell (`state`):** A module-level, graph-owned mutable value. It has a stable node ID and an initializer. `update` is the only way to change it.
- **Derived cell (`derive`):** A module-level, graph-owned value with a declared result type and a pure expression. It has a cache that starts dirty.
- **Dependency:** A declared directed edge from a derived cell to a source or derived cell that its expression may read. Dependencies are resolved to node IDs, not runtime name strings.
- **Invalidation:** Marking every transitive dependent of an updated source cell dirty. Invalidation never computes a value.
- **Recomputation:** Synchronously evaluating a dirty derived cell when it is read, caching a successful owned result, and returning a copy under Nimble's existing value semantics.
- **Graph instance:** The per-`Vm` arena of source values, derived caches, dependency edges, and dirty flags. It persists across executions on the same VM and is fresh for a new VM.

A relationship is a graph edge plus a derived cell. It is not a Nimble `&T` or `&mut T` reference. Graph IDs do not denote stack locations or source spans.

## Implemented source syntax

Add two module-level declarations and one statement. Declarations follow the existing `module` header and `use` imports; statements remain newline-terminated and semicolon-free.

```nimble
module Cart

state unit_price: Integer = 10
state quantity: Integer = 2

derive subtotal: Integer depends (unit_price, quantity) = unit_price * quantity
derive total: Integer depends (subtotal, tax) = subtotal + tax
state tax: Integer = 1

fn main() {
    console.write(total)
    update unit_price = 12
    console.write(total)
}
```

Grammar:

```text
state_decl   := "state" IDENT ":" Type "=" Expr
derive_decl  := "derive" IDENT ":" Type "depends" "(" [ident_list] ")" "=" Expr
update_stmt  := "update" IDENT "=" Expr
ident_list   := IDENT { "," IDENT } [","]
```

`depends ()` is permitted for a derived constant with no graph inputs. The dependency list is mandatory for every derived declaration; there is no implicit or inferred mode. `state`, `derive`, `depends`, and `update` are lexer keywords but remain accepted as names in identifier/expression positions. In a block, `update` followed by a same-line identifier is parsed as an update statement; calls such as `update(value)` remain ordinary calls. No new punctuation is needed.

Graph declarations share the existing module namespace with functions, types, and ordinary globals. They are visible independent of declaration order. `state` and `derive` require explicit type annotations. State initializers are restricted to literal constants represented by the current IR/bytecode constant model. A state cannot be initialized by calling a function or reading another graph cell.

An update targets exactly one `state` name, never a derived cell, ordinary global, field, or collection projection. Ordinary assignment to any graph cell is rejected. This creates one explicit, auditable mutation boundary.

## Static dependency and type rules

The compiler assigns deterministic node IDs in source declaration order. Each derived expression may directly read only graph cells listed in its `depends (...)` clause. Listing an unused dependency is allowed and conservatively causes extra invalidation. Reading an undeclared dependency is a compile-time error. Duplicate dependency names, missing names, non-node names, and explicit dependency cycles are compile-time errors with source spans.

A dependency on another derived cell is direct; transitive dependencies remain represented by that cell's own edges. For example, `total → subtotal` and `subtotal → unit_price` are separate edges. The compiler verifies the expression's type against the declared result type and verifies every dependency is a graph node.

### Phase 7: verified pure helpers

A derived expression may call a user function only when the semantic checker
proves that function pure. The proof follows user-function calls to a fixed
point, so wrappers around effectful functions remain impure. Pure recursive call
cycles are allowed when none of their members has a direct effect. Direct graph
reads stay in the derive expression and must match its declared dependency list.

Helpers must be graph-free and may not read mutable ordinary globals, write
state, borrow or use references, call builtins (including I/O), or call an
unproven helper. The source checker also rejects assignment statements in
helpers, even when the assignment only changes a local. IR and bytecode each run
their own fixed-point effect analysis; neither trusts source-level purity
metadata. This prevents malformed intermediate code from making a derive
computation call an effectful function. Helper execution uses ordinary VM
frames and shares the normal instruction fuel budget.

Derived expressions still use explicit dependencies. They may also use literals,
immutable local values, graph reads, immutable ordinary globals, and the existing
pure expression operators/constructors supported by IR. Helpers follow the
stricter policy above and cannot read ordinary globals. Update right-hand sides
use normal expression checking and are evaluated before the state cell changes.

## Runtime graph, update, and invalidation

The bytecode module carries graph schema metadata: node ID, name, type, kind, initializer or derived computation function, declared dependency IDs, and source span. `Vm` constructs an owned graph arena from this metadata. State values and cached derived values are owned `Value`s; graph edges contain stable IDs only. No graph node retains a frame reference or a projection into an aggregate.

Reading a state returns its current owned value. Reading a clean derived cell returns its cached value. Reading a dirty derived cell evaluates its synthetic zero-argument function synchronously through the existing VM/bytecode path, caches the result only on success, clears its dirty flag, and returns the value. A dirty cell's previous cache is never observable.

For `update x = expression`:

1. Evaluate the right-hand expression once before changing graph state.
2. Determine the full transitive dependent set and charge graph traversal to the VM fuel budget.
3. If the traversal cannot complete within the remaining fuel, do not commit the update.
4. Commit the owned value to source cell `x` (including when equal to the old value).
5. Mark the dependent derived cells dirty; do not recompute eagerly.

Multiple updates before a read coalesce as dirty state; the next read sees the latest source values. Repeated reads without an intervening update reuse the clean cache. Invalidations and dependency lists use ascending node ID for deterministic bookkeeping. Recompute order is synchronous depth-first and follows the existing left-to-right expression evaluation order; reading a dirty derived dependency recomputes it before its consumer continues.

A runtime active-node stack detects a repeated derived node and returns a path-oriented cycle error rather than recursing indefinitely. Semantic analysis rejects cycles in declared edges earlier; the runtime check remains defense in depth for malformed bytecode or future graph extensions. A computation failure propagates with the requesting/failing instruction span, leaves the node dirty, and never falls back to a stale cache. Because derived expressions are read-only, failed recomputation cannot leave graph writes to roll back.

Each bytecode instruction consumes the existing VM fuel. Each dependency edge traversed for invalidation also consumes fuel. The static graph is finite; computation itself continues to use ordinary bytecode and the same VM fuel. The first version is synchronous and has no background scheduler.

## Ownership, borrowing, and lifetime

Graph cells are owned by the VM graph and live until that VM is dropped. They are not addressable as ordinary places and cannot be borrowed with `&` or `&mut`. Updates copy/transfer ordinary Nimble values according to the language's existing ownership checks, but the graph stores an owned runtime value; derived results are returned by value.

This preserves Phase 5 restrictions: references are frame-scoped, cannot be stored in globals or aggregates, and do not represent persistent graph identity. Ordinary `var` locals/globals and mutable references continue to work for ordinary Nimble code; they do not automatically become dependencies. A mutable ordinary global cannot be read by a derivation because it would bypass graph invalidation. Fine-grained dependencies on mutable fields, array/list elements, maps, and aliases are deferred.

The VM itself does not enforce source-language borrowing. Therefore the design never exposes a graph cell through a bytecode storage place or ordinary reference instruction; `GraphRead` returns an owned value, and `GraphUpdate` is the sole graph mutation operation.

## Compiler and runtime integration

### Lexer, parser, and AST

Add keyword tokens for `state`, `derive`, `depends`, and `update`. Add `StateDecl` and `DerivedDecl` item forms, including spans for names, dependency entries, and expressions. Add `Update` to statement syntax. Preserve module/import ordering, newline rules, list parsing, nesting limits, and error recovery. No new semicolon or operator is introduced.

### Declaration collection and semantic analysis

Collect graph names and IDs with all other module names before checking expressions. Extend the module namespace and semantic snapshot with graph kind, ID, type, explicit dependency IDs, initializer/computation expression, and source spans. Check type annotations, constant-only source initializers, duplicate/unresolved/non-node dependencies, direct graph reads against the declared dependency set, pure-helper eligibility, update target kind, and update value type. Propagate direct effects through user-call edges to a fixed point and reject every derived call that does not target a proven-pure helper. Detect declared dependency cycles with deterministic graph traversal. Keep ordinary global initializer cycle checks separate.

### Typed IR and lowering

Extend `ir::Module` with typed graph-node declarations. A derived declaration lowers to a synthetic zero-argument IR function using the existing function/block/value model; it captures no Nimble references or locals. Graph reads lower to `GraphRead { node_id }` producing an SSA value of the node type. Updates lower to `GraphUpdate { node_id, value }`, a Unit/no-result effect operation. State initializer constants and explicit dependency IDs remain in module metadata.

The IR validator checks unique IDs/names, type validity, constant initializers, source-vs-derived operation roles, graph-read IDs/types, derived function references and signatures, dependency IDs/cycles, update operand types, and result/effect conventions. A separate fixed-point analysis rejects derived compute calls to impure helpers and direct calls to synthetic derive functions from ordinary IR. It continues to validate ordinary operands, initialization, dominance, places, and control flow.

### Bytecode and verifier

Add corresponding graph metadata and explicit `GraphRead`/`GraphUpdate` bytecode instructions. The generator only accepts validated IR, emits those instructions explicitly, and preserves source spans. The independent bytecode validator checks metadata, IDs, types, dependency references/cycles, compute function signatures and graph operation targets/types. Its own fixed-point analysis rejects derived compute calls to impure helpers and calls to synthetic derive functions from ordinary bytecode. Graph reads participate in destination/register typing; updates participate in operand validation and mutation-role checks. Hand-built bytecode must receive the same checks. There is no persisted bytecode ABI in this phase.

### VM

`Vm` owns graph state separately from ordinary globals. Graph reads use the dirty/cache state and invoke derived computation functions through the existing bytecode execution path; they do not introduce a second expression evaluator. Graph updates commit source values and invalidate reverse dependents. The active graph-node stack is VM-owned so nested graph reads share cycle state. A verified pure helper runs through the same normal frame path and cannot mutate graph state, perform I/O, or read undeclared graph inputs. Graph traversal and instruction work share the existing fuel budget; graph invalidation is planned before commit so fuel exhaustion cannot partially update graph state.

## Tests and validation

The Phase 6/7 integration target has 9 passing tests. It covers stable graph IDs, graph operations, malformed graph metadata, invalid dependency/effect/type/update cases, and function-name compatibility. It also covers the ROP example (`2244`), shared dependency chains (`517`), VM persistence (`23`), pure-helper recomputation (`79`), transitive effect rejection, and independent IR/bytecode rejection of an injected I/O call. Five VM-internal tests cover transitive invalidation and caching, cycle-path detection, failed recomputation, fuel exhaustion without partial update commit, and per-VM isolation.

The full workspace suite passes 124 tests across the CLI (10), VM library (5), frontend (18), IR (9), ownership (32), Phase 4 (13), Phase 6/7 (9), and semantic (28) targets. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `git diff --check` pass. CLI check/IR/bytecode/run succeeds for `examples/hello.nimble` and `examples/rop.nimble`; the pure-helper example also checks and runs successfully.

## Explicit limitations and future work

The implementation excludes inferred/dynamic dependencies, cross-module relationships, dynamic node creation/disposal, user-visible relationship handles, asynchronous/eager scheduling, observers/events, catchable relationship errors, stale-cache fallback, mutable graph projections, per-element dependencies, map writes, and equality-based update suppression. Source-level helper eligibility conservatively rejects assignment statements and reads of ordinary module-level values, including immutable ones. It also does not promise a persisted bytecode format or rollback for effectful derivations (which are not permitted).

Automatic dependency capture and projected mutable state remain separate work. Projected mutable state requires stable path identity, alias treatment, map semantics, and instrumentation of every mutation route before it can safely participate in the graph.

## Recommended next milestone

Phase 7 adds effect-safe pure-function composition while retaining explicit dependency lists. A later milestone can design automatic dependency capture or mutable projections separately because they require runtime dependency semantics and stable alias/path identity.
