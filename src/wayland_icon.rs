//! Wayland toplevel window icons via the `xdg_toplevel_icon_v1` protocol.
//!
//! Winit exposes the raw `xdg_toplevel` and display handles, but does not
//! implement the toplevel-icon protocol itself.  This module attaches to the
//! same `wl_display` as a foreign client and sets the icon directly, which lets
//! compositors such as KWin show per-window icons even when there is no matching
//! `.desktop` file.

use std::ffi::CString;
use std::fs::File;
use std::io::Write;
use std::os::fd::{AsFd, FromRawFd};
use std::sync::atomic::{AtomicU64, Ordering};

use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::xdg::shell::client::xdg_toplevel::XdgToplevel;
use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_manager_v1::{
    self, XdgToplevelIconManagerV1,
};
use wayland_protocols::xdg::toplevel_icon::v1::client::xdg_toplevel_icon_v1::XdgToplevelIconV1;
use winit::platform::wayland::WindowExtWayland;
use winit::window::Window;

pub(crate) struct WaylandIcon {
    connection: Connection,
    manager: XdgToplevelIconManagerV1,
    pool: wl_shm_pool::WlShmPool,
    icon: XdgToplevelIconV1,
    buffers: Vec<wl_buffer::WlBuffer>,
    _file: File,
}

impl Drop for WaylandIcon {
    fn drop(&mut self) {
        // Buffers must outlive the icon that references them.
        self.icon.destroy();
        for buffer in &self.buffers {
            buffer.destroy();
        }
        self.pool.destroy();
        self.manager.destroy();
        let _ = self.connection.flush();
    }
}

struct IconState {
    icon_sizes: Vec<i32>,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for IconState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for IconState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_shm::WlShm,
        _event: wl_shm::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for IconState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_shm_pool::WlShmPool,
        _event: wl_shm_pool::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for IconState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_buffer::WlBuffer,
        _event: wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgToplevelIconV1, ()> for IconState {
    fn event(
        _state: &mut Self,
        _proxy: &XdgToplevelIconV1,
        _event: <XdgToplevelIconV1 as Proxy>::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgToplevelIconManagerV1, ()> for IconState {
    fn event(
        state: &mut Self,
        _proxy: &XdgToplevelIconManagerV1,
        event: xdg_toplevel_icon_manager_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel_icon_manager_v1::Event::IconSize { size } => {
                state.icon_sizes.push(size);
            }
            xdg_toplevel_icon_manager_v1::Event::Done => {}
            _ => {}
        }
    }
}

pub(crate) fn set_wayland_icon(
    window: &Window,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Option<WaylandIcon> {
    if width == 0 || height == 0 {
        return None;
    }
    let toplevel_ptr = window.xdg_toplevel()?;
    let display_handle = window.display_handle().ok()?;
    let RawDisplayHandle::Wayland(wayland_display) = display_handle.as_raw() else {
        return None;
    };
    // SAFETY: the display pointer belongs to winit's live Wayland connection;
    // the guest backend does not close it on drop.
    let backend = unsafe { Backend::from_foreign_display(wayland_display.display.as_ptr().cast()) };
    let connection = Connection::from_backend(backend);
    // SAFETY: the toplevel pointer is owned by winit and valid while the window
    // is alive; the object itself lives on the same wl_display.
    let toplevel_id =
        unsafe { ObjectId::from_ptr(XdgToplevel::interface(), toplevel_ptr.as_ptr().cast()) }
            .ok()?;
    let toplevel = XdgToplevel::from_id(&connection, toplevel_id).ok()?;

    let (globals, mut queue) = registry_queue_init::<IconState>(&connection).ok()?;
    let qh = queue.handle();
    let manager: XdgToplevelIconManagerV1 = globals.bind(&qh, 1..=1, ()).ok()?;
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).ok()?;

    let mut state = IconState {
        icon_sizes: Vec::new(),
    };
    // Collect the compositor's preferred icon sizes.
    queue.roundtrip(&mut state).ok()?;

    let mut sizes: Vec<u32> = state
        .icon_sizes
        .into_iter()
        .filter(|size| *size > 0 && *size <= 512)
        .map(|size| size as u32)
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    if sizes.is_empty() {
        sizes.push(width.max(height).clamp(16, 256));
    }

    let mut data = Vec::new();
    let mut layout = Vec::with_capacity(sizes.len());
    for size in sizes {
        let pixels = render_square_icon(rgba, width, height, size);
        let offset = data.len();
        data.extend_from_slice(&pixels);
        layout.push((size, offset));
    }
    if data.len() > i32::MAX as usize {
        return None;
    }
    let mut file = create_shm_file(data.len())?;
    file.write_all(&data).ok()?;
    file.flush().ok()?;

    let pool = shm.create_pool(file.as_fd(), data.len() as i32, &qh, ());
    let icon = manager.create_icon(&qh, ());
    let mut buffers = Vec::with_capacity(layout.len());
    for (size, offset) in layout {
        let stride = (size * 4) as i32;
        let buffer = pool.create_buffer(
            offset as i32,
            size as i32,
            size as i32,
            stride,
            wl_shm::Format::Argb8888,
            &qh,
            (),
        );
        icon.add_buffer(&buffer, 1);
        buffers.push(buffer);
    }
    manager.set_icon(&toplevel, Some(&icon));
    connection.flush().ok()?;

    Some(WaylandIcon {
        connection,
        manager,
        pool,
        icon,
        buffers,
        _file: file,
    })
}

fn create_shm_file(size: usize) -> Option<File> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = CString::new(format!(
        "/qmlrs-icon-{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ))
    .ok()?;
    // SAFETY: `name` is a valid NUL-terminated path.
    let fd = unsafe {
        libc::shm_open(
            name.as_ptr(),
            libc::O_CREAT | libc::O_EXCL | libc::O_RDWR,
            0o600,
        )
    };
    if fd < 0 {
        return None;
    }
    // Unlink immediately; the open descriptor keeps the backing object alive.
    // SAFETY: `name` is a valid NUL-terminated path.
    unsafe { libc::shm_unlink(name.as_ptr()) };
    // SAFETY: `fd` was just opened by shm_open and is owned by this function.
    let file = unsafe { File::from_raw_fd(fd) };
    file.set_len(size as u64).ok()?;
    Some(file)
}

fn render_square_icon(rgba: &[u8], width: u32, height: u32, size: u32) -> Vec<u8> {
    let pixel_count = (size as usize).saturating_mul(size as usize);
    let mut output = vec![0u8; pixel_count * 4];
    if width == 0 || height == 0 || size == 0 {
        return output;
    }
    let source = match image::RgbaImage::from_raw(width, height, rgba.to_vec()) {
        Some(image) => image,
        None => return output,
    };

    if width == size && height == size {
        for (dst, src) in output
            .chunks_exact_mut(4)
            .zip(source.as_raw().chunks_exact(4))
        {
            // Wayland Argb8888 is B,G,R,A in memory.
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
        return output;
    }

    let scale = size as f64 / width.max(height) as f64;
    let resized_width = ((width as f64 * scale).round() as u32).clamp(1, size);
    let resized_height = ((height as f64 * scale).round() as u32).clamp(1, size);
    let resized = image::imageops::resize(
        &source,
        resized_width,
        resized_height,
        image::imageops::FilterType::Lanczos3,
    );
    let x_offset = (size - resized_width) / 2;
    let y_offset = (size - resized_height) / 2;
    let resized_raw = resized.as_raw();
    for y in 0..resized_height {
        for x in 0..resized_width {
            let src = ((y * resized_width + x) * 4) as usize;
            let dst = (((y + y_offset) * size + (x + x_offset)) * 4) as usize;
            output[dst] = resized_raw[src + 2];
            output[dst + 1] = resized_raw[src + 1];
            output[dst + 2] = resized_raw[src];
            output[dst + 3] = resized_raw[src + 3];
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::render_square_icon;

    #[test]
    fn renders_square_bgra_icon() {
        let rgba = vec![10, 20, 30, 255];
        let icon = render_square_icon(&rgba, 1, 1, 1);
        assert_eq!(icon, vec![30, 20, 10, 255]);
    }

    #[test]
    fn non_square_icons_are_padded_to_square() {
        let rgba = vec![255, 0, 0, 255, 255, 0, 0, 255];
        let icon = render_square_icon(&rgba, 2, 1, 4);
        assert_eq!(icon.len(), 4 * 4 * 4);
        // Center rows contain the scaled red pixels; the top row is transparent.
        assert_eq!(&icon[0..4], &[0, 0, 0, 0]);
        let middle_row = 2 * 4 * 4;
        assert!(icon[middle_row..middle_row + 16]
            .chunks_exact(4)
            .any(|px| px[2] > 0 && px[3] > 0));
    }
}
