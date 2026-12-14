//! Build-time bundling of JavaScript modules for precompiled targets.
//!
//! Both the web compiler and `native-precompiled` emit a single JavaScript
//! module per project instead of shipping every imported `.js` file
//! separately.  ES modules are flattened in dependency order using Boa's
//! parser/AST: top-level bindings are renamed to unique bundle identifiers,
//! static imports become references to the imported module's renamed binding,
//! and every module gets a live namespace object.  Qt-style JavaScript imports
//! are wrapped in isolated IIFEs that expose their top-level declarations via
//! live getters.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use boa_engine::ast::scope::Scope;
use boa_engine::ast::{
    declaration::{ExportDeclaration, ImportKind, ReExportKind, VarDeclaration},
    expression::{literal::PropertyDefinition, Identifier},
    operations::{bound_names, var_declared_names},
    property::PropertyName,
    visitor::{VisitWith, VisitorMut},
    Expression, Module, ModuleItem, Spanned, StatementListItem,
};
use boa_engine::interner::{Interner, Sym, ToIndentedString, ToInternedString};
use boa_engine::parser::Parser;
use boa_engine::Source;

use crate::error::{Error, Result};
use crate::web::WebImportMode;

pub(crate) struct BundledJavaScript {
    /// Declarations and module code without any top-level import/export
    /// statements.  All top-level bindings are prefixed for safe concatenation.
    pub code: String,
    /// Reachable modules in the order their namespace variables were declared.
    pub modules: Vec<BundledJavaScriptModule>,
}

pub(crate) struct BundledJavaScriptModule {
    pub path: PathBuf,
    pub namespace_var: String,
}

impl BundledJavaScript {
    pub fn namespace_for(&self, path: &Path) -> Option<&str> {
        self.modules
            .iter()
            .find(|module| module.path == path)
            .map(|module| module.namespace_var.as_str())
    }

    /// Renders a single ES module exporting an array with every module's
    /// namespace object, in the same order as [`Self::modules`].
    pub fn es_module_source(&self) -> String {
        let mut source = self.code.clone();
        if !self.modules.is_empty() {
            if !source.ends_with('\n') {
                source.push('\n');
            }
            source.push_str("export const __qmlrs_bundle_modules = [");
            source.push_str(
                &self
                    .modules
                    .iter()
                    .map(|module| module.namespace_var.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            );
            source.push_str("];\n");
        }
        source
    }
}

pub(crate) fn canonical_module_path(path: &Path) -> PathBuf {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    crate::precompile::normalize_path(&canonical)
}

pub(crate) fn bundle_js_modules(
    entry_paths: &[PathBuf],
    mode: WebImportMode,
) -> Result<BundledJavaScript> {
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    for path in entry_paths {
        let key = canonical_module_path(path);
        if seen.insert(key.clone()) {
            entries.push(key);
        }
    }
    if entries.is_empty() {
        return Ok(BundledJavaScript {
            code: String::new(),
            modules: Vec::new(),
        });
    }
    match mode {
        WebImportMode::QtStyle => bundle_qt_style(&entries),
        WebImportMode::Esm => bundle_esm(&entries),
    }
}

fn read_module(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|error| Error::io(path, error))
}

fn bundle_qt_style(entries: &[PathBuf]) -> Result<BundledJavaScript> {
    let mut code = String::new();
    let mut modules = Vec::new();
    for (index, path) in entries.iter().enumerate() {
        let source = read_module(path)?;
        let names = crate::js::top_level_declarations(&source);
        let namespace_var = format!("__qmlrs_js_{index}_ns");
        code.push_str(&format!("const {namespace_var} = (function() {{\n"));
        code.push_str(&source);
        if !source.ends_with('\n') {
            code.push('\n');
        }
        code.push_str("const __qmlrs_qt_exports__ = {};\n");
        for name in &names {
            code.push_str(&format!(
                "Object.defineProperty(__qmlrs_qt_exports__, {}, {{ enumerable: true, configurable: true, get: function() {{ return {name}; }} }});\n",
                js_string(name)
            ));
        }
        code.push_str("return __qmlrs_qt_exports__;\n})();\n");
        modules.push(BundledJavaScriptModule {
            path: path.clone(),
            namespace_var,
        });
    }
    Ok(BundledJavaScript { code, modules })
}

#[derive(Clone)]
enum PendingImportKind {
    Default,
    Named(String),
    Namespace,
    SideEffect,
}

struct PendingImport {
    specifier: String,
    local: Option<String>,
    kind: PendingImportKind,
}

enum PendingExport {
    Local {
        export_name: String,
        local_name: String,
    },
    DefaultSynthetic,
    ReExportNamed {
        export_name: String,
        import_name: String,
        specifier: String,
    },
    ReExportNamespace {
        export_name: String,
        specifier: String,
    },
    ReExportStar {
        specifier: String,
    },
}

struct PendingModule {
    declarations: BTreeSet<String>,
    imports: Vec<PendingImport>,
    exports: Vec<PendingExport>,
    specifiers: Vec<String>,
    synthetic_default: bool,
}

struct ImportEntry {
    target: usize,
    local: Option<String>,
    kind: PendingImportKind,
}

enum RawExport {
    Local {
        export_name: String,
        local_name: String,
    },
    DefaultSynthetic,
    ReExportNamed {
        export_name: String,
        import_name: String,
        target: usize,
    },
    ReExportNamespace {
        export_name: String,
        target: usize,
    },
    ReExportStar {
        target: usize,
    },
}

struct ModuleUnit {
    path: PathBuf,
    ast: Module,
    interner: Interner,
    declarations: BTreeSet<String>,
    imports: Vec<ImportEntry>,
    exports: Vec<RawExport>,
    dependencies: Vec<usize>,
    synthetic_default: bool,
    prefix: String,
    namespace_var: String,
    declared_bindings: BTreeMap<String, String>,
}

impl ModuleUnit {
    fn default_binding(&self) -> String {
        format!("{}_default", self.prefix)
    }
}

fn module_sym_name(interner: &Interner, sym: Sym) -> String {
    interner.resolve_expect(sym).to_string()
}

fn collect_pending(ast: &Module, interner: &Interner) -> PendingModule {
    let mut pending = PendingModule {
        declarations: BTreeSet::new(),
        imports: Vec::new(),
        exports: Vec::new(),
        specifiers: Vec::new(),
        synthetic_default: false,
    };

    for item in ast.items().items() {
        match item {
            ModuleItem::ImportDeclaration(import) => {
                let specifier = module_sym_name(interner, import.specifier().sym());
                pending.specifiers.push(specifier.clone());
                let mut has_binding = false;
                if let Some(default) = import.default() {
                    pending.imports.push(PendingImport {
                        specifier: specifier.clone(),
                        local: Some(module_sym_name(interner, default.sym())),
                        kind: PendingImportKind::Default,
                    });
                    has_binding = true;
                }
                match import.kind() {
                    ImportKind::DefaultOrUnnamed => {}
                    ImportKind::Namespaced { binding } => {
                        pending.imports.push(PendingImport {
                            specifier: specifier.clone(),
                            local: Some(module_sym_name(interner, binding.sym())),
                            kind: PendingImportKind::Namespace,
                        });
                        has_binding = true;
                    }
                    ImportKind::Named { names } => {
                        for specifier_name in names.iter() {
                            pending.imports.push(PendingImport {
                                specifier: specifier.clone(),
                                local: Some(module_sym_name(
                                    interner,
                                    specifier_name.binding().sym(),
                                )),
                                kind: PendingImportKind::Named(module_sym_name(
                                    interner,
                                    specifier_name.export_name(),
                                )),
                            });
                            has_binding = true;
                        }
                    }
                }
                if !has_binding {
                    pending.imports.push(PendingImport {
                        specifier,
                        local: None,
                        kind: PendingImportKind::SideEffect,
                    });
                }
            }
            ModuleItem::ExportDeclaration(export) => {
                collect_pending_export(&mut pending, export.as_ref(), interner);
            }
            ModuleItem::StatementListItem(StatementListItem::Declaration(declaration)) => {
                for sym in bound_names(&**declaration) {
                    pending.declarations.insert(module_sym_name(interner, sym));
                }
            }
            ModuleItem::StatementListItem(StatementListItem::Statement(_)) => {}
        }
    }
    for sym in var_declared_names(ast) {
        pending.declarations.insert(module_sym_name(interner, sym));
    }
    pending
}

fn collect_pending_export(
    pending: &mut PendingModule,
    export: &ExportDeclaration,
    interner: &Interner,
) {
    match export {
        ExportDeclaration::ReExport {
            kind, specifier, ..
        } => {
            let target = module_sym_name(interner, specifier.sym());
            pending.specifiers.push(target.clone());
            match kind {
                ReExportKind::Named { names } => {
                    for name in names.iter() {
                        pending.exports.push(PendingExport::ReExportNamed {
                            export_name: module_sym_name(interner, name.alias()),
                            import_name: module_sym_name(interner, name.private_name()),
                            specifier: target.clone(),
                        });
                    }
                }
                ReExportKind::Namespaced { name: Some(name) } => {
                    pending.exports.push(PendingExport::ReExportNamespace {
                        export_name: module_sym_name(interner, *name),
                        specifier: target,
                    });
                }
                ReExportKind::Namespaced { name: None } => {
                    pending
                        .exports
                        .push(PendingExport::ReExportStar { specifier: target });
                }
            }
        }
        ExportDeclaration::List(names) => {
            for specifier in names.iter() {
                pending.exports.push(PendingExport::Local {
                    export_name: module_sym_name(interner, specifier.alias()),
                    local_name: module_sym_name(interner, specifier.private_name()),
                });
            }
        }
        ExportDeclaration::VarStatement(var) => {
            collect_var_exports(pending, var, interner);
        }
        ExportDeclaration::Declaration(declaration) => {
            let declaration: &boa_engine::ast::Declaration = declaration;
            for sym in bound_names(declaration) {
                let name = module_sym_name(interner, sym);
                pending.declarations.insert(name.clone());
                pending.exports.push(PendingExport::Local {
                    export_name: name.clone(),
                    local_name: name,
                });
            }
        }
        ExportDeclaration::DefaultFunctionDeclaration(function) => {
            collect_default_declaration(pending, function.name().sym(), interner);
        }
        ExportDeclaration::DefaultGeneratorDeclaration(function) => {
            collect_default_declaration(pending, function.name().sym(), interner);
        }
        ExportDeclaration::DefaultAsyncFunctionDeclaration(function) => {
            collect_default_declaration(pending, function.name().sym(), interner);
        }
        ExportDeclaration::DefaultAsyncGeneratorDeclaration(function) => {
            collect_default_declaration(pending, function.name().sym(), interner);
        }
        ExportDeclaration::DefaultClassDeclaration(class) => {
            collect_default_declaration(pending, class.name().sym(), interner);
        }
        ExportDeclaration::DefaultAssignmentExpression(_) => {
            pending.synthetic_default = true;
            pending.exports.push(PendingExport::DefaultSynthetic);
        }
    }
}

fn collect_var_exports(pending: &mut PendingModule, var: &VarDeclaration, interner: &Interner) {
    for sym in bound_names(var) {
        let name = module_sym_name(interner, sym);
        pending.declarations.insert(name.clone());
        pending.exports.push(PendingExport::Local {
            export_name: name.clone(),
            local_name: name,
        });
    }
}

fn collect_default_declaration(pending: &mut PendingModule, sym: Sym, interner: &Interner) {
    if sym == Sym::DEFAULT {
        pending.synthetic_default = true;
        pending.exports.push(PendingExport::DefaultSynthetic);
    } else {
        let name = module_sym_name(interner, sym);
        pending.declarations.insert(name.clone());
        pending.exports.push(PendingExport::Local {
            export_name: "default".into(),
            local_name: name,
        });
    }
}

struct Loader {
    units: Vec<ModuleUnit>,
    index_by_path: HashMap<PathBuf, usize>,
}

impl Loader {
    fn load_entry(&mut self, path: &Path) -> Result<usize> {
        self.load(path)
    }

    fn load(&mut self, path: &Path) -> Result<usize> {
        let key = canonical_module_path(path);
        if let Some(index) = self.index_by_path.get(&key) {
            return Ok(*index);
        }
        let source = read_module(&key)?;
        let mut interner = Interner::new();
        let ast = {
            let mut parser = Parser::new(Source::from_bytes(&source));
            parser
                .parse_module(&Scope::new_global(), &mut interner)
                .map_err(|error| Error::JavaScript(format!("{}: {error}", key.display())))?
        };
        let pending = collect_pending(&ast, &interner);
        let index = self.units.len();
        self.index_by_path.insert(key.clone(), index);
        self.units.push(ModuleUnit {
            path: key.clone(),
            ast,
            interner,
            declarations: pending.declarations,
            imports: Vec::new(),
            exports: Vec::new(),
            dependencies: Vec::new(),
            synthetic_default: pending.synthetic_default,
            prefix: format!("__qmlrs_js_{index}"),
            namespace_var: format!("__qmlrs_js_{index}_ns"),
            declared_bindings: BTreeMap::new(),
        });

        let mut targets = HashMap::new();
        for specifier in pending.specifiers {
            if targets.contains_key(&specifier) {
                continue;
            }
            let target = self.load_specifier(&key, &specifier)?;
            targets.insert(specifier, target);
        }

        let mut imports = Vec::with_capacity(pending.imports.len());
        for import in pending.imports {
            let target = targets[&import.specifier];
            imports.push(ImportEntry {
                target,
                local: import.local,
                kind: import.kind,
            });
        }
        let mut exports = Vec::with_capacity(pending.exports.len());
        for export in pending.exports {
            let resolved = match export {
                PendingExport::Local {
                    export_name,
                    local_name,
                } => RawExport::Local {
                    export_name,
                    local_name,
                },
                PendingExport::DefaultSynthetic => RawExport::DefaultSynthetic,
                PendingExport::ReExportNamed {
                    export_name,
                    import_name,
                    specifier,
                } => RawExport::ReExportNamed {
                    export_name,
                    import_name,
                    target: targets[&specifier],
                },
                PendingExport::ReExportNamespace {
                    export_name,
                    specifier,
                } => RawExport::ReExportNamespace {
                    export_name,
                    target: targets[&specifier],
                },
                PendingExport::ReExportStar { specifier } => RawExport::ReExportStar {
                    target: targets[&specifier],
                },
            };
            exports.push(resolved);
        }
        let mut dependencies = Vec::new();
        let mut seen_deps = HashSet::new();
        for import in &imports {
            if seen_deps.insert(import.target) {
                dependencies.push(import.target);
            }
        }
        for export in &exports {
            let target = match export {
                RawExport::ReExportNamed { target, .. }
                | RawExport::ReExportNamespace { target, .. }
                | RawExport::ReExportStar { target } => Some(*target),
                RawExport::Local { .. } | RawExport::DefaultSynthetic => None,
            };
            if let Some(target) = target {
                if seen_deps.insert(target) {
                    dependencies.push(target);
                }
            }
        }
        let unit = &mut self.units[index];
        unit.imports = imports;
        unit.exports = exports;
        unit.dependencies = dependencies;
        Ok(index)
    }

    fn load_specifier(&mut self, module_path: &Path, specifier: &str) -> Result<usize> {
        let requested = Path::new(specifier);
        let candidate = if requested.is_absolute() {
            requested.to_path_buf()
        } else {
            module_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(requested)
        };
        let key = canonical_module_path(&candidate);
        if !key.is_file() {
            return Err(Error::JavaScript(format!(
                "could not load JavaScript module `{}`: file does not exist",
                candidate.display()
            )));
        }
        self.load(&key)
    }
}

fn sanitize_identifier(name: &str) -> String {
    let mut result = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
            result.push(ch);
        } else {
            result.push('_');
        }
    }
    if result.is_empty() {
        result.push('v');
    }
    result
}

fn js_string(value: &str) -> String {
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for ch in value.chars() {
        match ch {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other if other.is_control() => {
                output.push_str(&format!("\\u{:04x}", other as u32));
            }
            other => output.push(other),
        }
    }
    output.push('"');
    output
}

struct Renamer<'a> {
    mapping: &'a HashMap<Sym, Sym>,
}

impl<'ast> VisitorMut<'ast> for Renamer<'_> {
    type BreakTy = std::convert::Infallible;

    fn visit_identifier_mut(
        &mut self,
        node: &'ast mut Identifier,
    ) -> std::ops::ControlFlow<Self::BreakTy> {
        if let Some(mapped) = self.mapping.get(&node.sym()) {
            *node.sym_mut() = *mapped;
        }
        std::ops::ControlFlow::Continue(())
    }

    fn visit_property_definition_mut(
        &mut self,
        node: &'ast mut PropertyDefinition,
    ) -> std::ops::ControlFlow<Self::BreakTy> {
        if let PropertyDefinition::IdentifierReference(identifier) = node {
            if let Some(mapped) = self.mapping.get(&identifier.sym()) {
                let key = Identifier::new(identifier.sym(), identifier.span());
                let value = Identifier::new(*mapped, identifier.span());
                *node = PropertyDefinition::Property(
                    PropertyName::Literal(key),
                    Expression::Identifier(value),
                );
                return std::ops::ControlFlow::Continue(());
            }
        }
        node.visit_with_mut(self)
    }
}

fn bundle_esm(entries: &[PathBuf]) -> Result<BundledJavaScript> {
    let mut loader = Loader {
        units: Vec::new(),
        index_by_path: HashMap::new(),
    };
    let mut entry_indices = Vec::new();
    for entry in entries {
        entry_indices.push(loader.load_entry(entry)?);
    }
    let mut units = loader.units;
    let count = units.len();

    for unit in &mut units {
        let mut used = HashSet::new();
        let declarations = unit.declarations.clone();
        for name in declarations {
            let base = sanitize_identifier(&name);
            let mut suffix = base.clone();
            let mut counter = 2;
            while !used.insert(suffix.clone()) {
                suffix = format!("{base}_{counter}");
                counter += 1;
            }
            unit.declared_bindings
                .insert(name, format!("{}_{}", unit.prefix, suffix));
        }
    }

    let mut export_names: Vec<BTreeSet<String>> = units
        .iter()
        .map(|unit| {
            let mut names = BTreeSet::new();
            for export in &unit.exports {
                match export {
                    RawExport::Local { export_name, .. }
                    | RawExport::ReExportNamed { export_name, .. }
                    | RawExport::ReExportNamespace { export_name, .. } => {
                        names.insert(export_name.clone());
                    }
                    RawExport::DefaultSynthetic => {
                        names.insert("default".into());
                    }
                    RawExport::ReExportStar { .. } => {}
                }
            }
            names
        })
        .collect();

    loop {
        let mut changed = false;
        for index in 0..count {
            let stars: Vec<usize> = units[index]
                .exports
                .iter()
                .filter_map(|export| match export {
                    RawExport::ReExportStar { target } => Some(*target),
                    _ => None,
                })
                .collect();
            for target in stars {
                let names: Vec<String> = export_names[target]
                    .iter()
                    .filter(|name| name.as_str() != "default")
                    .cloned()
                    .collect();
                for name in names {
                    if export_names[index].insert(name) {
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }

    let mut memo: HashMap<(usize, String), Option<String>> = HashMap::new();
    let mut visiting: HashSet<(usize, String)> = HashSet::new();
    let mut resolved_exports = Vec::with_capacity(count);
    for (index, names) in export_names.iter().enumerate() {
        let mut map = BTreeMap::new();
        for name in names {
            if let Some(value) =
                resolve_export_value(index, name, &units, &mut memo, &mut visiting)?
            {
                map.insert(name.clone(), value);
            }
        }
        resolved_exports.push(map);
    }

    let mut local_renames: Vec<BTreeMap<String, String>> = Vec::with_capacity(count);
    for index in 0..count {
        let unit = &units[index];
        let mut renames = unit.declared_bindings.clone();
        for import in &unit.imports {
            let Some(local) = &import.local else {
                continue;
            };
            let value = match &import.kind {
                PendingImportKind::Default => resolve_export_value(
                    import.target,
                    "default",
                    &units,
                    &mut memo,
                    &mut visiting,
                )?,
                PendingImportKind::Named(name) => {
                    resolve_export_value(import.target, name, &units, &mut memo, &mut visiting)?
                }
                PendingImportKind::Namespace => Some(units[import.target].namespace_var.clone()),
                PendingImportKind::SideEffect => None,
            };
            let value = value.ok_or_else(|| {
                let imported = match &import.kind {
                    PendingImportKind::Default => "default".to_string(),
                    PendingImportKind::Named(name) => name.clone(),
                    _ => "namespace".to_string(),
                };
                Error::JavaScript(format!(
                    "module `{}` does not export `{imported}`",
                    units[import.target].path.display()
                ))
            })?;
            renames.insert(local.clone(), value);
        }
        local_renames.push(renames);
    }

    let mut code = String::new();
    for index in 0..count {
        let unit = &units[index];
        code.push_str(&format!("const {} = {{}};\n", unit.namespace_var));
        for (name, ident) in &resolved_exports[index] {
            code.push_str(&format!(
                "Object.defineProperty({}, {}, {{ enumerable: true, configurable: true, get: function() {{ return {}; }} }});\n",
                unit.namespace_var,
                js_string(name),
                ident
            ));
        }
    }

    for index in 0..count {
        let unit = &mut units[index];
        let mut mapping = HashMap::new();
        for (local, ident) in &local_renames[index] {
            if let Some(original) = unit.interner.get(local.as_str()) {
                let mapped = unit.interner.get_or_intern(ident.as_str());
                mapping.insert(original, mapped);
            }
        }
        if unit.synthetic_default {
            let default_ident = unit.default_binding();
            let mapped = unit.interner.get_or_intern(default_ident.as_str());
            mapping.insert(Sym::DEFAULT, mapped);
        }
        let mut renamer = Renamer { mapping: &mapping };
        let _ = unit.ast.visit_with_mut(&mut renamer);
    }

    let mut state = vec![0u8; count];
    let mut order = Vec::with_capacity(count);
    for &entry in &entry_indices {
        visit_module(entry, &units, &mut state, &mut order);
    }
    for index in 0..count {
        if state[index] == 0 {
            visit_module(index, &units, &mut state, &mut order);
        }
    }

    for index in order {
        let unit = &units[index];
        for item in unit.ast.items().items() {
            match item {
                ModuleItem::ImportDeclaration(_) => {}
                ModuleItem::StatementListItem(item) => {
                    code.push_str(&item.to_indented_string(&unit.interner, 0));
                    code.push('\n');
                }
                ModuleItem::ExportDeclaration(export) => match export.as_ref() {
                    ExportDeclaration::VarStatement(var) => {
                        code.push_str(&var.to_interned_string(&unit.interner));
                        code.push_str(";\n");
                    }
                    ExportDeclaration::Declaration(declaration) => {
                        code.push_str(&declaration.to_indented_string(&unit.interner, 0));
                        code.push('\n');
                    }
                    ExportDeclaration::DefaultFunctionDeclaration(function) => {
                        code.push_str(&function.to_indented_string(&unit.interner, 0));
                        code.push('\n');
                    }
                    ExportDeclaration::DefaultGeneratorDeclaration(function) => {
                        code.push_str(&function.to_indented_string(&unit.interner, 0));
                        code.push('\n');
                    }
                    ExportDeclaration::DefaultAsyncFunctionDeclaration(function) => {
                        code.push_str(&function.to_indented_string(&unit.interner, 0));
                        code.push('\n');
                    }
                    ExportDeclaration::DefaultAsyncGeneratorDeclaration(function) => {
                        code.push_str(&function.to_indented_string(&unit.interner, 0));
                        code.push('\n');
                    }
                    ExportDeclaration::DefaultClassDeclaration(class) => {
                        code.push_str(&class.to_indented_string(&unit.interner, 0));
                        code.push('\n');
                    }
                    ExportDeclaration::DefaultAssignmentExpression(expression) => {
                        code.push_str(&format!(
                            "const {} = {};\n",
                            unit.default_binding(),
                            expression.to_indented_string(&unit.interner, 0)
                        ));
                    }
                    ExportDeclaration::List(_) | ExportDeclaration::ReExport { .. } => {}
                },
            }
        }
    }

    let modules = units
        .into_iter()
        .map(|unit| BundledJavaScriptModule {
            path: unit.path,
            namespace_var: unit.namespace_var,
        })
        .collect();
    Ok(BundledJavaScript { code, modules })
}

fn visit_module(index: usize, units: &[ModuleUnit], state: &mut [u8], order: &mut Vec<usize>) {
    if state[index] != 0 {
        return;
    }
    state[index] = 1;
    for &dependency in &units[index].dependencies {
        if state[dependency] == 0 {
            visit_module(dependency, units, state, order);
        }
    }
    state[index] = 2;
    order.push(index);
}

fn resolve_export_value(
    index: usize,
    name: &str,
    units: &[ModuleUnit],
    memo: &mut HashMap<(usize, String), Option<String>>,
    visiting: &mut HashSet<(usize, String)>,
) -> Result<Option<String>> {
    let key = (index, name.to_string());
    if let Some(cached) = memo.get(&key) {
        return Ok(cached.clone());
    }
    if !visiting.insert(key.clone()) {
        return Ok(None);
    }
    let unit = &units[index];
    let mut found_explicit = false;
    let mut result = None;
    for export in &unit.exports {
        match export {
            RawExport::Local {
                export_name,
                local_name,
            } if export_name == name => {
                found_explicit = true;
                result = resolve_local_binding(index, local_name, units, memo, visiting)?;
                break;
            }
            RawExport::DefaultSynthetic if name == "default" => {
                found_explicit = true;
                result = Some(unit.default_binding());
                break;
            }
            RawExport::ReExportNamed {
                export_name,
                import_name,
                target,
            } if export_name == name => {
                found_explicit = true;
                result = resolve_export_value(*target, import_name, units, memo, visiting)?;
                break;
            }
            RawExport::ReExportNamespace {
                export_name,
                target,
            } if export_name == name => {
                found_explicit = true;
                result = Some(units[*target].namespace_var.clone());
                break;
            }
            _ => {}
        }
    }
    if !found_explicit && name != "default" {
        for export in &unit.exports {
            if let RawExport::ReExportStar { target } = export {
                if let Some(value) = resolve_export_value(*target, name, units, memo, visiting)? {
                    result = Some(value);
                    break;
                }
            }
        }
    }
    visiting.remove(&key);
    memo.insert(key, result.clone());
    Ok(result)
}

fn resolve_local_binding(
    index: usize,
    local_name: &str,
    units: &[ModuleUnit],
    memo: &mut HashMap<(usize, String), Option<String>>,
    visiting: &mut HashSet<(usize, String)>,
) -> Result<Option<String>> {
    let unit = &units[index];
    if let Some(identifier) = unit.declared_bindings.get(local_name) {
        return Ok(Some(identifier.clone()));
    }
    if let Some(import) = unit
        .imports
        .iter()
        .find(|import| import.local.as_deref() == Some(local_name))
    {
        return match &import.kind {
            PendingImportKind::Default => {
                resolve_export_value(import.target, "default", units, memo, visiting)
            }
            PendingImportKind::Named(name) => {
                resolve_export_value(import.target, name, units, memo, visiting)
            }
            PendingImportKind::Namespace => Ok(Some(units[import.target].namespace_var.clone())),
            PendingImportKind::SideEffect => Ok(None),
        };
    }
    Ok(None)
}
