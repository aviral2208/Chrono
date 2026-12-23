//! Build script compiling `.slint` UI definitions into Rust modules.

#[path = "../windows_resources.rs"]
mod windows_resources;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=ui");
    slint_build::compile("ui/overview.slint")?;
    windows_resources::embed("Chrono desktop dashboard")
}
