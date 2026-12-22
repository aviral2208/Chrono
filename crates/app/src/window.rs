//! Physical desktop coordinates, including monitors left of the primary.
use crate::OverviewWindow;
use slint::{
    winit_030::{winit::window::Theme, WinitWindowAccessor},
    ComponentHandle,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Bounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    maximized: bool,
}

pub fn install(ui: &OverviewWindow, saved: Option<Bounds>) -> Rc<Cell<Option<Bounds>>> {
    let bounds = Rc::new(Cell::new(saved));
    let state = bounds.clone();
    let preview = std::env::var_os("CHRONO_PREVIEW_SIZE").is_some();
    let weak = ui.as_weak();
    ui.on_save_bounds(move || {
        let Some(ui) = weak.upgrade() else { return };
        if preview || !ui.window().is_visible() {
            return;
        }
        let next = ui
            .window()
            .with_winit_window(|w| {
                if w.is_minimized() == Some(true) {
                    return None;
                }
                if w.is_maximized() {
                    return state.get().map(|b| Bounds {
                        maximized: true,
                        ..b
                    });
                }
                let pos = w.outer_position().ok()?;
                let size = w.inner_size();
                Some(Bounds {
                    x: pos.x,
                    y: pos.y,
                    width: size.width,
                    height: size.height,
                    maximized: false,
                })
            })
            .flatten();
        if next.is_some() && state.replace(next) != next {
            ui.invoke_configure();
        }
    });
    let weak = ui.as_weak();
    let pending = Cell::new(true);
    ui.on_restore_window(move || {
        let Some(ui) = weak.upgrade() else { return };
        if !pending.get() || ui.window().with_winit_window(|_| ()).is_none() {
            return;
        }
        pending.set(false);
        ui.invoke_sync_display(false);
        if preview {
            return;
        }
        if let Some(b) = saved {
            ui.window().with_winit_window(|w| {
                let monitor = w
                    .available_monitors()
                    .find(|m| {
                        let p = m.position();
                        let s = m.size();
                        (0..s.width.saturating_sub(80) as i32).contains(&b.x.saturating_sub(p.x))
                            && (0..s.height.saturating_sub(48) as i32)
                                .contains(&b.y.saturating_sub(p.y))
                    })
                    .or_else(|| w.primary_monitor());
                if let Some(m) = monitor {
                    let p = m.position();
                    let s = m.size();
                    let width = b.width.max(900).min(s.width);
                    let height = b.height.max(600).min(s.height);
                    let x = b.x.clamp(p.x, p.x + (s.width - width) as i32);
                    let y =
                        b.y.clamp(p.y, p.y + (s.height - height).saturating_sub(48) as i32);
                    let _ = w.request_inner_size(slint::winit_030::winit::dpi::PhysicalSize::new(
                        width, height,
                    ));
                    w.set_outer_position(slint::winit_030::winit::dpi::PhysicalPosition::new(x, y));
                    w.set_maximized(b.maximized);
                }
            });
        }
    });
    let weak = ui.as_weak();
    ui.on_sync_display(move |next| {
        let Some(ui) = weak.upgrade() else { return };
        ui.window().with_winit_window(|w| {
            if ui.get_system_theme() {
                if let Some(theme) = w.theme() {
                    ui.set_dark(theme == Theme::Dark);
                }
            }
            let mut displays: Vec<_> = w.available_monitors().collect();
            displays.sort_by_key(|m| (m.position().x, m.position().y));
            let count = displays.len();
            if count == 0 {
                return;
            }
            let mut prefs = ui.get_prefs();
            let mut index = displays
                .iter()
                .position(|m| {
                    let p = m.position();
                    let s = m.size();
                    (0..s.width as i32).contains(&prefs.px.saturating_sub(p.x))
                        && (0..s.height as i32).contains(&prefs.py.saturating_sub(p.y))
                })
                .unwrap_or(0);
            if next && count > 1 {
                index = (index + 1) % count;
                let p = displays[index].position();
                prefs.px = p.x + 32;
                prefs.py = p.y + 32;
                ui.set_prefs(prefs);
            }
            ui.set_monitor_label(if count == 1 {
                "Display 1".into()
            } else {
                format!("Display {} of {count}  →", index + 1).into()
            });
        });
    });
    bounds
}
