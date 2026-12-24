//! Windows resources shared by the dashboard and tray executable.
use std::{env, error::Error, fs, path::PathBuf, process::Command};

fn resource_compiler() -> PathBuf {
    if let Some(rc) = env::var_os("RC") {
        return rc.into();
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            let rc = dir.join("rc.exe");
            if rc.is_file() {
                return rc;
            }
        }
    }
    // Cargo can find MSVC outside a Developer Command Prompt. Look for
    // the SDK there too, without pinning a particular Windows build.
    let sdk = env::var_os("WindowsSdkDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
                .join("Windows Kits/10")
        });
    fs::read_dir(sdk.join("bin"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("10."))
        .map(|entry| entry.path().join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .max_by_key(|path| {
            path.ancestors()
                .nth(2)
                .and_then(|p| p.file_name())
                .map(|s| {
                    s.to_string_lossy()
                        .split('.')
                        .filter_map(|n| n.parse::<u32>().ok())
                        .collect::<Vec<_>>()
                })
        })
        .unwrap_or_else(|| "rc.exe".into())
}

pub fn embed(description: &str) -> Result<(), Box<dyn Error>> {
    if env::var("CARGO_CFG_TARGET_OS")? != "windows" {
        return Ok(());
    }
    println!("cargo:rerun-if-changed=../chrono.svg");
    println!("cargo:rerun-if-changed=../windows_resources.rs");
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=WindowsSdkDir");
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?);
    let tree = resvg::usvg::Tree::from_data(include_bytes!("chrono.svg"), &Default::default())?;
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    // ICONDIR, followed by one 16-byte ICONDIRENTRY per PNG.
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut images = Vec::new();
    for size in sizes {
        let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size).ok_or("icon size")?;
        let scale = size as f32 / tree.size().width();
        resvg::render(
            &tree,
            resvg::tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let png = pixmap.encode_png()?;
        if size == 128 {
            fs::write(out.join("chrono.png"), &png)?;
        }
        let offset = 6 + 16 * sizes.len() + images.len();
        // ICO represents 256 pixels with a zero dimension byte.
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        images.extend(png);
    }
    ico.extend(images);
    fs::write(out.join("chrono.ico"), ico)?;
    let name = env!("CARGO_PKG_NAME");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = concat!(
        env!("CARGO_PKG_VERSION_MAJOR"),
        ",",
        env!("CARGO_PKG_VERSION_MINOR"),
        ",",
        env!("CARGO_PKG_VERSION_PATCH"),
        ",0"
    );
    let rc = format!(
        r#"
1 ICON "chrono.ico"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "Aviral Varma\0"
            VALUE "LegalCopyright", "Copyright (c) 2026 Aviral Varma\0"
            VALUE "FileDescription", "{description}\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "InternalName", "{name}\0"
            VALUE "OriginalFilename", "{name}.exe\0"
            VALUE "ProductName", "Chrono\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );
    fs::write(out.join("chrono.rc"), rc)?;
    let compiler = resource_compiler();
    let result = Command::new(&compiler)
        .current_dir(&out)
        .args(["/nologo", "/fo", "chrono.res", "chrono.rc"])
        .output()
        .map_err(|e| {
            format!("Cannot run {compiler:?}: {e}. Set RC to the Windows SDK rc.exe path.")
        })?;
    if !result.status.success() {
        return Err(format!(
            "Windows resource compilation failed: {}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    println!(
        "cargo:rustc-link-arg-bin={name}={}",
        out.join("chrono.res").display()
    );
    Ok(())
}
