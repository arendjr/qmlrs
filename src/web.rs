//! Build-time QML to web compiler.
//!
//! The compiler parses QML at build time, resolves file-based components and
//! JavaScript imports, and emits a self-contained web bundle:
//!
//! - `index.html` bootstraps the application.
//! - `styles.css` contains the base styles plus precompiled static styles.
//! - `qmlrs-runtime.js` is the shared browser runtime.
//! - `project.js` describes the compiled component tree for the project.
//! - optionally `app.wasm` + `qmlrs-wasm.js` for Rust-backed code.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::builtins;
use crate::error::{Error, Result};
use crate::js;
use crate::parser::{self, ObjectDecl, PropertyKind, ValueExpr};
use crate::value::Value;

const RUNTIME_JS: &str = include_str!("web/runtime.js");
const BASE_CSS: &str = include_str!("web/base.css");

/// JavaScript import style used by the generated web project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WebImportMode {
    /// Standard ECMAScript modules (`export`/`import`).
    #[default]
    Esm,
    /// Qt-style script imports: all top-level declarations are exported.
    QtStyle,
}

/// Options for [`build_web_project`].
#[derive(Debug, Clone)]
pub struct WebBuildOptions {
    /// Directory that contains the QML project (used for relative paths and
    /// for copying JavaScript modules).
    pub project_dir: PathBuf,
    /// Entry `.qml` file, relative to `project_dir` unless absolute.
    pub entry: PathBuf,
    /// Output directory for the generated bundle.
    pub output_dir: PathBuf,
    /// Minify generated JavaScript and CSS.
    pub minify: bool,
    /// JavaScript import style.
    pub import_mode: WebImportMode,
    /// Optional document title for `index.html`.
    pub title: Option<String>,
    /// Optional Rust crate compiled to a WebAssembly bundle.
    pub wasm_crate: Option<PathBuf>,
    /// Whether unknown QML types may be application-defined Rust components.
    pub custom_components: bool,
    /// Extra QML component search paths, relative to the project directory.
    pub import_paths: Vec<PathBuf>,
}

impl WebBuildOptions {
    pub fn new(project_dir: impl Into<PathBuf>, entry: impl Into<PathBuf>) -> Self {
        let project_dir = project_dir.into();
        let entry = entry.into();
        let output_dir = project_dir.join("dist");
        Self {
            project_dir,
            entry,
            output_dir,
            minify: false,
            import_mode: WebImportMode::Esm,
            title: None,
            wasm_crate: None,
            custom_components: false,
            import_paths: Vec::new(),
        }
    }
}

/// Result of a web build.
#[derive(Debug, Clone)]
pub struct WebBuildReport {
    pub output_dir: PathBuf,
    pub entry: PathBuf,
    pub files: Vec<PathBuf>,
    pub wasm: Option<PathBuf>,
    pub component_count: usize,
}

/// Compiles a QML project into a browser bundle.
pub fn build_web_project(options: &WebBuildOptions) -> Result<WebBuildReport> {
    let project_dir =
        fs::canonicalize(&options.project_dir).unwrap_or_else(|_| options.project_dir.clone());
    let entry = if options.entry.is_absolute() {
        options.entry.clone()
    } else {
        project_dir.join(&options.entry)
    };
    let entry = fs::canonicalize(&entry).unwrap_or(entry);
    if !entry.exists() {
        return Err(Error::io(&entry, "entry QML file does not exist"));
    }

    let output_dir = if options.output_dir.is_absolute() {
        options.output_dir.clone()
    } else {
        project_dir.join(&options.output_dir)
    };
    fs::create_dir_all(&output_dir).map_err(|error| Error::io(&output_dir, error))?;
    let modules_dir = output_dir.join("modules");
    fs::create_dir_all(&modules_dir).map_err(|error| Error::io(&modules_dir, error))?;

    let mut compiler = Compiler {
        project_dir: project_dir.clone(),
        output_dir: output_dir.clone(),
        import_mode: options.import_mode,
        components: Vec::new(),
        component_by_path: HashMap::new(),
        js_import_statements: Vec::new(),
        js_vars: HashMap::new(),
        used_types: BTreeSet::new(),
        assets: BTreeSet::new(),
        css_rules: Vec::new(),
        node_counter: 0,
        title: options.title.clone(),
        wasm: options.wasm_crate.clone(),
        custom_components: options.custom_components,
        global_import_paths: options
            .import_paths
            .iter()
            .map(|path| {
                if path.is_absolute() {
                    path.clone()
                } else {
                    project_dir.join(path)
                }
            })
            .collect(),
    };
    let root_id = compiler.compile_component_file(&entry)?;
    let title = options
        .title
        .clone()
        .or_else(|| compiler.title.clone())
        .unwrap_or_else(|| "qmlrs".to_string());
    let project_js = compiler.assemble_project(root_id, Some(&title));

    let mut files = Vec::new();
    let runtime_source = if options.minify {
        minify_js(RUNTIME_JS)
    } else {
        RUNTIME_JS.to_string()
    };
    write_output(&output_dir, "qmlrs-runtime.js", &runtime_source, &mut files)?;

    let project_source = if options.minify {
        minify_js(&project_js)
    } else {
        project_js
    };
    write_output(&output_dir, "project.js", &project_source, &mut files)?;

    let mut css = format!("{BASE_CSS}\n{}", compiler.css_rules.join("\n"));
    if options.minify {
        css = minify_css(&css);
    }
    write_output(&output_dir, "styles.css", &css, &mut files)?;

    let title = options.title.clone().unwrap_or_else(|| "qmlrs".to_string());
    let html = index_html(&title);
    write_output(&output_dir, "index.html", &html, &mut files)?;

    fs::write(
        output_dir.join("package.json"),
        "{\"type\":\"module\",\"private\":true}\n",
    )
    .map_err(|error| Error::io(output_dir.join("package.json"), error))?;

    // JavaScript modules are copied preserving their project-relative layout so
    // relative imports between user modules keep working.
    copy_javascript_modules(&project_dir, &output_dir, &mut files)?;
    copy_assets(&project_dir, &output_dir, &compiler.assets, &mut files)?;

    let wasm = if let Some(crate_dir) = &options.wasm_crate {
        let crate_dir = if crate_dir.is_absolute() {
            crate_dir.clone()
        } else {
            project_dir.join(crate_dir)
        };
        Some(build_wasm_bundle(&crate_dir, &output_dir, &mut files)?)
    } else {
        None
    };

    Ok(WebBuildReport {
        output_dir,
        entry,
        files,
        wasm,
        component_count: compiler.components.len(),
    })
}

fn write_output(
    output_dir: &Path,
    name: &str,
    contents: &str,
    files: &mut Vec<PathBuf>,
) -> Result<()> {
    let path = output_dir.join(name);
    fs::write(&path, contents).map_err(|error| Error::io(&path, error))?;
    files.push(path);
    Ok(())
}

fn index_html(title: &str) -> String {
    let title = html_escape(title);
    format!(
        "<!doctype html>\n\
         <html lang=\"en\">\n\
         <head>\n\
         <meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n\
         <link rel=\"stylesheet\" href=\"./styles.css\">\n\
         </head>\n\
         <body>\n\
         <div id=\"qmlrs-root\"></div>\n\
         <script type=\"module\" src=\"./project.js\"></script>\n\
         </body>\n\
         </html>\n"
    )
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// ---------------------------------------------------------------------------
// Compiler
// ---------------------------------------------------------------------------

struct Compiler {
    project_dir: PathBuf,
    output_dir: PathBuf,
    import_mode: WebImportMode,
    components: Vec<CompiledComponent>,
    component_by_path: HashMap<PathBuf, usize>,
    js_import_statements: Vec<String>,
    js_vars: HashMap<PathBuf, String>,
    used_types: BTreeSet<String>,
    assets: BTreeSet<PathBuf>,
    css_rules: Vec<String>,
    node_counter: usize,
    title: Option<String>,
    wasm: Option<PathBuf>,
    custom_components: bool,
    global_import_paths: Vec<PathBuf>,
}

struct CompiledComponent {
    name: String,
    path: PathBuf,
    root_js: String,
    imports: Vec<JsBinding>,
}

struct JsBinding {
    alias: Option<String>,
    module_var: String,
}

struct NodeContext {
    base_dir: PathBuf,
    search_paths: Vec<PathBuf>,
}

impl Compiler {
    /// Compile a component that ships inside qmlrs (currently `FileDialog`).
    fn compile_embedded(&mut self, type_name: &str) -> Result<Option<usize>> {
        let source = match type_name {
            "FileDialog" => include_str!("qml/FileDialog.qml"),
            _ => return Ok(None),
        };
        let key = self
            .project_dir
            .join("__qmlrs_embedded__")
            .join(format!("{type_name}.qml"));
        if let Some(id) = self.component_by_path.get(&key) {
            return Ok(Some(*id));
        }
        let id = self.components.len();
        self.component_by_path.insert(key.clone(), id);
        self.components.push(CompiledComponent {
            name: type_name.to_string(),
            path: key,
            root_js: String::new(),
            imports: Vec::new(),
        });
        let document = parser::parse_document(source)?;
        let context = NodeContext {
            base_dir: self.project_dir.clone(),
            search_paths: self.global_import_paths.clone(),
        };
        let root_js = self.compile_node(&document.root, &context)?;
        self.components[id].root_js = root_js;
        Ok(Some(id))
    }

    fn compile_component_file(&mut self, path: &Path) -> Result<usize> {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(id) = self.component_by_path.get(&canonical) {
            return Ok(*id);
        }
        let id = self.components.len();
        self.component_by_path.insert(canonical.clone(), id);
        self.components.push(CompiledComponent {
            name: canonical
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("component_{id}")),
            path: canonical.clone(),
            root_js: String::new(),
            imports: Vec::new(),
        });

        let source =
            fs::read_to_string(&canonical).map_err(|error| Error::io(&canonical, error))?;
        let document = parser::parse_document(&source)?;
        let base_dir = canonical.parent().unwrap_or(Path::new(".")).to_path_buf();
        let mut search_paths = self.global_import_paths.clone();
        let mut imports = Vec::new();
        for import in &document.imports {
            if !import.is_file {
                continue;
            }
            if is_javascript_import(import) {
                let module_path = base_dir.join(&import.uri);
                let module_var = self.register_js_module(&module_path)?;
                imports.push(JsBinding {
                    alias: import.qualifier.clone(),
                    module_var,
                });
            } else {
                search_paths.push(base_dir.join(&import.uri));
            }
        }
        let context = NodeContext {
            base_dir,
            search_paths,
        };
        let root_js = self.compile_node(&document.root, &context)?;
        if let Some(assignment) = document.root.assignment("title") {
            if let ValueExpr::Binding(source) = &assignment.value {
                if self.title.is_none() {
                    if let Some(Literal::Str(title)) = parse_literal(source) {
                        self.title = Some(title);
                    }
                }
            }
        }

        let component = &mut self.components[id];
        component.root_js = root_js;
        component.imports = imports;
        Ok(id)
    }

    fn register_js_module(&mut self, path: &Path) -> Result<String> {
        let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(var) = self.js_vars.get(&canonical) {
            return Ok(var.clone());
        }
        if !canonical.exists() {
            return Err(Error::io(&canonical, "JavaScript module does not exist"));
        }
        let relative = canonical.strip_prefix(&self.project_dir).map_err(|_| {
            Error::runtime(format!(
                "JavaScript module '{}' is outside the project directory '{}'",
                canonical.display(),
                self.project_dir.display()
            ))
        })?;
        let relative = path_to_url(relative);
        let var = format!("__qmljs_{}", self.js_vars.len());
        let import_path = match self.import_mode {
            WebImportMode::Esm => format!("./modules/{relative}"),
            WebImportMode::QtStyle => {
                let source =
                    fs::read_to_string(&canonical).map_err(|error| Error::io(&canonical, error))?;
                let names = js::top_level_declarations(&source);
                let mut wrapper = source;
                wrapper.push('\n');
                if !names.is_empty() {
                    wrapper.push_str("export { ");
                    wrapper.push_str(&names.join(", "));
                    wrapper.push_str(" };\n");
                }
                let wrapper_rel = format!("{relative}.qt.mjs");
                let wrapper_path = self.output_dir.join("modules").join(&wrapper_rel);
                if let Some(parent) = wrapper_path.parent() {
                    fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
                }
                fs::write(&wrapper_path, wrapper)
                    .map_err(|error| Error::io(&wrapper_path, error))?;
                format!("./modules/{wrapper_rel}")
            }
        };
        self.js_import_statements
            .push(format!("import * as {var} from \"{import_path}\";"));
        self.js_vars.insert(canonical, var.clone());
        Ok(var)
    }

    fn compile_node(&mut self, decl: &ObjectDecl, context: &NodeContext) -> Result<String> {
        let type_name = if let Some(id) = self.compile_embedded(&decl.type_name)? {
            format!("@{id}")
        } else if builtins::is_builtin(&decl.type_name) {
            self.used_types.insert(decl.type_name.clone());
            decl.type_name.clone()
        } else {
            match self.resolve_component(&decl.type_name, context) {
                Ok(path) => {
                    let id = self.compile_component_file(&path)?;
                    format!("@{id}")
                }
                Err(_) if self.custom_components => {
                    // Application-defined Rust component.  The browser runtime
                    // asks the wasm bridge for the generated object tree.
                    format!("@custom:{}", decl.type_name)
                }
                Err(error) => return Err(error),
            }
        };

        let mut id = String::new();
        let mut properties = Vec::new();
        let mut functions = Vec::new();
        let mut signals = Vec::new();
        let mut assignments = Vec::new();
        let mut handlers = Vec::new();
        let mut children = Vec::new();

        for declaration in &decl.properties {
            properties.push(format!(
                "[{}, {}, {}]",
                js_string(&declaration.name),
                js_string(property_kind_name(declaration.kind)),
                declaration
                    .default
                    .as_ref()
                    .map(|value| js_string(&value_expr_source(value)))
                    .unwrap_or_else(|| "null".into())
            ));
        }
        for function in &decl.functions {
            functions.push(format!(
                "{}: {{p: [{}], b: {}}}",
                js_string(&function.name),
                function
                    .parameters
                    .iter()
                    .map(|name| js_string(name))
                    .collect::<Vec<_>>()
                    .join(", "),
                js_string(&function.body)
            ));
        }
        for signal in &decl.signals {
            signals.push(format!(
                "{}: [{}]",
                js_string(&signal.name),
                signal
                    .parameters
                    .iter()
                    .map(|name| js_string(name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }

        let mut static_values: BTreeMap<String, Literal> = BTreeMap::new();
        for assignment in &decl.assignments {
            if assignment.name == "id" {
                if let ValueExpr::Binding(source) = &assignment.value {
                    let candidate = source.trim();
                    if is_identifier(candidate) {
                        id = candidate.to_string();
                    }
                }
                continue;
            }
            if let Some(signal) = handler_signal_name(&assignment.name) {
                let ValueExpr::Binding(source) = &assignment.value else {
                    continue;
                };
                let parameters = decl
                    .signals
                    .iter()
                    .find(|declaration| {
                        declaration.name == signal || lower_first(&declaration.name) == signal
                    })
                    .map(|declaration| declaration.parameters.clone())
                    .unwrap_or_default();
                handlers.push(format!(
                    "[{}, {}, [{}]]",
                    js_string(&signal),
                    js_string(source),
                    parameters
                        .iter()
                        .map(|parameter| js_string(parameter))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                continue;
            }
            let value = match &assignment.value {
                ValueExpr::Binding(source) => {
                    let source =
                        self.rewrite_image_source(decl, &assignment.name, source, context)?;
                    if let Some(literal) = parse_literal(&source) {
                        static_values.insert(assignment.name.clone(), literal);
                    }
                    format!("{{e: {}}}", js_string(&source))
                }
                ValueExpr::Object(nested) => {
                    if is_template_assignment(&assignment.name, nested, decl) {
                        let template = if nested.type_name == "Component" {
                            match nested.children.first() {
                                Some(child) => Some(self.compile_node(child, context)?),
                                None => None,
                            }
                        } else {
                            Some(self.compile_node(nested, context)?)
                        };
                        match template {
                            Some(template) => format!("{{t: {template}}}"),
                            None => "{t: null}".into(),
                        }
                    } else {
                        format!("{{o: {}}}", self.compile_node(nested, context)?)
                    }
                }
                ValueExpr::Array(values) => {
                    let mut items = Vec::new();
                    for value in values {
                        match value {
                            ValueExpr::Binding(source) => {
                                items.push(format!("{{e: {}}}", js_string(source)))
                            }
                            ValueExpr::Object(nested) => items
                                .push(format!("{{o: {}}}", self.compile_node(nested, context)?)),
                            ValueExpr::Array(_) => items.push("{r: []}".into()),
                        }
                    }
                    format!("{{r: [{}]}}", items.join(", "))
                }
            };
            assignments.push(format!("[{}, {}]", js_string(&assignment.name), value));
        }

        for child in &decl.children {
            children.push(self.compile_node(child, context)?);
        }

        let css = self.static_css(&type_name, &static_values);
        let mut fields = vec![format!("t: {}", js_string(&type_name))];
        if !id.is_empty() {
            fields.push(format!("id: {}", js_string(&id)));
        }
        if !properties.is_empty() {
            fields.push(format!("p: [{}]", properties.join(", ")));
        }
        if !functions.is_empty() {
            fields.push(format!("f: {{{}}}", functions.join(", ")));
        }
        if !signals.is_empty() {
            fields.push(format!("s: {{{}}}", signals.join(", ")));
        }
        if !assignments.is_empty() {
            fields.push(format!("a: [{}]", assignments.join(", ")));
        }
        if !handlers.is_empty() {
            fields.push(format!("h: [{}]", handlers.join(", ")));
        }
        if !children.is_empty() {
            fields.push(format!("c: [{}]", children.join(", ")));
        }
        if let Some(css) = css {
            fields.push(format!("css: {}", js_string(&css)));
        }
        Ok(format!("{{{}}}", fields.join(", ")))
    }

    fn rewrite_image_source(
        &mut self,
        decl: &ObjectDecl,
        name: &str,
        source: &str,
        context: &NodeContext,
    ) -> Result<String> {
        if decl.type_name != "Image" || name != "source" {
            return Ok(source.to_string());
        }
        let Some(Literal::Str(path)) = parse_literal(source) else {
            return Ok(source.to_string());
        };
        if path.starts_with("http:")
            || path.starts_with("https:")
            || path.starts_with("data:")
            || path.starts_with("qrc:")
            || path.starts_with('/')
        {
            return Ok(source.to_string());
        }
        let resolved = context.base_dir.join(&path);
        if !resolved.exists() {
            return Ok(source.to_string());
        }
        let relative = resolved.strip_prefix(&self.project_dir).map_err(|_| {
            Error::runtime(format!(
                "image '{}' is outside the project directory '{}'",
                resolved.display(),
                self.project_dir.display()
            ))
        })?;
        self.assets.insert(relative.to_path_buf());
        Ok(js_string(&path_to_url(relative)))
    }

    fn resolve_component(&self, type_name: &str, context: &NodeContext) -> Result<PathBuf> {
        let relative = format!("{}.qml", type_name.replace('.', "/"));
        let mut candidates = vec![context.base_dir.join(&relative)];
        for path in &context.search_paths {
            candidates.push(path.join(&relative));
        }
        for candidate in candidates {
            if candidate.exists() {
                return Ok(candidate);
            }
        }
        Err(Error::UnknownType(type_name.to_string()))
    }

    fn static_css(
        &mut self,
        type_name: &str,
        values: &BTreeMap<String, Literal>,
    ) -> Option<String> {
        let mut declarations: BTreeMap<String, String> = BTreeMap::new();
        let mut border_width = None;
        let mut border_color = None;
        for (name, value) in values {
            match name.as_str() {
                "color" => match type_name {
                    "Rectangle" | "Window" | "ApplicationWindow" => {
                        if let Some(color) = value.as_css_color() {
                            declarations.insert("background-color".into(), color);
                        }
                    }
                    "Text" | "TextEdit" | "TextInput" => {
                        if let Some(color) = value.as_css_color() {
                            declarations.insert("color".into(), color);
                        }
                    }
                    _ => {}
                },
                "radius" => {
                    if let Some(number) = value.as_number() {
                        declarations.insert("border-radius".into(), format!("{number}px"));
                    }
                }
                "border.width" => {
                    if let Some(number) = value.as_number() {
                        border_width = Some(number);
                    }
                }
                "border.color" => {
                    border_color = value.as_css_color();
                }
                "font.pixelSize" => {
                    if let Some(number) = value.as_number() {
                        declarations.insert("font-size".into(), format!("{number}px"));
                    }
                }
                "font.family" => {
                    if let Some(family) = value.as_string() {
                        declarations.insert("font-family".into(), family);
                    }
                }
                "font.bold" => {
                    if let Some(bold) = value.as_bool() {
                        declarations.insert(
                            "font-weight".into(),
                            if bold { "700" } else { "400" }.into(),
                        );
                    }
                }
                "font.italic" => {
                    if let Some(italic) = value.as_bool() {
                        declarations.insert(
                            "font-style".into(),
                            if italic { "italic" } else { "normal" }.into(),
                        );
                    }
                }
                "opacity" => {
                    if let Some(number) = value.as_number() {
                        declarations.insert("opacity".into(), number.to_string());
                    }
                }
                _ => {}
            }
        }
        if let Some(width) = border_width.filter(|width| *width > 0.0) {
            let color = border_color.unwrap_or_else(|| "#000000".into());
            declarations.insert("border".into(), format!("{width}px solid {color}"));
        }
        if declarations.is_empty() {
            return None;
        }
        self.node_counter += 1;
        let class = format!("qmlrs-n{}", self.node_counter);
        let body = declarations
            .iter()
            .map(|(property, value)| format!("{property}: {value};"))
            .collect::<Vec<_>>()
            .join(" ");
        self.css_rules.push(format!(".{class} {{ {body} }}"));
        Some(class)
    }

    fn assemble_project(&self, root_id: usize, title: Option<&str>) -> String {
        let mut output = String::new();
        output.push_str("import \"./qmlrs-runtime.js\";\n");
        if self.wasm.is_some() {
            output.push_str(
                "import { loadWasm } from \"./qmlrs-wasm.js\";\nconst __qmlrs_wasm = await loadWasm();\n",
            );
        }
        for import in &self.js_import_statements {
            output.push_str(import);
            output.push('\n');
        }
        output.push_str("\nconst __qmlrs_defaults = {\n");
        for type_name in &self.used_types {
            let properties = builtins::default_properties(type_name);
            let mut entries = Vec::new();
            for (name, slot) in properties {
                entries.push(format!(
                    "{}: {}",
                    js_string(&name),
                    value_to_js(&slot.value)
                ));
            }
            output.push_str(&format!(
                "  {}: {{{}}},\n",
                js_string(type_name),
                entries.join(", ")
            ));
        }
        output.push_str("};\n\nconst __qmlrs_components = {\n");
        for (id, component) in self.components.iter().enumerate() {
            let imports = component
                .imports
                .iter()
                .map(|import| {
                    format!(
                        "{{alias: {}, module: {}}}",
                        import
                            .alias
                            .as_ref()
                            .map(|alias| js_string(alias))
                            .unwrap_or_else(|| "null".into()),
                        import.module_var
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            output.push_str(&format!(
                "  \"{id}\": {{name: {}, path: {}, imports: [{}], root: {}}},\n",
                js_string(&component.name),
                js_string(
                    &component
                        .path
                        .strip_prefix(&self.project_dir)
                        .unwrap_or(&component.path)
                        .display()
                        .to_string(),
                ),
                imports,
                component.root_js
            ));
        }
        output.push_str("};\n\n");
        let wasm = if self.wasm.is_some() {
            "__qmlrs_wasm"
        } else {
            "null"
        };
        output.push_str(&format!(
            "QmlRs.run({{components: __qmlrs_components, root: \"{root_id}\", defaults: __qmlrs_defaults, title: {}, wasm: {wasm}}});\n",
            title
                .map(js_string)
                .unwrap_or_else(|| "null".into())
        ));
        output
    }
}

fn value_expr_source(value: &ValueExpr) -> String {
    match value {
        ValueExpr::Binding(source) => source.clone(),
        ValueExpr::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(value_expr_source)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ValueExpr::Object(_) => "null".into(),
    }
}

fn property_kind_name(kind: PropertyKind) -> &'static str {
    match kind {
        PropertyKind::Var => "var",
        PropertyKind::Int => "int",
        PropertyKind::Real => "real",
        PropertyKind::Bool => "bool",
        PropertyKind::String => "string",
        PropertyKind::Color => "color",
        PropertyKind::Url => "url",
        PropertyKind::List => "list",
        PropertyKind::Alias => "alias",
    }
}

fn is_javascript_import(import: &parser::Import) -> bool {
    import.is_file
        && (import.uri.ends_with(".js")
            || import.uri.ends_with(".mjs")
            || import.uri.ends_with(".jsx"))
}

fn is_template_assignment(name: &str, nested: &ObjectDecl, parent: &ObjectDecl) -> bool {
    matches!(name, "delegate" | "sourceComponent")
        || nested.type_name == "Component"
        || parent
            .properties
            .iter()
            .find(|property| property.name == name)
            .is_some_and(|property| property.type_name == "Component")
}

fn handler_signal_name(name: &str) -> Option<String> {
    if name.starts_with("on") && name.len() > 2 {
        let mut chars = name[2..].chars();
        if chars.next().is_some_and(char::is_uppercase) {
            return Some(lower_first(&name[2..]));
        }
    }
    None
}

fn lower_first(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn is_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_alphabetic() || first == '_' || first == '$')
        && chars.all(|ch| ch.is_alphanumeric() || ch == '_' || ch == '$')
}

fn path_to_url(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn js_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            '\u{2028}' => output.push_str("\\u2028"),
            '\u{2029}' => output.push_str("\\u2029"),
            ch if ch.is_control() => output.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => output.push(ch),
        }
    }
    output.push('"');
    output
}

fn value_to_js(value: &Value) -> String {
    match value {
        Value::Undefined => "undefined".into(),
        Value::Null => "null".into(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => {
            if value.fract() == 0.0 && value.is_finite() {
                format!("{value:.1}")
            } else {
                value.to_string()
            }
        }
        Value::String(value) => js_string(value),
        Value::Color(color) => js_string(&color.to_css()),
        Value::List(values) => format!(
            "[{}]",
            values
                .iter()
                .map(value_to_js)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Map(values) => format!(
            "{{{}}}",
            values
                .iter()
                .map(|(key, value)| format!("{}: {}", js_string(key), value_to_js(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(_) | Value::Model(_) | Value::External(_) | Value::Component(_) => {
            "null".into()
        }
    }
}

// ---------------------------------------------------------------------------
// Literal handling for static CSS
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Literal {
    Number(f64),
    Bool(bool),
    Str(String),
}

impl Literal {
    fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    fn as_string(&self) -> Option<String> {
        match self {
            Self::Str(value) => Some(value.clone()),
            Self::Number(value) => Some(value.to_string()),
            Self::Bool(value) => Some(value.to_string()),
        }
    }

    fn as_css_color(&self) -> Option<String> {
        let value = self.as_string()?;
        Some(
            crate::value::Color::parse(&value)
                .map(|color| color.to_css())
                .unwrap_or(value),
        )
    }
}

fn parse_literal(source: &str) -> Option<Literal> {
    let source = source.trim();
    if source == "true" {
        return Some(Literal::Bool(true));
    }
    if source == "false" {
        return Some(Literal::Bool(false));
    }
    if let Ok(value) = source.parse::<f64>() {
        return Some(Literal::Number(value));
    }
    if (source.starts_with('"') && source.ends_with('"'))
        || (source.starts_with('\'') && source.ends_with('\''))
    {
        let inner = &source[1..source.len() - 1];
        if inner.contains('\\') {
            return None;
        }
        return Some(Literal::Str(inner.to_string()));
    }
    None
}

// ---------------------------------------------------------------------------
// JavaScript / CSS minification
// ---------------------------------------------------------------------------

/// A conservative minifier for generated JavaScript.
///
/// It removes comments and redundant whitespace while preserving string,
/// template and regular-expression literals.  User-provided modules are copied
/// verbatim, so only compiler output and the runtime are passed through here.
pub fn minify_js(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    let mut last = '\0';
    let mut pending_space = false;
    while let Some(ch) = chars.next() {
        match ch {
            '/' if chars.peek() == Some(&'/') => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        break;
                    }
                }
                pending_space = true;
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = '\0';
                for next in chars.by_ref() {
                    if prev == '*' && next == '/' {
                        break;
                    }
                    prev = next;
                }
                pending_space = true;
            }
            '"' | '\'' | '`' => {
                if pending_space && needs_space(last, ch) {
                    output.push(' ');
                }
                pending_space = false;
                output.push(ch);
                let quote = ch;
                let mut escaped = false;
                for next in chars.by_ref() {
                    output.push(next);
                    if escaped {
                        escaped = false;
                    } else if next == '\\' {
                        escaped = true;
                    } else if next == quote {
                        break;
                    }
                }
                last = quote;
            }
            ch if ch.is_whitespace() => {
                pending_space = true;
            }
            ch => {
                if pending_space && needs_space(last, ch) {
                    output.push(' ');
                }
                pending_space = false;
                output.push(ch);
                last = ch;
            }
        }
    }
    output.trim().to_string()
}

fn needs_space(previous: char, next: char) -> bool {
    let word = |ch: char| ch.is_alphanumeric() || ch == '_' || ch == '$';
    if word(previous) && word(next) {
        return true;
    }
    matches!(
        (previous, next),
        ('+', '+') | ('-', '-') | ('/', '/') | ('<', '!') | ('-', '>')
    )
}

/// Minifies the generated CSS bundle.
pub fn minify_css(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    let mut pending_space = false;
    while let Some(ch) = chars.next() {
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut prev = '\0';
            for next in chars.by_ref() {
                if prev == '*' && next == '/' {
                    break;
                }
                prev = next;
            }
            pending_space = true;
            continue;
        }
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if matches!(ch, '{' | '}' | ':' | ';' | ',') {
            while output.ends_with(' ') {
                output.pop();
            }
            output.push(ch);
            pending_space = false;
            continue;
        }
        if pending_space
            && !output.is_empty()
            && !matches!(output.chars().last(), Some('{' | '}' | ':' | ';' | ','))
        {
            output.push(' ');
        }
        pending_space = false;
        output.push(ch);
    }
    output.trim().to_string()
}

// ---------------------------------------------------------------------------
// JavaScript module copying
// ---------------------------------------------------------------------------

fn copy_javascript_modules(
    project_dir: &Path,
    output_dir: &Path,
    files: &mut Vec<PathBuf>,
) -> Result<()> {
    let modules_dir = output_dir.join("modules");
    let mut stack = vec![project_dir.to_path_buf()];
    while let Some(directory) = stack.pop() {
        if directory == output_dir || directory.starts_with(output_dir) {
            continue;
        }
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name == "target" || name == "node_modules" || name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                // A previous web bundle inside the project must not be treated
                // as source JavaScript for the next bundle.
                if path.join("qmlrs-runtime.js").exists() {
                    continue;
                }
                stack.push(path);
                continue;
            }
            let is_module = path
                .extension()
                .is_some_and(|extension| extension == "js" || extension == "mjs");
            if !is_module {
                continue;
            }
            let Ok(relative) = path.strip_prefix(project_dir) else {
                continue;
            };
            let destination = modules_dir.join(relative);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
            }
            fs::copy(&path, &destination).map_err(|error| Error::io(&path, error))?;
            files.push(destination);
        }
    }
    Ok(())
}

fn copy_assets(
    project_dir: &Path,
    output_dir: &Path,
    assets: &BTreeSet<PathBuf>,
    files: &mut Vec<PathBuf>,
) -> Result<()> {
    for relative in assets {
        let source = project_dir.join(relative);
        let destination = output_dir.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
        }
        fs::copy(&source, &destination).map_err(|error| Error::io(&source, error))?;
        files.push(destination);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Optional WebAssembly bundle
// ---------------------------------------------------------------------------

fn build_wasm_bundle(
    crate_dir: &Path,
    output_dir: &Path,
    files: &mut Vec<PathBuf>,
) -> Result<PathBuf> {
    let manifest = crate_dir.join("Cargo.toml");
    if !manifest.exists() {
        return Err(Error::io(
            &manifest,
            "WASM crate directory does not contain Cargo.toml",
        ));
    }
    // Parallel builds in the same process must not share a target directory:
    // one build would wipe the directory while the other is still compiling.
    static BUILD_COUNTER: AtomicU64 = AtomicU64::new(0);
    let target_dir = std::env::temp_dir().join(format!(
        "qmlrs-wasm-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default(),
        BUILD_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let output = Command::new("cargo")
        .arg("build")
        .arg("--release")
        .arg("--target")
        .arg("wasm32-unknown-unknown")
        .arg("--manifest-path")
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target_dir)
        .output()
        .map_err(|error| Error::runtime(format!("failed to run cargo for WASM bundle: {error}")))?;
    if !output.status.success() {
        let _ = fs::remove_dir_all(&target_dir);
        return Err(Error::runtime(format!(
            "failed to build WASM crate '{}':\n{}",
            crate_dir.display(),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    let release_dir = target_dir.join("wasm32-unknown-unknown").join("release");
    let wasm = find_wasm_artifact(&release_dir).ok_or_else(|| {
        Error::runtime(format!(
            "WASM build for '{}' produced no .wasm artifact",
            crate_dir.display()
        ))
    })?;
    let destination = output_dir.join("app.wasm");
    fs::copy(&wasm, &destination).map_err(|error| Error::io(&wasm, error))?;
    let _ = fs::remove_dir_all(&target_dir);
    files.push(destination.clone());

    let loader = "export async function loadWasm() {\n\
        const response = await fetch(new URL(\"./app.wasm\", import.meta.url));\n\
        const bytes = await response.arrayBuffer();\n\
        const { instance } = await WebAssembly.instantiate(bytes, {});\n\
        return instance.exports;\n\
        }\n";
    let loader_path = output_dir.join("qmlrs-wasm.js");
    fs::write(&loader_path, loader).map_err(|error| Error::io(&loader_path, error))?;
    files.push(loader_path);
    Ok(destination)
}

fn find_wasm_artifact(directory: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<_> = fs::read_dir(directory)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "wasm")
        })
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}
