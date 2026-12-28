//! Nimble compiler front end: source -> tokens -> AST -> semantic analysis.
pub mod ast;
pub mod bytecode;
pub mod diagnostic;
pub mod ir;
pub mod lexer;
pub mod ownership;
pub mod parser;
pub mod semantic;
pub mod token;
mod validate;
pub mod vm;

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

/// Parse and type-check a source file, returning checker-produced semantic facts
/// for compiler passes that need resolved types and declarations.
pub fn analyze_with_info(
    source: &str,
) -> Result<(ast::Program, semantic::AnalysisInfo), Vec<Diagnostic>> {
    let program = parse(source)?;
    let (errors, info) = semantic::analyze_with_info(&program);
    if errors.is_empty() {
        Ok((program, info))
    } else {
        Err(errors)
    }
}

/// Run the checked frontend, IR lowering, and bytecode generation pipeline.
pub fn compile_bytecode(source: &str) -> Result<bytecode::Module, Vec<Diagnostic>> {
    let (program, info) = analyze_with_info(source)?;
    let ir = ir::lower(&program, &info)?;
    bytecode::generate(&ir)
}

fn parse(source: &str) -> Result<ast::Program, Vec<Diagnostic>> {
    let tokens = lexer::lex(source).map_err(|e| vec![e])?;
    parser::parse(source, tokens)
}
