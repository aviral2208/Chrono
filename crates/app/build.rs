//! Build script compiling `.slint` UI definitions into Rust modules.

fn main() {
    println!("cargo:rerun-if-changed=ui");
    if let Err(err) = slint_build::compile("ui/overview.slint") {
        panic!("failed to compile Slint UI: {err}");
    }
}
