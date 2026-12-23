//! Embed the Chrono tray image and Windows executable metadata.
#[path = "../windows_resources.rs"]
mod windows_resources;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    windows_resources::embed("Chrono background tracker")
}
