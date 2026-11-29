//! Dev-only: capture Orbit's own window to a PNG. An app may always
//! capture its own windows, no Screen Recording permission needed.
//!
//!   ORBIT_SNAPSHOT=/tmp/shot.png ORBIT_DEMO=palette ./orbit
//!
//! `ORBIT_DEMO` drives the UI into a state first (see `run_demo`).

#![cfg(target_os = "macos")]

use core_foundation::{
    array::CFArray,
    base::{CFType, TCFType},
    dictionary::CFDictionary,
    number::CFNumber,
    string::CFString,
    url::CFURL,
};
use std::{ffi::c_void, path::Path};

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> *const c_void;
    fn CGWindowListCreateImage(
        bounds: CGRect,
        option: u32,
        window: u32,
        image_option: u32,
    ) -> *const c_void;
    fn CGImageRelease(image: *const c_void);
}

#[link(name = "ImageIO", kind = "framework")]
extern "C" {
    fn CGImageDestinationCreateWithURL(
        url: *const c_void,
        ty: *const c_void,
        count: usize,
        options: *const c_void,
    ) -> *const c_void;
    fn CGImageDestinationAddImage(dest: *const c_void, image: *const c_void, props: *const c_void);
    fn CGImageDestinationFinalize(dest: *const c_void) -> bool;
}

const ON_SCREEN_ONLY: u32 = 1;
const ALL_WINDOWS: u32 = 0;
const INCLUDING_WINDOW: u32 = 1 << 3;
const BOUNDS_IGNORE_FRAMING: u32 = 1;
/// Full backing-store resolution (2x on Retina).
const BEST_RESOLUTION: u32 = 1 << 3;

/// The largest on-screen window owned by this process.
fn own_window_id() -> Result<u32, String> {
    // On-screen first; a locked or sleeping screen lists nothing on screen,
    // so fall back to every window (capture still reads its backing store).
    own_window_in(ON_SCREEN_ONLY).or_else(|_| own_window_in(ALL_WINDOWS))
}

fn own_window_in(option: u32) -> Result<u32, String> {
    let pid = std::process::id() as i64;
    unsafe {
        let info = CGWindowListCopyWindowInfo(option, 0);
        if info.is_null() {
            return Err("no window list".into());
        }
        let arr: CFArray<CFDictionary<CFString, CFType>> =
            CFArray::wrap_under_create_rule(info as _);
        let mut best: Option<(u32, f64)> = None;
        for d in arr.iter() {
            let get_num = |k: &str| -> Option<f64> {
                d.find(CFString::new(k))
                    .and_then(|v| v.downcast::<CFNumber>())
                    .and_then(|n| n.to_f64())
            };
            if get_num("kCGWindowOwnerPID").map(|p| p as i64) != Some(pid) {
                continue;
            }
            let Some(id) = get_num("kCGWindowNumber") else {
                continue;
            };
            let area = d
                .find(CFString::new("kCGWindowBounds"))
                .and_then(|v| v.downcast::<CFDictionary>())
                .map(|b| {
                    let b: CFDictionary<CFString, CFType> =
                        CFDictionary::wrap_under_get_rule(b.as_concrete_TypeRef());
                    let f = |k: &str| {
                        b.find(CFString::new(k))
                            .and_then(|v| v.downcast::<CFNumber>())
                            .and_then(|n| n.to_f64())
                            .unwrap_or(0.0)
                    };
                    f("Width") * f("Height")
                })
                .unwrap_or(0.0);
            if best.is_none_or(|(_, a)| area > a) {
                best = Some((id as u32, area));
            }
        }
        let Some((wid, _)) = best else {
            return Err("no window for this process".into());
        };
        Ok(wid)
    }
}

/// Capture the largest on-screen window owned by this process.
pub fn capture_own_window(out: &Path) -> Result<(), String> {
    let wid = own_window_id()?;
    unsafe {
        let null_rect = CGRect {
            x: f64::INFINITY,
            y: f64::INFINITY,
            w: 0.0,
            h: 0.0,
        };
        let image =
            CGWindowListCreateImage(null_rect, INCLUDING_WINDOW, wid, BOUNDS_IGNORE_FRAMING);
        if image.is_null() {
            return Err("CGWindowListCreateImage returned null".into());
        }
        let url = CFURL::from_path(out, false).ok_or("bad path")?;
        let png = CFString::new("public.png");
        let dest = CGImageDestinationCreateWithURL(
            url.as_concrete_TypeRef() as _,
            png.as_concrete_TypeRef() as _,
            1,
            std::ptr::null(),
        );
        if dest.is_null() {
            CGImageRelease(image);
            return Err("could not create PNG destination".into());
        }
        CGImageDestinationAddImage(dest, image, std::ptr::null());
        let ok = CGImageDestinationFinalize(dest);
        core_foundation::base::CFRelease(dest);
        CGImageRelease(image);
        if ok {
            Ok(())
        } else {
            Err("PNG write failed".into())
        }
    }
}

// ── recording ─────────────────────────────────────────────────────────────

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGImageGetWidth(image: *const c_void) -> usize;
    fn CGImageGetHeight(image: *const c_void) -> usize;
    fn CGImageGetBytesPerRow(image: *const c_void) -> usize;
    fn CGImageGetDataProvider(image: *const c_void) -> *const c_void;
    fn CGDataProviderCopyData(provider: *const c_void) -> *const c_void;
}

/// Grab one frame of a window as tightly packed BGRA.
fn grab(wid: u32) -> Option<(usize, usize, Vec<u8>)> {
    use core_foundation::data::CFData;
    unsafe {
        let null_rect = CGRect {
            x: f64::INFINITY,
            y: f64::INFINITY,
            w: 0.0,
            h: 0.0,
        };
        let image = CGWindowListCreateImage(
            null_rect,
            INCLUDING_WINDOW,
            wid,
            BOUNDS_IGNORE_FRAMING | BEST_RESOLUTION,
        );
        if image.is_null() {
            return None;
        }
        let (w, h, bpr) = (
            CGImageGetWidth(image),
            CGImageGetHeight(image),
            CGImageGetBytesPerRow(image),
        );
        let data = CGDataProviderCopyData(CGImageGetDataProvider(image));
        CGImageRelease(image);
        if data.is_null() || w == 0 || h == 0 {
            return None;
        }
        let data = CFData::wrap_under_create_rule(data as _);
        let bytes = data.bytes();
        let mut out = Vec::with_capacity(w * h * 4);
        for row in 0..h {
            let start = row * bpr;
            out.extend_from_slice(bytes.get(start..start + w * 4)?);
        }
        Some((w, h, out))
    }
}

/// Dev-only screen recording of Orbit's own window, for demo videos:
/// frames at a fixed rate piped into ffmpeg (lossless QuickTime Animation
/// with alpha, so the rounded corners survive compositing; screen content
/// compresses to almost nothing). Slow captures repeat the previous
/// frame, so the video keeps real time.
pub struct Recorder {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<Result<u64, String>>>,
}

impl Recorder {
    pub fn start(out: std::path::PathBuf, fps: u32) -> Self {
        use std::io::Write;
        use std::sync::atomic::Ordering;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || -> Result<u64, String> {
            let frame = std::time::Duration::from_secs_f64(1.0 / fps as f64);
            let mut wid = own_window_id()?;
            let (w, h, first) = grab(wid).ok_or("first frame failed")?;
            let mut child = std::process::Command::new("ffmpeg")
                .args([
                    "-loglevel",
                    "error",
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                ])
                .args(["-s", &format!("{w}x{h}"), "-r", &fps.to_string(), "-i", "-"])
                .args(["-c:v", "qtrle", "-pix_fmt", "argb"])
                .arg(&out)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .map_err(|e| format!("ffmpeg: {e}"))?;
            let mut stdin = std::io::BufWriter::with_capacity(
                w * h * 4,
                child.stdin.take().ok_or("no ffmpeg stdin")?,
            );
            let started = std::time::Instant::now();
            let mut last = first;
            let mut written: u64 = 0;
            let mut n: u64 = 0;
            while !flag.load(Ordering::Relaxed) {
                n += 1;
                if n.is_multiple_of(30) {
                    wid = own_window_id().unwrap_or(wid);
                }
                if let Some((fw, fh, px)) = grab(wid) {
                    // Ignore frames from a resized window.
                    if (fw, fh) == (w, h) {
                        last = px;
                    }
                }
                // Fill every slot up to now with the newest frame.
                let due = (started.elapsed().as_secs_f64() * fps as f64) as u64 + 1;
                while written < due {
                    stdin.write_all(&last).map_err(|e| e.to_string())?;
                    written += 1;
                }
                let next = started + frame.mul_f64(written as f64);
                if let Some(wait) = next.checked_duration_since(std::time::Instant::now()) {
                    std::thread::sleep(wait);
                }
            }
            stdin.flush().map_err(|e| e.to_string())?;
            drop(stdin);
            let status = child.wait().map_err(|e| e.to_string())?;
            if !status.success() {
                return Err(format!("ffmpeg exited with {status}"));
            }
            Ok(written)
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Stop and wait for the file to be written. Returns frames written.
    pub fn finish(mut self) -> Result<u64, String> {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.thread
            .take()
            .ok_or("already finished")?
            .join()
            .map_err(|_| "recorder panicked".to_string())?
    }
}

/// Keep a window above everything while recording: macOS won't bring a
/// background-launched app forward, and GPUI stops drawing covered windows.
pub fn float_window(window: &gpui::Window) {
    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(h) = handle.as_raw() else {
        return;
    };
    // SAFETY: GPUI hands out its live NSView; we're on the main thread.
    let view: &NSView = unsafe { h.ns_view.cast().as_ref() };
    if let Some(w) = view.window() {
        use objc2_app_kit::NSWindowCollectionBehavior as B;
        // Show on the current Space too, even over a full-screen app.
        w.setCollectionBehavior(B::CanJoinAllSpaces | B::FullScreenAuxiliary);
        w.setLevel(3); // NSFloatingWindowLevel
        w.orderFrontRegardless();
        if std::env::var_os("ORBIT_RECORD_DEBUG").is_some() {
            eprintln!(
                "float: occlusion={:?} onActiveSpace={} visible={}",
                w.occlusionState(),
                w.isOnActiveSpace(),
                w.isVisible()
            );
        }
    }
}
