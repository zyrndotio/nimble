use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Usage:
  nimble check <file.nimble>...   check syntax, names and types
  nimble tokens <file.nimble>     print the token stream
  nimble ast <file.nimble>        print the syntax tree
  nimble ir <file.nimble>         lower and print validated IR
  nimble bytecode <file.nimble>   print verified bytecode
  nimble run <file.nimble>        execute the program in the Nimble VM
  nimble help                     print this help
  nimble --version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((flag, [])) if flag == "--version" => {
            println!("nimble {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some((flag, [])) if flag == "--help" || flag == "help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some((cmd, files)) if cmd == "check" && !files.is_empty() => {
            // Check every file; report the worst result.
            let worst = files.iter().map(|f| run(cmd, f)).max().unwrap_or(0);
            ExitCode::from(worst)
        }
        Some((cmd, [file]))
            if cmd == "tokens"
                || cmd == "ast"
                || cmd == "ir"
                || cmd == "bytecode"
                || cmd == "run" =>
        {
            ExitCode::from(run(cmd, file))
        }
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
        "tokens" => nimble_compiler::lexer::lex(&source)
            .map_err(|e| vec![e])
            .map(|tokens| {
                for t in tokens {
                    println!("{:>5}..{:<5} {:?}", t.span.start, t.span.end, t.kind);
                }
            }),
        "ast" => nimble_compiler::check(&source).map(|program| println!("{program:#?}")),
        "ir" => nimble_compiler::analyze_with_info(&source).and_then(|(program, info)| {
            let module = nimble_compiler::ir::lower(&program, &info)?;
            let errors = nimble_compiler::ir::validate(&module);
            if errors.is_empty() {
                print!("{module}");
                Ok(())
            } else {
                Err(errors)
            }
        }),
        "bytecode" => nimble_compiler::compile_bytecode(&source).map(|module| print!("{module}")),
        "run" => match nimble_compiler::compile_bytecode(&source) {
            Err(errors) => Err(errors),
            Ok(module) => {
                match nimble_compiler::vm::Vm::new(&module, nimble_compiler::vm::Config::default())
                {
                    Err(error) => {
                        render_runtime_error(path, &source, &error);
                        return 1;
                    }
                    Ok(mut vm) => match vm.run_main() {
                        Ok(_) => {
                            print!("{}", vm.output());
                            return 0;
                        }
                        Err(error) => {
                            print!("{}", vm.output());
                            render_runtime_error(path, &source, &error);
                            return 1;
                        }
                    },
                }
            }
        },
        _ => nimble_compiler::analyze(&source).map(|program| {
            let n = program.items.len();
            let s = if n == 1 { "" } else { "s" };
            println!("ok: {path} ({n} declaration{s})")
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

fn render_runtime_error(path: &str, source: &str, error: &nimble_compiler::vm::RuntimeError) {
    if let Some(span) = error.span {
        eprintln!(
            "{}",
            nimble_compiler::diagnostic::Diagnostic::typing(error.message.clone(), span)
                .render(path, source)
        );
    } else {
        eprintln!("runtime error: {}", error.message);
    }
}
