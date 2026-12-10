//! Project manifests plus native and wasm host generation.
//!
//! A project directory contains `qml-project.toml`, its QML files, and
//! optionally a shared Rust backend source.  The same backend is used by the
//! generated native host and by the generated wasm bridge.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};
use crate::web::{build_web_project, WebBuildOptions, WebBuildReport, WebImportMode};

/// Parsed `qml-project.toml`.
#[derive(Debug, Clone, Default)]
pub struct QmlProject {
    pub name: String,
    pub entry: PathBuf,
    pub title: Option<String>,
    pub output: PathBuf,
    pub minify: bool,
    pub import_mode: WebImportMode,
    pub backend: Option<PathBuf>,
    pub import_paths: Vec<PathBuf>,
}

/// Loads and validates `qml-project.toml` from a project directory.
pub fn load_project(project_dir: &Path) -> Result<QmlProject> {
    let manifest_path = project_dir.join("qml-project.toml");
    let source =
        fs::read_to_string(&manifest_path).map_err(|error| Error::io(&manifest_path, error))?;
    let value: toml::Value = source.parse().map_err(|error| {
        Error::runtime(format!(
            "failed to parse {}: {error}",
            manifest_path.display()
        ))
    })?;
    let table = value
        .as_table()
        .ok_or_else(|| Error::runtime("qml-project.toml must contain a table"))?;
    let project = table
        .get("project")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| Error::runtime("qml-project.toml is missing [project]"))?;
    let name = project
        .get("name")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| Error::runtime("qml-project.toml is missing project.name"))?
        .to_string();
    let entry = project
        .get("entry")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| Error::runtime("qml-project.toml is missing project.entry"))?;
    let backend = project
        .get("backend")
        .and_then(toml::Value::as_str)
        .map(PathBuf::from);
    let title = project
        .get("title")
        .and_then(toml::Value::as_str)
        .map(str::to_string);
    let web = table.get("web").and_then(toml::Value::as_table);
    let output = web
        .and_then(|web| web.get("output"))
        .and_then(toml::Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("dist"));
    let minify = web
        .and_then(|web| web.get("minify"))
        .and_then(toml::Value::as_bool)
        .unwrap_or(false);
    let import_mode = match web
        .and_then(|web| web.get("js-imports"))
        .and_then(toml::Value::as_str)
        .unwrap_or("esm")
        .to_ascii_lowercase()
        .as_str()
    {
        "esm" | "module" | "modules" => WebImportMode::Esm,
        "qt" | "qt-style" | "script" => WebImportMode::QtStyle,
        other => {
            return Err(Error::runtime(format!(
                "unknown web.js-imports value '{other}'"
            )))
        }
    };
    let import_paths = table
        .get("imports")
        .and_then(|imports| {
            imports.as_array().or_else(|| {
                imports
                    .as_table()
                    .and_then(|table| table.get("paths"))
                    .and_then(toml::Value::as_array)
            })
        })
        .map(|values| {
            values
                .iter()
                .filter_map(toml::Value::as_str)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default();
    let project = QmlProject {
        name,
        entry: PathBuf::from(entry),
        title,
        output,
        minify,
        import_mode,
        backend,
        import_paths,
    };
    if project.entry.is_absolute() {
        return Err(Error::runtime("project.entry must be relative"));
    }
    Ok(project)
}

/// Builds the web bundle for a project directory.
pub fn build_web(
    project_dir: &Path,
    output_override: Option<PathBuf>,
    minify_override: Option<bool>,
) -> Result<WebBuildReport> {
    let project_dir = fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let manifest = load_project(&project_dir)?;
    let output = output_override.unwrap_or_else(|| manifest.output.clone());
    let mut options = WebBuildOptions::new(&project_dir, &manifest.entry);
    options.output_dir = output;
    options.minify = minify_override.unwrap_or(manifest.minify);
    options.import_mode = manifest.import_mode;
    options.title = manifest.title.clone();
    options.import_paths = manifest.import_paths.clone();
    if let Some(backend) = &manifest.backend {
        let backend = project_dir.join(backend);
        let wasm_crate = generate_wasm_crate(&manifest, &backend)?;
        options.wasm_crate = Some(wasm_crate);
    }
    build_web_project(&options)
}

/// Generates the native host crate and returns its manifest directory.
pub fn generate_native_host(project_dir: &Path) -> Result<PathBuf> {
    let project_dir = fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let manifest = load_project(&project_dir)?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let generated = root
        .join("target")
        .join("qmlrs-generated")
        .join(sanitize(&manifest.name))
        .join("native");
    let src = generated.join("src");
    fs::create_dir_all(&src).map_err(|error| Error::io(&src, error))?;

    let package = format!("qmlrs-project-{}", sanitize(&manifest.name));
    let cargo = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dependencies]\nqmlrs = {{ path = \"{}\", default-features = false, features = [\"engine\", \"renderer\", \"window\"] }}\n\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\nopt-level = \"s\"\npanic = \"abort\"\nstrip = \"symbols\"\n",
        toml_path(root)
    );
    fs::write(generated.join("Cargo.toml"), cargo)
        .map_err(|error| Error::io(generated.join("Cargo.toml"), error))?;

    let entry = project_dir.join(&manifest.entry);
    let mut source = String::from("use qmlrs::{QmlEngine, Result};\n\n");
    if let Some(backend) = &manifest.backend {
        source.push_str(&format!(
            "#[path = \"{}\"]\nmod backend;\n\n",
            rust_path(&project_dir.join(backend))
        ));
    }
    source.push_str("fn main() -> Result<()> {\n    let mut engine = QmlEngine::new();\n");
    for path in &manifest.import_paths {
        source.push_str(&format!(
            "    engine.add_import_path(\"{}\");\n",
            rust_path(&project_dir.join(path))
        ));
    }
    if manifest.backend.is_some() {
        source.push_str("    backend::install(&mut engine);\n");
    }
    source.push_str(&format!(
        "    engine.load_file(\"{}\")?;\n    engine.run()\n}}\n",
        rust_path(&entry)
    ));
    let main = src.join("main.rs");
    fs::write(&main, source).map_err(|error| Error::io(&main, error))?;
    Ok(generated)
}

/// Builds (and optionally runs) the generated native host.
pub fn build_native(project_dir: &Path, release: bool, run: bool) -> Result<()> {
    let generated = generate_native_host(project_dir)?;
    let mut command = Command::new("cargo");
    command.arg(if run { "run" } else { "build" });
    command
        .arg("--manifest-path")
        .arg(generated.join("Cargo.toml"));
    if release {
        command.arg("--release");
    }
    let status = command
        .status()
        .map_err(|error| Error::runtime(format!("failed to run cargo: {error}")))?;
    if !status.success() {
        return Err(Error::runtime("native project build failed"));
    }
    Ok(())
}

fn generate_wasm_crate(manifest: &QmlProject, backend: &Path) -> Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let generated = root
        .join("target")
        .join("qmlrs-generated")
        .join(sanitize(&manifest.name))
        .join("wasm");
    let src = generated.join("src");
    fs::create_dir_all(&src).map_err(|error| Error::io(&src, error))?;
    let package = format!("qmlrs-project-{}-wasm", sanitize(&manifest.name));
    let cargo = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[workspace]\n\n[dependencies]\nqmlrs = {{ path = \"{}\", default-features = false }}\nqmlrs-wasm = {{ path = \"{}\" }}\n\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\nopt-level = \"s\"\npanic = \"abort\"\nstrip = \"symbols\"\n",
        toml_path(root),
        toml_path(&root.join("crates/qmlrs-wasm"))
    );
    fs::write(generated.join("Cargo.toml"), cargo)
        .map_err(|error| Error::io(generated.join("Cargo.toml"), error))?;
    let lib = format!(
        "#[path = \"{}\"]\nmod backend;\n\nqmlrs_wasm::export_backend!(backend::install);\n",
        rust_path(backend)
    );
    let lib_path = src.join("lib.rs");
    fs::write(&lib_path, lib).map_err(|error| Error::io(&lib_path, error))?;
    Ok(generated)
}

fn sanitize(name: &str) -> String {
    let mut value: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    value.make_ascii_lowercase();
    if value.is_empty() {
        value.push_str("project");
    }
    value
}

fn toml_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
}

fn rust_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
}
