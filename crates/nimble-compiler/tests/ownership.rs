use nimble_compiler::{analyze, diagnostic::Diagnostic};

fn module(body: &str) -> String {
    format!("module own\nuse standard.console\n{body}\n")
}
fn errors(source: &str) -> Vec<Diagnostic> {
    analyze(source).err().unwrap_or_default()
}
fn ok(source: &str) {
    let found = errors(source);
    assert!(found.is_empty(), "{source}\n{found:#?}");
}
fn has(source: &str, message: &str) {
    let found = errors(source);
    assert!(
        found.iter().any(|d| d.message.contains(message)),
        "{source}\n{found:#?}"
    );
}

#[test]
fn owned_text_moves_and_reports_the_original_move_site() {
    let source = module(
        "fn main() { let original = \"first\"\nlet moved = original\nconsole.write(original) }",
    );
    let found = errors(&source);
    let error = found
        .iter()
        .find(|d| d.message.contains("use of moved value"))
        .expect("use after move");
    assert!(error
        .note
        .as_ref()
        .is_some_and(|(note, _)| note.contains("moved here")));
    assert!(error.help.is_some());
}

#[test]
fn moved_mutable_value_can_be_reinitialized() {
    ok(&module("fn main() { var value = \"old\"\nlet moved = value\nvalue = \"new\"\nconsole.write(value) }"));
}

#[test]
fn copy_values_and_shared_references_can_be_reused() {
    ok(&module("fn main() { let value = 3\nlet a = value\nlet b = value\nvar n = 4\nlet first = &n\nlet second = &n\nconsole.write(*first)\nconsole.write(*second) }"));
}

#[test]
fn mutable_and_shared_borrows_conflict_with_each_other_and_direct_access() {
    ok(&module(
        "fn main() { var value = 1\nlet shared = &value\nlet unique = &mut value\n*unique = 2 }",
    ));
    has(&module("fn main() { var value = 1\nlet shared = &value\nlet unique = &mut value\nconsole.write(*shared)\n*unique = 2 }"), "mutable borrow while another borrow");
    ok(&module(
        "fn main() { var value = 1\nlet unique = &mut value\nvalue = 2 }",
    ));
    has(&module("fn main() { var value = 1\nlet unique = &mut value\nvalue = 2\nconsole.write(*unique) }"), "cannot mutate a value while it is borrowed");
    ok(&module(
        "fn main() { var value = 1\nlet shared = &value\nvalue = 2 }",
    ));
    has(
        &module(
            "fn main() { var value = 1\nlet shared = &value\nvalue = 2\nconsole.write(*shared) }",
        ),
        "cannot mutate a value while it is borrowed",
    );
}

#[test]
fn mutable_borrow_is_usable_through_its_reference_and_call() {
    ok(&module("fn increment(value: &mut Integer) { *value = *value + 1 }\nfn main() { var count = 0\nlet reference = &mut count\n*reference = *reference + 1 }"));
    ok(&module("fn increment(value: &mut Integer) { *value = *value + 1 }\nfn main() { var count = 0\nincrement(&mut count) }"));
    has(&module("fn pair(first: &mut Integer, second: &mut Integer) {}\nfn main() { var value = 0\nlet reference = &mut value\npair(reference, reference) }"), "mutable borrow while another borrow");
    ok(&module("fn main() { var value = 0\nlet unique = &mut value\nlet shared = &*unique\nlet moved = unique }"));
    has(&module("fn main() { var value = 0\nlet unique = &mut value\nlet shared = &*unique\nlet moved = unique\nconsole.write(*shared) }"), "cannot move a value while it is borrowed");
    ok(&module("fn pair(first: &Integer, second: &Integer) {}\nfn main() { var value = 1\nlet reference = &value\npair(reference, reference) }"));
    has(&module("fn identity(value: &mut Integer) -> &mut Integer { give value }\nfn main() { var value = 0\nlet first = &mut value\nlet second = identity(first)\n*second = 1\n*first = 2 }"), "use of moved value");
    has(&module("fn main() { var value = 0\nlet unique = &mut value\nlet child = &mut *unique\n*unique = 1\n*child = 2 }"), "cannot mutate a value while it is borrowed");
    ok(&module("fn main() { var value = 0\nlet unique = &mut value\nwhen true { let child = &mut *unique\n*child = 1 }\n*unique = 2 }"));
    ok(&module("fn main() { var value = 0\nlet unique = &mut value\nlet child = &mut *unique\n*child = 1\n*unique = 2 }"));
    has(&module("fn main() { var value = 0\nlet unique = &mut value\nlet child = &mut *unique\nlet moved = unique\n*child = 1 }"), "cannot move a value while it is borrowed");
}

#[test]
fn move_only_function_arguments_transfer_ownership_and_returns_transfer_back() {
    has(&module("fn take(value: Text) { console.write(value) }\nfn main() { let value = \"owned\"\ntake(value)\nconsole.write(value) }"), "use of moved value");
    ok(&module("fn create() -> Text { give \"created\" }\nfn main() { let value = create()\nconsole.write(value) }"));
}

#[test]
fn aggregate_and_collection_bindings_move_as_whole_values() {
    has(&module("type Holder { value: Text }\nfn main() { let first = Holder { value: \"owned\" }\nlet second = first\nconsole.write(first.value) }"), "use of moved value");
    has(&module("fn main() { let first: List<Text> = [\"owned\"]\nlet second = first\nconsole.write(first[0]) }"), "use of moved value");
    has(&module("enum Message { Text(Text) }\nfn main() { let first = Message.Text(\"owned\")\nlet second = first\nlet third = first }"), "use of moved value");
}

#[test]
fn current_grammar_requires_local_initializers() {
    let found = errors(&module("fn main() { var value: Integer }"));
    assert!(
        found
            .iter()
            .any(|diagnostic| diagnostic.message.contains("initial value")),
        "{found:#?}"
    );
}

#[test]
fn lexical_borrows_end_with_their_inner_scope() {
    ok(&module("fn main() { var value = 1\nwhen true { let reference = &value\nconsole.write(*reference) }\nvalue = 2 }"));
    ok(&module(
        "fn main() { let value = \"owned\"\nconsole.write(value)\nconsole.write(value) }",
    ));
}

#[test]
fn assigning_references_preserves_loans_and_prevents_mutable_aliases() {
    has(&module("fn main() { var value = 1\nlet unique = &mut value\nlet other = unique\n*other = 2\n*unique = 3 }"), "use of moved value");
    has(&module("fn main() { var value = 1\nvar reference: &Integer = &value\nwhen true { let inner = 2\nreference = &inner } }"), "escapes the scope");
}

#[test]
fn global_reference_storage_and_nested_reference_aggregates_are_rejected() {
    has(
        &module("var global: &Integer = &1\nfn main() {}"),
        "global values containing references",
    );
    has(
        &module("type Wrapper { values: List<&Integer> }\nfn take(value: Wrapper) {}"),
        "nested references are not supported",
    );
    has(
        &module("const GLOBAL: Text = \"owned\"\nfn main() { let local = GLOBAL }"),
        "moving a non-Copy global value",
    );
    ok(&module("fn pair(first: &Integer, second: &Integer) {}\nfn main() { var value = 1\nlet reference = &value\npair(reference, reference) }"));
    has(&module("fn identity(value: &mut Integer) -> &mut Integer { give value }\nfn main() { var value = 0\nlet first = &mut value\nlet second = identity(first)\n*second = 1\n*first = 2 }"), "use of moved value");
}

#[test]
fn projected_global_borrows_are_rejected() {
    has(
        &module("type Cell { value: Integer }\nvar global: Cell = Cell { value: 1 }\nfn main() { let reference = &global.value }"),
        "borrowing global storage",
    );
    has(
        &module("type Cell { value: Integer }\nvar global: Cell = Cell { value: 1 }\nfn main() { let reference = &mut global.value }"),
        "borrowing global storage",
    );
}

#[test]
fn moving_a_borrowed_owned_value_is_rejected() {
    ok(&module("fn inspect(value: &Text) {}\nfn main() { let value = \"owned\"\nlet reference = &value\ninspect(reference)\nlet moved = value\nconsole.write(moved) }"));
    has(
        &module("fn inspect(value: &Text) {}\nfn main() { let value = \"owned\"\nlet reference = &value\nlet moved = value\ninspect(reference) }"),
        "cannot move a value while it is borrowed",
    );
}

#[test]
fn reference_to_local_cannot_escape_and_parameter_reference_can_return() {
    has(
        &module("fn invalid() -> &Integer { var value = 1\ngive &value }"),
        "cannot escape this function",
    );
    has(
        &module("fn invalid(value: Integer) -> &Integer { give &value }"),
        "cannot escape this function",
    );
    ok(&module(
        "fn identity(value: &Integer) -> &Integer { give value }",
    ));
    ok(&module("fn identity(value: &Integer) -> &Integer { give value }\nfn main() { var number = 3\nlet alias = identity(&number)\nconsole.write(*alias) }"));
}

#[test]
fn local_reference_cannot_escape_its_nested_scope() {
    has(&module("fn main() { var outer = 0\nvar reference: &Integer = &outer\nwhen true { let inner = 1\nreference = &inner } }"), "escapes the scope");
}

#[test]
fn joins_preserve_maybe_moved_and_allow_reinitialization_on_all_paths() {
    has(&module("fn main() { let value = \"owned\"\nwhen true { let taken = value } otherwise {}\nconsole.write(value) }"), "may have been moved");
    ok(&module("fn main() { var value = \"owned\"\nwhen true { let taken = value\nvalue = \"left\" } otherwise { value = \"right\" }\nconsole.write(value) }"));
    has(&module("fn main() { var value = \"owned\"\nlet moved = value\nwhen true { value = \"new\" }\nconsole.write(value) }"), "may have been moved");
}

#[test]
fn joins_reject_reference_values_with_ambiguous_referents() {
    has(
        &module("fn main(condition: Boolean) { var left = 1\nvar right = 2\nvar reference: &Integer = &left\nwhen condition { reference = &left } otherwise { reference = &right }\nconsole.write(*reference) }"),
        "cannot prove which value `reference` refers to",
    );
    ok(&module("fn main(condition: Boolean) { var left = 1\nvar reference: &Integer = &left\nwhen condition { reference = &left } otherwise { reference = &left }\nconsole.write(*reference) }"));
}

#[test]
fn last_use_lifetimes_follow_branch_and_loop_edges() {
    ok(&module("fn main(condition: Boolean) { var value = 1\nlet reference = &value\nwhen condition { console.write(*reference) } otherwise { value = 2 } }"));
    ok(&module("fn main(condition: Boolean) { var value = 1\nlet reference = &value\nwhen condition { console.write(*reference) } otherwise { console.write(*reference) }\nvalue = 2 }"));
    has(&module("fn main(condition: Boolean) { var value = 1\nlet reference = &value\nwhen condition { console.write(*reference) } otherwise {}\nvalue = 2\nconsole.write(*reference) }"), "cannot mutate a value while it is borrowed");
    ok(&module("fn main(condition: Boolean) { var value = 1\nlet reference = &value\nwhile condition { console.write(*reference) }\nvalue = 2 }"));
    has(&module("fn main() { var value = 1\nlet reference = &value\nwhile *reference < 10 { value = 2 } }"), "cannot mutate a value while it is borrowed");
    ok(&module("fn main() { var value = 1\nlet reference = &value\nwhile false { console.write(*reference) }\nvalue = 2 }"));
    ok(&module("fn finish(condition: Boolean) { var value = 1\nlet reference = &value\nwhen condition { console.write(*reference)\ngive } otherwise { value = 2 } }"));
}

#[test]
fn loops_analyze_back_edges_and_keep_zero_iteration_paths() {
    has(
        &module("fn main() { var value = \"owned\"\nwhile true { let taken = value } }"),
        "moved",
    );
    ok(&module("fn main() { var value = \"owned\"\nwhile false { let taken = value }\nvalue = \"again\"\nconsole.write(value) }"));
}

#[test]
fn each_loops_analyze_back_edges_and_keep_zero_iteration_paths() {
    has(
        &module("fn main() { let value = \"owned\"\neach index in 0..2 { let taken = value } }"),
        "may have been moved",
    );
    ok(&module("fn main() { var value = \"owned\"\neach index in 0..0 { let taken = value }\nvalue = \"again\"\nconsole.write(value) }"));
    ok(&module("fn main() { let value = \"owned\"\neach index in 0..2 { let taken = value\ngive }\nconsole.write(value) }"));
}

/// A function whose `each` loop over `range` moves `value` in its body.
fn move_in_each(range: &str, after: &str) -> String {
    module(&format!(
        "fn work(low: Integer, high: Integer) {{ var value = \"owned\"\neach index in {range} {{ let taken = value }}\n{after} }}"
    ))
}

#[test]
fn each_over_statically_empty_range_does_not_move_after_the_loop() {
    for range in ["0..0", "3..3", "5..2", "(0..0)", "-1..-1", "0..-1"] {
        ok(&move_in_each(range, "console.write(value)"));
    }
    // A move made before the loop is not undone by a body that never runs.
    has(
        &module("fn main() { var value = \"owned\"\nlet moved = value\neach index in 0..0 { value = \"new\" }\nconsole.write(value) }"),
        "use of moved value",
    );
    // Nested inside a loop that does run, the empty loop still moves nothing.
    ok(&module("fn main() { let value = \"owned\"\neach outer in 0..3 { each inner in 0..0 { let taken = value } }\nconsole.write(value) }"));
}

#[test]
fn each_body_over_empty_range_is_still_checked() {
    has(
        &module("fn main() { let value = \"owned\"\neach index in 0..0 { let a = value\nlet b = value } }"),
        "use of moved value",
    );
    has(
        &module("fn main() { let value = \"owned\"\nlet moved = value\neach index in 0..0 { console.write(value) } }"),
        "use of moved value",
    );
}

#[test]
fn each_over_nonempty_or_unknown_range_keeps_moves() {
    for range in [
        "0..1",
        "0..2",
        "-1..0",
        "low..high",
        "0..high",
        "low..0",
        "0..1 - 1",
    ] {
        // Used after the loop, and moved again by a possible second iteration.
        has(
            &move_in_each(range, "console.write(value)"),
            "may have been moved",
        );
        has(&move_in_each(range, ""), "may have been moved");
    }
    // Only literal bounds in the loop header are evaluated.
    has(
        &module("fn main() { let value = \"owned\"\nlet none = 0..0\neach index in none { let taken = value }\nconsole.write(value) }"),
        "may have been moved",
    );
}

#[test]
fn each_reinitialization_joins_with_the_zero_iteration_path() {
    for range in ["0..2", "low..high"] {
        // Restored within the iteration: available on every path.
        ok(&module(&format!("fn work(low: Integer, high: Integer) {{ var value = \"owned\"\neach index in {range} {{ let taken = value\nvalue = \"next\" }}\nconsole.write(value) }}")));
        // Restoring after the loop is too late for a second iteration.
        has(
            &move_in_each(range, "value = \"again\"\nconsole.write(value)"),
            "may have been moved",
        );
        // A conditional move leaves the value only maybe available.
        has(
            &module(&format!("fn work(low: Integer, high: Integer) {{ var value = \"owned\"\neach index in {range} {{ when index == 0 {{ let taken = value }} otherwise {{ value = \"other\" }} }}\nconsole.write(value) }}")),
            "may have been moved",
        );
        // The loop may not run, so it cannot be relied on to reinitialize.
        has(
            &module(&format!("fn work(low: Integer, high: Integer) {{ var value = \"owned\"\nlet moved = value\neach index in {range} {{ value = \"new\" }}\nconsole.write(value) }}")),
            "may have been moved",
        );
    }
}

#[test]
fn each_borrows_follow_whether_the_body_can_run() {
    let program = |range: &str| {
        module(&format!("fn work(high: Integer) {{ var value = 1\nlet reference = &value\nvalue = 2\neach index in {range} {{ console.write(*reference) }} }}"))
    };
    ok(&program("0..0"));
    has(
        &program("0..2"),
        "cannot mutate a value while it is borrowed",
    );
    has(
        &program("0..high"),
        "cannot mutate a value while it is borrowed",
    );
    // A borrow still needed after an empty loop stays active.
    has(
        &module("fn main() { var value = 1\nlet reference = &value\neach index in 0..0 {}\nvalue = 2\nconsole.write(*reference) }"),
        "cannot mutate a value while it is borrowed",
    );
    // A loan created only inside an unreachable body does not escape it.
    ok(&module("fn main() { var left = 1\nvar right = 2\nvar reference: &Integer = &left\neach index in 0..0 { reference = &right }\nright = 3\nconsole.write(*reference) }"));
}

#[test]
fn early_returns_only_join_continuing_paths() {
    ok(&module("fn consume_when_true(condition: Boolean) { let value = \"owned\"\nwhen condition { let moved = value\ngive }\nconsole.write(value) }"));
}

#[test]
fn struct_field_moves_leave_unrelated_fields_available() {
    ok(&module(
        "type Person { name: Text, age: Integer }\nfn main() { let person = Person { name: \"Nim\", age: 8 }\nlet name = person.name\nconsole.write(person.age) }",
    ));
    has(
        &module(
            "type Person { name: Text, age: Integer }\nfn main() { let person = Person { name: \"Nim\", age: 8 }\nlet name = person.name\nconsole.write(person.name) }",
        ),
        "was moved",
    );
    has(
        &module(
            "type Person { name: Text, age: Integer }\nfn take(value: Person) {}\nfn main() { let person = Person { name: \"Nim\", age: 8 }\nlet name = person.name\ntake(person) }",
        ),
        "partially moved",
    );
}

#[test]
fn nested_field_moves_reinitialize_and_join_per_field() {
    ok(&module(
        "type Inner { left: Text, right: Integer }\ntype Outer { inner: Inner, tail: Boolean }\nfn main() { var value = Outer { inner: Inner { left: \"left\", right: 4 }, tail: true }\nlet left = value.inner.left\nconsole.write(value.inner.right)\nvalue.inner.left = \"restored\"\nconsole.write(value.inner.left) }",
    ));
    has(
        &module(
            "type Inner { left: Text, right: Integer }\ntype Outer { inner: Inner, tail: Boolean }\nfn main() { let value = Outer { inner: Inner { left: \"left\", right: 4 }, tail: true }\nwhen true { let left = value.inner.left } otherwise {}\nconsole.write(value.inner.left) }",
        ),
        "may have been moved",
    );
    has(
        &module(
            "type Inner { left: Text, right: Integer }\ntype Outer { inner: Inner, tail: Boolean }\nfn main() { var value = Outer { inner: Inner { left: \"left\", right: 4 }, tail: true }\nlet inner = value.inner\nvalue.inner.left = \"restored\" }",
        ),
        "containing field was moved",
    );
}

#[test]
fn projected_reinitialization_preserves_sibling_ownership() {
    ok(&module(
        "type Inner { text: Text, count: Integer }\ntype Outer { inner: Inner, flag: Boolean }\nfn main() { var value = Outer { inner: Inner { text: \"before\", count: 3 }, flag: true }\nlet moved = value.inner.text\nvalue.inner.text = \"after\"\nconsole.write(value.inner.count)\nconsole.write(value.inner.text) }",
    ));
    has(
        &module("type Point { x: Integer }\nfn main() { let point = Point { x: 1 }\npoint.x = 2 }"),
        "cannot assign",
    );
}

#[test]
fn indexed_mutation_obeys_active_loans_and_rejects_maps() {
    ok(&module(
        "fn main() { var values: List<Integer> = [1, 2]\nvalues[0] = 3\nconsole.write(values[0]) }",
    ));
    has(
        &module("fn main() { var values: List<Integer> = [1]\nlet reference = &values\nvalues[0] = 2\nconsole.write(reference[0]) }"),
        "borrowed",
    );
    has(
        &module(
            "fn main() { var values: Map<Text, Integer> = { \"one\": 1 }\nvalues[\"one\"] = 2 }",
        ),
        "map index assignment is not supported",
    );
}

#[test]
fn diagnostic_points_at_use_and_move_locations() {
    let source = module("fn main() { let value = \"x\"\nlet moved = value\nconsole.write(value) }");
    let error = errors(&source)
        .into_iter()
        .find(|d| d.message.contains("moved value"))
        .unwrap();
    assert!(error.span.start > 0);
    assert!(error.note.unwrap().1.start < error.span.start);
}

#[test]
fn malformed_or_hostile_ownership_inputs_never_panic() {
    for source in [
        "module own\nfn main( {",
        "module own\nfn main() { let value = \"x\"\nlet moved = value\nconsole.write(value) }",
    ] {
        let _ = errors(source);
    }
}
