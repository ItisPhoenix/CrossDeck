#![allow(unsafe_op_in_unsafe_fn)]
use clipboard::{ClipboardPayload, EchoDetector, FileEntry, SensitiveRules, compute_hash};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

#[cfg(windows)]
use windows::{
    Win32::{
        Foundation::{HANDLE, HGLOBAL, HMODULE, HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
            WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                RemoveClipboardFormatListener, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
        },
        UI::{
            Shell::{DragQueryFileW, HDROP, SHCreateMemStream},
            WindowsAndMessaging::{
                CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow,
                DispatchMessageW, GetMessageW, MSG, PostMessageW, RegisterClassExW,
                WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY,
                WNDCLASSEXW,
            },
        },
    },
    core::{PCWSTR, w},
};

#[cfg(windows)]
const CF_UNICODETEXT_ID: u32 = 13;
#[cfg(windows)]
const CF_HDROP_ID: u32 = 15;
#[cfg(windows)]
const CF_DIB_ID: u32 = 8;
#[cfg(windows)]
const CF_DIBV5_ID: u32 = 17;

pub struct ClipboardWatcher {
    #[cfg(windows)]
    hwnd_raw: isize,
    thread: Option<JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
}

impl ClipboardWatcher {
    #[cfg(windows)]
    pub fn start<F>(on_change: F, echo_detector: Arc<Mutex<EchoDetector>>) -> Result<Self, String>
    where
        F: Fn(ClipboardPayload) + Send + Sync + 'static,
    {
        let stopped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = std::sync::mpsc::channel::<Result<isize, String>>();
        let stopped_clone = stopped.clone();

        let thread = thread::Builder::new()
            .name("crossdeck-clip-watcher".into())
            .spawn(move || {
                let class_name = w!("CrossDeckClipboardWatcherClass");
                let wnd_class = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(clip_wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: HMODULE::default().into(),
                    hIcon: Default::default(),
                    hCursor: Default::default(),
                    hbrBackground: Default::default(),
                    lpszMenuName: PCWSTR::null(),
                    lpszClassName: class_name,
                    hIconSm: Default::default(),
                };

                unsafe {
                    let _ = RegisterClassExW(&wnd_class);
                    let hwnd = CreateWindowExW(
                        WINDOW_EX_STYLE::default(),
                        class_name,
                        w!("CrossDeckClipboardWatcher"),
                        WINDOW_STYLE::default(),
                        0,
                        0,
                        0,
                        0,
                        None,
                        None,
                        None,
                        None,
                    );

                    let hwnd = match hwnd {
                        Ok(h) => h,
                        Err(e) => {
                            let _ = tx.send(Err(format!("Failed to create message window: {e}")));
                            return;
                        }
                    };

                    if let Err(e) = AddClipboardFormatListener(hwnd) {
                        let _ = tx.send(Err(format!("AddClipboardFormatListener failed: {e}")));
                        let _ = DestroyWindow(hwnd);
                        return;
                    }

                    WATCHER_CALLBACK.with(|cell| {
                        *cell.borrow_mut() = Some(Box::new(on_change));
                    });
                    WATCHER_ECHO.with(|cell| {
                        *cell.borrow_mut() = Some(echo_detector);
                    });

                    let _ = tx.send(Ok(hwnd.0 as isize));

                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                        if stopped_clone.load(Ordering::Acquire) {
                            break;
                        }
                        let _ = DispatchMessageW(&msg);
                    }

                    let _ = RemoveClipboardFormatListener(hwnd);
                    let _ = DestroyWindow(hwnd);
                }
            })
            .map_err(|e| e.to_string())?;

        let hwnd_raw = rx
            .recv()
            .map_err(|_| "watcher thread terminated early")?
            .map_err(|e| e.to_string())?;

        Ok(Self {
            hwnd_raw,
            thread: Some(thread),
            stopped,
        })
    }

    #[cfg(not(windows))]
    pub fn start<F>(_on_change: F, _echo_detector: Arc<Mutex<EchoDetector>>) -> Result<Self, String>
    where
        F: Fn(ClipboardPayload) + Send + Sync + 'static,
    {
        Ok(Self {
            thread: None,
            stopped: Arc::new(AtomicBool::new(false)),
        })
    }
}

impl Drop for ClipboardWatcher {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        #[cfg(windows)]
        unsafe {
            let _ = PostMessageW(
                Some(HWND(self.hwnd_raw as *mut std::ffi::c_void)),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(windows)]
type WatcherCallback = Box<dyn Fn(ClipboardPayload) + Send + Sync>;

#[cfg(windows)]
thread_local! {
    static WATCHER_CALLBACK: std::cell::RefCell<Option<WatcherCallback>> = const { std::cell::RefCell::new(None) };
    static WATCHER_ECHO: std::cell::RefCell<Option<Arc<Mutex<EchoDetector>>>> = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
unsafe extern "system" fn clip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            if let Some(payload) = read_clipboard_native(hwnd) {
                let hash = compute_hash(&payload);
                let is_echo = WATCHER_ECHO.with(|echo_cell| {
                    if let Some(ref echo) = *echo_cell.borrow() {
                        let detector = echo.lock().unwrap();
                        detector.is_duplicate_or_echo("", &hash)
                    } else {
                        false
                    }
                });

                if !is_echo {
                    WATCHER_CALLBACK.with(|cb_cell| {
                        if let Some(ref cb) = *cb_cell.borrow() {
                            cb(payload);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(windows)]
fn read_clipboard_native(hwnd: HWND) -> Option<ClipboardPayload> {
    unsafe {
        let cf_exclude =
            RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let cf_ignore = RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"));
        let cf_history = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));

        if (cf_exclude != 0 && IsClipboardFormatAvailable(cf_exclude).is_ok())
            || (cf_ignore != 0 && IsClipboardFormatAvailable(cf_ignore).is_ok())
        {
            return None;
        }

        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(Some(hwnd)).is_ok() {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            return None;
        }

        if cf_history != 0 && IsClipboardFormatAvailable(cf_history).is_ok() {
            let handle_res = GetClipboardData(cf_history);
            if let Ok(handle) = handle_res {
                let ptr = GlobalLock(HGLOBAL(handle.0));
                if !ptr.is_null() {
                    let can_include = *(ptr as *const u32);
                    let _ = GlobalUnlock(HGLOBAL(handle.0));
                    if can_include == 0 {
                        let _ = CloseClipboard();
                        return None;
                    }
                }
            }
        }

        let cf_png = RegisterClipboardFormatW(w!("PNG"));
        let cf_html = RegisterClipboardFormatW(w!("HTML Format"));

        let payload = if IsClipboardFormatAvailable(CF_HDROP_ID).is_ok() {
            read_files_format()
        } else if (cf_png != 0 && IsClipboardFormatAvailable(cf_png).is_ok())
            || IsClipboardFormatAvailable(CF_DIBV5_ID).is_ok()
            || IsClipboardFormatAvailable(CF_DIB_ID).is_ok()
        {
            read_image_format(cf_png)
        } else if cf_html != 0 && IsClipboardFormatAvailable(cf_html).is_ok() {
            read_html_format(cf_html)
        } else if IsClipboardFormatAvailable(CF_UNICODETEXT_ID).is_ok() {
            read_unicode_format()
        } else {
            None
        };

        let _ = CloseClipboard();
        payload
    }
}

#[cfg(windows)]
unsafe fn read_unicode_format() -> Option<ClipboardPayload> {
    let handle = GetClipboardData(CF_UNICODETEXT_ID).ok()?;
    let h_mem = HGLOBAL(handle.0);
    let max_bytes = GlobalSize(h_mem);
    let ptr = GlobalLock(h_mem);
    if ptr.is_null() || max_bytes < 2 {
        return None;
    }
    let u16_ptr = ptr as *const u16;
    let max_u16 = max_bytes / 2;
    let mut len = 0;
    while len < max_u16 && *u16_ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(u16_ptr, len);
    let text = String::from_utf16_lossy(slice);
    let _ = GlobalUnlock(h_mem);

    if SensitiveRules::standard().should_exclude_text(&text) {
        return None;
    }

    let trimmed = text.trim();
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && !trimmed.contains('\n')
        && !trimmed.contains(' ')
    {
        Some(ClipboardPayload::Link(trimmed.to_string()))
    } else {
        Some(ClipboardPayload::Text(text))
    }
}

#[cfg(windows)]
unsafe fn read_files_format() -> Option<ClipboardPayload> {
    let handle = GetClipboardData(CF_HDROP_ID).ok()?;
    let hdrop = HDROP(handle.0);
    let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
    if count == 0 {
        return None;
    }

    let mut files = Vec::new();
    let mut total_size = 0u64;

    for i in 0..count {
        let len = DragQueryFileW(hdrop, i, None) as usize;
        let mut buffer = vec![0u16; len + 1];
        DragQueryFileW(hdrop, i, Some(&mut buffer));
        buffer.truncate(len);
        let path_str = String::from_utf16_lossy(&buffer);
        let path = PathBuf::from(&path_str);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path_str.clone());
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        total_size += size;
        files.push(FileEntry {
            name,
            size,
            path: Some(path_str),
        });
    }

    Some(ClipboardPayload::Files { files, total_size })
}

#[cfg(windows)]
unsafe fn read_html_format(cf_html: u32) -> Option<ClipboardPayload> {
    let handle = GetClipboardData(cf_html).ok()?;
    let h_mem = HGLOBAL(handle.0);
    let size = GlobalSize(h_mem);
    let ptr = GlobalLock(h_mem);
    if ptr.is_null() || size == 0 {
        return None;
    }
    let slice = std::slice::from_raw_parts(ptr as *const u8, size);
    let nul_pos = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let raw_str = String::from_utf8_lossy(&slice[..nul_pos]).into_owned();
    let _ = GlobalUnlock(h_mem);

    let mut start_frag = None;
    let mut end_frag = None;
    for line in raw_str.lines() {
        if let Some(rest) = line.strip_prefix("StartFragment:") {
            start_frag = rest.trim().parse::<usize>().ok();
        } else if let Some(rest) = line.strip_prefix("EndFragment:") {
            end_frag = rest.trim().parse::<usize>().ok();
        }
    }

    let html = if let (Some(s), Some(e)) = (start_frag, end_frag) {
        if s <= e
            && e <= raw_str.len()
            && raw_str.is_char_boundary(s)
            && raw_str.is_char_boundary(e)
        {
            raw_str[s..e].to_string()
        } else {
            raw_str
        }
    } else {
        raw_str
    };

    let plain_text = read_unicode_format().and_then(|p| match p {
        ClipboardPayload::Text(t) => Some(t),
        _ => None,
    });

    Some(ClipboardPayload::Html { html, plain_text })
}

#[cfg(windows)]
unsafe fn read_image_format(cf_png: u32) -> Option<ClipboardPayload> {
    if cf_png != 0
        && IsClipboardFormatAvailable(cf_png).is_ok()
        && let Ok(handle) = GetClipboardData(cf_png)
    {
        let h_mem = HGLOBAL(handle.0);
        let size = GlobalSize(h_mem);
        let ptr = GlobalLock(h_mem);
        if !ptr.is_null() && size > 8 {
            let slice = std::slice::from_raw_parts(ptr as *const u8, size);
            if slice.starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']) {
                let mut width = None;
                let mut height = None;
                if slice.len() >= 24 {
                    width = Some(u32::from_be_bytes(
                        slice[16..20].try_into().unwrap_or([0; 4]),
                    ));
                    height = Some(u32::from_be_bytes(
                        slice[20..24].try_into().unwrap_or([0; 4]),
                    ));
                }
                let data = slice.to_vec();
                let _ = GlobalUnlock(h_mem);
                return Some(ClipboardPayload::Image {
                    mime_type: "image/png".to_string(),
                    data,
                    width,
                    height,
                    thumbnail: None,
                });
            }
            let _ = GlobalUnlock(h_mem);
        }
    }

    let (format_id, _is_v5) = if IsClipboardFormatAvailable(CF_DIBV5_ID).is_ok() {
        (CF_DIBV5_ID, true)
    } else {
        (CF_DIB_ID, false)
    };
    let handle = GetClipboardData(format_id).ok()?;
    let h_mem = HGLOBAL(handle.0);
    let alloc_size = GlobalSize(h_mem);
    let ptr = GlobalLock(h_mem);
    if ptr.is_null() || alloc_size < 40 {
        return None;
    }

    let slice = std::slice::from_raw_parts(ptr as *const u8, 40);
    let header_size = u32::from_le_bytes(slice[0..4].try_into().unwrap()) as usize;
    let width = i32::from_le_bytes(slice[4..8].try_into().unwrap()).unsigned_abs();
    let height = i32::from_le_bytes(slice[8..12].try_into().unwrap()).unsigned_abs();
    let bit_count = u16::from_le_bytes(slice[14..16].try_into().unwrap()) as usize;
    let image_size = u32::from_le_bytes(slice[20..24].try_into().unwrap()) as usize;

    let row_size = (width as usize * bit_count).div_ceil(32) * 4;
    let calc_bytes = if image_size > 0 {
        header_size + image_size
    } else {
        header_size + row_size * height as usize
    };
    let total_bytes = calc_bytes.min(alloc_size).min(5 * 1024 * 1024);
    let data_slice = std::slice::from_raw_parts(ptr as *const u8, total_bytes);
    let raw_dib = data_slice.to_vec();

    let _ = GlobalUnlock(h_mem);

    // Convert raw Windows CF_DIB into standard BMP so all devices receive standard image format
    let data = dib_to_bmp(&raw_dib);

    Some(ClipboardPayload::Image {
        mime_type: "image/bmp".to_string(),
        data,
        width: Some(width),
        height: Some(height),
        thumbnail: None,
    })
}

pub fn write_clipboard(
    payload: &ClipboardPayload,
    echo_detector: &Arc<Mutex<EchoDetector>>,
) -> Result<(), String> {
    let hash = compute_hash(payload);
    echo_detector.lock().unwrap().mark_local_write(hash);

    #[cfg(windows)]
    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        if !opened {
            return Err("Cannot open clipboard for writing".into());
        }

        let _ = EmptyClipboard();

        match payload {
            ClipboardPayload::Text(text) | ClipboardPayload::Link(text) => {
                let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = units.len() * 2;
                let h_mem = GlobalAlloc(GMEM_MOVEABLE, bytes)
                    .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
                let ptr = GlobalLock(h_mem);
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(
                        units.as_ptr() as *const u8,
                        ptr as *mut u8,
                        bytes,
                    );
                    let _ = GlobalUnlock(h_mem);
                    let _ = SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(h_mem.0)));
                }
            }
            ClipboardPayload::Html { html, plain_text } => {
                let cf_html = RegisterClipboardFormatW(w!("HTML Format"));
                if cf_html != 0 {
                    let formatted = format_cf_html(html);
                    let h_mem = GlobalAlloc(GMEM_MOVEABLE, formatted.len() + 1)
                        .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
                    let ptr = GlobalLock(h_mem);
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(
                            formatted.as_ptr(),
                            ptr as *mut u8,
                            formatted.len(),
                        );
                        *(ptr as *mut u8).add(formatted.len()) = 0;
                        let _ = GlobalUnlock(h_mem);
                        let _ = SetClipboardData(cf_html, Some(HANDLE(h_mem.0)));
                    }
                }
                if let Some(plain) = plain_text {
                    let units: Vec<u16> = plain.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes = units.len() * 2;
                    if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
                        let ptr = GlobalLock(h_mem);
                        if !ptr.is_null() {
                            std::ptr::copy_nonoverlapping(
                                units.as_ptr() as *const u8,
                                ptr as *mut u8,
                                bytes,
                            );
                            let _ = GlobalUnlock(h_mem);
                            let _ = SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(h_mem.0)));
                        }
                    }
                }
            }
            ClipboardPayload::Image {
                data, mime_type, ..
            } => {
                let cf_png = RegisterClipboardFormatW(w!("PNG"));
                if data.starts_with(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'])
                    || mime_type.contains("png")
                {
                    // 1. Set cf_png for apps that support raw PNG
                    if cf_png != 0
                        && let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, data.len())
                    {
                        let ptr = GlobalLock(h_mem);
                        if !ptr.is_null() {
                            std::ptr::copy_nonoverlapping(
                                data.as_ptr(),
                                ptr as *mut u8,
                                data.len(),
                            );
                            let _ = GlobalUnlock(h_mem);
                            let _ = SetClipboardData(cf_png, Some(HANDLE(h_mem.0)));
                        }
                    }
                    // 2. ALSO decode to DIB and set CF_DIB so all standard Windows apps (Paint, Word, Discord, browsers) can paste it!
                    if let Some(dib) = png_to_dib_wic(data)
                        && let Ok(h_dib) = GlobalAlloc(GMEM_MOVEABLE, dib.len())
                    {
                        let p_dib = GlobalLock(h_dib);
                        if !p_dib.is_null() {
                            std::ptr::copy_nonoverlapping(
                                dib.as_ptr(),
                                p_dib as *mut u8,
                                dib.len(),
                            );
                            let _ = GlobalUnlock(h_dib);
                            let _ = SetClipboardData(CF_DIB_ID, Some(HANDLE(h_dib.0)));
                        }
                    }
                } else {
                    // Extract DIB slice (skipping 14-byte BITMAPFILEHEADER if present)
                    let dib = bmp_to_dib(data);
                    let is_v5 = if dib.len() >= 4 {
                        u32::from_le_bytes(dib[0..4].try_into().unwrap_or([0; 4])) >= 120
                    } else {
                        false
                    };
                    let target_format = if is_v5 { CF_DIBV5_ID } else { CF_DIB_ID };
                    if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, dib.len()) {
                        let ptr = GlobalLock(h_mem);
                        if !ptr.is_null() {
                            std::ptr::copy_nonoverlapping(dib.as_ptr(), ptr as *mut u8, dib.len());
                            let _ = GlobalUnlock(h_mem);
                            let _ = SetClipboardData(target_format, Some(HANDLE(h_mem.0)));
                            if is_v5 && let Ok(h_leg) = GlobalAlloc(GMEM_MOVEABLE, dib.len()) {
                                let p_leg = GlobalLock(h_leg);
                                if !p_leg.is_null() {
                                    std::ptr::copy_nonoverlapping(
                                        dib.as_ptr(),
                                        p_leg as *mut u8,
                                        dib.len(),
                                    );
                                    let _ = GlobalUnlock(h_leg);
                                    let _ = SetClipboardData(CF_DIB_ID, Some(HANDLE(h_leg.0)));
                                }
                            }
                        }
                    }
                }
            }
            ClipboardPayload::Files { files, .. } => {
                let mut valid_paths = Vec::new();
                for f in files {
                    if let Some(p) = &f.path
                        && std::path::Path::new(p).exists()
                    {
                        valid_paths.push(p.clone());
                    }
                }
                if !valid_paths.is_empty() {
                    let mut wide_chars: Vec<u16> = Vec::new();
                    for path in &valid_paths {
                        wide_chars.extend(path.encode_utf16());
                        wide_chars.push(0);
                    }
                    wide_chars.push(0);

                    let total_bytes = 20 + wide_chars.len() * 2;
                    if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, total_bytes) {
                        let ptr = GlobalLock(h_mem);
                        if !ptr.is_null() {
                            let p_files = 20u32;
                            let f_wide = 1i32;
                            let raw = ptr as *mut u8;
                            std::ptr::write_bytes(raw, 0, 20);
                            std::ptr::copy_nonoverlapping(
                                &p_files as *const u32 as *const u8,
                                raw,
                                4,
                            );
                            std::ptr::copy_nonoverlapping(
                                &f_wide as *const i32 as *const u8,
                                raw.add(16),
                                4,
                            );
                            std::ptr::copy_nonoverlapping(
                                wide_chars.as_ptr() as *const u8,
                                raw.add(20),
                                wide_chars.len() * 2,
                            );
                            let _ = GlobalUnlock(h_mem);
                            let _ = SetClipboardData(CF_HDROP_ID, Some(HANDLE(h_mem.0)));
                        }
                    }
                }
                let names_text = files
                    .iter()
                    .map(|f| f.name.as_str())
                    .collect::<Vec<_>>()
                    .join("\r\n");
                let units: Vec<u16> = names_text
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let bytes = units.len() * 2;
                if let Ok(h_mem) = GlobalAlloc(GMEM_MOVEABLE, bytes) {
                    let ptr = GlobalLock(h_mem);
                    if !ptr.is_null() {
                        std::ptr::copy_nonoverlapping(
                            units.as_ptr() as *const u8,
                            ptr as *mut u8,
                            bytes,
                        );
                        let _ = GlobalUnlock(h_mem);
                        let _ = SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(h_mem.0)));
                    }
                }
            }
        }

        let _ = CloseClipboard();
        Ok(())
    }

    #[cfg(not(windows))]
    Ok(())
}

#[cfg(windows)]
fn format_cf_html(html: &str) -> String {
    let header = "Version:0.9\r\nStartHTML:<<<<<<<<1\r\nEndHTML:<<<<<<<<2\r\nStartFragment:<<<<<<<<3\r\nEndFragment:<<<<<<<<4\r\n";
    let pre = "<html><body><!--StartFragment-->";
    let post = "<!--EndFragment--></body></html>";

    let dummy = format!("{header}{pre}{html}{post}");
    let start_html = header.len();
    let end_html = dummy.len();
    let start_fragment = start_html + pre.len();
    let end_fragment = start_fragment + html.len();

    let header_filled = format!(
        "Version:0.9\r\nStartHTML:{:09}\r\nEndHTML:{:09}\r\nStartFragment:{:09}\r\nEndFragment:{:09}\r\n",
        start_html, end_html, start_fragment, end_fragment
    );
    format!("{header_filled}{pre}{html}{post}")
}

/// Converts a raw Windows CF_DIB / CF_DIBV5 byte buffer into a standard BMP file byte buffer
/// by prepending the 14-byte BITMAPFILEHEADER.
pub fn dib_to_bmp(dib: &[u8]) -> Vec<u8> {
    if dib.len() < 40 || dib.starts_with(b"BM") {
        return dib.to_vec();
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().unwrap_or([0; 4])) as usize;
    let bit_count = if dib.len() >= 16 {
        u16::from_le_bytes(dib[14..16].try_into().unwrap_or([0; 2])) as usize
    } else {
        0
    };
    let compression = if dib.len() >= 20 {
        u32::from_le_bytes(dib[16..20].try_into().unwrap_or([0; 4])) as usize
    } else {
        0
    };
    let clr_used = if dib.len() >= 36 {
        u32::from_le_bytes(dib[32..36].try_into().unwrap_or([0; 4])) as usize
    } else {
        0
    };

    let palette_size = if header_size == 40 {
        if clr_used > 0 {
            clr_used * 4
        } else if bit_count <= 8 && bit_count > 0 {
            (1 << bit_count) * 4
        } else if (bit_count == 16 || bit_count == 32) && compression == 3 {
            12
        } else {
            0
        }
    } else {
        if clr_used > 0 {
            clr_used * 4
        } else if bit_count <= 8 && bit_count > 0 {
            (1 << bit_count) * 4
        } else {
            0
        }
    };

    let off_bits = (14 + header_size + palette_size) as u32;
    let total_size = (14 + dib.len()) as u32;

    let mut bmp = Vec::with_capacity(14 + dib.len());
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total_size.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 4]); // bfReserved1, bfReserved2
    bmp.extend_from_slice(&off_bits.to_le_bytes());
    bmp.extend_from_slice(dib);
    bmp
}

/// Extracts the raw DIB byte slice from a BMP file buffer by skipping the 14-byte BITMAPFILEHEADER.
pub fn bmp_to_dib(bmp: &[u8]) -> &[u8] {
    if bmp.starts_with(b"BM") && bmp.len() > 14 {
        &bmp[14..]
    } else {
        bmp
    }
}

/// Decodes PNG or JPEG image bytes to standard 32-bit BGRA DIB using Windows Imaging Component (WIC).
#[cfg(windows)]
pub fn png_to_dib_wic(bytes: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let stream = SHCreateMemStream(Some(bytes))?;
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let (mut width, mut height) = (0u32, 0u32);
        converter.GetSize(&mut width, &mut height).ok()?;
        if width == 0 || height == 0 || width > 16384 || height > 16384 {
            return None;
        }

        let stride = width.checked_mul(4)?;
        let pixel_bytes = stride.checked_mul(height)? as usize;
        let mut pixels = vec![0u8; pixel_bytes];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .ok()?;

        // Flip to bottom-up order for standard CF_DIB compatibility
        let mut bottom_up_pixels = vec![0u8; pixel_bytes];
        let stride_sz = stride as usize;
        for row in 0..(height as usize) {
            let src_start = row * stride_sz;
            let dst_start = (height as usize - 1 - row) * stride_sz;
            bottom_up_pixels[dst_start..dst_start + stride_sz]
                .copy_from_slice(&pixels[src_start..src_start + stride_sz]);
        }

        let header_size = 40u32;
        let mut dib = Vec::with_capacity(40 + pixel_bytes);
        dib.extend_from_slice(&header_size.to_le_bytes()); // biSize
        dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
        dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
        dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
        dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
        dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
        dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
        dib.extend_from_slice(&0u32.to_le_bytes()); // biXPelsPerMeter
        dib.extend_from_slice(&0u32.to_le_bytes()); // biYPelsPerMeter
        dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
        dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant
        dib.extend_from_slice(&bottom_up_pixels);

        Some(dib)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    static CLIPBOARD_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn format_cf_html_has_valid_offsets() {
        #[cfg(windows)]
        {
            let html = "<p>Test <b>CrossDeck</b></p>";
            let result = format_cf_html(html);
            assert!(result.contains("StartFragment:"));
            assert!(result.contains(html));
        }
    }

    #[test]
    fn test_clipboard_watcher_catches_write() {
        #[cfg(windows)]
        {
            let _clipboard_test_guard = CLIPBOARD_TEST_LOCK.lock().unwrap();
            let echo = Arc::new(Mutex::new(EchoDetector::new(50)));
            let received = Arc::new(Mutex::new(None));
            let recv_clone = received.clone();

            let watcher = ClipboardWatcher::start(
                move |payload| {
                    *recv_clone.lock().unwrap() = Some(payload);
                },
                echo.clone(),
            )
            .unwrap();

            std::thread::sleep(Duration::from_millis(100));

            // Write without echo marking to simulate an external copy
            let test_str = format!(
                "CrossDeck-WatcherTest-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_millis()
            );
            let dummy_echo = Arc::new(Mutex::new(EchoDetector::new(10)));
            write_clipboard(&ClipboardPayload::Text(test_str.clone()), &dummy_echo).unwrap();

            let mut caught = false;
            for _ in 0..40 {
                std::thread::sleep(Duration::from_millis(50));
                if let Some(ClipboardPayload::Text(ref text)) = *received.lock().unwrap() {
                    caught = text == &test_str;
                    if caught {
                        break;
                    }
                }
            }

            drop(watcher);
            assert!(
                caught,
                "ClipboardWatcher must catch external clipboard write"
            );
        }
    }

    #[test]
    fn test_clipboard_image_roundtrip() {
        #[cfg(windows)]
        {
            let _clipboard_test_guard = CLIPBOARD_TEST_LOCK.lock().unwrap();
            let dummy_echo = Arc::new(Mutex::new(EchoDetector::new(10)));
            let sample_png = vec![
                0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', 0x00, 0x00, 0x00, 0x0d, b'I',
                b'H', b'D', b'R', 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00,
                0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89,
            ];
            let payload = ClipboardPayload::Image {
                mime_type: "image/png".to_string(),
                data: sample_png.clone(),
                width: Some(1),
                height: Some(1),
                thumbnail: None,
            };
            write_clipboard(&payload, &dummy_echo).unwrap();
            let read_back =
                read_clipboard_native(HWND::default()).expect("Must read back clipboard");
            match read_back {
                ClipboardPayload::Image {
                    data, mime_type, ..
                } => {
                    assert_eq!(mime_type, "image/png");
                    assert!(data.starts_with(&[0x89, b'P', b'N', b'G']));
                }
                other => panic!("Expected Image payload, got: {:?}", other),
            }
        }
    }

    #[test]
    fn test_dib_to_bmp_and_bmp_to_dib_roundtrip() {
        // Construct a minimal 1x1 24-bit DIB
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
        dib.extend_from_slice(&1i32.to_le_bytes()); // biWidth
        dib.extend_from_slice(&1i32.to_le_bytes()); // biHeight
        dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
        dib.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
        dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression
        dib.extend_from_slice(&4u32.to_le_bytes()); // biSizeImage (1 pixel row padded to 4 bytes)
        dib.extend_from_slice(&0u32.to_le_bytes()); // biXPelsPerMeter
        dib.extend_from_slice(&0u32.to_le_bytes()); // biYPelsPerMeter
        dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
        dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant
        dib.extend_from_slice(&[0x12, 0x34, 0x56, 0x00]); // 24-bit BGR pixel + 1 byte pad

        let bmp = dib_to_bmp(&dib);
        assert_eq!(&bmp[0..2], b"BM", "Must have BM magic bytes");
        let total_size = u32::from_le_bytes(bmp[2..6].try_into().unwrap());
        assert_eq!(total_size, 14 + dib.len() as u32);
        let off_bits = u32::from_le_bytes(bmp[10..14].try_into().unwrap());
        assert_eq!(
            off_bits, 54,
            "Offset to bits for 24-bit DIB is 14 + 40 = 54"
        );

        let extracted_dib = bmp_to_dib(&bmp);
        assert_eq!(
            extracted_dib,
            dib.as_slice(),
            "Extracted DIB must match original DIB exactly"
        );
    }

    #[test]
    fn test_clipboard_files_roundtrip() {
        #[cfg(windows)]
        {
            let _clipboard_test_guard = CLIPBOARD_TEST_LOCK.lock().unwrap();
            let dummy_echo = Arc::new(Mutex::new(EchoDetector::new(10)));
            let temp_dir = std::env::temp_dir();
            let test_file = temp_dir.join("crossdeck_test_clip.txt");
            std::fs::write(&test_file, b"test content").unwrap();
            let payload = ClipboardPayload::Files {
                files: vec![clipboard::FileEntry {
                    name: "crossdeck_test_clip.txt".to_string(),
                    size: 12,
                    path: Some(test_file.to_string_lossy().to_string()),
                }],
                total_size: 12,
            };
            write_clipboard(&payload, &dummy_echo).unwrap();
            let read_back =
                read_clipboard_native(HWND::default()).expect("Must read back clipboard");
            let _ = std::fs::remove_file(test_file);
            match read_back {
                ClipboardPayload::Files { files, .. } => {
                    assert_eq!(files.len(), 1);
                    assert_eq!(files[0].name, "crossdeck_test_clip.txt");
                }
                other => panic!("Expected Files payload, got: {:?}", other),
            }
        }
    }
}
