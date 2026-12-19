//! Application-local motion policy. Confine version-sensitive Slint APIs here.
use crate::generated::OverviewWindow;
use i_slint_core::MotionPreference;
use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
use slint::ComponentHandle;

fn apply(reduced: bool) {
    let _ = i_slint_core::with_existing_context(|ctx| {
        ctx.set_motion_preference(if reduced {
            MotionPreference::Reduced
        } else {
            MotionPreference::NoPreference
        });
    });
}

pub(crate) fn install(ui: &OverviewWindow) {
    apply(ui.get_reduced());
    ui.on_motion_changed(apply);
    let weak = ui.as_weak();
    ui.window().on_winit_window_event(move |_, event| {
        if matches!(event, WindowEvent::Focused(true)) {
            // Winit applies Windows' preference after the callback returns.
            // Restore Chrono's choice once on the next event-loop turn.
            let _ = weak.upgrade_in_event_loop(|app| apply(app.get_reduced()));
        }
        EventResult::Propagate
    });
}
