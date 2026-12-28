use nimble_compiler::{analyze, diagnostic::Category, diagnostic::Diagnostic};

fn diagnostics(src: &str) -> Vec<Diagnostic> {
    analyze(src).err().unwrap_or_default()
}

/// Declarations only; the module header is added.
fn module(items: &str) -> String {
    format!("module t\n{items}\n")
}

/// Statements inside a function with no result.
fn body(statements: &str) -> String {
    module(&format!("fn f() {{\n{statements}\n}}"))
}

#[track_caller]
fn ok(src: &str) {
    let found = diagnostics(src);
    assert!(found.is_empty(), "{src}\ngave {found:#?}");
}

/// Exactly one error containing `needle`: also guards against cascades.
#[track_caller]
fn one(src: &str, needle: &str) -> Diagnostic {
    let mut found = diagnostics(src);
    assert!(
        found.len() == 1 && found[0].message.contains(needle),
        "{src}\nwanted {needle:?}, gave {found:#?}"
    );
    found.remove(0)
}

#[test]
fn valid_variable_declarations() {
    ok(&body(
        "let a: Integer = 1\nvar b: Float = 2.5\nconst c: Boolean = true\nlet d: Text = \"x\"\nlet e: Character = 'x'",
    ));
    ok(&module("const A = 1\nlet b: Integer = A + 1\nvar c = b"));
}

#[test]
fn type_inference() {
    ok(&body(
        "let a = 1\nlet b = a + 2\nlet c: Integer = b\nlet d = 1.5\nlet e: Float = d * d",
    ));
    ok(&body("let a = [1, 2]\nlet b: List<Integer> = a\nlet c = { \"k\": 1.0 }\nlet d: Map<Text, Float> = c"));
    ok(&body("var a = []\na = [1]\nlet b: List<Integer> = a"));
    one(&body("let a = []"), "cannot infer the element type");
    one(&body("let a = {}"), "cannot infer the type of this map");
    one(
        &body("let a = 1\nlet b: Text = a"),
        "expected `Text`, found `Integer`",
    );
}

#[test]
fn undefined_names() {
    let e = one(&body("let a = missing"), "undefined variable `missing`");
    assert_eq!(e.category, Category::Name);
    one(&body("missing()"), "undefined function `missing`");
    one(&body("let a: Nope = 1"), "undefined type `Nope`");
    one(&body("let a = Nope { x: 1 }"), "undefined type `Nope`");
    one(
        &body("let a = x + 1\nlet b = x * 2\nlet c: Text = a"),
        "undefined variable `x`",
    );
    one(&body("let a = a"), "undefined variable `a`");
    let e = one(
        &body("let count = 1\nlet a = cuont"),
        "undefined variable `cuont`",
    );
    assert_eq!(e.help.as_deref(), Some("did you mean `count`?"));
}

#[test]
fn invalid_references() {
    one(
        &module("fn g() {}\nfn f() { let a = g }"),
        "`g` is a function",
    );
    one(
        &module("type T { x: Integer }\nfn f() { let a = T }"),
        "`T` is a type",
    );
    one(&module("fn f() { let x = 1\nx() }"), "cannot be called");
    one(
        &module("const A = 1\nfn f() { let a: A = 1 }"),
        "`A` is not a type",
    );
    one(
        &module("fn f() { console.write(1) }"),
        "undefined variable `console`",
    );
    one(
        "module t\nuse standard.network\nfn f() { network.get(1) }\n",
        "unknown module",
    );
    one(
        "module t\nuse standard.console\nfn f() { console.read() }\n",
        "has no function `read`",
    );
}

#[test]
fn duplicate_declarations() {
    let e = one(&body("let a = 1\nlet a = 2"), "duplicate variable `a`");
    assert!(e.note.is_some());
    one(
        &module("fn a() {}\nconst a = 1"),
        "duplicate declaration `a`",
    );
    one(
        &module("fn f(a: Integer, a: Integer) {}"),
        "duplicate parameter `a`",
    );
    one(
        &module("fn f(a: Integer) { let a = 1 }"),
        "duplicate variable `a`",
    );
    one(
        &module("type T { x: Integer\n x: Float }"),
        "duplicate field `x`",
    );
    one(&module("enum E { A\n A }"), "duplicate variant `A`");
    one(&module("type Integer { x: Float }"), "built-in type");
    one(
        "module t\nuse standard.console\nfn console() {}\n",
        "duplicate declaration `console`",
    );
}

#[test]
fn nested_scopes_and_shadowing() {
    ok(&body(
        "let a = 1\nwhen true { let a = \"inner\"\nlet b: Text = a }\nlet c: Integer = a",
    ));
    ok(&module(
        "const A = 1\nfn f() { let A = \"local\"\nlet b: Text = A }",
    ));
    ok(&body(
        "var total = 0\nwhen true { while total < 3 { total = total + 1 } }",
    ));
    let e = one(
        &body("when true { let inner = 1 }\nlet a = inner"),
        "undefined variable `inner`",
    );
    assert!(e.help.unwrap().contains("block that has ended"));
    one(
        &body("each i in 0..3 {}\nlet a = i"),
        "undefined variable `i`",
    );
}

#[test]
fn valid_and_invalid_assignments() {
    ok(&body("var a = 1\na = 2"));
    ok(&body("var a = [1]\na[0] = 2"));
    one(
        &body("var m = { \"k\": 1 }\nm[\"k\"] = 2"),
        "map index assignment is not supported",
    );
    ok(&module(
        "type P { x: Integer }\nfn f() { var p = P { x: 1 }\np.x = 2 }",
    ));
    ok(&module("fn f(r: &mut Integer) { *r = *r + 1 }"));
    one(&body("var a = 1\na = 2.0"), "invalid assignment");
    one(&body("let a = 1\na = 2"), "`a` is a `let` binding");
    one(&body("const a = 1\na = 2"), "a constant");
    one(&body("each i in 0..3 { i = 1 }"), "loop variable");
    one(&module("fn f(a: Integer) { a = 2 }"), "a parameter");
    one(
        &module("fn f(r: &Integer) { *r = 1 }"),
        "behind a `&` reference",
    );
    one(
        &module("type P { x: Integer }\nfn f(p: &P) { p.x = 1 }"),
        "behind a `&` reference",
    );
    one(
        &module("type P { x: Integer }\nfn f() { let p = P { x: 1 }\np.x = 2 }"),
        "`p` is a `let` binding",
    );
    one(&module("const L = [1]\nfn f() { L[0] = 2 }"), "a constant");
}

#[test]
fn references() {
    ok(&module("type P { x: Integer }\nfn read(p: &P) -> Integer { give p.x }\nfn f() { let p = P { x: 1 }\nread(&p) }"));
    ok(&module(
        "fn inc(r: &mut Integer) { *r = *r + 1 }\nfn f() { var a = 0\ninc(&mut a) }",
    ));
    one(
        &module("fn inc(r: &mut Integer) {}\nfn f() { let a = 0\ninc(&mut a) }"),
        "cannot borrow as mutable",
    );
    one(
        &module("fn inc(r: &mut Integer) {}\nfn f() { var a = 0\ninc(a) }"),
        "expected `&mut Integer`",
    );
    one(
        &module("fn f(r: &Integer) -> Integer { give r }"),
        "return type mismatch",
    );
    one(&body("let a = *1"), "cannot dereference");
}

#[test]
fn functions_and_calls() {
    ok(&module("fn add(a: Integer, b: Integer) -> Integer { give a + b }\nfn f() { let c: Integer = add(1, 2) }"));
    ok(&module(
        "fn f() -> Integer { give g() }\nfn g() -> Integer { give 1 }",
    ));
    ok(&module(
        "fn f(n: Integer) -> Integer { when n <= 0 { give 0 }\ngive f(n - 1) }",
    ));
    ok(&module("fn f() { give }\nfn g() -> Unit { f() }"));
}

#[test]
fn incorrect_argument_types() {
    let e = one(
        &module("fn g(a: Float) {}\nfn f() { g(1) }"),
        "argument 1 of `g`: expected `Float`, found `Integer`",
    );
    assert!(e.help.unwrap().contains("never converted"));
}

#[test]
fn incorrect_argument_counts() {
    let g = "fn g(a: Integer) -> Integer { give a }\n";
    one(
        &module(&format!("{g}fn f() {{ let x: Integer = g() }}")),
        "expects 1 argument(s), found 0",
    );
    one(
        &module(&format!("{g}fn f() {{ g(1, 2) }}")),
        "expects 1 argument(s), found 2",
    );
}

#[test]
fn return_type_mismatches_and_paths() {
    one(
        &module("fn f() -> Integer { give \"a\" }"),
        "return type mismatch",
    );
    one(&module("fn f() { give 1 }"), "declares no return type");
    one(&module("fn f() -> Integer { give }"), "needs a value");
    one(&module("fn f() -> Integer {}"), "on every path");
    one(
        &module("fn f(a: Boolean) -> Integer { when a { give 1 } }"),
        "on every path",
    );
    one(
        &module("fn f(a: Boolean) -> Integer { while a { give 1 } }"),
        "on every path",
    );
    ok(&module(
        "fn f(a: Boolean) -> Integer { when a { give 1 } otherwise { give 2 } }",
    ));
    ok(&module("fn f() -> Integer { while true {} }"));
}

#[test]
fn operators() {
    ok(&body("let a = 7 % 2 == 1 && !(1.5 < 2.0) || 'a' <= 'b'\nlet b = -9223372036854775808\nlet c = \"a\" != \"b\""));
    one(
        &body("let a = 1 + 2.0"),
        "operator `+` cannot be applied to `Integer` and `Float`",
    );
    one(&body("let a = \"x\" + \"y\""), "operator `+`");
    one(&body("let a = \"x\" < \"y\""), "operator `<`");
    one(&body("let a = 1 == \"1\""), "operator `==`");
    one(&body("let a = [1] == [1]"), "operator `==`");
    one(&body("let a = !1"), "operator `!`");
    one(&body("let a = -true"), "operator `-`");
    one(&body("let a = 1 && true"), "operand of `&&`");
    one(&body("when 1 {}"), "condition");
    one(&body("while \"a\" {}"), "condition");
    one(&body("let a = 9223372036854775808"), "does not fit");
}

#[test]
fn structs_and_enums() {
    let t = "type P { x: Integer\n y: Text }\nenum S { On\n Off\n Code(Integer) }\nenum C { Red\n Blue }\n";
    ok(&module(&format!(
        "{t}fn f() {{ let p = P {{ x: 1, y: \"a\" }}\nlet n: Integer = p.x\nlet s: S = S.Code(1)\nlet o = S.On\nlet c = C.Red == C.Blue }}"
    )));
    let with = |s: &str| module(&format!("{t}fn f() {{ {s} }}"));
    one(&with("let p = P { x: 1 }"), "missing field(s) `y`");
    one(&with("let p = P { x: 1, y: \"\", z: 2 }"), "no field `z`");
    one(&with("let p = P { x: \"\", y: \"\" }"), "field `x`");
    one(
        &with("let p = P { x: 1, y: \"\" }\nlet a = p.z"),
        "no field `z`",
    );
    one(&with("let s = S.Of"), "no variant `Of`");
    one(&with("let s = S.Code"), "needs arguments");
    one(&with("let s = S.Code(\"\")"), "argument 1 of `S.Code`");
    one(&with("let s = S.On == S.Off"), "operator `==`");
}

#[test]
fn generics() {
    let d = "type Box<T> { item: T }\nenum Maybe<T> { Some(T)\n None }\nfn id<T>(a: T) -> T { give a }\n";
    ok(&module(&format!(
        "{d}fn f() {{ let a: Integer = id(1)\nlet b: Text = id<Text>(\"\")\nlet c: Float = Box {{ item: 1.0 }}.item\nlet m: Maybe<Integer> = Maybe.None\nlet n = Maybe.Some(1) }}"
    )));
    let with = |s: &str| module(&format!("{d}fn f() {{ {s} }}"));
    one(&with("let a: Text = id(1)"), "found `Integer`");
    one(
        &with("let m = Maybe.None"),
        "cannot infer the type arguments",
    );
    one(
        &with("let a = id<Integer, Text>(1)"),
        "takes 1 type argument(s)",
    );
    one(
        &with("let m: Maybe<Integer> = Maybe.Some(\"\")"),
        "argument 1 of `Maybe.Some`",
    );
    one(
        &module("fn f<T>(a: T) -> Integer { give a }"),
        "return type mismatch",
    );
    one(
        &module("fn f<T>(a: T, b: T) { let c = a == b }"),
        "operator `==`",
    );
}

#[test]
fn collections_and_loops() {
    ok(&body(
        "let a: Array<Float, 2> = [1.0, 2.0]\neach x in a { let y: Float = x }",
    ));
    one(&body("let a: Array<Float, 3> = [1.0]"), "array of 3");
    one(&body("let a = [1, \"a\"]"), "list element");
    one(&body("let a = [1]\nlet b = a[\"0\"]"), "index");
    one(&body("let a = 1\nlet b = a[0]"), "cannot be indexed");
    one(&body("each x in 5 {}"), "cannot iterate");
    one(&body("let a = 0..1.5"), "range bound");
    one(
        &body("let a: Map<Float, Integer> = {}"),
        "cannot be a map key",
    );
    one(
        &body("let a: List<Integer, Text> = []"),
        "takes 1 type argument(s)",
    );
}

#[test]
fn interpolation_and_console() {
    let with = |s: &str| format!("module t\nuse standard.console as out\nfn f() {{ {s} }}\n");
    ok(&with("out.write(1)\nout.write(\"{1 + 2} {true}\")"));
    one(&with("out.write([1])"), "cannot be displayed");
    one(&with("out.write(\"{[1]}\")"), "cannot be displayed");
    one(&with("out.write(1, 2)"), "expects 1 argument");
    let src = with("out.write(\"{nope}\")");
    assert_eq!(
        one(&src, "undefined variable `nope`").span.start,
        src.find("nope").unwrap()
    );
}

#[test]
fn module_level_values_are_order_independent_and_acyclic() {
    ok(&module("const A = B + 1\nconst B = 1"));
    one(&module("const A = B\nconst B = A"), "cyclic definition");
    one(&module("const A: Integer = A"), "cyclic definition");
}

#[test]
fn unsupported_try_is_rejected_not_ignored() {
    one(&body("let a = 1?"), "not supported");
}

#[test]
fn multiple_independent_errors_in_source_order() {
    let src =
        module("fn a() { let x: Integer = \"\" }\nfn b() { missing() }\nfn c() -> Text { give 1 }");
    let found = diagnostics(&src);
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found.windows(2).all(|w| w[0].span.start < w[1].span.start));
}

#[test]
fn rendered_diagnostic_has_category_location_and_help() {
    let src = body("let a: Float = 1");
    let text = diagnostics(&src)[0].render("t.nimble", &src);
    for part in ["error[type]", "t.nimble:3:16", "^", "= help:"] {
        assert!(text.contains(part), "{text}");
    }
}

#[test]
fn hostile_programs_do_not_crash() {
    // Self-referential and ever-growing types.
    one(&body("var a = []\na[0] = a"), "contains itself");
    let doubling: String = (1..60)
        .map(|i| format!("let a{i} = {{ a{}: a{} }}\n", i - 1, i - 1))
        .collect();
    assert!(!diagnostics(&body(&format!("let a0 = 1\n{doubling}"))).is_empty());
    let chain: String = (0..3000).map(|i| format!("let a{i} = []\n")).collect();
    let links: String = (1..3000)
        .map(|i| format!("a{}[0] = a{i}\n", i - 1))
        .collect();
    assert!(!diagnostics(&body(&format!("{chain}{links}"))).is_empty());
    // Long dependency chains between module-level values.
    let globals: String = (0..5000)
        .map(|i| format!("const C{i} = C{}\n", i + 1))
        .collect();
    ok(&module(&format!("{globals}const C5000 = 1")));
    // The longest expressions the parser accepts, nested in each other.
    let mut deep = "1".to_string();
    for _ in 0..30 {
        deep = format!("({deep}{})", " + 1".repeat(250));
    }
    assert!(!diagnostics(&body(&format!("let a = {deep}"))).is_empty());
    // Every prefix of a real program must produce a result, never a panic.
    let tour = include_str!("../../../examples/tour.nimble");
    for (i, _) in tour.char_indices() {
        let _ = analyze(&tour[..i]);
    }
}

#[test]
fn nothing_behind_a_shared_reference_is_writable() {
    let d = "type P { n: Integer }\ntype H { r: &mut P }\n";
    for statement in [
        "h.r.n = 2",
        "*h.r = P { n: 3 }",
        "let a = &mut h.r.n",
        "(*h.r).n = 4",
    ] {
        one(
            &module(&format!("{d}fn f(h: &H) {{ {statement} }}")),
            "behind a `&` reference",
        );
    }
    one(
        &module("fn f(a: &List<&mut Integer>) { *a[0] = 1 }"),
        "behind a `&` reference",
    );
    one(
        &module("fn f(h: & &mut Integer) { **h = 1 }"),
        "behind a `&` reference",
    );
    ok(&module(&format!("{d}fn f(h: &mut H) {{ h.r.n = 2 }}")));
    ok(&module("fn f() { var x = 0\nlet r = &mut x\n*r = 1 }"));
}

#[test]
fn map_keys_are_checked_after_inference() {
    one(&body("var m = {}\nm[1.5] = 1"), "cannot be a map key");
    one(&body("var m = {}\nm = { [1]: 1 }"), "cannot be a map key");
    one(
        &module("fn f<K>(m: Map<K, Integer>) {}"),
        "cannot be a map key",
    );
}

#[test]
fn types_must_be_constructible() {
    one(&module("type S { s: S }"), "can never be constructed");
    one(
        &module("type A { b: B }\ntype B { a: A }"),
        "can never be constructed",
    );
    one(&module("enum E { V(E) }"), "can never be constructed");
    ok(&module(
        "type Node { children: List<Node> }\nenum Tree { Leaf\n Branch(Tree, Tree) }",
    ));
}

#[test]
fn initialization_cycles_through_functions() {
    one(
        &module("let a: Integer = g()\nfn g() -> Integer { give a }"),
        "cyclic definition",
    );
    one(&module("let a: Integer = g()\nlet b: Integer = a\nfn g() -> Integer { give h() }\nfn h() -> Integer { give b }"), "cyclic definition");
    ok(&module(
        "let a = g(1)\nfn g(n: Integer) -> Integer { when n > 0 { give g(n - 1) }\n give 0 }",
    ));
    ok(&module(
        "let a = g()\nfn g() -> Integer { let a = 1\n give a }",
    ));
}

#[test]
fn single_mistakes_give_single_errors() {
    one(
        "module t\nuse foo.bar\nfn f(x: bar.T) { let y: bar.T = bar.T { a: 1 } }\n",
        "unknown module",
    );
    one(
        &module("type B<T> { v: T }\nfn f() { let b = B { w: 1 } }"),
        "no field `w`",
    );
    one(
        &module("fn f(a: Integer, a: Text) -> Integer { give a }"),
        "duplicate parameter",
    );
    one(
        &body("let a = 1\nlet a = \"s\"\nlet b: Integer = a"),
        "duplicate variable",
    );
    one(
        &body("var xs = []\nlet y = -xs[0]\nxs = [1]"),
        "cannot infer this type yet",
    );
    one(
        &module("enum C { Red }\nfn f() { let c = C.Red() }"),
        "takes no arguments",
    );
}

#[test]
fn long_expressions_within_parser_limits_are_accepted() {
    let chain = " + 1".repeat(200);
    ok(&body(&format!("let a: Integer = (1{chain}){chain}")));
}
