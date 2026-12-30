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
