use std::path::PathBuf;

use qmlrs::project::{build_native, build_native_precompiled, build_web};

fn main() {
    if let Err(error) = run() {
        eprintln!("qmlproject: {error}");
        std::process::exit(1);
    }
}

fn run() -> qmlrs::Result<()> {
    let mut args = std::env::args().skip(1);
    let Some(command) = args.next() else {
        print_help();
        return Ok(());
    };
    if command == "--help" || command == "-h" {
        print_help();
        return Ok(());
    }
    let mut project_dir: Option<PathBuf> = None;
    let mut output: Option<PathBuf> = None;
    let mut minify: Option<bool> = None;
    let mut release = false;
    let mut run_native = command == "run";
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--project" => project_dir = Some(PathBuf::from(next(&mut args, "--project")?)),
            "--output" => output = Some(PathBuf::from(next(&mut args, "--output")?)),
            "--minify" => minify = Some(true),
            "--no-minify" => minify = Some(false),
            "--release" => release = true,
            "--run" => run_native = true,
            "--help" | "-h" => {
                print_help();
                return Ok(());
            }
            other if !other.starts_with('-') && project_dir.is_none() => {
                project_dir = Some(PathBuf::from(other));
            }
            other => {
                return Err(qmlrs::Error::runtime(format!(
                    "unknown argument '{other}' (try --help)"
                )))
            }
        }
    }
    let project_dir = project_dir.unwrap_or_else(|| PathBuf::from("."));
    match command.as_str() {
        "web" => {
            let output = output.map(|path| {
                std::env::current_dir()
                    .map(|cwd| cwd.join(&path))
                    .unwrap_or(path)
            });
            let report = build_web(&project_dir, output, minify)?;
            println!(
                "qmlproject: compiled {} component(s) to {}",
                report.component_count,
                report.output_dir.display()
            );
            for file in &report.files {
                println!("  {}", file.display());
            }
            if let Some(wasm) = &report.wasm {
                println!("  wasm: {}", wasm.display());
            }
        }
        "native" | "run" => {
            build_native(&project_dir, release, run_native)?;
        }
        "native-precompiled" => {
            let report = build_native_precompiled(&project_dir, release, run_native)?;
            println!(
                "qmlproject: precompiled {} component(s) and {} JavaScript module(s) ({} bytes) to {}",
                report.component_count,
                report.js_module_count,
                report.precompiled_bytes,
                report.generated_dir.display()
            );
        }
        other => {
            return Err(qmlrs::Error::runtime(format!(
                "unknown command '{other}' (expected web, native, native-precompiled or run)"
            )))
        }
    }
    Ok(())
}

fn next(args: &mut impl Iterator<Item = String>, flag: &str) -> qmlrs::Result<String> {
    args.next()
        .ok_or_else(|| qmlrs::Error::runtime(format!("missing value for {flag}")))
}

fn print_help() {
    println!(
        "qmlproject — build a qml-project.toml for native, precompiled native or web\n\
         \n\
         Usage:\n\
           qmlproject web [PROJECT_DIR] [--output DIR] [--minify|--no-minify]\n\
           qmlproject native [PROJECT_DIR] [--release]\n\
           qmlproject native-precompiled [PROJECT_DIR] [--release] [--run]\n\
           qmlproject run [PROJECT_DIR] [--release]\n\
         \n\
         Each project directory contains qml-project.toml, QML files and\n\
         optional shared Rust sources:\n\
         \n\
           [project]\n\
           name = \"todo\"\n\
           entry = \"Main.qml\"\n\
           title = \"qmlrs — Todo\"\n\
           icon = \"assets/icon.png\"        # optional window icon\n\
           backend = \"backend.rs\"            # optional models/IO\n\
           components = \"components.rs\"      # optional QML types in Rust\n\
         \n\
           [imports]\n\
           paths = [\"../common\"]       # optional component search paths\n\
         \n\
           [web]\n\
           output = \"dist\"\n\
           minify = false\n\
           js-imports = \"esm\""
    );
}
