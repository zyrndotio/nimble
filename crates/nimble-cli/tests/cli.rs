use std::process::Command;

fn nimble(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nimble"))
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (
        out.status.code().unwrap(),
        text(out.stdout),
        text(out.stderr),
    )
}

#[test]
fn check_accepts_valid_programs() {
    let (code, stdout, _) = nimble(&["check", "hello.nimble", "tour.nimble"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("ok: hello.nimble"));
}

#[test]
fn check_rejects_invalid_programs() {
    let (code, _, stderr) = nimble(&["check", "broken.nimble"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("broken.nimble:5:5"), "{stderr}");
}

#[test]
fn usage_and_io_errors_exit_with_2() {
    assert_eq!(nimble(&[]).0, 2);
    assert_eq!(nimble(&["check", "missing.nimble"]).0, 2);
    assert_eq!(nimble(&["check", "file.txt"]).0, 2);
}

#[test]
fn help_and_version_commands_succeed() {
    for command in ["help", "--help"] {
        let (code, stdout, stderr) = nimble(&[command]);
        assert_eq!(code, 0, "{command}: {stderr}");
        assert!(stderr.is_empty());
        assert!(stdout.contains("nimble check <file.nimble>"));
        assert!(stdout.contains("nimble help"));
    }

    let (code, stdout, stderr) = nimble(&["--version"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.is_empty());
    assert!(stdout.starts_with("nimble "));
}

#[test]
fn tokens_command_prints_the_lexed_token_stream() {
    let (code, stdout, stderr) = nimble(&["tokens", "hello.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stderr.is_empty());
    assert!(stdout.contains("Module"));
    assert!(stdout.contains("Ident(\"hello\")"));
    assert!(stdout.contains("Fn"));
}

#[test]
fn check_reports_every_semantic_error() {
    let (code, stdout, stderr) = nimble(&["check", "type_errors.nimble"]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    for part in [
        "error[type]",
        "error[name]",
        "type_errors.nimble:8:22",
        "4 error(s)",
    ] {
        assert!(stderr.contains(part), "{stderr}");
    }
}

#[test]
fn ast_does_not_require_a_well_typed_program() {
    assert_eq!(nimble(&["ast", "type_errors.nimble"]).0, 0);
}

#[test]
fn ir_lowers_and_displays_hello_program() {
    let (code, stdout, stderr) = nimble(&["ir", "hello.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("CallBuiltin"));
    assert!(stdout.contains("Hello, Nimble!"));
}

#[test]
fn ir_handles_functions_aggregates_references_and_loops() {
    let (code, stdout, stderr) = nimble(&["ir", "ir.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    for expected in [
        "global BASE",
        "type Point struct",
        "ConstructVariant",
        "BorrowPlace",
        "IterHasNext",
        "br_if",
    ] {
        assert!(stdout.contains(expected), "missing {expected}: {stdout}");
    }
}

#[test]
fn bytecode_and_run_commands_execute_the_vm_pipeline() {
    let (code, stdout, stderr) = nimble(&["bytecode", "hello.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("CallBuiltin"));
    assert!(stdout.contains("fn main"));

    let (code, stdout, stderr) = nimble(&["run", "hello.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "Hello, Nimble!");
}

#[test]
fn vm_runs_examples_for_calls_and_control_flow() {
    for (file, expected) in [
        ("arithmetic.nimble", "5"),
        ("flow.nimble", "3"),
        ("recursion.nimble", "120"),
        ("ir.nimble", "442"),
    ] {
        let (code, stdout, stderr) = nimble(&["run", file]);
        assert_eq!(code, 0, "{file}: {stderr}");
        assert_eq!(stdout, expected, "{file}");
    }
}

#[test]
fn ownership_examples_check_and_execute_with_move_diagnostics() {
    let (code, stdout, stderr) = nimble(&["check", "ownership.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("ok: ownership.nimble"));

    let (code, stdout, stderr) = nimble(&["run", "ownership.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "NimbleNimble22");

    let (code, stdout, stderr) = nimble(&["run", "ownership-partial-move.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "Nim12Nimble");

    let (code, stdout, stderr) = nimble(&["run", "mutation.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "oldnew79");

    let (code, stdout, stderr) = nimble(&["check", "mutation-invalid-map.nimble"]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    assert!(stderr.contains("map index assignment is not supported"));

    let (code, stdout, stderr) = nimble(&["check", "ownership-invalid-move.nimble"]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    assert!(stderr.contains("use of moved value"), "{stderr}");
    assert!(stderr.contains("value was moved here"), "{stderr}");

    let (code, stdout, stderr) = nimble(&["check", "ownership-invalid-partial-move.nimble"]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    assert!(stderr.contains("partially moved aggregate"), "{stderr}");
    assert!(stderr.contains("field was moved here"), "{stderr}");

    let (code, stdout, stderr) = nimble(&["run", "lifetime-last-use.nimble"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "78");

    let (code, stdout, stderr) = nimble(&["check", "lifetime-still-borrowed.nimble"]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    assert!(
        stderr.contains("cannot mutate a value while it is borrowed"),
        "{stderr}"
    );
    assert!(stderr.contains("borrow is active here"), "{stderr}");
}
