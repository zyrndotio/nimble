# Changelog

All notable Nimble changes are recorded here. There are no published releases yet; entries remain under `Unreleased` until the project owner approves a versioned release.

## Unreleased

### Added

- Added a configurable VM console-output byte limit (default 1 MiB); rejected writes produce a source-located runtime error without appending partial output.
- Added a configurable total active frame-slot limit (default 1,048,576 register, local, and parameter slots), enforced before frame allocation and call-argument cloning.
- Added module-level `state` and `derive` declarations, explicit dependency lists, lazy derived-value caching, and transitive invalidation through `update`.
- Added verified calls from derived computations to user functions proven pure by semantic analysis and independently checked by IR and bytecode validators.
- Added example programs for graph updates and pure helper composition in derives.
- Added `nimble help` as an alias for `--help`, with CLI integration coverage for tokens, help, and version commands.

### Changed

- Completed Phase 5.4 ownership analysis for `each` loop back edges, zero-iteration paths, and projected global borrow rejection; the 32-test ownership suite passes.

### Fixed

- Corrected IR lowering of the valid minimum signed 64-bit integer literal so it is represented directly instead of triggering a runtime negation overflow. Added regression coverage for the minimum literal and overflow behavior of all signed integer arithmetic operators.

### Known limitations

- Nimble project/package management, multi-file module loading, a broad standard library, FFI, native code generation, installers, and non-Linux platform CI are not implemented or verified. See [the project audit](docs/NIMBLE_PROJECT_AUDIT.md).
