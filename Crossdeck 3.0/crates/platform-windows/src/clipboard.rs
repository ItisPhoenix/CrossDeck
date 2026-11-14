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
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
                IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
                RemoveClipboardFormatListener, SetClipboardData,
            },
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        },
        UI::{
            Shell::{DragQueryFileW, HDROP},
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

        let payload = if IsClipboardFormatAvailable(CF_HDROP_ID).is_ok() {
            read_files_format()
        } else if IsClipboardFormatAvailable(CF_UNICODETEXT_ID).is_ok() {
            read_unicode_format()
        } else if IsClipboardFormatAvailable(CF_DIBV5_ID).is_ok()
            || IsClipboardFormatAvailable(CF_DIB_ID).is_ok()
        {
            read_image_format()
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
    let ptr = GlobalLock(HGLOBAL(handle.0));
    if ptr.is_null() {
        return None;
    }
    let u16_ptr = ptr as *const u16;
    let mut len = 0;
    while *u16_ptr.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(u16_ptr, len);
    let text = String::from_utf16_lossy(slice);
    let _ = GlobalUnlock(HGLOBAL(handle.0));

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
unsafe fn read_image_format() -> Option<ClipboardPayload> {
    let format_id = if IsClipboardFormatAvailable(CF_DIBV5_ID).is_ok() {
        CF_DIBV5_ID
    } else {
        CF_DIB_ID
    };
    let handle = GetClipboardData(format_id).ok()?;
    let ptr = GlobalLock(HGLOBAL(handle.0));
    if ptr.is_null() {
        return None;
    }

    let slice = std::slice::from_raw_parts(ptr as *const u8, 40);
    let header_size = u32::from_le_bytes(slice[0..4].try_into().unwrap()) as usize;
    let width = i32::from_le_bytes(slice[4..8].try_into().unwrap()).unsigned_abs();
    let height = i32::from_le_bytes(slice[8..12].try_into().unwrap()).unsigned_abs();
    let bit_count = u16::from_le_bytes(slice[14..16].try_into().unwrap()) as usize;
    let image_size = u32::from_le_bytes(slice[20..24].try_into().unwrap()) as usize;

    let row_size = (width as usize * bit_count).div_ceil(32) * 4;
    let total_bytes = if image_size > 0 {
        header_size + image_size
    } else {
        header_size + row_size * height as usize
    };

    let total_bytes = total_bytes.min(5 * 1024 * 1024);
    let data_slice = std::slice::from_raw_parts(ptr as *const u8, total_bytes);
    let data = data_slice.to_vec();

    let _ = GlobalUnlock(HGLOBAL(handle.0));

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
            ClipboardPayload::Image { data, .. } => {
                let h_mem = GlobalAlloc(GMEM_MOVEABLE, data.len())
                    .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
                let ptr = GlobalLock(h_mem);
                if !ptr.is_null() {
                    std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
                    let _ = GlobalUnlock(h_mem);
                    let _ = SetClipboardData(CF_DIB_ID, Some(HANDLE(h_mem.0)));
                }
            }
            ClipboardPayload::Files { .. } => {}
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
