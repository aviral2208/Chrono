//! Public contract for icons, including local Windows resource extraction.
use screentime_probe::{FakeIconProbe, IconProbe};
use std::path::Path;
#[test]
fn unavailable_is_normal() {
    let mut fake = FakeIconProbe::default();
    let path = Path::new("editor.exe");
    assert!(fake.icon(path).is_none());
    fake.icons.insert(path.into(), [17; 4096]);
    assert_eq!(fake.icon(path), Some([17; 4096]));
}

#[cfg(windows)]
#[test]
fn extract_explorer_without_leaking_handles() {
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetGuiResources, GR_GDIOBJECTS, GR_USEROBJECTS,
    };
    let probe = screentime_probe::WindowsIconProbe;
    let path =
        std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("explorer.exe");
    assert!(probe.icon(&path.with_extension("missing")).is_none());
    let icon = probe.icon(&path).unwrap();
    assert!(icon
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[3] > 0 && p[..3] != [0; 3]));
    let counts = || {
        // SAFETY: GetCurrentProcess returns a borrowed pseudo-handle valid in this process.
        unsafe {
            [
                GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS),
                GetGuiResources(GetCurrentProcess(), GR_USEROBJECTS),
            ]
        }
    };
    let before = counts();
    for _ in 0..32 {
        assert!(probe.icon(&path).is_some());
    }
    assert_eq!(counts(), before);
}
