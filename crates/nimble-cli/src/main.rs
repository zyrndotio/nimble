use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Usage:
  nimble check <file.nimble>...   check syntax and declarations
  nimble tokens <file.nimble>     print the token stream
  nimble ast <file.nimble>        print the syntax tree
  nimble --version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((flag, [])) if flag == "--version" => {
            println!("nimble {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some((flag, [])) if flag == "--help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some((cmd, files)) if cmd == "check" && !files.is_empty() => {
            // Check every file; report the worst result.
            let worst = files.iter().map(|f| run(cmd, f)).max().unwrap_or(0);
            ExitCode::from(worst)
        }
        Some((cmd, [file])) if cmd == "tokens" || cmd == "ast" => ExitCode::from(run(cmd, file)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Returns 0 on success, 1 for errors in the program, 2 for usage or I/O errors.
fn run(command: &str, path: &str) -> u8 {
    if Path::new(path).extension().and_then(|e| e.to_str()) != Some("nimble") {
        eprintln!("error: `{path}` is not a .nimble file");
        return 2;
    }
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{path}`: {e}");
            return 2;
        }
    };
    let result = match command {
        "tokens" => nimble_compiler::lexer::lex(&source).map_err(|e| vec![e]).map(|tokens| {
            for t in tokens {
                println!("{:>5}..{:<5} {:?}", t.span.start, t.span.end, t.kind);
            }
        }),
        "ast" => nimble_compiler::check(&source).map(|program| println!("{program:#?}")),
        _ => nimble_compiler::check(&source).map(|program| {
            let n = program.items.len();
            let s = if n == 1 { "" } else { "s" };
            println!("ok: {path} ({n} declaration{s}; syntax checked, types and names not yet checked)")
        }),
    };
    match result {
        Ok(()) => 0,
        Err(errors) => {
            for e in &errors {
                eprintln!("{}", e.render(path, &source));
            }
            eprintln!("{path}: {} error(s)", errors.len());
            1
        }
    }
}
