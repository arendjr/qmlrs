//! Minimal file-system bridge used by the embedded `FileDialog` type.
//!
//! The bridge is installed as the internal `__qmlFileSystem` context object.
//! It intentionally exposes a tiny, synchronous API so the dialog can stay a
//! regular QML component while native builds use the real file system.

use std::fs;
use std::path::{Path, PathBuf};

use indexmap::IndexMap;

use crate::object::QObject;
use crate::value::Value;

pub(crate) struct FileSystemApi;

impl QObject for FileSystemApi {
    fn type_name(&self) -> &'static str {
        "FileSystem"
    }

    fn property_names(&self) -> Vec<String> {
        vec!["nativeDialogs".to_string()]
    }

    fn get_property(&self, name: &str) -> Option<Value> {
        (name == "nativeDialogs").then_some(Value::Bool(native_dialogs_available()))
    }

    fn method_names(&self) -> Vec<String> {
        [
            "homeDirectory",
            "currentDirectory",
            "list",
            "join",
            "parent",
            "fileName",
            "isDirectory",
            "exists",
            "nativeOpenFile",
            "nativeSaveFile",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    }

    fn invoke(&mut self, method: &str, args: &[Value]) -> std::result::Result<Value, String> {
        let path_arg = |index: usize| -> PathBuf {
            args.get(index)
                .map(Value::display_string)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(current_directory)
        };
        match method {
            "homeDirectory" => Ok(Value::String(home_directory().display().to_string())),
            "currentDirectory" => Ok(Value::String(current_directory().display().to_string())),
            "list" => {
                let path = path_arg(0);
                let mut entries = Vec::new();
                let Ok(read_dir) = fs::read_dir(&path) else {
                    return Ok(Value::List(entries));
                };
                for entry in read_dir.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    let entry_path = entry.path();
                    let metadata = entry.metadata().ok();
                    let is_dir = metadata.as_ref().map(fs::Metadata::is_dir).unwrap_or(false);
                    let is_file = metadata
                        .as_ref()
                        .map(fs::Metadata::is_file)
                        .unwrap_or(false);
                    if !is_dir && !is_file {
                        continue;
                    }
                    let extension = entry_path
                        .extension()
                        .and_then(|value| value.to_str())
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let mut row = IndexMap::new();
                    row.insert("name".to_string(), Value::String(name));
                    row.insert(
                        "path".to_string(),
                        Value::String(entry_path.display().to_string()),
                    );
                    row.insert("isDir".to_string(), Value::Bool(is_dir));
                    row.insert(
                        "size".to_string(),
                        Value::Number(metadata.map(|m| m.len() as f64).unwrap_or(0.0)),
                    );
                    row.insert("extension".to_string(), Value::String(extension));
                    entries.push(Value::Map(row));
                }
                entries.sort_by(|a, b| {
                    let key = |value: &Value| match value {
                        Value::Map(row) => (
                            !matches!(row.get("isDir"), Some(Value::Bool(true))),
                            row.get("name")
                                .map(Value::display_string)
                                .unwrap_or_default()
                                .to_ascii_lowercase(),
                        ),
                        _ => (true, String::new()),
                    };
                    key(a).cmp(&key(b))
                });
                Ok(Value::List(entries))
            }
            "join" => {
                let base = path_arg(0);
                let name = args.get(1).map(Value::display_string).unwrap_or_default();
                Ok(Value::String(base.join(name).display().to_string()))
            }
            "parent" => {
                let path = path_arg(0);
                Ok(Value::String(
                    path.parent()
                        .unwrap_or(Path::new("/"))
                        .display()
                        .to_string(),
                ))
            }
            "fileName" => {
                let path = path_arg(0);
                Ok(Value::String(
                    path.file_name()
                        .map(|name| name.to_string_lossy().to_string())
                        .unwrap_or_default(),
                ))
            }
            "isDirectory" => Ok(Value::Bool(path_arg(0).is_dir())),
            "exists" => Ok(Value::Bool(path_arg(0).exists())),
            "nativeOpenFile" => {
                let title = args.first().map(Value::display_string).unwrap_or_default();
                let folder = args.get(1).map(Value::display_string).unwrap_or_default();
                Ok(dialog_result(crate::native_dialog::open_file(
                    &title, &folder,
                )))
            }
            "nativeSaveFile" => {
                let title = args.first().map(Value::display_string).unwrap_or_default();
                let folder = args.get(1).map(Value::display_string).unwrap_or_default();
                let file_name = args.get(2).map(Value::display_string).unwrap_or_default();
                Ok(dialog_result(crate::native_dialog::save_file(
                    &title, &folder, &file_name,
                )))
            }
            _ => Err(format!("unknown file system method '{method}'")),
        }
    }
}

fn native_dialogs_available() -> bool {
    if std::env::var_os("QMLRS_DISABLE_NATIVE_DIALOGS").is_some() {
        return false;
    }
    cfg!(all(
        feature = "native-dialogs",
        any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "dragonfly",
            target_os = "netbsd",
            target_os = "openbsd"
        )
    ))
}

fn dialog_result(result: crate::native_dialog::NativeDialogResult) -> Value {
    use crate::native_dialog::NativeDialogResult;
    let mut row = IndexMap::new();
    match result {
        NativeDialogResult::Selected(path) => {
            row.insert("status".into(), Value::String("selected".into()));
            row.insert("path".into(), Value::String(path));
        }
        NativeDialogResult::Cancelled => {
            row.insert("status".into(), Value::String("cancelled".into()));
        }
        NativeDialogResult::Unavailable => {
            row.insert("status".into(), Value::String("unavailable".into()));
        }
    }
    Value::Map(row)
}

fn current_directory() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn home_directory() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .unwrap_or_else(current_directory)
}
