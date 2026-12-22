//! Build-time precompiled QML project data and runtime decoding.
//!
//! `qmlproject native-precompiled` parses every reachable QML file at build
//! time, resolves component references, and embeds the resulting declarations
//! and JavaScript module sources in the generated native host.  The runtime
//! decodes this compact data directly into the engine's object tree without
//! reading or parsing QML files.

use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};
use crate::parser::{
    Assignment, Document, FunctionDeclaration, Import, ObjectDecl, PropertyDeclaration,
    PropertyKind, SignalDeclaration, ValueExpr,
};

const MAGIC: &[u8; 8] = b"QMLRSPC3";

/// Normalizes `.` and `..` components lexically without touching the file
/// system.
///
/// Precompiled paths use this representation so lookups still work after the
/// original project files have been removed.
pub(crate) fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if depth > 0 {
                    normalized.pop();
                    depth -= 1;
                } else if !normalized.has_root() {
                    normalized.push("..");
                }
            }
            Component::RootDir => {
                normalized.push(component.as_os_str());
                depth = 0;
            }
            Component::Prefix(_) => {
                normalized.push(component.as_os_str());
            }
            Component::Normal(_) => {
                normalized.push(component.as_os_str());
                depth += 1;
            }
        }
    }
    normalized
}

fn invalid(message: impl Into<String>) -> Error {
    Error::runtime(format!("invalid precompiled project: {}", message.into()))
}

struct Reader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    fn read_bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(count)
            .ok_or_else(|| invalid("offset overflow"))?;
        if end > self.data.len() {
            return Err(invalid("unexpected end of data"));
        }
        let bytes = &self.data[self.position..end];
        self.position = end;
        Ok(bytes)
    }

    fn read_u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_bool(&mut self) -> Result<bool> {
        match self.read_u8()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(invalid(format!("invalid boolean value {value}"))),
        }
    }

    fn read_u32(&mut self) -> Result<u32> {
        let bytes = self.read_bytes(4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().expect("four bytes were read"),
        ))
    }

    fn read_len(&mut self) -> Result<usize> {
        Ok(self.read_u32()? as usize)
    }

    fn read_string(&mut self) -> Result<String> {
        let length = self.read_len()?;
        let bytes = self.read_bytes(length)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| invalid("string is not UTF-8"))
    }

    fn read_path(&mut self) -> Result<PathBuf> {
        Ok(PathBuf::from(self.read_string()?))
    }

    fn read_strings(&mut self) -> Result<Vec<String>> {
        let count = self.read_len()?;
        let mut values = Vec::with_capacity(count.min(self.data.len() - self.position));
        for _ in 0..count {
            values.push(self.read_string()?);
        }
        Ok(values)
    }

    fn read_optional_string(&mut self) -> Result<Option<String>> {
        if self.read_bool()? {
            Ok(Some(self.read_string()?))
        } else {
            Ok(None)
        }
    }
}

pub(crate) struct PrecompiledProject {
    pub entry: PathBuf,
    pub components: Vec<PrecompiledComponent>,
    pub js_bundle: Option<PrecompiledJsBundle>,
}

pub(crate) struct PrecompiledJsBundle {
    pub source: String,
    pub modules: Vec<PathBuf>,
}

pub(crate) struct PrecompiledComponent {
    pub path: PathBuf,
    pub document: Document,
    pub resolved: Vec<(String, PathBuf)>,
    pub embedded_name: Option<String>,
}

pub(crate) fn decode_precompiled(data: &[u8]) -> Result<PrecompiledProject> {
    let mut reader = Reader::new(data);
    if reader.read_bytes(MAGIC.len())? != MAGIC {
        return Err(invalid("header mismatch"));
    }
    let entry_index = reader.read_len()?;
    let component_count = reader.read_len()?;
    let mut components = Vec::with_capacity(component_count.min(data.len()));
    for _ in 0..component_count {
        let path = reader.read_path()?;
        let embedded_name = reader.read_optional_string()?;
        let resolved_count = reader.read_len()?;
        let mut resolved = Vec::with_capacity(resolved_count.min(data.len()));
        for _ in 0..resolved_count {
            resolved.push((reader.read_string()?, reader.read_path()?));
        }
        let document = read_document(&mut reader)?;
        components.push(PrecompiledComponent {
            path,
            document,
            resolved,
            embedded_name,
        });
    }
    let js_source = reader.read_string()?;
    let js_count = reader.read_len()?;
    let mut js_modules = Vec::with_capacity(js_count.min(data.len()));
    for _ in 0..js_count {
        js_modules.push(reader.read_path()?);
    }
    let js_bundle = if js_modules.is_empty() {
        None
    } else {
        Some(PrecompiledJsBundle {
            source: js_source,
            modules: js_modules,
        })
    };
    let entry = components
        .get(entry_index)
        .map(|component| component.path.clone())
        .ok_or_else(|| invalid("entry component index is out of range"))?;
    Ok(PrecompiledProject {
        entry,
        components,
        js_bundle,
    })
}

fn read_optional_value(reader: &mut Reader<'_>) -> Result<Option<ValueExpr>> {
    if reader.read_bool()? {
        Ok(Some(read_value_expr(reader)?))
    } else {
        Ok(None)
    }
}

fn read_value_expr(reader: &mut Reader<'_>) -> Result<ValueExpr> {
    match reader.read_u8()? {
        0 => Ok(ValueExpr::Binding(reader.read_string()?)),
        1 => Ok(ValueExpr::Object(Box::new(read_object_decl(reader)?))),
        2 => {
            let count = reader.read_len()?;
            let mut items = Vec::with_capacity(count.min(reader.data.len()));
            for _ in 0..count {
                items.push(read_value_expr(reader)?);
            }
            Ok(ValueExpr::Array(items))
        }
        tag => Err(invalid(format!("unknown value expression tag {tag}"))),
    }
}

fn read_property_kind(reader: &mut Reader<'_>) -> Result<PropertyKind> {
    match reader.read_u8()? {
        0 => Ok(PropertyKind::Var),
        1 => Ok(PropertyKind::Int),
        2 => Ok(PropertyKind::Real),
        3 => Ok(PropertyKind::Bool),
        4 => Ok(PropertyKind::String),
        5 => Ok(PropertyKind::Color),
        6 => Ok(PropertyKind::Url),
        7 => Ok(PropertyKind::List),
        8 => Ok(PropertyKind::Alias),
        tag => Err(invalid(format!("unknown property kind {tag}"))),
    }
}

fn read_import(reader: &mut Reader<'_>) -> Result<Import> {
    Ok(Import {
        uri: reader.read_string()?,
        version: reader.read_optional_string()?,
        qualifier: reader.read_optional_string()?,
        is_file: reader.read_bool()?,
    })
}

fn read_document(reader: &mut Reader<'_>) -> Result<Document> {
    let import_count = reader.read_len()?;
    let mut imports = Vec::with_capacity(import_count.min(reader.data.len()));
    for _ in 0..import_count {
        imports.push(read_import(reader)?);
    }
    let root = read_object_decl(reader)?;
    Ok(Document { imports, root })
}

fn read_object_decl(reader: &mut Reader<'_>) -> Result<ObjectDecl> {
    let type_name = reader.read_string()?;
    let line = reader.read_len()?;
    let assignment_count = reader.read_len()?;
    let mut assignments = Vec::with_capacity(assignment_count.min(reader.data.len()));
    for _ in 0..assignment_count {
        assignments.push(Assignment {
            name: reader.read_string()?,
            value: read_value_expr(reader)?,
            line: reader.read_len()?,
        });
    }
    let property_count = reader.read_len()?;
    let mut properties = Vec::with_capacity(property_count.min(reader.data.len()));
    for _ in 0..property_count {
        properties.push(PropertyDeclaration {
            name: reader.read_string()?,
            type_name: reader.read_string()?,
            kind: read_property_kind(reader)?,
            default: read_optional_value(reader)?,
            readonly: reader.read_bool()?,
            required: reader.read_bool()?,
            is_default: reader.read_bool()?,
            line: reader.read_len()?,
        });
    }
    let signal_count = reader.read_len()?;
    let mut signals = Vec::with_capacity(signal_count.min(reader.data.len()));
    for _ in 0..signal_count {
        signals.push(SignalDeclaration {
            name: reader.read_string()?,
            parameters: reader.read_strings()?,
            line: reader.read_len()?,
        });
    }
    let function_count = reader.read_len()?;
    let mut functions = Vec::with_capacity(function_count.min(reader.data.len()));
    for _ in 0..function_count {
        functions.push(FunctionDeclaration {
            name: reader.read_string()?,
            parameters: reader.read_strings()?,
            body: reader.read_string()?,
            line: reader.read_len()?,
        });
    }
    let child_count = reader.read_len()?;
    let mut children = Vec::with_capacity(child_count.min(reader.data.len()));
    for _ in 0..child_count {
        children.push(read_object_decl(reader)?);
    }
    Ok(ObjectDecl {
        type_name,
        assignments,
        properties,
        signals,
        functions,
        children,
        line,
    })
}

#[cfg(feature = "compiler")]
mod build {
    use std::collections::{BTreeMap, BTreeSet, HashMap};
    use std::fs;

    use super::*;
    use crate::builtins;
    use crate::parser;
    use crate::web::WebImportMode;

    pub(crate) struct PrecompiledOutput {
        pub bytes: Vec<u8>,
        pub component_count: usize,
        pub js_module_count: usize,
        pub used_types: BTreeSet<String>,
    }

    struct Writer {
        data: Vec<u8>,
    }

    impl Writer {
        fn new() -> Self {
            Self {
                data: Vec::from(MAGIC.as_slice()),
            }
        }

        fn write_u8(&mut self, value: u8) {
            self.data.push(value);
        }

        fn write_bool(&mut self, value: bool) {
            self.write_u8(u8::from(value));
        }

        fn write_u32(&mut self, value: u32) {
            self.data.extend_from_slice(&value.to_le_bytes());
        }

        fn write_len(&mut self, value: usize) {
            self.write_u32(value as u32);
        }

        fn write_string(&mut self, value: &str) {
            self.write_len(value.len());
            self.data.extend_from_slice(value.as_bytes());
        }

        fn write_path(&mut self, path: &Path) {
            self.write_string(&path.to_string_lossy());
        }

        fn write_optional_string(&mut self, value: Option<&str>) {
            match value {
                Some(value) => {
                    self.write_bool(true);
                    self.write_string(value);
                }
                None => self.write_bool(false),
            }
        }

        fn write_strings(&mut self, values: &[String]) {
            self.write_len(values.len());
            for value in values {
                self.write_string(value);
            }
        }

        fn write_optional_value(&mut self, value: Option<&ValueExpr>) {
            match value {
                Some(value) => {
                    self.write_bool(true);
                    self.write_value_expr(value);
                }
                None => self.write_bool(false),
            }
        }

        fn write_property_kind(&mut self, kind: PropertyKind) {
            self.write_u8(match kind {
                PropertyKind::Var => 0,
                PropertyKind::Int => 1,
                PropertyKind::Real => 2,
                PropertyKind::Bool => 3,
                PropertyKind::String => 4,
                PropertyKind::Color => 5,
                PropertyKind::Url => 6,
                PropertyKind::List => 7,
                PropertyKind::Alias => 8,
            });
        }

        fn write_value_expr(&mut self, value: &ValueExpr) {
            match value {
                ValueExpr::Binding(source) => {
                    self.write_u8(0);
                    self.write_string(source);
                }
                ValueExpr::Object(object) => {
                    self.write_u8(1);
                    self.write_object_decl(object);
                }
                ValueExpr::Array(items) => {
                    self.write_u8(2);
                    self.write_len(items.len());
                    for item in items {
                        self.write_value_expr(item);
                    }
                }
            }
        }

        fn write_import(&mut self, import: &Import) {
            self.write_string(&import.uri);
            self.write_optional_string(import.version.as_deref());
            self.write_optional_string(import.qualifier.as_deref());
            self.write_bool(import.is_file);
        }

        fn write_document(&mut self, document: &Document) {
            self.write_len(document.imports.len());
            for import in &document.imports {
                self.write_import(import);
            }
            self.write_object_decl(&document.root);
        }

        fn write_object_decl(&mut self, decl: &ObjectDecl) {
            self.write_string(&decl.type_name);
            self.write_len(decl.line);
            self.write_len(decl.assignments.len());
            for assignment in &decl.assignments {
                self.write_string(&assignment.name);
                self.write_value_expr(&assignment.value);
                self.write_len(assignment.line);
            }
            self.write_len(decl.properties.len());
            for property in &decl.properties {
                self.write_string(&property.name);
                self.write_string(&property.type_name);
                self.write_property_kind(property.kind);
                self.write_optional_value(property.default.as_ref());
                self.write_bool(property.readonly);
                self.write_bool(property.required);
                self.write_bool(property.is_default);
                self.write_len(property.line);
            }
            self.write_len(decl.signals.len());
            for signal in &decl.signals {
                self.write_string(&signal.name);
                self.write_strings(&signal.parameters);
                self.write_len(signal.line);
            }
            self.write_len(decl.functions.len());
            for function in &decl.functions {
                self.write_string(&function.name);
                self.write_strings(&function.parameters);
                self.write_string(&function.body);
                self.write_len(function.line);
            }
            self.write_len(decl.children.len());
            for child in &decl.children {
                self.write_object_decl(child);
            }
        }
    }

    struct CompiledComponent {
        path: PathBuf,
        document: Document,
        resolved: BTreeMap<String, PathBuf>,
        embedded_name: Option<String>,
    }

    struct Compiler {
        project_dir: PathBuf,
        import_paths: Vec<PathBuf>,
        custom_components: bool,
        import_mode: WebImportMode,
        components: Vec<Option<CompiledComponent>>,
        component_by_path: HashMap<PathBuf, usize>,
        embedded_by_name: HashMap<String, usize>,
        js_entries: Vec<PathBuf>,
        used_types: BTreeSet<String>,
    }

    pub(crate) fn compile_project(
        project_dir: &Path,
        entry: &Path,
        import_paths: &[PathBuf],
        custom_components: bool,
        import_mode: WebImportMode,
    ) -> Result<PrecompiledOutput> {
        let project_dir = normalize_path(
            &fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf()),
        );
        let entry =
            normalize_path(&fs::canonicalize(entry).unwrap_or_else(|_| entry.to_path_buf()));
        if !entry.is_file() {
            return Err(Error::io(&entry, "entry QML file does not exist"));
        }
        let import_paths: Vec<PathBuf> = import_paths
            .iter()
            .map(|path| {
                let path = if path.is_absolute() {
                    path.clone()
                } else {
                    project_dir.join(path)
                };
                normalize_path(&fs::canonicalize(&path).unwrap_or(path))
            })
            .collect();
        let mut compiler = Compiler {
            project_dir,
            import_paths,
            custom_components,
            import_mode,
            components: Vec::new(),
            component_by_path: HashMap::new(),
            embedded_by_name: HashMap::new(),
            js_entries: Vec::new(),
            used_types: BTreeSet::new(),
        };
        let entry_index = compiler.compile_file(&entry)?;
        let js_bundle = if compiler.js_entries.is_empty() {
            None
        } else {
            Some(crate::js_bundle::bundle_js_modules(
                &compiler.js_entries,
                compiler.import_mode,
            )?)
        };
        let js_module_count = js_bundle.as_ref().map_or(0, |bundle| bundle.modules.len());
        let components = compiler
            .components
            .into_iter()
            .map(|component| component.expect("all compiled components were populated"))
            .collect::<Vec<_>>();
        let mut writer = Writer::new();
        writer.write_len(entry_index);
        writer.write_len(components.len());
        for component in &components {
            writer.write_path(&component.path);
            writer.write_optional_string(component.embedded_name.as_deref());
            writer.write_len(component.resolved.len());
            for (type_name, target) in &component.resolved {
                writer.write_string(type_name);
                writer.write_path(target);
            }
            writer.write_document(&component.document);
        }
        let js_source = js_bundle
            .as_ref()
            .map(crate::js_bundle::BundledJavaScript::es_module_source)
            .unwrap_or_default();
        writer.write_string(&js_source);
        writer.write_len(js_module_count);
        if let Some(bundle) = &js_bundle {
            for module in &bundle.modules {
                writer.write_path(&module.path);
            }
        }
        Ok(PrecompiledOutput {
            bytes: writer.data,
            component_count: components.len(),
            js_module_count,
            used_types: compiler.used_types,
        })
    }

    impl Compiler {
        fn compile_file(&mut self, path: &Path) -> Result<usize> {
            let path = normalize_path(path);
            if let Some(index) = self.component_by_path.get(&path) {
                return Ok(*index);
            }
            let index = self.components.len();
            self.component_by_path.insert(path.clone(), index);
            self.components.push(None);
            let source = fs::read_to_string(&path).map_err(|error| Error::io(&path, error))?;
            let document = parser::parse_document(&source)?;
            let base_dir = path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.project_dir.clone());
            let mut search_paths = self.import_paths.clone();
            for import in &document.imports {
                if import.is_file {
                    if is_javascript_import(import) {
                        self.register_js_module(&normalize_path(&base_dir.join(&import.uri)))?;
                    } else {
                        let directory = normalize_path(&base_dir.join(&import.uri));
                        if !search_paths.contains(&directory) {
                            search_paths.push(directory);
                        }
                    }
                } else if !builtins::accepts_module(&import.uri) {
                    return Err(Error::runtime(format!(
                        "unsupported module import '{}'",
                        import.uri
                    )));
                }
            }
            let mut resolved = BTreeMap::new();
            self.compile_decl_types(&document.root, &base_dir, &search_paths, &mut resolved)?;
            self.components[index] = Some(CompiledComponent {
                path,
                document,
                resolved,
                embedded_name: None,
            });
            Ok(index)
        }

        fn compile_embedded(&mut self, type_name: &str) -> Result<bool> {
            let source = if type_name == "FileDialog" {
                include_str!("qml/FileDialog.qml")
            } else if let Some(source) = crate::embedded::controls_source(type_name) {
                source
            } else {
                return Ok(false);
            };
            if self.embedded_by_name.contains_key(type_name) {
                return Ok(true);
            }
            let path = PathBuf::from(format!("<qmlrs>/{type_name}.qml"));
            let index = self.components.len();
            self.components.push(None);
            self.component_by_path.insert(path.clone(), index);
            self.embedded_by_name.insert(type_name.to_string(), index);
            let document = parser::parse_document(source)?;
            let base_dir = PathBuf::from("<qmlrs>");
            let search_paths = self.import_paths.clone();
            let mut resolved = BTreeMap::new();
            self.compile_decl_types(&document.root, &base_dir, &search_paths, &mut resolved)?;
            self.components[index] = Some(CompiledComponent {
                path,
                document,
                resolved,
                embedded_name: Some(type_name.to_string()),
            });
            Ok(true)
        }

        fn compile_decl_types(
            &mut self,
            decl: &ObjectDecl,
            base_dir: &Path,
            search_paths: &[PathBuf],
            resolved: &mut BTreeMap<String, PathBuf>,
        ) -> Result<()> {
            let type_name = decl.type_name.clone();
            if builtins::is_builtin(&type_name) {
                self.used_types.insert(type_name);
            } else if let Some(path) = resolve_component(&type_name, base_dir, search_paths) {
                resolved.insert(type_name, path.clone());
                self.compile_file(&path)?;
            } else if self.compile_embedded(&type_name)? {
                self.used_types.insert(type_name);
            } else if !self.custom_components {
                return Err(Error::UnknownType(type_name));
            }
            for assignment in &decl.assignments {
                self.compile_value_expr_types(&assignment.value, base_dir, search_paths, resolved)?;
            }
            for property in &decl.properties {
                if let Some(default) = &property.default {
                    self.compile_value_expr_types(default, base_dir, search_paths, resolved)?;
                }
            }
            for child in &decl.children {
                self.compile_decl_types(child, base_dir, search_paths, resolved)?;
            }
            Ok(())
        }

        fn compile_value_expr_types(
            &mut self,
            value: &ValueExpr,
            base_dir: &Path,
            search_paths: &[PathBuf],
            resolved: &mut BTreeMap<String, PathBuf>,
        ) -> Result<()> {
            match value {
                ValueExpr::Binding(_) => {}
                ValueExpr::Object(decl) => {
                    self.compile_decl_types(decl, base_dir, search_paths, resolved)?;
                }
                ValueExpr::Array(items) => {
                    for item in items {
                        self.compile_value_expr_types(item, base_dir, search_paths, resolved)?;
                    }
                }
            }
            Ok(())
        }

        fn register_js_module(&mut self, path: &Path) -> Result<()> {
            let path = crate::js_bundle::canonical_module_path(path);
            if !self.js_entries.contains(&path) {
                self.js_entries.push(path);
            }
            Ok(())
        }
    }

    fn is_javascript_import(import: &Import) -> bool {
        import.is_file && import.uri.ends_with(".js")
    }

    fn resolve_component(
        type_name: &str,
        base_dir: &Path,
        search_paths: &[PathBuf],
    ) -> Option<PathBuf> {
        let relative = format!("{}.qml", type_name.replace('.', "/"));
        let mut candidates = Vec::with_capacity(search_paths.len() + 1);
        candidates.push(base_dir.join(&relative));
        candidates.extend(search_paths.iter().map(|path| path.join(&relative)));
        for candidate in candidates {
            let candidate = normalize_path(&candidate);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
}

#[cfg(feature = "compiler")]
pub(crate) use build::compile_project;
