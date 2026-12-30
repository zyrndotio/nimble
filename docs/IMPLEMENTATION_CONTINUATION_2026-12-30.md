# Nimble implementation continuation record — 2026-12-30

## Completed milestones

The VM now caps cumulative `console.write` output through `Config::max_output_bytes` (default 1,048,576 UTF-8 bytes). Formatting appends incrementally; a write that exceeds the remaining budget fails with a source-located error and does not retain partial output.

The VM also caps combined live register, local, and parameter slots across active call frames through `Config::max_total_frame_slots` (default 1,048,576 slots). It checks the budget before allocating frame vectors or cloning call arguments, tracks reservations through frame returns, and restores accounting across nested VM executions and errors.

The changes, tests, and documentation are committed directly to the existing `main` branch. The output-limit commit is `e9e322c` (`feat(vm): bound console output`); the frame-slot change is the subsequent commit in this session. No other branch was created.

## Files changed

| File | Update |
|---|---|
| `crates/nimble-compiler/src/vm.rs` | Bounded incremental output formatting and active frame-slot accounting/configuration. |
| `crates/nimble-compiler/tests/phase4.rs` | Output-budget and frame-slot-budget regression tests. |
| `README.md`, `CHANGELOG.md` | User-facing runtime limits and unreleased notes. |
| `docs/phase4-bytecode.md`, `docs/roadmap.md` | Runtime limits, accurate safety boundaries, and milestone evidence. |
| `docs/NIMBLE_PROJECT_AUDIT.md` | Dated implementation evidence and remaining limits. |
| `docs/IMPLEMENTATION_CONTINUATION_2026-12-30.md` | This continuation record. |

## Verification

`cargo fmt --all -- --check`, `cargo test --workspace` (133 tests), and `cargo clippy --workspace --all-targets -- -D warnings` passed. All 18 examples were smoke-checked: 12 expected-valid examples passed, six intentional negative examples were rejected, and the hello/ROP/ROP-helper CLI runs produced `Hello, Nimble!`, `2244`, and `79`.

## Boundaries and remaining work

These limits constrain console output and active frame-slot vector counts only. They do not bound aggregate value sizes, all heap allocation or cloning, source/module size, collection sizes, or all host work; Nimble is not thereby a general-purpose sandbox. The project remains an early single-file compiler/VM prototype, not a stable 1.0 toolchain. Multi-file module loading, broad standard library, native/Wasm backends, FFI, package management, cross-platform verification, licensing/release policy, installers, and complete stable-release documentation remain unfinished. The audit and roadmap describe the known boundaries.

## Next recommended work

1. Audit aggregate-value copying, global/graph storage, output/error paths, and compiler input sizes for additional bounded-resource gaps; document which limits are configurable versus absent.
2. Add malformed/adversarial bytecode and source fuzz targets using a maintained fuzzing toolchain, and run sustained tests before making any sandbox claim.
3. Build a conformance map and cross-pipeline tests for each advertised syntax feature from parser through VM.
4. Implement and test multi-file module loading before introducing manifests or package-management commands.
5. Obtain the project owner's license decision before adding license metadata or preparing a public distribution.

## Source-audit follow-up — bytecode fixed-array invariant

The bytecode verifier previously checked the element types of `MakeList` instructions used to produce `Array<T, N>`, but did not check that the number of elements equaled `N`. Because bytecode modules are public input to `bytecode::validate` and `Vm::new` validates before execution, malformed bytecode could construct an array whose runtime length contradicted its declared type. `verify_operation_types` now compares the encoded element count with the declared fixed length and reports a validation diagnostic on either underflow or overflow.

Regression coverage is in `crates/nimble-compiler/tests/phase4.rs::bytecode_verifier_rejects_fixed_array_construction_with_wrong_length`: a valid two-element array passes, while modified bytecode with one or three elements is rejected. No dependency or language syntax changed.

Verification after this change: `cargo fmt --all -- --check`, `cargo test --workspace` (134 tests), and `cargo clippy --workspace --all-targets -- -D warnings` passed. All 18 examples retained their expected check result (12 accepted, six intentional negative examples rejected); VM runs printed `Hello, Nimble!`, `2244`, and `79` for hello, ROP, and ROP-helper examples.

## Remaining source-audit priorities

The broader audit is scoped rather than exhaustive. Next bounded fixes should address the public parser's panic on empty/EOF-less token vectors; the confirmed IR terminator operand definite-initialization gap; and the ownership summary mismatch for unreachable `give` statements inside statically false loops. Also prioritize bytecode struct-field uniqueness and function parameter/local/return metadata validation, and interpolation scanning across quoted characters/comments. The VM's deeply nested acyclic derived-graph reads need a stack-safety/resource analysis. Keep the intended empty-enum and postfix-`?` policies explicit rather than silently changing them. ROP dependency lookup and purity fixed-point scaling, minimum Rust version/CI coverage, fuzzing, and broader heap/input limits remain separate debt; none was resolved by this verifier fix.
