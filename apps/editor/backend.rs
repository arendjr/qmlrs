//! qmlrs Studio backend shared by the native and web builds.
//!
//! The QML front-end calls these methods for file browsing, loading/saving and
//! live preview rendering. Preview rendering uses a second headless qmlrs
//! engine and is therefore native-only; the browser build still exposes the
//! same API and reports that previews are unavailable.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use qmlrs::{BackendHost, Color, QObject, Value};

/// Installs the editor backend into a native or generated wasm host.
pub fn install<H: BackendHost>(host: &mut H) {
    host.set_context_object("studio", EditorBackend::new());
}

/// Installs the editor backend using an explicit recent-documents file.
///
/// Useful for tests or portable configurations that should not touch the
/// user's normal configuration directory.
pub fn install_with_recent_file<H: BackendHost>(host: &mut H, path: impl Into<PathBuf>) {
    host.set_context_object(
        "studio",
        EditorBackend::with_recent_store(Some(path.into())),
    );
}

const MAX_RECENT_DOCUMENTS: usize = 10;

fn recent_store_path() -> Option<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        None
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Some(path) = std::env::var_os("QMLRS_STUDIO_RECENT_FILE") {
            if !path.is_empty() {
                return Some(PathBuf::from(path));
            }
        }
        let base = if let Some(path) = std::env::var_os("QMLRS_STUDIO_CONFIG_DIR") {
            PathBuf::from(path)
        } else {
            #[cfg(target_os = "windows")]
            {
                std::env::var_os("APPDATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(std::env::temp_dir)
            }
            #[cfg(target_os = "macos")]
            {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join("Library/Application Support"))
                    .unwrap_or_else(std::env::temp_dir)
            }
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            {
                std::env::var_os("XDG_CONFIG_HOME")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
                    })
                    .unwrap_or_else(std::env::temp_dir)
            }
        };
        Some(base.join("qmlrs-studio").join("recent-documents.txt"))
    }
}

fn load_recent_documents(path: &Path) -> Vec<String> {
    let Ok(contents) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut documents = Vec::new();
    for line in contents.lines() {
        let document = line.trim();
        if document.is_empty() || documents.iter().any(|existing| existing == document) {
            continue;
        }
        documents.push(document.to_string());
        if documents.len() >= MAX_RECENT_DOCUMENTS {
            break;
        }
    }
    documents
}

#[derive(Default, Clone)]
struct SelectionProperty {
    name: String,
    kind: String,
    custom: bool,
    declaration_line: usize,
    default_editable: bool,
}

#[derive(Clone, Default)]
struct PreviewOverride {
    key: String,
    name: String,
    value: String,
    kind: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum HoverSource {
    #[default]
    None,
    Preview,
    Hierarchy,
}

#[derive(QObject)]
#[qobject(methods(
    qml_set_root = "setRoot",
    qml_new_file = "newFile",
    qml_open_file = "openFile",
    qml_save_file = "saveFile",
    qml_update_preview = "updatePreview",
    qml_poll_preview = "pollPreview",
    qml_select_at = "selectAt",
    qml_select_hierarchy = "selectHierarchy",
    qml_toggle_hierarchy = "toggleHierarchy",
    qml_hover_at = "hoverAt",
    qml_hover_hierarchy = "hoverHierarchy",
    qml_clear_hierarchy_hover = "clearHierarchyHover",
    qml_clear_preview_hover = "clearPreviewHover",
    qml_clear_hover = "clearHover",
    qml_set_selected_property = "setSelectedProperty",
    qml_set_selected_default = "setSelectedDefault",
    qml_set_selected_anchors = "setSelectedAnchors",
    qml_insert_component = "insertComponent",
    qml_parent_path = "parentPath",
    qml_base_name = "baseName"
))]
struct EditorBackend {
    #[qobject(changed_properties)]
    changes: u32,
    root_path: String,
    current_file: String,
    recent_documents: Vec<Value>,
    status: String,
    last_error: String,
    preview_image: String,
    preview_error: String,
    preview_warning: String,
    preview_available: bool,
    preview_pending: bool,
    preview_width: u32,
    preview_height: u32,
    selection_type: String,
    selection_id: String,
    selection_line: usize,
    selection_file: String,
    selection_editable: bool,
    selection_container: bool,
    selection_bounds: Vec<f64>,
    selection_revision: u64,
    property_rows: Vec<Value>,
    selected_index: i64,
    hierarchy_rows: Vec<Value>,
    hierarchy_revision: u64,
    hover_bounds: Vec<f64>,
    hover_type: String,
    hover_id: String,
    hover_revision: u64,
    #[qobject(skip)]
    root: PathBuf,
    #[qobject(skip)]
    hover_source: HoverSource,
    #[cfg(not(target_arch = "wasm32"))]
    #[qobject(skip)]
    preview: preview::Preview,
    #[cfg(not(target_arch = "wasm32"))]
    #[qobject(skip)]
    preview_objects: Vec<preview::PreviewObject>,
    #[cfg(not(target_arch = "wasm32"))]
    #[qobject(skip)]
    selection: Option<usize>,
    #[cfg(not(target_arch = "wasm32"))]
    #[qobject(skip)]
    hover_index: Option<usize>,
    #[cfg(not(target_arch = "wasm32"))]
    #[qobject(skip)]
    collapsed: HashSet<String>,
    #[qobject(skip)]
    selection_key: Option<(String, String, usize, String)>,
    #[qobject(skip)]
    selection_edit_type: String,
    #[qobject(skip)]
    selection_edit_line: usize,
    #[qobject(skip)]
    selection_object_key: String,
    #[qobject(skip)]
    selection_properties: Vec<SelectionProperty>,
    #[qobject(skip)]
    preview_overrides: Vec<PreviewOverride>,
    #[qobject(skip)]
    recent_store: Option<PathBuf>,
}

impl EditorBackend {
    fn new() -> Self {
        Self::with_recent_store(recent_store_path())
    }

    fn with_recent_store(recent_store: Option<PathBuf>) -> Self {
        let recent_documents = recent_store
            .as_deref()
            .map(load_recent_documents)
            .unwrap_or_default();
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        Self {
            changes: 0,
            root_path: root.display().to_string(),
            current_file: String::new(),
            recent_documents: recent_documents.into_iter().map(Value::String).collect(),
            status: String::new(),
            last_error: String::new(),
            preview_image: String::new(),
            preview_error: String::new(),
            preview_warning: String::new(),
            preview_available: cfg!(not(target_arch = "wasm32")),
            preview_pending: false,
            preview_width: 0,
            preview_height: 0,
            selection_type: String::new(),
            selection_id: String::new(),
            selection_line: 0,
            selection_file: String::new(),
            selection_editable: false,
            selection_container: false,
            selection_bounds: vec![0.0; 4],
            selection_revision: 0,
            property_rows: Vec::new(),
            selected_index: -1,
            hierarchy_rows: Vec::new(),
            hierarchy_revision: 0,
            hover_bounds: vec![0.0; 4],
            hover_type: String::new(),
            hover_id: String::new(),
            hover_revision: 0,
            root,
            hover_source: HoverSource::None,
            #[cfg(not(target_arch = "wasm32"))]
            preview: preview::Preview::new(),
            #[cfg(not(target_arch = "wasm32"))]
            preview_objects: Vec::new(),
            #[cfg(not(target_arch = "wasm32"))]
            selection: None,
            #[cfg(not(target_arch = "wasm32"))]
            hover_index: None,
            #[cfg(not(target_arch = "wasm32"))]
            collapsed: HashSet::new(),
            selection_key: None,
            selection_edit_type: String::new(),
            selection_edit_line: 0,
            selection_object_key: String::new(),
            selection_properties: Vec::new(),
            preview_overrides: Vec::new(),
            recent_store,
        }
    }

    fn recent_paths(&self) -> Vec<String> {
        self.recent_documents
            .iter()
            .map(Value::display_string)
            .collect()
    }

    fn remember_recent_document(&mut self, path: &Path) {
        let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let document = resolved.to_string_lossy().to_string();
        let mut documents = self.recent_paths();
        documents.retain(|existing| existing != &document);
        documents.insert(0, document);
        documents.truncate(MAX_RECENT_DOCUMENTS);
        self.persist_recent_documents(&documents);
        self.set_recent_documents(documents.into_iter().map(Value::String).collect());
    }

    fn persist_recent_documents(&self, documents: &[String]) {
        let Some(store) = &self.recent_store else {
            return;
        };
        if let Some(parent) = store.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let mut contents = String::new();
        for document in documents {
            contents.push_str(document);
            contents.push('\n');
        }
        let _ = fs::write(store, contents);
    }

    fn resolve(&self, path: &str) -> PathBuf {
        let path = Path::new(path);
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        }
    }

    fn set_root(&mut self, path: &str) -> bool {
        let path = PathBuf::from(path);
        if !path.is_dir() {
            let error = format!("'{}' is not a directory", path.display());
            self.set_last_error(error.clone());
            self.set_status(error);
            return false;
        }
        let root = fs::canonicalize(&path).unwrap_or(path);
        self.preview_overrides.clear();
        self.set_root_path(root.display().to_string());
        self.root = root;
        self.set_current_file(String::new());
        self.set_last_error(String::new());
        self.set_status("Ready".to_string());
        true
    }

    fn open_file(&mut self, path: &str) -> String {
        let resolved = self.resolve(path);
        match fs::read_to_string(&resolved) {
            Ok(text) => {
                let relative = self.relative_path(&resolved);
                self.preview_overrides.clear();
                self.set_current_file(relative);
                self.remember_recent_document(&resolved);
                self.set_last_error(String::new());
                self.set_status(format!("Loaded {}", resolved.display()));
                text
            }
            Err(error) => {
                let message = format!("Could not open {}: {error}", resolved.display());
                self.set_last_error(message.clone());
                self.set_status(message);
                String::new()
            }
        }
    }

    fn relative_path(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    fn save_file(&mut self, path: &str, text: &str) -> bool {
        let resolved = self.resolve(path);
        if let Some(parent) = resolved.parent() {
            if let Err(error) = fs::create_dir_all(parent) {
                let message = format!("Could not create {}: {error}", parent.display());
                self.set_last_error(message.clone());
                self.set_status(message);
                return false;
            }
        }
        match fs::write(&resolved, text) {
            Ok(()) => {
                let relative = self.relative_path(&resolved);
                self.set_current_file(relative);
                self.remember_recent_document(&resolved);
                self.set_last_error(String::new());
                self.set_status(format!(
                    "Saved {} ({} bytes)",
                    resolved.display(),
                    text.len()
                ));
                true
            }
            Err(error) => {
                let message = format!("Could not save {}: {error}", resolved.display());
                self.set_last_error(message.clone());
                self.set_status(message);
                false
            }
        }
    }

    fn new_file(&mut self) -> String {
        self.preview_overrides.clear();
        self.set_current_file(String::new());
        self.set_last_error(String::new());
        self.set_status("New QML document — save it into the project".to_string());
        String::from(
            r##"import QtQuick 2.15
import QtQuick.Window 2.15

Window {
    width: 480
    height: 320
    visible: true

    Rectangle {
        anchors.centerIn: parent
        width: 180
        height: 90
        radius: 14
        color: "#3ddc97"
    }
}
"##,
        )
    }

    fn update_preview(&mut self, text: &str, file_path: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (text, file_path);
            self.set_preview_available(false);
            let message = "Live preview rendering is not available in the web build.".to_string();
            self.set_preview_error(message.clone());
            self.set_status(message);
            return false;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let resolved = self.resolve(file_path);
            let base_dir = resolved
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.root.clone());
            let source_name = resolved
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.preview.request(
                text.to_string(),
                base_dir,
                self.root.clone(),
                source_name,
                self.preview_overrides.clone(),
            );
            self.set_preview_pending(true);
            self.set_preview_error(String::new());
            self.set_preview_warning(String::new());
            self.set_status("Rendering preview…".to_string());
            true
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn reselect(&mut self) {
        if let Some((id, source_file, line, type_name)) = self.selection_key.clone() {
            let found = self
                .preview_objects
                .iter()
                .position(|object| {
                    object.qml_id == id
                        && object.source_file == source_file
                        && object.source_line == line
                        && object.type_name == type_name
                })
                .or_else(|| {
                    if id.is_empty() {
                        return None;
                    }
                    self.preview_objects.iter().position(|object| {
                        object.qml_id == id
                            && object.source_file == source_file
                            && object.type_name == type_name
                    })
                });
            if let Some(index) = found {
                self.selection = Some(index);
                self.remember_selection();
                return;
            }
        }
        self.selection = self
            .preview_objects
            .iter()
            .position(|object| object.depth == 0 && object.editable)
            .or_else(|| self.preview_objects.first().map(|_| 0));
        self.remember_selection();
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn remember_selection(&mut self) {
        let object = self
            .selection
            .and_then(|index| self.preview_objects.get(index))
            .cloned();
        self.selection_key = object.as_ref().map(|object| {
            (
                object.qml_id.clone(),
                object.source_file.clone(),
                object.source_line,
                object.type_name.clone(),
            )
        });
        self.selection_object_key = object
            .as_ref()
            .map(|object| object.key.clone())
            .unwrap_or_default();
        if let Some(object) = object {
            self.set_selection_type(object.type_name.clone());
            self.selection_edit_type = object.edit_type_name.clone();
            self.set_selection_id(object.qml_id.clone());
            self.set_selection_line(object.source_line);
            self.selection_edit_line = object.edit_source_line;
            self.set_selection_file(object.source_file.clone());
            self.set_selection_editable(object.editable);
            self.set_selection_container(object.container);
            self.set_selection_bounds(object.bounds.to_vec());
            let property_rows = object
                .properties
                .iter()
                .map(|property| {
                    Value::map([
                        ("name", Value::String(property.name.clone())),
                        ("value", Value::String(property.value.clone())),
                        ("kind", Value::String(property.kind.clone())),
                        ("editable", Value::Bool(object.editable)),
                        ("custom", Value::Bool(property.custom)),
                        ("default", Value::String(property.default.clone())),
                        (
                            "defaultExpression",
                            Value::String(property.default_expression.clone()),
                        ),
                        (
                            "declarationLine",
                            Value::Number(property.declaration_line as f64),
                        ),
                        ("defaultEditable", Value::Bool(property.default_editable)),
                    ])
                })
                .collect();
            self.set_property_rows(property_rows);
            self.selection_properties = object
                .properties
                .iter()
                .map(|property| SelectionProperty {
                    name: property.name.clone(),
                    kind: property.kind.clone(),
                    custom: property.custom,
                    declaration_line: property.declaration_line,
                    default_editable: property.default_editable,
                })
                .collect();
        } else {
            self.set_selection_type(String::new());
            self.selection_edit_type.clear();
            self.set_selection_id(String::new());
            self.set_selection_line(0);
            self.selection_edit_line = 0;
            self.set_selection_file(String::new());
            self.set_selection_editable(false);
            self.set_selection_container(false);
            self.set_selection_bounds(vec![0.0; 4]);
            self.set_property_rows(Vec::new());
            self.selection_properties.clear();
        }
        let revision = self.selection_revision.wrapping_add(1);
        self.set_selection_revision(revision);
        let selected_index = self.selection.map(|index| index as i64).unwrap_or(-1);
        self.set_selected_index(selected_index);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn hit_test(&self, x: f64, y: f64) -> Option<usize> {
        self.preview_objects
            .iter()
            .enumerate()
            .rev()
            .find(|(_, object)| {
                let [left, top, width, height] = object.bounds;
                width > 0.0
                    && height > 0.0
                    && x >= left
                    && y >= top
                    && x <= left + width
                    && y <= top + height
            })
            .map(|(index, _)| index)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn select_at(&mut self, x: f64, y: f64) -> bool {
        let Some(index) = self.hit_test(x, y) else {
            return false;
        };
        self.select_index(index)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn select_index(&mut self, index: usize) -> bool {
        if index >= self.preview_objects.len() {
            return false;
        }
        self.selection = Some(index);
        self.remember_selection();
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn hover_at(&mut self, x: f64, y: f64) -> bool {
        let found = self.hit_test(x, y);
        if found == self.hover_index {
            return false;
        }
        self.set_hover(found, HoverSource::Preview);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn hover_hierarchy(&mut self, index: usize) -> bool {
        if index >= self.preview_objects.len()
            || (self.hover_index == Some(index) && self.hover_source == HoverSource::Hierarchy)
        {
            return false;
        }
        self.set_hover(Some(index), HoverSource::Hierarchy);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn clear_hierarchy_hover(&mut self, index: usize) -> bool {
        if self.hover_source == HoverSource::Hierarchy && self.hover_index == Some(index) {
            self.clear_hover()
        } else {
            false
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn clear_hover(&mut self) -> bool {
        if self.hover_index.is_none() {
            return false;
        }
        self.set_hover(None, HoverSource::None);
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn clear_preview_hover(&mut self) -> bool {
        if self.hover_source != HoverSource::Preview {
            return false;
        }
        self.clear_hover()
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn set_hover(&mut self, index: Option<usize>, source: HoverSource) {
        self.hover_index = index;
        self.hover_source = if index.is_some() {
            source
        } else {
            HoverSource::None
        };
        let hovered = index
            .and_then(|index| self.preview_objects.get(index))
            .map(|object| {
                (
                    object.bounds.to_vec(),
                    object.type_name.clone(),
                    object.qml_id.clone(),
                )
            });
        if let Some((bounds, type_name, qml_id)) = hovered {
            self.set_hover_bounds(bounds);
            self.set_hover_type(type_name);
            self.set_hover_id(qml_id);
        } else {
            self.set_hover_bounds(vec![0.0; 4]);
            self.set_hover_type(String::new());
            self.set_hover_id(String::new());
        }
        let revision = self.hover_revision.wrapping_add(1);
        self.set_hover_revision(revision);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn toggle_hierarchy(&mut self, index: usize) -> bool {
        let Some(object) = self.preview_objects.get(index) else {
            return false;
        };
        if !object.has_children {
            return false;
        }
        let key = object.key.clone();
        if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
        let revision = self.hierarchy_revision.wrapping_add(1);
        self.set_hierarchy_revision(revision);
        self.refresh_hierarchy_rows();
        true
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn refresh_hierarchy_rows(&mut self) {
        let rows = self.build_hierarchy_rows();
        self.set_hierarchy_rows(rows);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn build_hierarchy_rows(&self) -> Vec<Value> {
        let mut rows = Vec::new();
        let mut skip_below_depth: Option<usize> = None;
        for (index, object) in self.preview_objects.iter().enumerate() {
            if let Some(depth) = skip_below_depth {
                if object.depth > depth {
                    continue;
                }
                skip_below_depth = None;
            }
            let expanded = !self.collapsed.contains(&object.key);
            let label = if object.qml_id.is_empty() {
                object.type_name.clone()
            } else {
                format!("{} #{}", object.type_name, object.qml_id)
            };
            rows.push(Value::map([
                ("index", Value::Number(index as f64)),
                ("label", Value::String(label)),
                ("type", Value::String(object.type_name.clone())),
                ("id", Value::String(object.qml_id.clone())),
                ("depth", Value::Number(object.depth as f64)),
                ("hasChildren", Value::Bool(object.has_children)),
                ("expanded", Value::Bool(expanded)),
                ("editable", Value::Bool(object.editable)),
                ("visible", Value::Bool(object.visible)),
                ("sourceLine", Value::Number(object.source_line as f64)),
            ]));
            if object.has_children && !expanded {
                skip_below_depth = Some(object.depth);
            }
        }
        rows
    }

    fn poll_preview(&mut self) {
        #[cfg(target_arch = "wasm32")]
        {
            self.set_preview_pending(false);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(result) = self.preview.poll() {
            // A request made while an older render was already in flight can
            // produce an intermediate result. Keep polling until the newest
            // request lands; otherwise the poll timer stops before the latest
            // edit is shown.
            if result.generation < self.preview.generation() {
                return;
            }
            if !result.image.is_empty() {
                self.set_preview_image(result.image);
            }
            self.set_preview_available(result.available);
            self.set_preview_error(result.error);
            self.set_preview_warning(result.warning.clone());
            self.set_preview_width(result.width);
            self.set_preview_height(result.height);
            self.preview_objects = result.objects;
            let revision = self.hierarchy_revision.wrapping_add(1);
            self.set_hierarchy_revision(revision);
            self.refresh_hierarchy_rows();
            self.clear_hover();
            self.reselect();
            let status = if result.available {
                if result.warning.is_empty() {
                    result.note
                } else {
                    format!("Preview warning: {}", result.warning)
                }
            } else {
                self.preview_error.clone()
            };
            self.set_status(status);
            self.set_preview_pending(false);
        }
    }

    fn edit_selected_property(
        &mut self,
        source: &str,
        name: &str,
        value: &str,
    ) -> Result<String, String> {
        if self.selection_type.is_empty() {
            return Err("Select a component in the preview first".into());
        }
        if !self.selection_editable {
            return Err(format!(
                "{} is defined in {} and cannot be edited here",
                self.selection_type, self.selection_file
            ));
        }
        let selected_property = self
            .selection_properties
            .iter()
            .find(|property| property.name == name)
            .cloned();
        if let Some(property) = &selected_property {
            if property.custom {
                parse_preview_value(value, &property.kind)?;
                let key = self.selection_object_key.clone();
                if key.is_empty() {
                    return Err("The selected component has no preview key".into());
                }
                if let Some(existing) = self
                    .preview_overrides
                    .iter_mut()
                    .find(|over| over.key == key && over.name == name)
                {
                    existing.value = value.to_string();
                    existing.kind = property.kind.clone();
                } else {
                    self.preview_overrides.push(PreviewOverride {
                        key,
                        name: name.to_string(),
                        value: value.to_string(),
                        kind: property.kind.clone(),
                    });
                }
                self.set_last_error(String::new());
                self.set_status(format!("Previewing {name} = {value}"));
                return Ok(source.to_string());
            }
        }
        let kind = if is_anchor_name(name) {
            "anchor".to_string()
        } else {
            selected_property
                .map(|property| property.kind.clone())
                .unwrap_or_else(|| design_kind(name).to_string())
        };
        let line = self.selection_edit_line;
        let type_name = self.selection_edit_type.clone();
        let updated = design::set_property(source, line, &type_name, name, value, &kind)?;
        self.set_last_error(String::new());
        self.set_status(format!("Updated {name}"));
        Ok(updated)
    }

    fn edit_selected_default(
        &mut self,
        source: &str,
        name: &str,
        value: &str,
    ) -> Result<String, String> {
        if self.selection_type.is_empty() {
            return Err("Select a component in the preview first".into());
        }
        let property = self
            .selection_properties
            .iter()
            .find(|property| property.name == name)
            .cloned()
            .ok_or_else(|| format!("Property '{name}' is not available on this component"))?;
        if !property.custom {
            return Err(format!("'{name}' is an inherited property"));
        }
        if !property.default_editable {
            return Err(format!(
                "{name} is defined in {} and its default cannot be edited here",
                self.selection_file
            ));
        }
        let updated = design::set_property_default(
            source,
            property.declaration_line,
            name,
            value,
            &property.kind,
        )?;
        let key = self.selection_object_key.clone();
        self.preview_overrides
            .retain(|over| !(over.key == key && over.name == name));
        self.set_last_error(String::new());
        self.set_status(format!("Updated default for {name}"));
        Ok(updated)
    }

    fn edit_selected_anchors(&mut self, source: &str, mode: &str) -> Result<String, String> {
        if self.selection_type.is_empty() {
            return Err("Select a component in the preview first".into());
        }
        if !self.selection_editable {
            return Err(format!(
                "{} is defined in {} and cannot be edited here",
                self.selection_type, self.selection_file
            ));
        }
        let line = self.selection_edit_line;
        let type_name = self.selection_edit_type.clone();
        let updated = design::set_anchor_preset(source, line, &type_name, mode)?;
        self.set_last_error(String::new());
        self.set_status(format!("Applied {mode} anchors"));
        Ok(updated)
    }

    fn insert_selected_component(&mut self, source: &str, snippet: &str) -> Result<String, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (source, snippet);
            return Err("Design editing is not available in the web build".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let (line, type_name) = {
                let target = self
                    .insertion_target()
                    .ok_or_else(|| "Select a container in the preview first".to_string())?;
                (target.source_line, target.type_name.clone())
            };
            let updated = design::insert_child(source, line, &type_name, snippet)?;
            self.set_last_error(String::new());
            self.set_status(format!("Added component to {type_name}"));
            Ok(updated)
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn insertion_target(&self) -> Option<&preview::PreviewObject> {
        let index = self.selection?;
        let selected = self.preview_objects.get(index)?;
        if selected.container && selected.editable {
            return Some(selected);
        }
        let mut depth = selected.depth;
        for object in self.preview_objects[..index].iter().rev() {
            if object.depth < depth {
                depth = object.depth;
                if object.container && object.editable {
                    return Some(object);
                }
            }
        }
        None
    }
}

fn parse_preview_value(value: &str, kind: &str) -> Result<Value, String> {
    match kind {
        "number" => value
            .trim()
            .parse::<f64>()
            .map(Value::Number)
            .map_err(|_| format!("'{value}' is not a number")),
        "bool" => match value.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(Value::Bool(true)),
            "false" | "0" | "no" | "off" => Ok(Value::Bool(false)),
            _ => Err(format!("'{value}' is not a boolean")),
        },
        "color" => Color::parse(value)
            .map(Value::Color)
            .ok_or_else(|| format!("'{value}' is not a colour")),
        "var" => {
            let trimmed = value.trim();
            match trimmed {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                "null" => Ok(Value::Null),
                "undefined" => Ok(Value::Undefined),
                _ => {
                    if let Ok(number) = trimmed.parse::<f64>() {
                        Ok(Value::Number(number))
                    } else if trimmed.len() >= 2
                        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
                            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
                    {
                        Ok(Value::String(trimmed[1..trimmed.len() - 1].to_string()))
                    } else {
                        Ok(Value::String(value.to_string()))
                    }
                }
            }
        }
        _ => Ok(Value::String(value.to_string())),
    }
}

fn design_kind(name: &str) -> &'static str {
    match name {
        "x" | "y" | "width" | "height" | "opacity" | "radius" | "rotation" | "scale" | "z"
        | "border.width" | "font.pixelSize" | "anchors.margins" => "number",
        "visible" | "font.bold" => "bool",
        "color" | "border.color" => "color",
        _ if is_anchor_name(name) => "anchor",
        _ => "string",
    }
}

fn is_anchor_name(name: &str) -> bool {
    matches!(
        name,
        "anchors.fill"
            | "anchors.centerIn"
            | "anchors.left"
            | "anchors.right"
            | "anchors.top"
            | "anchors.bottom"
            | "anchors.horizontalCenter"
            | "anchors.verticalCenter"
    )
}

impl EditorBackend {
    fn qml_set_root(&mut self, args: &[Value]) -> Result<Value, String> {
        let path = args.first().map(Value::display_string).unwrap_or_default();
        Ok(Value::Bool(self.set_root(&path)))
    }

    fn qml_new_file(&mut self, _args: &[Value]) -> Result<Value, String> {
        Ok(Value::String(self.new_file()))
    }

    fn qml_open_file(&mut self, args: &[Value]) -> Result<Value, String> {
        let path = args.first().map(Value::display_string).unwrap_or_default();
        Ok(Value::String(self.open_file(&path)))
    }

    fn qml_save_file(&mut self, args: &[Value]) -> Result<Value, String> {
        let path = args.first().map(Value::display_string).unwrap_or_default();
        let text = args.get(1).map(Value::display_string).unwrap_or_default();
        Ok(Value::Bool(self.save_file(&path, &text)))
    }

    fn qml_update_preview(&mut self, args: &[Value]) -> Result<Value, String> {
        let text = args.first().map(Value::display_string).unwrap_or_default();
        let path = args.get(1).map(Value::display_string).unwrap_or_default();
        Ok(Value::Bool(self.update_preview(&text, &path)))
    }

    fn qml_poll_preview(&mut self, _args: &[Value]) -> Result<Value, String> {
        self.poll_preview();
        Ok(Value::Bool(!self.preview_pending))
    }

    fn qml_select_at(&mut self, args: &[Value]) -> Result<Value, String> {
        let x = args.first().and_then(Value::as_f64).unwrap_or(0.0);
        let y = args.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(self.select_at(x, y)))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (x, y);
            Ok(Value::Bool(false))
        }
    }

    fn qml_select_hierarchy(&mut self, args: &[Value]) -> Result<Value, String> {
        let index = args.first().and_then(Value::as_f64).unwrap_or(-1.0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(
                index >= 0.0 && self.select_index(index as usize),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = index;
            Ok(Value::Bool(false))
        }
    }

    fn qml_toggle_hierarchy(&mut self, args: &[Value]) -> Result<Value, String> {
        let index = args.first().and_then(Value::as_f64).unwrap_or(-1.0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(
                index >= 0.0 && self.toggle_hierarchy(index as usize),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = index;
            Ok(Value::Bool(false))
        }
    }

    fn qml_hover_at(&mut self, args: &[Value]) -> Result<Value, String> {
        let x = args.first().and_then(Value::as_f64).unwrap_or(0.0);
        let y = args.get(1).and_then(Value::as_f64).unwrap_or(0.0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(self.hover_at(x, y)))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (x, y);
            Ok(Value::Bool(false))
        }
    }

    fn qml_hover_hierarchy(&mut self, args: &[Value]) -> Result<Value, String> {
        let index = args.first().and_then(Value::as_f64).unwrap_or(-1.0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(
                index >= 0.0 && self.hover_hierarchy(index as usize),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = index;
            Ok(Value::Bool(false))
        }
    }

    fn qml_clear_hierarchy_hover(&mut self, args: &[Value]) -> Result<Value, String> {
        let index = args.first().and_then(Value::as_f64).unwrap_or(-1.0);
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(
                index >= 0.0 && self.clear_hierarchy_hover(index as usize),
            ))
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = index;
            Ok(Value::Bool(false))
        }
    }

    fn qml_clear_preview_hover(&mut self, _args: &[Value]) -> Result<Value, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(self.clear_preview_hover()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(Value::Bool(false))
        }
    }

    fn qml_clear_hover(&mut self, _args: &[Value]) -> Result<Value, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            Ok(Value::Bool(self.clear_hover()))
        }
        #[cfg(target_arch = "wasm32")]
        {
            Ok(Value::Bool(false))
        }
    }

    fn qml_set_selected_property(&mut self, args: &[Value]) -> Result<Value, String> {
        let source = args.first().map(Value::display_string).unwrap_or_default();
        let name = args.get(1).map(Value::display_string).unwrap_or_default();
        let value = args.get(2).map(Value::display_string).unwrap_or_default();
        match self.edit_selected_property(&source, &name, &value) {
            Ok(updated) => Ok(Value::String(updated)),
            Err(error) => {
                self.set_last_error(error.clone());
                self.set_status(error);
                Ok(Value::String(String::new()))
            }
        }
    }

    fn qml_set_selected_default(&mut self, args: &[Value]) -> Result<Value, String> {
        let source = args.first().map(Value::display_string).unwrap_or_default();
        let name = args.get(1).map(Value::display_string).unwrap_or_default();
        let value = args.get(2).map(Value::display_string).unwrap_or_default();
        match self.edit_selected_default(&source, &name, &value) {
            Ok(updated) => Ok(Value::String(updated)),
            Err(error) => {
                self.set_last_error(error.clone());
                self.set_status(error);
                Ok(Value::String(String::new()))
            }
        }
    }

    fn qml_set_selected_anchors(&mut self, args: &[Value]) -> Result<Value, String> {
        let source = args.first().map(Value::display_string).unwrap_or_default();
        let mode = args.get(1).map(Value::display_string).unwrap_or_default();
        match self.edit_selected_anchors(&source, &mode) {
            Ok(updated) => Ok(Value::String(updated)),
            Err(error) => {
                self.set_last_error(error.clone());
                self.set_status(error);
                Ok(Value::String(String::new()))
            }
        }
    }

    fn qml_insert_component(&mut self, args: &[Value]) -> Result<Value, String> {
        let source = args.first().map(Value::display_string).unwrap_or_default();
        let snippet = args.get(1).map(Value::display_string).unwrap_or_default();
        match self.insert_selected_component(&source, &snippet) {
            Ok(updated) => Ok(Value::String(updated)),
            Err(error) => {
                self.set_last_error(error.clone());
                self.set_status(error);
                Ok(Value::String(String::new()))
            }
        }
    }

    fn qml_parent_path(&mut self, args: &[Value]) -> Result<Value, String> {
        let path = args.first().map(Value::display_string).unwrap_or_default();
        let resolved = self.resolve(&path);
        let parent = resolved
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.root.clone());
        Ok(Value::String(parent.display().to_string()))
    }

    fn qml_base_name(&mut self, args: &[Value]) -> Result<Value, String> {
        let path = args.first().map(Value::display_string).unwrap_or_default();
        let resolved = self.resolve(&path);
        Ok(Value::String(
            resolved
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
        ))
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod preview {
    use std::collections::{HashMap, VecDeque};
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::{Arc, Mutex};
    use std::thread::{self, JoinHandle};
    use std::time::{SystemTime, UNIX_EPOCH};

    use qmlrs::{Color, HeadlessRenderer, PropertyKind, QmlEngine, QmlObject, Rect, Value};

    use super::{parse_preview_value, PreviewOverride};

    const PREVIEW_SCALE: f32 = 2.0;
    const PREVIEW_FALLBACK_WIDTH: f64 = 240.0;
    const PREVIEW_FALLBACK_HEIGHT: f64 = 180.0;
    const PREVIEW_CONTENT_PADDING: f64 = 24.0;
    const PREVIEW_MAX_WIDTH: u32 = 960;
    const PREVIEW_MAX_HEIGHT: u32 = 720;

    struct Request {
        generation: u64,
        source: String,
        base_dir: PathBuf,
        import_path: PathBuf,
        source_name: String,
        overrides: Vec<PreviewOverride>,
    }

    #[derive(Clone, Default)]
    pub struct PreviewProperty {
        pub name: String,
        pub value: String,
        pub kind: String,
        pub custom: bool,
        pub default: String,
        pub default_expression: String,
        pub declaration_line: usize,
        pub default_editable: bool,
    }

    #[derive(Clone, Default)]
    pub struct PreviewObject {
        pub type_name: String,
        pub edit_type_name: String,
        pub qml_id: String,
        pub source_file: String,
        pub source_line: usize,
        pub edit_source_line: usize,
        pub depth: usize,
        pub editable: bool,
        pub visible: bool,
        pub container: bool,
        pub has_children: bool,
        pub key: String,
        pub parent: Option<usize>,
        pub bounds: [f64; 4],
        pub properties: Vec<PreviewProperty>,
    }

    #[derive(Clone, Default)]
    pub struct RenderResult {
        pub generation: u64,
        pub image: String,
        pub note: String,
        pub error: String,
        pub warning: String,
        pub available: bool,
        pub width: u32,
        pub height: u32,
        pub objects: Vec<PreviewObject>,
    }

    /// Renders previews on a dedicated thread.
    ///
    /// The engine and wgpu renderer are created on the worker thread and never
    /// cross threads; only plain strings and paths move through the channel.
    /// Coalescing queued requests keeps typing responsive: when the worker is
    /// busy, only the newest source is rendered next.
    pub struct Preview {
        sender: Option<Sender<Request>>,
        state: Arc<Mutex<RenderResult>>,
        generation: u64,
        seen: u64,
        worker: Option<JoinHandle<()>>,
    }

    impl Preview {
        pub fn new() -> Self {
            let (sender, receiver) = mpsc::channel();
            let state = Arc::new(Mutex::new(RenderResult::default()));
            let worker_state = state.clone();
            let worker = thread::Builder::new()
                .name("qmlrs-preview".to_string())
                .spawn(move || run_worker(receiver, worker_state))
                .ok();
            Self {
                sender: Some(sender),
                state,
                generation: 0,
                seen: 0,
                worker,
            }
        }

        pub fn request(
            &mut self,
            source: String,
            base_dir: PathBuf,
            import_path: PathBuf,
            source_name: String,
            overrides: Vec<PreviewOverride>,
        ) {
            self.generation += 1;
            let request = Request {
                generation: self.generation,
                source,
                base_dir,
                import_path,
                source_name,
                overrides,
            };
            if let Some(sender) = &self.sender {
                let _ = sender.send(request);
            }
        }

        pub fn poll(&mut self) -> Option<RenderResult> {
            let state = self.state.lock().ok()?;
            if state.generation > self.seen {
                self.seen = state.generation;
                Some(state.clone())
            } else {
                None
            }
        }

        pub fn generation(&self) -> u64 {
            self.generation
        }
    }

    impl Drop for Preview {
        fn drop(&mut self) {
            self.sender.take();
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
            if let Ok(state) = self.state.lock() {
                if !state.image.is_empty() {
                    let _ = fs::remove_file(&state.image);
                }
            }
        }
    }

    fn run_worker(receiver: Receiver<Request>, state: Arc<Mutex<RenderResult>>) {
        let mut renderer: Option<HeadlessRenderer> = None;
        let mut width = 0;
        let mut height = 0;
        let mut recent_paths: VecDeque<PathBuf> = VecDeque::new();
        while let Ok(mut request) = receiver.recv() {
            while let Ok(newer) = receiver.try_recv() {
                request = newer;
            }
            let result = render(
                &mut renderer,
                &mut width,
                &mut height,
                &mut recent_paths,
                &request,
            );
            if let Ok(mut state) = state.lock() {
                *state = result;
            }
        }
        for path in recent_paths {
            let _ = fs::remove_file(path);
        }
        if let Some(renderer) = renderer.take() {
            drop(renderer);
        }
    }

    fn apply_preview_defaults(engine: &mut QmlEngine, root: &QmlObject, source_name: &str) {
        let set = |engine: &mut QmlEngine, name: &str, value: Value| {
            let _ = engine.set_property(root, name, value);
        };
        match source_name {
            "PropertyField" => set(
                engine,
                "row",
                Value::map([
                    ("name", Value::String("color".into())),
                    ("value", Value::String("#57b9fc".into())),
                    ("kind", Value::String("color".into())),
                    ("editable", Value::Bool(true)),
                ]),
            ),
            "HierarchyRow" => set(
                engine,
                "row",
                Value::map([
                    ("label", Value::String("Rectangle".into())),
                    ("type", Value::String("Rectangle".into())),
                    ("depth", Value::Number(0.0)),
                    ("index", Value::Number(0.0)),
                    ("hasChildren", Value::Bool(false)),
                    ("expanded", Value::Bool(false)),
                    ("editable", Value::Bool(true)),
                    ("visible", Value::Bool(true)),
                ]),
            ),
            "DesignElement" => {
                set(engine, "name", Value::String("Rectangle".into()));
                set(engine, "kind", Value::String("rectangle".into()));
                set(engine, "hint", Value::String("Filled shape".into()));
            }
            "Badge" => set(engine, "text", Value::String("12".into())),
            "Panel" => {
                set(engine, "title", Value::String("Panel".into()));
                set(engine, "hint", Value::String("Design surface".into()));
            }
            "SectionHeader" => {
                set(engine, "title", Value::String("Basic".into()));
                set(engine, "count", Value::Number(4.0));
            }
            "CodeEditor" => {
                let has_text = root
                    .property("text")
                    .as_str()
                    .map(|text| !text.is_empty())
                    .unwrap_or(false);
                if !has_text {
                    set(
                        engine,
                        "text",
                        Value::String(
                            "import QtQuick 2.15\n\nRectangle {\n    width: 320\n    height: 180\n    radius: 12\n    color: \"#57b9fc\"\n}\n"
                                .into(),
                        ),
                    );
                }
            }
            _ => {}
        }
    }

    fn preview_background(root: &QmlObject) -> Option<Color> {
        let Value::Map(palette) = root.property("palette") else {
            return None;
        };
        for key in ["background", "panel", "editor"] {
            if let Some(Value::String(color)) = palette.get(key) {
                if let Some(color) = Color::parse(color) {
                    return Some(color);
                }
            }
        }
        None
    }

    fn preview_dimension(root: &QmlObject, property: &str, implicit: &str) -> f64 {
        let explicit = root.property(property).as_f64().unwrap_or(0.0);
        if explicit >= 1.0 {
            explicit
        } else {
            root.property(implicit).as_f64().unwrap_or(0.0)
        }
    }

    fn content_extent(scene: &qmlrs::Scene, root: &QmlObject) -> (f64, f64) {
        let root_id = root.node_id();
        let mut bounds: Option<Rect> = None;
        for item in &scene.items {
            if item.node_id() == root_id {
                continue;
            }
            let item_bounds = item.bounds();
            if item_bounds.width <= 0.0 && item_bounds.height <= 0.0 {
                continue;
            }
            bounds = Some(match bounds {
                Some(existing) => union(existing, item_bounds),
                None => item_bounds,
            });
        }
        bounds
            .map(|bounds| {
                (
                    bounds.width.max(bounds.right()).max(0.0) as f64,
                    bounds.height.max(bounds.bottom()).max(0.0) as f64,
                )
            })
            .unwrap_or((0.0, 0.0))
    }

    fn fallback_preview_dimension(content: f64, fallback: f64) -> u32 {
        if content >= 1.0 {
            (content + PREVIEW_CONTENT_PADDING * 2.0)
                .round()
                .max(fallback) as u32
        } else {
            fallback as u32
        }
    }

    fn apply_preview_overrides(
        engine: &mut QmlEngine,
        root: &QmlObject,
        overrides: &[PreviewOverride],
    ) {
        if overrides.is_empty() {
            return;
        }
        apply_preview_overrides_recursive(engine, root, "0", overrides);
    }

    fn apply_preview_overrides_recursive(
        engine: &mut QmlEngine,
        node: &QmlObject,
        path: &str,
        overrides: &[PreviewOverride],
    ) {
        let type_name = node.type_name();
        if is_design_node(&type_name) {
            let key = format!(
                "{path}:{type_name}:{}:{}",
                node.id().unwrap_or_default(),
                node.source_line()
            );
            for over in overrides {
                if over.key != key {
                    continue;
                }
                if let Ok(value) = parse_preview_value(&over.value, &over.kind) {
                    let _ = engine.set_property(node, &over.name, value);
                }
            }
        }
        if !recurse_children(&type_name) {
            return;
        }
        for (ordinal, child) in node.children().into_iter().enumerate() {
            let child_path = format!("{path}.{ordinal}");
            apply_preview_overrides_recursive(engine, &child, &child_path, overrides);
        }
    }

    fn render(
        renderer: &mut Option<HeadlessRenderer>,
        width_slot: &mut u32,
        height_slot: &mut u32,
        recent_paths: &mut VecDeque<PathBuf>,
        request: &Request,
    ) -> RenderResult {
        let failed = |error: String| RenderResult {
            generation: request.generation,
            image: String::new(),
            note: String::new(),
            error,
            warning: String::new(),
            available: false,
            ..RenderResult::default()
        };
        let mut warnings = Vec::new();
        let mut engine = QmlEngine::new();
        // The preview should still show the rest of a document when it refers
        // to native, third-party or otherwise unavailable QML types.
        engine.set_unknown_type_placeholders(true);
        engine.add_import_path(&request.base_dir);
        engine.add_import_path(&request.import_path);
        if let Err(error) = engine.load_str_with_base(&request.source, &request.base_dir) {
            return failed(format!("Preview error:\n{error}"));
        }
        if let Some(root) = engine.root() {
            apply_preview_overrides(&mut engine, &root, &request.overrides);
        }
        collect_preview_warnings(&mut engine, &mut warnings);

        let root = engine.root();
        let is_window = root
            .as_ref()
            .map(|root| matches!(root.type_name().as_str(), "Window" | "ApplicationWindow"))
            .unwrap_or(false);
        let mut content_width = 0.0;
        let mut content_height = 0.0;
        if !is_window {
            if let Some(root) = &root {
                apply_preview_defaults(&mut engine, root, &request.source_name);
                // Resolve implicit sizes (for example a container's column)
                // before measuring the component.
                let initial_scene = engine.scene_shared();
                let (width, height) = content_extent(&initial_scene, root);
                content_width = width;
                content_height = height;
            }
            collect_preview_warnings(&mut engine, &mut warnings);
        }

        let window = engine.window_properties();
        let (width, height) = if is_window {
            (
                window.width.clamp(240, PREVIEW_MAX_WIDTH),
                window.height.clamp(180, PREVIEW_MAX_HEIGHT),
            )
        } else {
            let root = engine.root();
            let intrinsic_width = root
                .as_ref()
                .map(|root| preview_dimension(root, "width", "implicitWidth"))
                .unwrap_or(0.0);
            let intrinsic_height = root
                .as_ref()
                .map(|root| preview_dimension(root, "height", "implicitHeight"))
                .unwrap_or(0.0);
            let width = if intrinsic_width >= 1.0 {
                intrinsic_width.round() as u32
            } else {
                fallback_preview_dimension(content_width, PREVIEW_FALLBACK_WIDTH)
            };
            let height = if intrinsic_height >= 1.0 {
                intrinsic_height.round() as u32
            } else {
                fallback_preview_dimension(content_height, PREVIEW_FALLBACK_HEIGHT)
            };
            (
                width.clamp(40, PREVIEW_MAX_WIDTH),
                height.clamp(24, PREVIEW_MAX_HEIGHT),
            )
        };
        if let Some(root) = engine.root() {
            let current_width = root.property("width").as_f64().unwrap_or(0.0);
            let current_height = root.property("height").as_f64().unwrap_or(0.0);
            if is_window || current_width < 1.0 {
                let _ = engine.set_property(&root, "width", width as f64);
            }
            if is_window || current_height < 1.0 {
                let _ = engine.set_property(&root, "height", height as f64);
            }
        }
        let physical_width = (width as f32 * PREVIEW_SCALE).round() as u32;
        let physical_height = (height as f32 * PREVIEW_SCALE).round() as u32;
        if renderer.is_none() || *width_slot != physical_width || *height_slot != physical_height {
            match HeadlessRenderer::new(physical_width, physical_height) {
                Ok(new_renderer) => {
                    *renderer = Some(new_renderer);
                    *width_slot = physical_width;
                    *height_slot = physical_height;
                }
                Err(error) => {
                    return failed(format!("Preview renderer unavailable: {error}"));
                }
            }
        }
        let scene = engine.scene_shared();
        collect_preview_warnings(&mut engine, &mut warnings);
        let mut scene = (*scene).clone();
        if !is_window {
            if let Some(root) = engine.root() {
                // Without an explicit palette, leave the canvas transparent so
                // translucent roots composite over the editor's own surface
                // instead of a hard-coded white backdrop.
                scene.background = preview_background(&root).unwrap_or(Color::TRANSPARENT);
            }
        }
        let objects = engine
            .root()
            .map(|root| preview_objects(&root, &scene))
            .unwrap_or_default();
        let png = match renderer
            .as_mut()
            .expect("renderer initialized above")
            .render_png_scaled(&scene, PREVIEW_SCALE)
        {
            Ok(png) => png,
            Err(error) => return failed(format!("Preview render failed: {error}")),
        };

        let directory = std::env::temp_dir().join("qmlrs-editor-preview");
        if let Err(error) = fs::create_dir_all(&directory) {
            return failed(format!("Could not create preview directory: {error}"));
        }
        static PREVIEW_COUNTER: AtomicU64 = AtomicU64::new(0);
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or_default();
        let unique = PREVIEW_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!(
            "preview-{}-{}-{}-{unique}.png",
            std::process::id(),
            stamp,
            request.generation
        ));
        if let Err(error) = fs::write(&path, png) {
            return failed(format!("Could not write preview image: {error}"));
        }
        recent_paths.push_back(path.clone());
        while recent_paths.len() > 4 {
            if let Some(previous) = recent_paths.pop_front() {
                let _ = fs::remove_file(previous);
            }
        }
        RenderResult {
            generation: request.generation,
            image: path.display().to_string(),
            note: format!(
                "Preview rendered at {width}×{height} ({} objects)",
                objects.len()
            ),
            error: String::new(),
            warning: warnings.join("\n"),
            available: true,
            width,
            height,
            objects,
        }
    }

    fn collect_preview_warnings(engine: &mut QmlEngine, warnings: &mut Vec<String>) {
        while let Some(message) = engine.take_status_message() {
            if !warnings.iter().any(|existing| existing == &message) {
                warnings.push(message);
            }
        }
    }

    fn preview_objects(root: &QmlObject, scene: &qmlrs::Scene) -> Vec<PreviewObject> {
        let mut item_bounds: HashMap<u64, Rect> = HashMap::new();
        for item in &scene.items {
            let bounds = item.bounds();
            item_bounds
                .entry(item.node_id())
                .and_modify(|existing| *existing = union(*existing, bounds))
                .or_insert(bounds);
        }
        let mut objects = Vec::new();
        collect_objects(root, 0, None, "0", &item_bounds, None, &mut objects);
        let mut child_counts = vec![0usize; objects.len()];
        for object in &objects {
            if let Some(parent) = object.parent {
                child_counts[parent] += 1;
            }
        }
        for (object, count) in objects.iter_mut().zip(child_counts) {
            object.has_children = count > 0;
        }
        objects
    }

    #[derive(Clone)]
    struct EditTarget {
        source_line: usize,
        type_name: String,
        editable: bool,
        node: QmlObject,
    }

    fn edit_target_for(node: &QmlObject, inherited: Option<&EditTarget>) -> EditTarget {
        let source_file = node.source_file();
        if source_file.is_none() {
            return EditTarget {
                source_line: node.source_line(),
                type_name: node.type_name(),
                editable: node.source_line() > 0,
                node: node.clone(),
            };
        }
        if let Some(site) = node.instantiation_site() {
            return EditTarget {
                source_line: site.source_line,
                type_name: site.type_name,
                editable: site.source_file.is_none() && site.source_line > 0,
                node: node.clone(),
            };
        }
        let embedded = source_file
            .as_ref()
            .is_some_and(|path| path.to_string_lossy().starts_with('<'));
        if embedded {
            if let Some(target) = inherited {
                return target.clone();
            }
        }
        EditTarget {
            source_line: node.source_line(),
            type_name: node.type_name(),
            editable: false,
            node: node.clone(),
        }
    }

    fn collect_objects(
        node: &QmlObject,
        depth: usize,
        parent: Option<usize>,
        path: &str,
        item_bounds: &HashMap<u64, Rect>,
        inherited: Option<&EditTarget>,
        objects: &mut Vec<PreviewObject>,
    ) {
        let type_name = node.type_name();
        let target = edit_target_for(node, inherited);
        let mut next_depth = depth;
        let mut next_parent = parent;
        if is_design_node(&type_name) {
            let bounds = subtree_bounds(node, item_bounds).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
            let qml_id = node.id().unwrap_or_default();
            let source_line = node.source_line();
            let key = format!("{path}:{type_name}:{qml_id}:{source_line}");
            let index = objects.len();
            objects.push(PreviewObject {
                type_name: type_name.clone(),
                edit_type_name: target.type_name.clone(),
                qml_id,
                source_file: node.source_label(),
                source_line,
                edit_source_line: target.source_line,
                depth,
                editable: target.editable,
                visible: node.property("visible").as_bool().unwrap_or(true),
                container: is_container(&type_name),
                has_children: false,
                key,
                parent,
                bounds: [
                    bounds.x as f64,
                    bounds.y as f64,
                    bounds.width as f64,
                    bounds.height as f64,
                ],
                properties: preview_properties(&target.node, &target.type_name),
            });
            next_depth = depth + 1;
            next_parent = Some(index);
        }
        if !recurse_children(&type_name) {
            return;
        }
        for (ordinal, child) in node.children().into_iter().enumerate() {
            let child_path = format!("{path}.{ordinal}");
            collect_objects(
                &child,
                next_depth,
                next_parent,
                &child_path,
                item_bounds,
                Some(&target),
                objects,
            );
        }
    }

    fn is_design_node(type_name: &str) -> bool {
        !matches!(
            type_name,
            "QtObject"
                | "Component"
                | "Repeater"
                | "ListModel"
                | "ListElement"
                | "ObjectModel"
                | "DelegateModel"
                | "Binding"
                | "State"
                | "PropertyChanges"
                | "StateChangeScript"
                | "Transition"
                | "Behavior"
                | "Gradient"
                | "GradientStop"
                | "PropertyAnimation"
                | "NumberAnimation"
                | "ColorAnimation"
                | "RotationAnimation"
                | "Vector3dAnimation"
                | "SmoothedAnimation"
                | "SpringAnimation"
                | "SequentialAnimation"
                | "ParallelAnimation"
                | "PauseAnimation"
                | "ScriptAction"
        )
    }

    fn recurse_children(type_name: &str) -> bool {
        !matches!(
            type_name,
            "QtObject"
                | "Component"
                | "Repeater"
                | "ListModel"
                | "ListElement"
                | "ObjectModel"
                | "DelegateModel"
                | "Binding"
                | "State"
                | "PropertyChanges"
                | "StateChangeScript"
                | "Transition"
                | "Behavior"
                | "Gradient"
                | "GradientStop"
                | "PropertyAnimation"
                | "NumberAnimation"
                | "ColorAnimation"
                | "RotationAnimation"
                | "Vector3dAnimation"
                | "SmoothedAnimation"
                | "SpringAnimation"
                | "SequentialAnimation"
                | "ParallelAnimation"
                | "PauseAnimation"
                | "ScriptAction"
        )
    }

    fn subtree_bounds(node: &QmlObject, item_bounds: &HashMap<u64, Rect>) -> Option<Rect> {
        let mut result = item_bounds.get(&node.node_id()).copied();
        for child in node.children() {
            if let Some(bounds) = subtree_bounds(&child, item_bounds) {
                result = Some(match result {
                    Some(existing) => union(existing, bounds),
                    None => bounds,
                });
            }
        }
        result
    }

    fn union(a: Rect, b: Rect) -> Rect {
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        let right = a.right().max(b.right());
        let bottom = a.bottom().max(b.bottom());
        Rect::new(x, y, right - x, bottom - y)
    }

    fn is_container(type_name: &str) -> bool {
        matches!(
            type_name,
            "Item"
                | "FocusScope"
                | "Rectangle"
                | "Window"
                | "ApplicationWindow"
                | "Row"
                | "Column"
                | "Grid"
                | "ListView"
                | "Flickable"
                | "MouseArea"
                | "Loader"
        )
    }

    fn preview_kind_name(kind: PropertyKind) -> &'static str {
        match kind {
            PropertyKind::Int | PropertyKind::Real => "number",
            PropertyKind::Bool => "bool",
            PropertyKind::Color => "color",
            PropertyKind::Var => "var",
            PropertyKind::String | PropertyKind::Url | PropertyKind::List | PropertyKind::Alias => {
                "string"
            }
        }
    }

    fn format_property_value(value: &Value) -> Option<(String, &'static str)> {
        match value {
            Value::Number(value) => Some((value.to_string(), "number")),
            Value::Bool(value) => Some((value.to_string(), "bool")),
            Value::String(value) => Some((value.clone(), "string")),
            Value::Color(value) => Some((value.to_css(), "color")),
            Value::Null => Some(("null".to_string(), "var")),
            _ => None,
        }
    }

    fn default_display_for_kind(kind: PropertyKind) -> &'static str {
        match kind {
            PropertyKind::Int | PropertyKind::Real => "0",
            PropertyKind::Bool => "false",
            PropertyKind::Color => "#00000000",
            PropertyKind::Var => "undefined",
            PropertyKind::String | PropertyKind::Url | PropertyKind::List | PropertyKind::Alias => {
                ""
            }
        }
    }

    fn format_declared_default(raw: Option<&str>, kind: PropertyKind) -> String {
        let Some(raw) = raw.map(str::trim).filter(|raw| !raw.is_empty()) else {
            return default_display_for_kind(kind).to_string();
        };
        if raw.len() >= 2 {
            let first = raw.as_bytes()[0];
            let last = raw.as_bytes()[raw.len() - 1];
            if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
                let inner = &raw[1..raw.len() - 1];
                let delimiter = first as char;
                let mut escaped = false;
                let mut single_literal = true;
                for ch in inner.chars() {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == delimiter {
                        single_literal = false;
                        break;
                    }
                }
                if single_literal {
                    return inner.to_string();
                }
            }
        }
        raw.to_string()
    }

    fn preview_properties(node: &QmlObject, type_name: &str) -> Vec<PreviewProperty> {
        let declared = node.declared_properties();
        let mut custom_names = Vec::new();
        let mut properties = Vec::new();
        for declaration in &declared {
            custom_names.push(declaration.name.clone());
            let declared_kind = preview_kind_name(declaration.kind);
            let (value, kind) = match format_property_value(&node.property(&declaration.name)) {
                Some((text, value_kind)) => {
                    let kind = if declaration.kind == PropertyKind::Var {
                        value_kind
                    } else {
                        declared_kind
                    };
                    (text, kind)
                }
                None => (
                    format_declared_default(declaration.default.as_deref(), declaration.kind),
                    declared_kind,
                ),
            };
            properties.push(PreviewProperty {
                name: declaration.name.clone(),
                value,
                kind: kind.to_string(),
                custom: true,
                default: format_declared_default(declaration.default.as_deref(), declaration.kind),
                default_expression: declaration.default.clone().unwrap_or_default(),
                declaration_line: declaration.line,
                default_editable: node.source_file().is_none(),
            });
        }
        let candidates: &[&str] = match type_name {
            "Rectangle" => &[
                "x",
                "y",
                "width",
                "height",
                "color",
                "radius",
                "border.width",
                "border.color",
                "opacity",
                "visible",
                "rotation",
                "scale",
                "z",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
            "Text" => &[
                "text",
                "x",
                "y",
                "width",
                "height",
                "color",
                "font.pixelSize",
                "font.family",
                "font.bold",
                "horizontalAlignment",
                "opacity",
                "rotation",
                "scale",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
            "TextInput" | "TextEdit" => &[
                "text",
                "placeholderText",
                "x",
                "y",
                "width",
                "height",
                "color",
                "font.pixelSize",
                "font.family",
                "opacity",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
            "TextField" | "TextArea" => &[
                "text",
                "placeholderText",
                "readOnly",
                "x",
                "y",
                "width",
                "height",
                "font.pixelSize",
                "font.family",
                "font.bold",
                "font.italic",
                "opacity",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
            "Image" => &[
                "source",
                "x",
                "y",
                "width",
                "height",
                "fillMode",
                "opacity",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
            "MouseArea" => &[
                "x",
                "y",
                "width",
                "height",
                "hoverEnabled",
                "cursorShape",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
            "Timer" => &["interval", "running", "repeat", "triggeredOnStart"],
            "Loader" => &[
                "source",
                "active",
                "asynchronous",
                "x",
                "y",
                "width",
                "height",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
            ],
            "Row" | "Column" | "Grid" => &[
                "spacing",
                "x",
                "y",
                "width",
                "height",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
            ],
            "ListView" => &[
                "spacing",
                "contentY",
                "x",
                "y",
                "width",
                "height",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
            ],
            "Flickable" => &[
                "contentX",
                "contentY",
                "contentWidth",
                "contentHeight",
                "interactive",
                "x",
                "y",
                "width",
                "height",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
            ],
            "Window" | "ApplicationWindow" => &["title", "width", "height", "color"],
            _ => &[
                "x",
                "y",
                "width",
                "height",
                "opacity",
                "visible",
                "rotation",
                "scale",
                "anchors.fill",
                "anchors.centerIn",
                "anchors.left",
                "anchors.right",
                "anchors.top",
                "anchors.bottom",
                "anchors.horizontalCenter",
                "anchors.verticalCenter",
                "anchors.margins",
            ],
        };
        properties.extend(
            candidates
                .iter()
                .filter_map(|name| {
                    if custom_names.iter().any(|custom| custom == *name) {
                        return None;
                    }
                    if name.starts_with("anchors.") {
                        if !node.has_property(name) {
                            return None;
                        }
                        let value = node.property(name);
                        if matches!(&value, Value::Undefined | Value::Null) {
                            return None;
                        }
                        let text = if *name == "anchors.margins" {
                            value.as_f64()?.to_string()
                        } else if let Some(target) = value.as_object() {
                            let parent_is_target = node
                                .parent()
                                .is_some_and(|parent| parent.node_id() == target.node_id());
                            if parent_is_target {
                                "parent".to_string()
                            } else if let Some(id) = target.id() {
                                id
                            } else {
                                target.type_name()
                            }
                        } else {
                            "undefined".to_string()
                        };
                        let kind = if *name == "anchors.margins" {
                            "number"
                        } else {
                            "anchor"
                        };
                        return Some(PreviewProperty {
                            name: name.to_string(),
                            value: text,
                            kind: kind.to_string(),
                            custom: false,
                            default: String::new(),
                            default_expression: String::new(),
                            declaration_line: 0,
                            default_editable: false,
                        });
                    }
                    if !node.has_property(name) {
                        return None;
                    }
                    let value = node.property(name);
                    let (text, kind) = format_property_value(&value)?;
                    Some(PreviewProperty {
                        name: name.to_string(),
                        value: text,
                        kind: kind.to_string(),
                        custom: false,
                        default: String::new(),
                        default_expression: String::new(),
                        declaration_line: 0,
                        default_editable: false,
                    })
                })
                .collect::<Vec<_>>(),
        );
        properties
    }
}

mod design {
    use qmlrs::Color;

    pub fn set_property(
        source: &str,
        line: usize,
        type_name: &str,
        name: &str,
        value: &str,
        kind: &str,
    ) -> Result<String, String> {
        let literal = format_literal(value, kind)?;
        let starts = line_starts(source);
        let (open, close) = find_block(source, &starts, line, type_name)?;
        let member_indent = member_indent(source, &starts, open, close, line);
        let open_line = line_index(&starts, open);
        let close_line = line_index(&starts, close);
        for index in (open_line + 1)..=close_line {
            let Some(&start) = starts.get(index) else {
                break;
            };
            if start >= close {
                break;
            }
            let end = line_end(source, start).min(close);
            let text = &source[start..end];
            let trimmed = text.trim_start();
            if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('}') {
                continue;
            }
            let indent = text.len() - trimmed.len();
            if indent != member_indent {
                continue;
            }
            let Some((member, colon)) = parse_member(trimmed) else {
                continue;
            };
            if member != name {
                continue;
            }
            let value_start = start + indent + colon + 1;
            let mut value_start = value_start;
            while value_start < end && source.as_bytes()[value_start].is_ascii_whitespace() {
                value_start += 1;
            }
            let comment = comment_start(source, value_start, end);
            let mut value_end = comment.unwrap_or(end);
            while value_end > value_start && source.as_bytes()[value_end - 1].is_ascii_whitespace()
            {
                value_end -= 1;
            }
            let suffix = &source[value_end..end];
            let mut updated = String::with_capacity(source.len() + literal.len());
            updated.push_str(&source[..value_start]);
            updated.push_str(&literal);
            if !suffix.is_empty() {
                if !suffix.starts_with(' ') {
                    updated.push(' ');
                }
                updated.push_str(suffix);
            }
            updated.push_str(&source[end..]);
            return Ok(updated);
        }

        // Property is not present yet; add it before the closing brace.
        insert_member(
            source,
            &starts,
            close_line,
            close,
            member_indent,
            name,
            &literal,
        )
    }

    pub fn set_property_default(
        source: &str,
        line: usize,
        name: &str,
        value: &str,
        kind: &str,
    ) -> Result<String, String> {
        let literal = format_literal(value, kind)?;
        let starts = line_starts(source);
        if line == 0 {
            return Err("The property declaration has no source position".into());
        }
        let start = starts
            .get(line - 1)
            .copied()
            .ok_or_else(|| "The property declaration is outside the document".to_string())?;
        let end = line_end(source, start);
        let comment = comment_start(source, start, end);
        let line_limit = comment.unwrap_or(end);
        let colon = source[start..line_limit]
            .find(':')
            .map(|offset| start + offset);
        let header_end = colon.unwrap_or(line_limit);
        let header = source[start..header_end].trim_end();
        let found_name = header
            .char_indices()
            .rev()
            .take_while(|(_, ch)| ch.is_alphanumeric() || *ch == '_' || *ch == '$')
            .last()
            .map(|(index, _)| &header[index..])
            .unwrap_or("");
        if found_name != name {
            return Err(format!(
                "Could not find the declaration for custom property '{name}'"
            ));
        }
        let name_end = start + header.len();
        if let Some(colon) = colon {
            let mut value_start = colon + 1;
            while value_start < line_limit && source.as_bytes()[value_start].is_ascii_whitespace() {
                value_start += 1;
            }
            let mut value_end = line_limit;
            while value_end > value_start && source.as_bytes()[value_end - 1].is_ascii_whitespace()
            {
                value_end -= 1;
            }
            let suffix = &source[value_end..end];
            let mut updated = String::with_capacity(source.len() + literal.len());
            updated.push_str(&source[..value_start]);
            updated.push_str(&literal);
            if !suffix.is_empty() {
                if !suffix.starts_with(' ') {
                    updated.push(' ');
                }
                updated.push_str(suffix);
            }
            updated.push_str(&source[end..]);
            Ok(updated)
        } else {
            let suffix = &source[name_end..end];
            let mut updated = String::with_capacity(source.len() + literal.len() + 2);
            updated.push_str(&source[..name_end]);
            updated.push_str(": ");
            updated.push_str(&literal);
            if !suffix.is_empty() && !suffix.starts_with(' ') {
                updated.push(' ');
            }
            updated.push_str(suffix);
            updated.push_str(&source[end..]);
            Ok(updated)
        }
    }

    pub fn set_anchor_preset(
        source: &str,
        line: usize,
        type_name: &str,
        mode: &str,
    ) -> Result<String, String> {
        const ANCHORS: &[&str] = &[
            "anchors.fill",
            "anchors.centerIn",
            "anchors.left",
            "anchors.right",
            "anchors.top",
            "anchors.bottom",
            "anchors.horizontalCenter",
            "anchors.verticalCenter",
        ];
        let targets: &[&str] = match mode {
            "fill" => &["anchors.fill"],
            "center" => &["anchors.centerIn"],
            "left" => &["anchors.left"],
            "right" => &["anchors.right"],
            "top" => &["anchors.top"],
            "bottom" => &["anchors.bottom"],
            "horizontal" => &["anchors.horizontalCenter"],
            "vertical" => &["anchors.verticalCenter"],
            "clear" => &[],
            _ => return Err(format!("Unknown anchor preset '{mode}'")),
        };
        let mut updated = source.to_string();
        for name in ANCHORS {
            updated = remove_property(&updated, line, type_name, name)?;
        }
        for name in targets {
            updated = set_property(&updated, line, type_name, name, "parent", "anchor")?;
        }
        Ok(updated)
    }

    fn remove_property(
        source: &str,
        line: usize,
        type_name: &str,
        name: &str,
    ) -> Result<String, String> {
        let starts = line_starts(source);
        let (open, close) = find_block(source, &starts, line, type_name)?;
        let member_indent = member_indent(source, &starts, open, close, line);
        let open_line = line_index(&starts, open);
        let close_line = line_index(&starts, close);
        for index in (open_line + 1)..=close_line {
            let Some(&start) = starts.get(index) else {
                break;
            };
            if start >= close {
                break;
            }
            let end = line_end(source, start).min(close);
            let text = &source[start..end];
            let trimmed = text.trim_start();
            if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('}') {
                continue;
            }
            let indent = text.len() - trimmed.len();
            if indent != member_indent {
                continue;
            }
            let Some((member, _)) = parse_member(trimmed) else {
                continue;
            };
            if member != name {
                continue;
            }
            let remove_end = if source.as_bytes().get(end) == Some(&b'\n') {
                end + 1
            } else {
                end
            };
            let mut updated = String::with_capacity(source.len());
            updated.push_str(&source[..start]);
            updated.push_str(&source[remove_end..]);
            return Ok(updated);
        }
        Ok(source.to_string())
    }

    pub fn insert_child(
        source: &str,
        line: usize,
        type_name: &str,
        snippet: &str,
    ) -> Result<String, String> {
        let starts = line_starts(source);
        let (open, close) = find_block(source, &starts, line, type_name)?;
        let close_line = line_index(&starts, close);
        let indent = member_indent(source, &starts, open, close, line);
        let formatted = indent_snippet(snippet.trim_matches('\n'), indent);
        if formatted.is_empty() {
            return Err("The component snippet is empty".into());
        }
        Ok(insert_before_closing_brace(
            source, &starts, close_line, close, &formatted,
        ))
    }

    fn insert_member(
        source: &str,
        starts: &[usize],
        close_line: usize,
        close: usize,
        indent: usize,
        name: &str,
        literal: &str,
    ) -> Result<String, String> {
        let spaces = " ".repeat(indent);
        let member = format!("{spaces}{name}: {literal}");
        Ok(insert_before_closing_brace(
            source, starts, close_line, close, &member,
        ))
    }

    fn insert_before_closing_brace(
        source: &str,
        starts: &[usize],
        close_line: usize,
        close: usize,
        content: &str,
    ) -> String {
        let close_line_start = starts.get(close_line).copied().unwrap_or(close);
        let prefix = &source[close_line_start..close];
        if prefix.trim().is_empty() {
            let mut updated = String::with_capacity(source.len() + content.len() + 1);
            updated.push_str(&source[..close_line_start]);
            updated.push_str(content);
            updated.push('\n');
            updated.push_str(&source[close_line_start..]);
            return updated;
        }
        let indent = {
            let line_start = starts
                .iter()
                .rev()
                .copied()
                .find(|start| *start <= close)
                .unwrap_or(0);
            source[line_start..]
                .chars()
                .take_while(|ch| *ch == ' ' || *ch == '\t')
                .count()
        };
        let mut updated = String::with_capacity(source.len() + content.len() + indent + 2);
        updated.push_str(&source[..close]);
        updated.push('\n');
        updated.push_str(content);
        updated.push('\n');
        updated.push_str(&" ".repeat(indent));
        updated.push_str(&source[close..]);
        updated
    }

    fn indent_snippet(snippet: &str, indent: usize) -> String {
        let spaces = " ".repeat(indent);
        snippet
            .lines()
            .map(|line| {
                if line.trim().is_empty() {
                    String::new()
                } else {
                    format!("{spaces}{line}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn format_literal(value: &str, kind: &str) -> Result<String, String> {
        match kind {
            "number" => value
                .trim()
                .parse::<f64>()
                .map(|number| number.to_string())
                .map_err(|_| format!("'{value}' is not a number")),
            "bool" => match value.trim().to_ascii_lowercase().as_str() {
                "true" | "1" | "yes" | "on" => Ok("true".into()),
                "false" | "0" | "no" | "off" => Ok("false".into()),
                _ => Err(format!("'{value}' is not a boolean")),
            },
            "color" => Color::parse(value)
                .map(|color| quote(&color.to_css()))
                .ok_or_else(|| format!("'{value}' is not a colour")),
            "anchor" => {
                let value = value.trim();
                if value == "undefined" || value == "null" || is_identifier_path(value) {
                    Ok(value.to_string())
                } else {
                    Err(format!("'{value}' is not an anchor target"))
                }
            }
            _ => Ok(quote(value)),
        }
    }

    fn is_identifier_path(value: &str) -> bool {
        !value.is_empty()
            && value
                .chars()
                .next()
                .is_some_and(|ch| ch == '_' || ch == '$' || ch.is_alphabetic())
            && value
                .chars()
                .all(|ch| ch == '_' || ch == '$' || ch == '.' || ch.is_alphanumeric())
    }

    fn quote(value: &str) -> String {
        let mut result = String::with_capacity(value.len() + 2);
        result.push('"');
        for ch in value.chars() {
            match ch {
                '"' => result.push_str("\\\""),
                '\\' => result.push_str("\\\\"),
                '\n' => result.push_str("\\n"),
                '\r' => result.push_str("\\r"),
                '\t' => result.push_str("\\t"),
                ch => result.push(ch),
            }
        }
        result.push('"');
        result
    }

    fn parse_member(trimmed: &str) -> Option<(&str, usize)> {
        let end =
            trimmed.find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '.'))?;
        if end == 0 {
            return None;
        }
        let name = &trimmed[..end];
        let rest = &trimmed[end..];
        let colon = rest.find(':')?;
        let between = &rest[..colon];
        if !between.chars().all(char::is_whitespace) {
            return None;
        }
        Some((name, end + colon))
    }

    fn member_indent(
        source: &str,
        starts: &[usize],
        open: usize,
        close: usize,
        declaration_line: usize,
    ) -> usize {
        let open_line = line_index(starts, open);
        let close_line = line_index(starts, close);
        for index in (open_line + 1)..close_line {
            let Some(&start) = starts.get(index) else {
                break;
            };
            let end = line_end(source, start);
            let text = &source[start..end];
            let trimmed = text.trim_start();
            if trimmed.is_empty() || trimmed.starts_with("//") || trimmed.starts_with('}') {
                continue;
            }
            return text.len() - trimmed.len();
        }
        let declaration_start = starts
            .get(declaration_line.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let declaration = &source[declaration_start..];
        let base = declaration
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .count();
        base + 4
    }

    fn find_block(
        source: &str,
        starts: &[usize],
        line: usize,
        type_name: &str,
    ) -> Result<(usize, usize), String> {
        if line == 0 {
            return Err("The selected component has no source position".into());
        }
        let start = starts
            .get(line - 1)
            .copied()
            .ok_or_else(|| "The selected component is outside the document".to_string())?;
        let window_end = source.len().min(start + 1024);
        let type_offset = source[start..window_end]
            .find(type_name)
            .ok_or_else(|| format!("Could not find the {type_name} declaration"))?;
        let type_end = start + type_offset + type_name.len();
        let open = source[type_end..window_end]
            .find('{')
            .map(|offset| type_end + offset)
            .ok_or_else(|| format!("Could not find the {type_name} body"))?;
        let close = matching_brace(source, open)
            .ok_or_else(|| format!("Unbalanced braces around the {type_name} declaration"))?;
        Ok((open, close))
    }

    fn matching_brace(source: &str, open: usize) -> Option<usize> {
        let bytes = source.as_bytes();
        let mut depth = 0usize;
        let mut index = open;
        let mut state = Scan::Normal;
        while index < bytes.len() {
            let byte = bytes[index];
            match state {
                Scan::Normal => {
                    if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
                        state = Scan::LineComment;
                        index += 2;
                        continue;
                    }
                    if byte == b'/' && bytes.get(index + 1) == Some(&b'*') {
                        state = Scan::BlockComment;
                        index += 2;
                        continue;
                    }
                    match byte {
                        b'"' | b'\'' => state = Scan::String(byte),
                        b'`' => state = Scan::Template,
                        b'{' => depth += 1,
                        b'}' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                return Some(index);
                            }
                        }
                        _ => {}
                    }
                    index += 1;
                }
                Scan::LineComment => {
                    if byte == b'\n' {
                        state = Scan::Normal;
                    }
                    index += 1;
                }
                Scan::BlockComment => {
                    if byte == b'*' && bytes.get(index + 1) == Some(&b'/') {
                        state = Scan::Normal;
                        index += 2;
                    } else {
                        index += 1;
                    }
                }
                Scan::String(quote) => {
                    if byte == b'\\' {
                        index += 2;
                    } else {
                        if byte == quote {
                            state = Scan::Normal;
                        }
                        index += 1;
                    }
                }
                Scan::Template => {
                    if byte == b'\\' {
                        index += 2;
                    } else {
                        if byte == b'`' {
                            state = Scan::Normal;
                        }
                        index += 1;
                    }
                }
            }
        }
        None
    }

    fn comment_start(source: &str, from: usize, to: usize) -> Option<usize> {
        let bytes = source.as_bytes();
        let mut index = from;
        let mut quote = None;
        while index + 1 < to {
            let byte = bytes[index];
            match quote {
                Some(delimiter) => {
                    if byte == b'\\' {
                        index += 2;
                        continue;
                    }
                    if byte == delimiter {
                        quote = None;
                    }
                }
                None => {
                    if byte == b'"' || byte == b'\'' {
                        quote = Some(byte);
                    } else if byte == b'/' && bytes[index + 1] == b'/' {
                        return Some(index);
                    }
                }
            }
            index += 1;
        }
        None
    }

    fn line_starts(source: &str) -> Vec<usize> {
        let mut starts = vec![0];
        for (index, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                starts.push(index + 1);
            }
        }
        starts
    }

    fn line_index(starts: &[usize], offset: usize) -> usize {
        starts
            .partition_point(|start| *start <= offset)
            .saturating_sub(1)
    }

    fn line_end(source: &str, start: usize) -> usize {
        source[start..]
            .find('\n')
            .map(|offset| start + offset)
            .unwrap_or(source.len())
    }

    enum Scan {
        Normal,
        LineComment,
        BlockComment,
        String(u8),
        Template,
    }
}

#[cfg(test)]
mod design_tests {
    use super::design;

    const SOURCE: &str = r##"import QtQuick 2.15

Window {
    id: window
    width: 320
    height: 220

    Rectangle {
        id: card
        x: 10
        y: 20
        width: 120
        height: 80
        color: "#123456" // note

        Text {
            text: "hi"
        }
    }
}
"##;

    #[test]
    fn updates_existing_properties_and_keeps_trailing_comments() {
        let updated =
            design::set_property(SOURCE, 8, "Rectangle", "width", "200", "number").unwrap();
        assert!(updated.contains("        width: 200\n"));
        let updated =
            design::set_property(SOURCE, 8, "Rectangle", "color", "#ff0000", "color").unwrap();
        assert!(updated.contains("        color: \"#ff0000\" // note\n"));
    }

    #[test]
    fn adds_missing_properties_before_the_closing_brace() {
        let updated =
            design::set_property(SOURCE, 8, "Rectangle", "radius", "12", "number").unwrap();
        assert!(updated.contains("\n        radius: 12\n    }\n"));
        let updated =
            design::set_property(SOURCE, 8, "Rectangle", "opacity", "0.5", "number").unwrap();
        assert!(updated.contains("        opacity: 0.5"));
    }

    #[test]
    fn inserts_children_into_the_selected_container() {
        let updated =
            design::insert_child(SOURCE, 8, "Rectangle", "Rectangle {\n    color: \"red\"\n}")
                .unwrap();
        assert!(
            updated.contains("        Rectangle {\n            color: \"red\"\n        }\n    }\n")
        );
        assert!(updated.contains("Text {"));
    }

    #[test]
    fn updates_nested_text_properties() {
        let updated = design::set_property(SOURCE, 16, "Text", "text", "hello", "string").unwrap();
        assert!(updated.contains("            text: \"hello\""));
    }

    #[test]
    fn updates_custom_property_defaults() {
        const DECLARATIONS: &str = r##"import QtQuick 2.15

Item {
    property string title: "Old" // keep
    property int count
}
"##;
        let updated =
            design::set_property_default(DECLARATIONS, 4, "title", "New", "string").unwrap();
        assert!(updated.contains("    property string title: \"New\" // keep\n"));
        let updated = design::set_property_default(&updated, 5, "count", "7", "number").unwrap();
        assert!(updated.contains("    property int count: 7\n"));
    }

    #[test]
    fn anchor_presets_replace_conflicting_anchors() {
        let updated = design::set_anchor_preset(SOURCE, 8, "Rectangle", "left").unwrap();
        assert!(updated.contains("        anchors.left: parent\n"));

        let updated = design::set_anchor_preset(&updated, 8, "Rectangle", "fill").unwrap();
        assert!(updated.contains("        anchors.fill: parent\n"));
        assert!(!updated.contains("anchors.left: parent"));

        let updated = design::set_anchor_preset(&updated, 8, "Rectangle", "left").unwrap();
        let repeated = design::set_anchor_preset(&updated, 8, "Rectangle", "left").unwrap();
        assert_eq!(repeated.matches("anchors.left: parent").count(), 1);

        let cleared = design::set_anchor_preset(&repeated, 8, "Rectangle", "clear").unwrap();
        assert!(!cleared.contains("anchors.left: parent"));
        assert!(!cleared.contains("anchors.fill: parent"));
    }
}
