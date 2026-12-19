//! Native Slint dashboard.
use generated::SpikeWindow;
use slint::ComponentHandle;
// Wrapping it in a private module lets us silence lints ONLY for generated code while
// keeping the rest of `crates/app` under full strict checks.
mod generated {
    #![allow(missing_docs, clippy::all, clippy::unwrap_used, clippy::expect_used)]
    slint::include_modules!();
}

fn main() -> anyhow::Result<()> {
    SpikeWindow::new()?.run()?;
    Ok(())
}
