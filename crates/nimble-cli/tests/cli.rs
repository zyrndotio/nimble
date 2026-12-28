use std::process::Command;

fn nimble(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_nimble"))
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"))
        .output()
        .unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    (out.status.code().unwrap(), text(out.stdout), text(out.stderr))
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
