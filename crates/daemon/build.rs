//! Rasterize the same vector used by the dashboard for the Windows tray.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=../chrono.svg");
    let tree = resvg::usvg::Tree::from_data(include_bytes!("../chrono.svg"), &Default::default())?;
    let mut pixels = resvg::tiny_skia::Pixmap::new(128, 128).ok_or("icon size")?;
    resvg::render(&tree, Default::default(), &mut pixels.as_mut());
    pixels.save_png(std::path::PathBuf::from(std::env::var("OUT_DIR")?).join("chrono.png"))?;
    Ok(())
}
