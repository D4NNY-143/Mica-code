use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use image::ImageEncoder as _;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetWindowDC, HBITMAP, HDC, HGDIOBJ,
    ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    MOUSEINPUT, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, SendInput, VK_BACK, VK_C, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP, VK_V,
    VK_X, VK_Z,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowRect, GetWindowTextW,
    IsWindowVisible, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SetCursorPos, SetForegroundWindow,
};

use super::{
    DesktopBackend, DesktopScreenshot, DesktopTarget, DesktopWindow, MouseButton, NormalizedPoint,
};
use crate::engine::ToolError;

const MAX_WINDOWS: usize = 256;
const MAX_CAPTURE_PIXELS: usize = 16_000_000;

pub(super) struct WindowsDesktop;

#[derive(Debug, Clone, Copy)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Debug)]
struct ResolvedTarget {
    hwnd: HWND,
    bounds: Bounds,
    title: String,
    screen: bool,
    named: bool,
}

#[derive(Default)]
struct Enumeration {
    windows: Vec<DesktopWindow>,
    truncated: bool,
}

impl DesktopBackend for WindowsDesktop {
    fn screenshot(&self, target: &DesktopTarget) -> Result<DesktopScreenshot, ToolError> {
        let resolved = resolve_target(target, false)?;
        capture(&resolved)
    }

    fn windows(&self) -> Result<Vec<DesktopWindow>, ToolError> {
        let enumeration = enumerate_windows()?;
        if enumeration.truncated {
            return Err(ToolError::new("too many visible windows; narrow the request"));
        }
        Ok(enumeration.windows)
    }

    fn click(
        &self,
        target: &DesktopTarget,
        point: NormalizedPoint,
        button: MouseButton,
    ) -> Result<(), ToolError> {
        let resolved = resolve_target(target, false)?;
        if resolved.named {
            focus_window(resolved.hwnd)?;
        }
        let (x, y) = physical_point(resolved.bounds, point)?;
        set_cursor(x, y)?;
        let (down, up) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        send_inputs(&[mouse_input(down, 0), mouse_input(up, 0)])
    }

    fn type_text(&self, target: &DesktopTarget, text: &str) -> Result<(), ToolError> {
        let resolved = resolve_target(target, true)?;
        ensure_keyboard_target(&resolved)?;
        let mut inputs = Vec::new();
        for character in text.chars() {
            match character {
                '\n' | '\r' => push_key(&mut inputs, VK_RETURN),
                '\t' => push_key(&mut inputs, VK_TAB),
                _ => {
                    let mut buffer = [0u16; 2];
                    for unit in character.encode_utf16(&mut buffer) {
                        inputs.push(unicode_input(*unit, false));
                        inputs.push(unicode_input(*unit, true));
                    }
                }
            }
        }
        send_inputs(&inputs)
    }

    fn key(&self, target: &DesktopTarget, key: &str) -> Result<(), ToolError> {
        let resolved = resolve_target(target, true)?;
        ensure_keyboard_target(&resolved)?;
        let keys: &[u16] = match key {
            "enter" => &[VK_RETURN],
            "escape" => &[VK_ESCAPE],
            "tab" => &[VK_TAB],
            "backspace" => &[VK_BACK],
            "delete" => &[VK_DELETE],
            "up" => &[VK_UP],
            "down" => &[VK_DOWN],
            "left" => &[VK_LEFT],
            "right" => &[VK_RIGHT],
            "home" => &[VK_HOME],
            "end" => &[VK_END],
            "pageup" => &[VK_PRIOR],
            "pagedown" => &[VK_NEXT],
            "ctrl+c" => &[VK_CONTROL, VK_C],
            "ctrl+v" => &[VK_CONTROL, VK_V],
            "ctrl+x" => &[VK_CONTROL, VK_X],
            "ctrl+z" => &[VK_CONTROL, VK_Z],
            _ => return Err(ToolError::new("unsupported Windows key")),
        };
        let mut inputs = Vec::with_capacity(keys.len() * 2);
        for key in keys {
            inputs.push(key_input(*key, 0));
        }
        for key in keys.iter().rev() {
            inputs.push(key_input(*key, KEYEVENTF_KEYUP));
        }
        send_inputs(&inputs)
    }

    fn scroll(
        &self,
        target: &DesktopTarget,
        point: NormalizedPoint,
        delta_x: i32,
        delta_y: i32,
    ) -> Result<(), ToolError> {
        let resolved = resolve_target(target, false)?;
        if resolved.named {
            focus_window(resolved.hwnd)?;
        }
        let (x, y) = physical_point(resolved.bounds, point)?;
        set_cursor(x, y)?;
        let mut inputs = Vec::with_capacity(2);
        if delta_y != 0 {
            inputs.push(mouse_input(MOUSEEVENTF_WHEEL, delta_y as u32));
        }
        if delta_x != 0 {
            inputs.push(mouse_input(MOUSEEVENTF_HWHEEL, delta_x as u32));
        }
        send_inputs(&inputs)
    }
}

fn resolve_target(target: &DesktopTarget, keyboard: bool) -> Result<ResolvedTarget, ToolError> {
    if let Some(title) = &target.window {
        let enumeration = enumerate_windows()?;
        if enumeration.truncated {
            return Err(ToolError::new("too many visible windows to resolve the target"));
        }
        let mut matches = enumeration.windows.iter().filter(|window| window.title == *title);
        let window = matches.next().ok_or_else(|| {
            ToolError::new(format!("no visible window has the exact title '{title}'"))
        })?;
        if matches.next().is_some() {
            return Err(ToolError::new(format!(
                "window title '{title}' is ambiguous; close or rename one of the windows"
            )));
        }
        let hwnd = window.id as HWND;
        let bounds = window_bounds(hwnd)?;
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return Err(ToolError::new("the target window is no longer visible"));
        }
        return Ok(ResolvedTarget {
            hwnd,
            bounds,
            title: window.title.clone(),
            screen: false,
            named: true,
        });
    }
    if keyboard {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.is_null() {
            return Err(ToolError::new("there is no focused window for keyboard input"));
        }
        let bounds = window_bounds(hwnd)?;
        let title = window_title(hwnd).unwrap_or_else(|| "(unnamed window)".into());
        return Ok(ResolvedTarget {
            hwnd,
            bounds,
            title,
            screen: false,
            named: false,
        });
    }
    Ok(ResolvedTarget {
        hwnd: null_mut(),
        bounds: virtual_screen_bounds()?,
        title: "Virtual screen".into(),
        screen: true,
        named: false,
    })
}

fn ensure_keyboard_target(target: &ResolvedTarget) -> Result<(), ToolError> {
    if target.named {
        focus_window(target.hwnd)
    } else if unsafe { GetForegroundWindow() } != target.hwnd {
        Err(ToolError::new(format!(
            "the focused window '{}' changed after approval; no text was sent",
            target.title
        )))
    } else {
        Ok(())
    }
}

fn focus_window(hwnd: HWND) -> Result<(), ToolError> {
    if hwnd.is_null() {
        return Err(ToolError::new("cannot focus a null window handle"));
    }
    let result = unsafe { SetForegroundWindow(hwnd) };
    if result == 0 || unsafe { GetForegroundWindow() } != hwnd {
        return Err(ToolError::new(
            "Windows did not grant focus to the approved window; no input was sent",
        ));
    }
    Ok(())
}

fn enumerate_windows() -> Result<Enumeration, ToolError> {
    let mut enumeration = Enumeration::default();
    let result = unsafe {
        EnumWindows(
            Some(collect_window),
            &mut enumeration as *mut Enumeration as LPARAM,
        )
    };
    if result == 0 && !enumeration.truncated {
        return Err(ToolError::new("EnumWindows failed"));
    }
    Ok(enumeration)
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let enumeration = unsafe { &mut *(lparam as *mut Enumeration) };
    if enumeration.windows.len() >= MAX_WINDOWS {
        enumeration.truncated = true;
        return 0;
    }
    if unsafe { IsWindowVisible(hwnd) } == 0 {
        return 1;
    }
    let Some(title) = window_title(hwnd) else {
        return 1;
    };
    if title.trim().is_empty() {
        return 1;
    }
    let Ok(bounds) = window_bounds(hwnd) else {
        return 1;
    };
    enumeration.windows.push(DesktopWindow {
        id: hwnd as usize,
        title,
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: bounds.height,
    });
    1
}

fn window_title(hwnd: HWND) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let length = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if length <= 0 {
        return None;
    }
    let title = String::from_utf16_lossy(&buffer[..length as usize]);
    Some(title.chars().take(512).collect())
}

fn window_bounds(hwnd: HWND) -> Result<Bounds, ToolError> {
    let mut rectangle = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rectangle) } == 0 {
        return Err(ToolError::new("GetWindowRect failed for the target window"));
    }
    bounds(
        rectangle.left,
        rectangle.top,
        rectangle.right - rectangle.left,
        rectangle.bottom - rectangle.top,
    )
}

fn virtual_screen_bounds() -> Result<Bounds, ToolError> {
    bounds(
        unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) },
        unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) },
        unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) },
        unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) },
    )
}

fn bounds(x: i32, y: i32, width: i32, height: i32) -> Result<Bounds, ToolError> {
    if width <= 0 || height <= 0 {
        return Err(ToolError::new("the target has invalid or empty bounds"));
    }
    Ok(Bounds {
        x,
        y,
        width,
        height,
    })
}

fn physical_point(bounds: Bounds, point: NormalizedPoint) -> Result<(i32, i32), ToolError> {
    if bounds.width <= 0 || bounds.height <= 0 {
        return Err(ToolError::new("cannot map coordinates to an empty target"));
    }
    let x = i64::from(bounds.x)
        + (i64::from(point.x) * i64::from(bounds.width - 1)) / 999;
    let y = i64::from(bounds.y)
        + (i64::from(point.y) * i64::from(bounds.height - 1)) / 999;
    Ok((x as i32, y as i32))
}

fn set_cursor(x: i32, y: i32) -> Result<(), ToolError> {
    if unsafe { SetCursorPos(x, y) } == 0 {
        return Err(ToolError::new("SetCursorPos failed; no mouse action was sent"));
    }
    Ok(())
}

fn mouse_input(flags: u32, data: u32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn key_input(key: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(unit: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: unit,
                dwFlags: KEYEVENTF_UNICODE | if key_up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn push_key(inputs: &mut Vec<INPUT>, key: u16) {
    inputs.push(key_input(key, 0));
    inputs.push(key_input(key, KEYEVENTF_KEYUP));
}

fn send_inputs(inputs: &[INPUT]) -> Result<(), ToolError> {
    if inputs.is_empty() {
        return Ok(());
    }
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    if sent as usize != inputs.len() {
        return Err(ToolError::new(format!(
            "SendInput completed only {sent} of {} actions",
            inputs.len()
        )));
    }
    Ok(())
}

struct CaptureGuard {
    hwnd: HWND,
    dc: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.previous.is_null() {
                SelectObject(self.memory, self.previous);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.memory.is_null() {
                DeleteDC(self.memory);
            }
            if !self.dc.is_null() {
                ReleaseDC(self.hwnd, self.dc);
            }
        }
    }
}

fn capture(target: &ResolvedTarget) -> Result<DesktopScreenshot, ToolError> {
    let width = target.bounds.width;
    let height = target.bounds.height;
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| ToolError::new("capture dimensions overflow"))?;
    if pixels == 0 || pixels > MAX_CAPTURE_PIXELS {
        return Err(ToolError::new(format!(
            "capture exceeds the {MAX_CAPTURE_PIXELS} pixel limit"
        )));
    }
    let dc = unsafe {
        if target.screen {
            GetDC(null_mut())
        } else {
            GetWindowDC(target.hwnd)
        }
    };
    if dc.is_null() {
        return Err(ToolError::new("could not acquire the capture device context"));
    }
    let memory = unsafe { CreateCompatibleDC(dc) };
    if memory.is_null() {
        unsafe { ReleaseDC(target.hwnd, dc) };
        return Err(ToolError::new("could not create the capture memory DC"));
    }
    let bitmap = unsafe { CreateCompatibleBitmap(dc, width, height) };
    if bitmap.is_null() {
        unsafe {
            DeleteDC(memory);
            ReleaseDC(target.hwnd, dc);
        }
        return Err(ToolError::new("could not create the capture bitmap"));
    }
    let previous = unsafe { SelectObject(memory, bitmap) };
    if previous.is_null() {
        unsafe {
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(target.hwnd, dc);
        }
        return Err(ToolError::new("could not select the capture bitmap"));
    }
    let _guard = CaptureGuard {
        hwnd: target.hwnd,
        dc,
        memory,
        bitmap,
        previous,
    };
    let source_x = if target.screen { target.bounds.x } else { 0 };
    let source_y = if target.screen { target.bounds.y } else { 0 };
    if unsafe { BitBlt(memory, 0, 0, width, height, dc, source_x, source_y, SRCCOPY) } == 0 {
        return Err(ToolError::new("BitBlt failed while capturing the target"));
    }

    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let byte_count = pixels
        .checked_mul(4)
        .ok_or_else(|| ToolError::new("capture byte size overflow"))?;
    let mut bgra = vec![0u8; byte_count];
    let lines = unsafe {
        GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            bgra.as_mut_ptr().cast::<c_void>(),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    if lines == 0 {
        return Err(ToolError::new("GetDIBits failed while reading the capture"));
    }
    let mut rgba = Vec::with_capacity(byte_count);
    for pixel in bgra.chunks_exact(4) {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &rgba,
            width as u32,
            height as u32,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| ToolError::new(format!("could not encode screenshot PNG: {error}")))?;
    Ok(DesktopScreenshot {
        width: width as u32,
        height: height as u32,
        png,
    })
}
