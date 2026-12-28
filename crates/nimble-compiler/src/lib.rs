//! Nimble compiler front end (Phase 1): source -> tokens -> AST -> structural checks.
pub mod ast;
pub mod diagnostic;
pub mod lexer;
pub mod parser;
pub mod token;
mod validate;

use diagnostic::Diagnostic;

/// Lex, parse and structurally validate one source file.
/// Name resolution and type checking are Phase 2 and are NOT performed.
pub fn check(source: &str) -> Result<ast::Program, Vec<Diagnostic>> {
    let tokens = lexer::lex(source).map_err(|e| vec![e])?;
    let program = parser::parse(source, tokens)?;
    let errors = validate::validate(&program);
    if errors.is_empty() {
        Ok(program)
    } else {
        Err(errors)
    }
}
