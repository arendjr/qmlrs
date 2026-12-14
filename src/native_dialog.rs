//! Native file dialogs for the embedded `FileDialog` type.
//!
//! Linux desktops use the XDG Desktop Portal (`org.freedesktop.portal.
//! FileChooser`).  When the portal is unavailable the QML dialog continues to
//! work as a fallback.  Other platforms keep using the QML dialog for now.

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum NativeDialogResult {
    Selected(String),
    Cancelled,
    Unavailable,
}

#[cfg(all(
    feature = "native-dialogs",
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    )
))]
pub(crate) fn open_file(title: &str, folder: &str) -> NativeDialogResult {
    use ashpd::desktop::file_chooser::OpenFileRequest;
    use std::path::{Path, PathBuf};

    let mut request = OpenFileRequest::default()
        .title(Some(title))
        .multiple(false);
    if !folder.is_empty() && Path::new(folder).is_dir() {
        let Ok(updated) = request.current_folder::<PathBuf>(Some(PathBuf::from(folder))) else {
            return NativeDialogResult::Unavailable;
        };
        request = updated;
    }
    let request = match pollster::block_on(request.send()) {
        Ok(request) => request,
        Err(_) => return NativeDialogResult::Unavailable,
    };
    selection(request.response().ok())
}

#[cfg(all(
    feature = "native-dialogs",
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    )
))]
pub(crate) fn save_file(title: &str, folder: &str, file_name: &str) -> NativeDialogResult {
    use ashpd::desktop::file_chooser::SaveFileRequest;
    use std::path::{Path, PathBuf};

    let mut request = SaveFileRequest::default().title(Some(title));
    if !folder.is_empty() && Path::new(folder).is_dir() {
        let Ok(updated) = request.current_folder::<PathBuf>(Some(PathBuf::from(folder))) else {
            return NativeDialogResult::Unavailable;
        };
        request = updated;
    }
    if !file_name.is_empty() {
        request = request.current_name(Some(file_name));
    }
    let request = match pollster::block_on(request.send()) {
        Ok(request) => request,
        Err(_) => return NativeDialogResult::Unavailable,
    };
    selection(request.response().ok())
}

#[cfg(all(
    feature = "native-dialogs",
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    )
))]
fn selection(files: Option<ashpd::desktop::file_chooser::SelectedFiles>) -> NativeDialogResult {
    let Some(files) = files else {
        return NativeDialogResult::Cancelled;
    };
    match files.uris().first().and_then(|uri| uri.to_file_path().ok()) {
        Some(path) => NativeDialogResult::Selected(path.display().to_string()),
        None => NativeDialogResult::Cancelled,
    }
}

#[cfg(not(all(
    feature = "native-dialogs",
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    )
)))]
pub(crate) fn open_file(_title: &str, _folder: &str) -> NativeDialogResult {
    NativeDialogResult::Unavailable
}

#[cfg(not(all(
    feature = "native-dialogs",
    any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd",
        target_os = "openbsd"
    )
)))]
pub(crate) fn save_file(_title: &str, _folder: &str, _file_name: &str) -> NativeDialogResult {
    NativeDialogResult::Unavailable
}
