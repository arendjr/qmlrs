//! Project manifests plus native and wasm host generation.
//!
//! A project directory contains `qml-project.toml`, its QML files, and
//! optionally shared Rust sources for a backend (`backend.rs`) and
//! application-defined QML components (`components.rs`).  The same sources are
//! used by the generated native host and by the generated wasm bridge.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Result};
use crate::web::{build_web_project, WebBuildOptions, WebBuildReport, WebImportMode};

/// Parsed `qml-project.toml`.
#[derive(Debug, Clone, Default)]
pub struct QmlProject {
    pub name: String,
    pub entry: PathBuf,
    pub title: Option<String>,
    pub icon: Option<PathBuf>,
    pub output: PathBuf,
    pub minify: bool,
    pub import_mode: WebImportMode,
    pub backend: Option<PathBuf>,
    pub components: Option<PathBuf>,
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
    let components = project
        .get("components")
        .and_then(toml::Value::as_str)
        .map(PathBuf::from);
    let title = project
        .get("title")
        .and_then(toml::Value::as_str)
        .map(str::to_string);
    let icon = project
        .get("icon")
        .and_then(toml::Value::as_str)
        .map(PathBuf::from);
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
        icon,
        output,
        minify,
        import_mode,
        backend,
        components,
        import_paths,
    };
    if project.entry.is_absolute() {
        return Err(Error::runtime("project.entry must be relative"));
    }
    if project.icon.as_ref().is_some_and(|icon| icon.is_absolute()) {
        return Err(Error::runtime("project.icon must be relative"));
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
    options.icon = manifest.icon.clone();
    options.import_paths = manifest.import_paths.clone();
    options.custom_components = manifest.components.is_some();
    if manifest.backend.is_some() || manifest.components.is_some() {
        let backend = manifest
            .backend
            .as_ref()
            .map(|backend| project_dir.join(backend));
        let components = manifest
            .components
            .as_ref()
            .map(|components| project_dir.join(components));
        let wasm_crate = generate_wasm_crate(&manifest, backend.as_deref(), components.as_deref())?;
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
    let uses_file_dialog = uses_type(&project_dir, &manifest, "FileDialog");
    let mut features = vec!["engine", "renderer", "window", "qml-parser"];
    if uses_file_dialog {
        // Only projects that actually use FileDialog pay for the XDG portal
        // client (and its D-Bus dependencies) and the embedded QML dialog.
        features.push("native-dialogs");
        features.push("file-dialog");
    }
    if manifest.backend.is_some()
        || manifest.components.is_some()
        || uses_type(&project_dir, &manifest, "Image")
    {
        features.push("images");
    }
    if uses_type(&project_dir, &manifest, "WebView") {
        // WebView pulls in the Servo web engine; only link it for projects
        // that actually declare a WebView.
        features.push("webview");
    }
    let features = features
        .into_iter()
        .map(|feature| format!("\"{feature}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let cargo = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dependencies]\nqmlrs = {{ path = \"{}\", default-features = false, features = [{features}] }}\n\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\nopt-level = \"s\"\npanic = \"abort\"\nstrip = \"symbols\"\n\n[profile.dev]\nopt-level = 2\n\n[profile.dev.package.\"*\"]\nopt-level = 2\n",
        toml_path(root)
    );
    write_generated(&generated.join("Cargo.toml"), cargo.as_bytes())?;

    let entry = project_dir.join(&manifest.entry);
    let mut source = String::from("use qmlrs::{QmlEngine, Result};\n\n");
    if let Some(backend) = &manifest.backend {
        source.push_str(&format!(
            "#[path = \"{}\"]\nmod backend;\n\n",
            rust_path(&project_dir.join(backend))
        ));
    }
    if let Some(components) = &manifest.components {
        source.push_str(&format!(
            "#[path = \"{}\"]\nmod components;\n\n",
            rust_path(&project_dir.join(components))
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
    if manifest.components.is_some() {
        source.push_str("    components::install(&mut engine);\n");
    }
    source.push_str(&format!(
        "    engine.load_file(\"{}\")?;\n    {}\n}}\n",
        rust_path(&entry),
        native_run_call(&project_dir, &manifest)
    ));
    let main = src.join("main.rs");
    write_generated(&main, source.as_bytes())?;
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

/// Result of generating/building a precompiled native host.
#[derive(Debug, Clone)]
pub struct NativePrecompiledReport {
    pub generated_dir: PathBuf,
    pub component_count: usize,
    pub js_module_count: usize,
    pub precompiled_bytes: usize,
}

/// Generates a native host whose reachable QML files are precompiled at build
/// time and embedded into the executable.
pub fn generate_native_precompiled_host(project_dir: &Path) -> Result<PathBuf> {
    Ok(generate_native_precompiled_host_with_report(project_dir)?.0)
}

fn generate_native_precompiled_host_with_report(
    project_dir: &Path,
) -> Result<(PathBuf, NativePrecompiledReport)> {
    let project_dir = fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let manifest = load_project(&project_dir)?;
    let entry = project_dir.join(&manifest.entry);
    let import_paths: Vec<PathBuf> = manifest
        .import_paths
        .iter()
        .map(|path| project_dir.join(path))
        .collect();
    let compiled = crate::precompile::compile_project(
        &project_dir,
        &entry,
        &import_paths,
        manifest.components.is_some(),
        manifest.import_mode,
    )?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let generated = root
        .join("target")
        .join("qmlrs-generated")
        .join(sanitize(&manifest.name))
        .join("native-precompiled");
    let src = generated.join("src");
    fs::create_dir_all(&src).map_err(|error| Error::io(&src, error))?;
    let package = format!("qmlrs-project-{}-precompiled", sanitize(&manifest.name));
    let uses_file_dialog = compiled.used_types.contains("FileDialog");
    let has_runtime_extensions = manifest.backend.is_some() || manifest.components.is_some();
    let mut features = vec!["engine", "renderer", "window"];
    if manifest.backend.is_some() {
        // Backends may load additional QML source at runtime (for example the
        // editor's live preview), so keep the source parser available.
        features.push("qml-parser");
    }
    if uses_file_dialog || manifest.backend.is_some() {
        features.push("file-dialog");
    }
    if uses_file_dialog {
        features.push("native-dialogs");
    }
    if has_runtime_extensions || compiled.used_types.contains("Image") {
        features.push("images");
    }
    if compiled.used_types.contains("WebView") {
        features.push("webview");
    }
    let features = features
        .into_iter()
        .map(|feature| format!("\"{feature}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let cargo = format!(
        "[package]\nname = \"{package}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dependencies]\nqmlrs = {{ path = \"{}\", default-features = false, features = [{features}] }}\n\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\nopt-level = \"s\"\npanic = \"abort\"\nstrip = \"symbols\"\n\n[profile.dev]\nopt-level = 2\n\n[profile.dev.package.\"*\"]\nopt-level = 2\n",
        toml_path(root)
    );
    write_generated(&generated.join("Cargo.toml"), cargo.as_bytes())?;
    let blob_path = generated.join("precompiled.qmlrs");
    let precompiled_bytes = compiled.bytes.len();
    write_generated(&blob_path, &compiled.bytes)?;

    let mut source = String::from("use qmlrs::{JsImportMode, QmlEngine, Result};\n\n");
    if let Some(backend) = &manifest.backend {
        source.push_str(&format!(
            "#[path = \"{}\"]\nmod backend;\n\n",
            rust_path(&project_dir.join(backend))
        ));
    }
    if let Some(components) = &manifest.components {
        source.push_str(&format!(
            "#[path = \"{}\"]\nmod components;\n\n",
            rust_path(&project_dir.join(components))
        ));
    }
    source.push_str("const PRECOMPILED: &[u8] = include_bytes!(\"../precompiled.qmlrs\");\n\n");
    source.push_str("fn main() -> Result<()> {\n    let mut engine = QmlEngine::new();\n");
    source.push_str(match manifest.import_mode {
        WebImportMode::Esm => "    engine.set_js_import_mode(JsImportMode::Esm);\n",
        WebImportMode::QtStyle => "    engine.set_js_import_mode(JsImportMode::QtStyle);\n",
    });
    if manifest.backend.is_some() {
        source.push_str("    backend::install(&mut engine);\n");
    }
    if manifest.components.is_some() {
        source.push_str("    components::install(&mut engine);\n");
    }
    source.push_str(&format!(
        "    engine.load_precompiled(PRECOMPILED)?;\n    {}\n}}\n",
        native_run_call(&project_dir, &manifest)
    ));
    let main = src.join("main.rs");
    write_generated(&main, source.as_bytes())?;
    let report = NativePrecompiledReport {
        generated_dir: generated.clone(),
        component_count: compiled.component_count,
        js_module_count: compiled.js_module_count,
        precompiled_bytes,
    };
    Ok((generated, report))
}

/// Builds (and optionally runs) a native host with precompiled embedded QML.
pub fn build_native_precompiled(
    project_dir: &Path,
    release: bool,
    run: bool,
) -> Result<NativePrecompiledReport> {
    let (generated, report) = generate_native_precompiled_host_with_report(project_dir)?;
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
        return Err(Error::runtime("native precompiled project build failed"));
    }
    Ok(report)
}

fn generate_wasm_crate(
    manifest: &QmlProject,
    backend: Option<&Path>,
    components: Option<&Path>,
) -> Result<PathBuf> {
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
    write_generated(&generated.join("Cargo.toml"), cargo.as_bytes())?;
    let mut lib = String::new();
    if let Some(backend) = backend {
        lib.push_str(&format!(
            "#[path = \"{}\"]\nmod backend;\n",
            rust_path(backend)
        ));
    }
    if let Some(components) = components {
        lib.push_str(&format!(
            "#[path = \"{}\"]\nmod components;\n",
            rust_path(components)
        ));
    }
    lib.push('\n');
    match (backend.is_some(), components.is_some()) {
        (true, true) => {
            lib.push_str("qmlrs_wasm::export_host!(backend::install, components::install);\n")
        }
        (true, false) => lib.push_str("qmlrs_wasm::export_backend!(backend::install);\n"),
        (false, true) => lib.push_str("qmlrs_wasm::export_components!(components::install);\n"),
        (false, false) => {
            return Err(Error::runtime(
                "wasm host generation requires a backend or components source",
            ))
        }
    }
    let lib_path = src.join("lib.rs");
    write_generated(&lib_path, lib.as_bytes())?;
    Ok(generated)
}

fn write_generated(path: &Path, contents: &[u8]) -> Result<()> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "generated".into());
    let temporary = path.with_file_name(format!(
        ".{name}.{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&temporary, contents).map_err(|error| Error::io(&temporary, error))?;
    fs::rename(&temporary, path).map_err(|error| {
        let _ = fs::remove_file(&temporary);
        Error::io(path, error)
    })
}

fn uses_type(project_dir: &Path, manifest: &QmlProject, type_name: &str) -> bool {
    let mut roots = vec![project_dir.to_path_buf()];
    for path in &manifest.import_paths {
        roots.push(project_dir.join(path));
    }
    roots
        .into_iter()
        .any(|root| directory_uses_type(&root, type_name, 0))
}

fn directory_uses_type(directory: &Path, type_name: &str, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return false;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if matches!(name, "target" | ".git" | "dist" | "node_modules") {
                continue;
            }
            if directory_uses_type(&path, type_name, depth + 1) {
                return true;
            }
        } else if path.extension().and_then(|extension| extension.to_str()) == Some("qml") {
            if let Ok(source) = fs::read_to_string(&path) {
                if source.contains(type_name) {
                    return true;
                }
            }
        }
    }
    false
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
    rust_string(&path.to_string_lossy())
}

fn rust_string(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn native_run_call(project_dir: &Path, manifest: &QmlProject) -> String {
    let mut fields = vec![format!(
        "app_id: Some(\"{}\".to_string())",
        rust_string(&manifest.name)
    )];
    if let Some(icon) = &manifest.icon {
        let icon = project_dir.join(icon);
        fields.push(format!(
            "icon: Some(std::path::PathBuf::from(\"{}\"))",
            rust_path(&icon)
        ));
    }
    format!(
        "engine.run_with_options(qmlrs::RunOptions {{\n        {},\n        ..qmlrs::RunOptions::default()\n    }})",
        fields.join(",\n        ")
    )
}
