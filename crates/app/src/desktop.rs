//! Native policy for the borderless widget. Never reparent into Explorer.
use crate::generated::WidgetWindow;
use slint::{
    winit_030::{
        winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
        WinitWindowAccessor,
    },
    ComponentHandle,
};
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*},
    UI::WindowsAndMessaging::*,
};

fn hwnd(view: &WidgetWindow) -> Option<HWND> {
    view.window().with_winit_window(|w| {
        let RawWindowHandle::Win32(h) = w.window_handle().ok()?.as_raw() else {
            return None;
        };
        Some(HWND(h.hwnd.get() as *mut _))
    })?
}

// Borderless games often fill a display without setting WS_MAXIMIZE.
fn covers_display(window: HWND, monitor: HMONITOR) -> bool {
    let mut rect = RECT::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut name = [0u16; 64];
    // SAFETY: All buffers live through these synchronous window queries.
    unsafe {
        let n = GetClassNameW(window, &mut name);
        if matches!(
            String::from_utf16_lossy(&name[..n as usize]).as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        ) {
            return false;
        }
        if IsZoomed(window).as_bool() {
            return true;
        }
        if GetForegroundWindow() != window
            || GetWindowRect(window, &mut rect).is_err()
            || !GetMonitorInfoW(monitor, &mut info).as_bool()
        {
            return false;
        }
    }
    let m = info.rcMonitor;
    rect.left <= m.left && rect.top <= m.top && rect.right >= m.right && rect.bottom >= m.bottom
}

struct Search {
    widget: HWND,
    monitor: HMONITOR,
    found: bool,
}
unsafe extern "system" fn visit(window: HWND, data: LPARAM) -> windows::core::BOOL {
    // SAFETY: EnumWindows synchronously borrows the stack search and supplies each HWND.
    unsafe {
        let search = &mut *(data.0 as *mut Search);
        if IsWindowVisible(window).as_bool()
            && !IsIconic(window).as_bool()
            && window != search.widget
            && (IsZoomed(window).as_bool() || window == GetForegroundWindow())
            && MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) == search.monitor
            && window != GetShellWindow()
            && covers_display(window, search.monitor)
        {
            let mut cloaked = 0u32;
            let _ =
                DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
            if cloaked == 0 {
                search.found = true;
                return false.into();
            }
        }
        true.into()
    }
}

pub fn refresh(view: &WidgetWindow, place: bool) {
    let Some(handle) = hwnd(view) else { return };
    let prefs = view.get_prefs();
    if place {
        use slint::winit_030::winit::platform::windows::WindowExtWindows;
        let _ = view
            .window()
            .with_winit_window(|w| w.set_skip_taskbar(true));
    }
    // SAFETY: All calls are synchronous on the owning UI thread. The widget stays alive.
    unsafe {
        let style = GetWindowLongW(handle, GWL_EXSTYLE) as u32;
        let tool = (style | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        if tool != style {
            SetWindowLongW(handle, GWL_EXSTYLE, tool as i32);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(handle, DWMWA_CLOAKED, (&mut cloaked as *mut u32).cast(), 4);
        // Leave windows on other virtual desktops under shell control.
        if cloaked & 2 != 0 {
            return;
        }
        let place = place
            || MonitorFromPoint(
                POINT {
                    x: prefs.px,
                    y: prefs.py,
                },
                MONITOR_DEFAULTTONULL,
            )
            .0
            .is_null();
        if place {
            let mut x = prefs.px;
            let mut y = prefs.py;
            let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                let area = info.rcWork;
                let size = view.window().size();
                x = x.clamp(area.left, (area.right - size.width as i32).max(area.left));
                y = y.clamp(area.top, (area.bottom - size.height as i32).max(area.top));
            }
            let _ = SetWindowPos(
                handle,
                Some(if prefs.top {
                    HWND_TOPMOST
                } else {
                    HWND_NOTOPMOST
                }),
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_FRAMECHANGED,
            );
        }
        let mut search = Search {
            widget: handle,
            monitor: MonitorFromWindow(handle, MONITOR_DEFAULTTONEAREST),
            found: false,
        };
        if !prefs.top {
            let _ = EnumWindows(Some(visit), LPARAM((&mut search as *mut Search) as isize));
        }
        if search.found {
            if IsWindowVisible(handle).as_bool() {
                let _ = ShowWindow(handle, SW_HIDE);
            }
        } else {
            let restore = !IsWindowVisible(handle).as_bool() || IsIconic(handle).as_bool();
            if restore {
                let _ = ShowWindow(handle, SW_SHOWNOACTIVATE);
            }
            if prefs.top && style & WS_EX_TOPMOST.0 == 0 {
                let _ = SetWindowPos(
                    handle,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
                );
            } else if !prefs.top
                && (place
                    || restore
                    || GetForegroundWindow() == handle
                    || style & WS_EX_TOPMOST.0 != 0)
            {
                let _ = SetWindowPos(
                    handle,
                    Some(HWND_BOTTOM),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
                );
            }
        }
    }
}
