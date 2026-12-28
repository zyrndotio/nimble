//! Nimble compiler front end: source -> tokens -> AST -> semantic analysis.
pub mod ast;
pub mod diagnostic;
pub mod lexer;
pub mod parser;
pub mod semantic;
pub mod token;
mod validate;

use diagnostic::Diagnostic;

/// Lex, parse and structurally validate one source file, without resolving names
/// or checking types. Use [`analyze`] to validate a program.
pub fn check(source: &str) -> Result<ast::Program, Vec<Diagnostic>> {
    let program = parse(source)?;
    let errors = validate::validate(&program);
    if errors.is_empty() {
        Ok(program)
    } else {
        Err(errors)
    }
}

/// Lex, parse, resolve names and type check one source file.
pub fn analyze(source: &str) -> Result<ast::Program, Vec<Diagnostic>> {
    let program = parse(source)?;
    let errors = semantic::analyze(&program);
    if errors.is_empty() {
        Ok(program)
    } else {
        Err(errors)
    }
}

fn parse(source: &str) -> Result<ast::Program, Vec<Diagnostic>> {
    let tokens = lexer::lex(source).map_err(|e| vec![e])?;
    parser::parse(source, tokens)
}
