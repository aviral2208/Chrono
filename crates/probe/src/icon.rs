//! Extract embedded resources without starting applications or resolving shell links.
use crate::IconProbe;
use screentime_core::AppIcon;
use std::{
    os::windows::ffi::OsStrExt,
    path::{Component, Path, Prefix},
};
use windows::Win32::{
    Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
        BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC,
    },
    UI::WindowsAndMessaging::{DestroyIcon, DrawIconEx, PrivateExtractIconsW, DI_NORMAL, HICON},
};

/// Best-effort extraction for absolute drive paths within MAX_PATH.
pub struct WindowsIconProbe;

#[derive(Default)]
struct Resources {
    icon: HICON,
    dc: HDC,
    bitmap: HBITMAP,
}
impl Drop for Resources {
    fn drop(&mut self) {
        // SAFETY: These handles are private to this extraction. Deleting the memory
        // DC first releases its selection of the bitmap, including on early returns.
        unsafe {
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
            }
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
            if !self.icon.is_invalid() {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}
impl IconProbe for WindowsIconProbe {
    fn revision(&self, path: &Path) -> Option<i64> {
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return None;
        };
        let Prefix::Disk(letter) = prefix.kind() else {
            return None;
        };
        if !path.is_absolute() || !path.extension()?.eq_ignore_ascii_case("exe") {
            return None;
        }
        let root = [u16::from(letter), 58, 92, 0];
        // SAFETY: root contains a terminated UTF-16 drive root, valid throughout this call.
        let drive = unsafe {
            windows::Win32::Storage::FileSystem::GetDriveTypeW(windows::core::PCWSTR(root.as_ptr()))
        };
        if drive != 3 {
            return None;
        } // DRIVE_FIXED
        use std::os::windows::fs::MetadataExt;
        i64::try_from(path.metadata().ok()?.last_write_time()).ok()
    }
    fn icon(&self, exe: &Path) -> Option<AppIcon> {
        let Some(Component::Prefix(prefix)) = exe.components().next() else {
            return None;
        };
        if !matches!(prefix.kind(), Prefix::Disk(_))
            || !exe.is_absolute()
            || !exe.extension()?.eq_ignore_ascii_case("exe")
        {
            return None;
        }
        let mut path = [0; 260];
        for (idx, c) in exe.as_os_str().encode_wide().enumerate() {
            if c == 0 || idx >= 259 {
                return None;
            }
            path[idx] = c;
        }
        if !exe.is_file() {
            return None;
        }
        let mut res = Resources::default();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: Terminated path, single writable icon slot, and a top-down 32-bit
        // uncompressed DIB. The guard owns all handles through both pixel copies.
        unsafe {
            if PrivateExtractIconsW(
                &path,
                0,
                32,
                32,
                Some(std::slice::from_mut(&mut res.icon)),
                None,
                0,
            ) != 1
                || res.icon.is_invalid()
            {
                return None;
            }
            res.dc = CreateCompatibleDC(None);
            if res.dc.is_invalid() {
                return None;
            }
            res.bitmap =
                CreateDIBSection(Some(res.dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            if bits.is_null() || SelectObject(res.dc, res.bitmap.into()).is_invalid() {
                return None;
            }
            // A 32-pixel row has exactly 128 bytes including DWORD alignment.
            // Flush GDI before CPU access, never borrow pixel storage across a draw.
            let render = |fill: u8| -> Option<AppIcon> {
                bits.write_bytes(fill, 4096);
                DrawIconEx(res.dc, 0, 0, res.icon, 32, 32, 0, None, DI_NORMAL).ok()?;
                GdiFlush().ok().ok()?;
                Some(bits.cast::<AppIcon>().read())
            };
            let mut dark = render(0)?;
            let light = render(255)?;
            // Two backgrounds recover alpha for legacy mask icons as well as ARGB.
            for (p, q) in dark
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(light.as_chunks::<4>().0)
            {
                let alpha = 255 - q[0].saturating_sub(p[0]);
                p.swap(0, 2);
                p[3] = alpha;
                if alpha != 0 {
                    for v in &mut p[..3] {
                        *v = (u32::from(*v) * 255 / u32::from(alpha)).min(255) as u8;
                    }
                }
            }
            Some(dark)
        }
    }
}
