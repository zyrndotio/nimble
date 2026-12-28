use nimble_compiler::{ast::*, check, lexer::lex, token::TokenKind};

fn errors(src: &str) -> Vec<String> {
    check(src)
        .err()
        .unwrap_or_default()
        .into_iter()
        .map(|d| d.message)
        .collect()
}
fn body(src: &str) -> Block {
    let mut program = check(&format!("module t\nfn f() {{\n{src}\n}}\n")).expect("should parse");
    match program.items.remove(0).kind {
        ItemKind::Function(f) => f.body,
        _ => panic!("expected function"),
    }
}
fn assert_error(src: &str, needle: &str) {
    let found = errors(src);
    assert!(
        found.iter().any(|m| m.contains(needle)),
        "{src:?} gave {found:?}"
    );
}

#[test]
fn lexes_the_spec_example() {
    let kinds: Vec<_> = lex("let answer = 42")
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            TokenKind::Let,
            TokenKind::Ident("answer".into()),
            TokenKind::Assign,
            TokenKind::Int(42),
            TokenKind::Eof
        ]
    );
}

#[test]
fn ranges_are_not_floats() {
    let kinds: Vec<_> = lex("1..10 1.5")
        .unwrap()
        .into_iter()
        .map(|t| t.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            TokenKind::Int(1),
            TokenKind::DotDot,
            TokenKind::Int(10),
            TokenKind::Float(1.5),
            TokenKind::Eof
        ]
    );
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    let block = body("let x = 1 + 2 * 3");
    let Stmt::Binding(b) = &block[0] else {
        panic!()
    };
    let ExprKind::Binary {
        op: BinaryOp::Add,
        right,
        ..
    } = &b.value.kind
    else {
        panic!("{b:?}")
    };
    assert!(matches!(
        right.kind,
        ExprKind::Binary {
            op: BinaryOp::Mul,
            ..
        }
    ));
}

#[test]
fn a_leading_star_starts_a_new_statement() {
    assert_eq!(body("let a = b\n*c = 1").len(), 2);
}

#[test]
fn lines_continue_inside_parentheses_and_before_dots() {
    assert_eq!(body("f(1\n+ 2,\n3)\nitems\n.first()").len(), 2);
}

#[test]
fn brace_after_a_condition_opens_the_body() {
    assert!(matches!(body("when ready { go() }")[0], Stmt::When { .. }));
}

#[test]
fn generic_calls_and_comparisons_are_distinguished() {
    let block = body("json.parse<Settings>(file)?\nlet c = a < b");
    let Stmt::Expr(e) = &block[0] else { panic!() };
    let ExprKind::Try(inner) = &e.kind else {
        panic!()
    };
    assert!(matches!(&inner.kind, ExprKind::Call { type_args, .. } if type_args.len() == 1));
    let Stmt::Binding(b) = &block[1] else {
        panic!()
    };
    assert!(matches!(
        b.value.kind,
        ExprKind::Binary {
            op: BinaryOp::Lt,
            ..
        }
    ));
}

#[test]
fn interpolation_is_parsed() {
    assert!(errors("module t\nfn f() { g(\"{a + 1} \\{ok\\}\") }").is_empty());
    assert_error(
        "module t\nfn f() { g(\"{a +}\") }",
        "expected an expression",
    );
    assert_error("module t\nfn f() { g(\"{a\") }", "unterminated");
}

#[test]
fn helpful_errors() {
    assert_error("fn main() {}", "`module` declaration");
    assert_error("module t\nfn f() { let a = 1; }", "no semicolons");
    assert_error("module t\nfn f() {\n return 1\n}", "`give`");
    assert_error("module t\nfn f() { let a = 1 let b = 2 }", "new line");
    assert_error("module t\nfn f() { 1 = 2 }", "cannot be assigned");
    assert_error("module t\nfn f() { a < b < c }", "chained");
    assert_error("module t\nfn f() {", "end of file");
    assert_error("module t\nsystem S {}", "not supported yet");
    assert_error("module t\nfn f(a: A, a: A) {}", "duplicate parameter");
}

#[test]
fn reports_several_independent_errors() {
    let found = errors("module t\nfn a() {\n let = 1\n let y = )\n}\nfn b( {}\n");
    assert_eq!(found.len(), 3, "{found:?}");
}

#[test]
fn hostile_input_does_not_crash() {
    let deep = format!(
        "module t\nfn f() {{ let a = {}1{} }}",
        "(".repeat(100_000),
        ")".repeat(100_000)
    );
    assert_error(&deep, "too deeply");
    assert_error(
        &format!("module t\nfn f() {{ let a = 1{} }}", "+1".repeat(100_000)),
        "too long",
    );
    assert_error(
        &format!("module t\nfn f() {{ let a = {}1 }}", "-".repeat(100_000)),
        "too deeply",
    );
    // Every prefix of a real program must produce a result, never a panic.
    let tour = include_str!("../../../examples/tour.nimble");
    for (i, _) in tour.char_indices() {
        let _ = check(&tour[..i]);
    }
}

#[test]
fn windows_line_endings_and_bom() {
    assert!(errors("\u{feff}module t\r\nfn f() {\r\n}\r\n").is_empty());
}

#[test]
fn columns_count_characters() {
    let src = "module t\nfn f() { g(\"é\") ; }";
    let error = &check(src).unwrap_err()[0];
    assert_eq!(error.line_col(src), (2, 17));
}

#[test]
fn recovery_does_not_swallow_a_following_unsupported_block() {
    let found = errors("module t\nfn a( {\n}\nsystem S {\n}\n");
    assert_eq!(found.len(), 2, "{found:?}");
}
