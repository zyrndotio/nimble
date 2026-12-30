# Roadmap to a verifiable first stable release

This roadmap translates the attached master completion directive into staged work without weakening its acceptance criteria. It is an execution plan, not a claim that the listed capabilities already exist. A milestone is complete only when the behavior is implemented, tested, documented, and its platform or distribution evidence is available.

## Verified starting point

The current project is a Rust 2021 compiler and custom VM with a partial Nimble language. Phases 5.4 ownership analysis, Phase 6 static Relationship-Oriented Programming graph behavior, and Phase 7 pure helper calls in derives are present. The CLI provides `check`, `tokens`, `ast`, `ir`, `bytecode`, `run`, `help`/`--help`, and `--version`; integration tests cover tokens, both help forms, version output, and existing compiler/VM commands. The workspace has Linux CI only. There is no Nimble manifest/package manager, multi-file loader, broad standard library, FFI, native backend, installer, or verified non-Linux platform support. See the [project audit](NIMBLE_PROJECT_AUDIT.md) for evidence and boundaries.

## Sequenced milestones

| Order | Milestone | Status | Exit evidence |
|---|---|---|---|
| 0 | Audit the repository and establish truthful project status. | Complete for the Phase 7 baseline; continue to maintain. | Source-based audit, test/CI evidence, known limitations, and historical reports clearly labeled. |
| 1 | Strengthen CLI usability and regression coverage. | Complete for the current command set. | `help` and `--help` print identical usage successfully; `--version` reports the package version; `tokens` output and the primary CLI workflows are covered by integration tests; errors preserve documented exit codes. |
| 2 | Close correctness and runtime-safety gaps. | In progress. | Minimum signed-integer lowering is corrected, and regression tests cover that value plus overflow for add, subtract, multiply, divide, remainder, and negation. VM console output now has a configurable UTF-8 byte cap (default 1 MiB), with tests for exact limits, over-limit writes, atomic output, and UTF-8 accounting. Heap allocation, collection/source size, and other host work remain unbounded; fuzzing and sandbox claims require actual evidence. |
| 3 | Stabilize language semantics and module behavior. | Not started. | Publish a source-of-truth specification and conformance map across lexer, parser, semantic analysis, ownership, IR, bytecode, and VM. Resolve provisional decisions through evidence and owner-approved language choices. Implement and test multi-file imports, visibility, initialization, cycles, and diagnostics before claiming a general module system. |
| 4 | Establish supported-platform evidence. | Not started. | Select target triples and test actual build, tests, and representative CLI examples for macOS ARM64/x86-64, Windows x86-64/ARM64, and Linux x86-64/ARM64. CI configuration alone or cross-compilation alone does not establish support. |
| 5 | Build a useful standard library. | Not started. | Audit needs and API semantics; implement a small cohesive set with tests and documentation rather than placeholder modules. Keep OS-dependent behavior portable or explicitly platform-scoped. |
| 6 | Establish interoperability foundations. | Not started. | Design an ABI and safety boundary, then treat C, C++, Rust, Swift, Python, and JavaScript/TypeScript as separate integrations with their own implementation, tests, supported-platform statements, and examples. Do not imply broad FFI from one binding. |
| 7 | Implement modules, project manifests, and dependency management. | Not started. | Define a documented manifest and lockfile; load and compile modules; resolve and validate dependency versions; test reproducible local dependency workflows. Do not expose placeholder `add`, `install`, or `update` commands. |
| 8 | Deliver installation and release distribution. | Blocked on foundational work and owner decisions. | Owner selects licensing terms; supported targets are verified; produce versioned artifacts/installers with checksums; test install, upgrade, and uninstall on clean environments; automate release preparation without claiming signing/notarization unless verified. |
| 9 | Complete stable-release documentation and acceptance review. | Ongoing. | Maintain getting-started, language/CLI/stdlib/module/FFI/platform/install/release guides and runnable examples; pass every compiler, language, runtime, platform, distribution, and developer-experience criterion in the master directive before recommending 1.0. |

The order follows the directive's stated priorities: correctness and safety first, then semantics and compiler integrity, followed by platform support, standard library, interoperability, package management, installation, and release work. Cross-cutting documentation, tests, and audit updates are required throughout rather than deferred to the end.

## Decisions and release gates

The project owner must select or confirm a license before a `LICENSE` file or public release is added; no license terms are assumed here. Provisional language decisions must be resolved against implementation and accepted design, not chosen silently to make a milestone appear complete. A stable release remains blocked until modules, standard-library APIs, resource behavior, platform support, installation, and release artifacts meet the master directive's acceptance criteria. The current recommendation remains development-only; the roadmap itself does not raise that status.
