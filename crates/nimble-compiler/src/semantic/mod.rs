//! Phase 2: name resolution and static type checking.
//!
//! `collect` gathers every module-level declaration first, so declaration order
//! does not matter. `check` then walks initializers and function bodies,
//! resolving names through `symbols` and typing expressions with `types`.
//! The rules are documented in `docs/phase2-semantics.md`.
mod builtins;
mod check;
mod collect;
mod symbols;
mod types;

use crate::ast::Program;
use crate::diagnostic::Diagnostic;

const MAX_ERRORS: usize = 100;
/// Expression checking recurses, so it gets its own stack of a known size.
const STACK_BYTES: usize = 32 * 1024 * 1024;

/// Returns every semantic error in source order; empty means the program is valid.
pub fn analyze(program: &Program) -> Vec<Diagnostic> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, || run(program));
        match worker.expect("cannot start the analysis thread").join() {
            Ok(errors) => errors,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

fn run(program: &Program) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let mut env = collect::collect(program, &mut errors);
    check::check_program(program, &mut env, &mut errors);
    errors.sort_by_key(|e| e.span.start);
    errors.truncate(MAX_ERRORS);
    errors
}
