//! Step 0 Slint UI Spike: validates theme switching, eased animations, and SVG `Path` charts.

use std::f64::consts::TAU;
use std::fmt::Write as _;

use anyhow::Result;
use slint::ComponentHandle;

// Mentoring Note (Scoped #[allow] for generated UI code):
// `slint::include_modules!()` expands build-time generated Rust code from `.slint` files.
// That generated code may contain internal `.unwrap()` calls or lack doc comments, which
// would trip our strict workspace lints (`unwrap_used = "deny"`, `missing_docs = "warn"`).
// Wrapping it in a private module lets us silence lints ONLY for generated code while
// keeping the rest of `crates/app` under full strict checks.
mod generated {
    #![allow(missing_docs, clippy::all, clippy::unwrap_used, clippy::expect_used)]
    slint::include_modules!();
}

use generated::SpikeWindow;

struct BarData {
    focused: f64,
    visible: f64,
    hidden: f64,
    background: f64,
}

struct StackedPaths {
    focused: String,
    visible: String,
    hidden: String,
    background: String,
}

fn build_hardcoded_stacked_bars() -> StackedPaths {
    let days = [
        BarData {
            focused: 3.2,
            visible: 1.1,
            hidden: 0.6,
            background: 0.5,
        },
        BarData {
            focused: 4.5,
            visible: 1.4,
            hidden: 0.8,
            background: 0.4,
        },
        BarData {
            focused: 2.8,
            visible: 0.9,
            hidden: 0.5,
            background: 0.6,
        },
        BarData {
            focused: 5.1,
            visible: 1.6,
            hidden: 0.7,
            background: 0.3,
        },
        BarData {
            focused: 4.1,
            visible: 1.2,
            hidden: 0.9,
            background: 0.5,
        },
        BarData {
            focused: 1.9,
            visible: 0.6,
            hidden: 0.3,
            background: 0.2,
        },
        BarData {
            focused: 3.6,
            visible: 1.0,
            hidden: 0.4,
            background: 0.4,
        },
    ];

    let width = 420.0;
    let height = 180.0;
    let max_total = 8.0;
    let slot_w = width / (days.len() as f64);
    let bar_w = slot_w * 0.56;

    let mut out = StackedPaths {
        focused: String::new(),
        visible: String::new(),
        hidden: String::new(),
        background: String::new(),
    };

    for (i, d) in days.iter().enumerate() {
        let x = (i as f64) * slot_w + (slot_w - bar_w) * 0.5;
        let mut y_bottom = height - 8.0;
        let usable_h = height - 16.0;

        for (val, dst) in [
            (d.focused, &mut out.focused),
            (d.visible, &mut out.visible),
            (d.hidden, &mut out.hidden),
            (d.background, &mut out.background),
        ] {
            let h = (val / max_total) * usable_h;
            let y_top = y_bottom - h;
            let _ = write!(
                dst,
                "M {x:.2} {y_top:.2} L {:.2} {y_top:.2} L {:.2} {y_bottom:.2} L {x:.2} {y_bottom:.2} Z ",
                x + bar_w,
                x + bar_w,
            );
            y_bottom = y_top;
        }
    }

    out
}

fn build_donut_slices(fractions: &[f64]) -> Vec<String> {
    let cx = 100.0;
    let cy = 100.0;
    let r_out = 86.0;
    let r_in = 54.0;

    let total: f64 = fractions.iter().sum();
    let mut start_angle = -TAU / 4.0; // 12 o'clock
    let gap = 0.025; // small clean visual gap between slices

    fractions
        .iter()
        .map(|&v| {
            let sweep = ((v / total) * TAU - gap).max(0.01);
            let a0 = start_angle + gap * 0.5;
            let a1 = a0 + sweep;
            start_angle += (v / total) * TAU;

            let large_arc = if sweep > std::f64::consts::PI { 1 } else { 0 };
            let (ox0, oy0) = (cx + r_out * a0.cos(), cy + r_out * a0.sin());
            let (ox1, oy1) = (cx + r_out * a1.cos(), cy + r_out * a1.sin());
            let (ix1, iy1) = (cx + r_in * a1.cos(), cy + r_in * a1.sin());
            let (ix0, iy0) = (cx + r_in * a0.cos(), cy + r_in * a0.sin());

            format!(
                "M {ox0:.2} {oy0:.2} A {r_out:.2} {r_out:.2} 0 {large_arc} 1 {ox1:.2} {oy1:.2} \
                 L {ix1:.2} {iy1:.2} A {r_in:.2} {r_in:.2} 0 {large_arc} 0 {ix0:.2} {iy0:.2} Z"
            )
        })
        .collect()
}

fn main() -> Result<()> {
    let window = SpikeWindow::new()?;

    let bars = build_hardcoded_stacked_bars();
    window.set_bar_focused_path(bars.focused.into());
    window.set_bar_visible_path(bars.visible.into());
    window.set_bar_hidden_path(bars.hidden.into());
    window.set_bar_background_path(bars.background.into());

    let slices = build_donut_slices(&[0.44, 0.27, 0.18, 0.11]);
    if let [s1, s2, s3, s4] = slices.as_slice() {
        window.set_donut_slice_1(s1.as_str().into());
        window.set_donut_slice_2(s2.as_str().into());
        window.set_donut_slice_3(s3.as_str().into());
        window.set_donut_slice_4(s4.as_str().into());
    }

    window.run()?;
    Ok(())
}
