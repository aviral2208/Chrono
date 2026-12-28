//! One anonymous HTTPS request, with system TLS verification and no redirects.
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows::{core::w, Win32::Networking::WinHttp::*};

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> anyhow::Result<Self> {
        anyhow::ensure!(!p.is_null(), "WinHTTP unavailable");
        Ok(Self(p))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // Each non-null handle is owned once, in child-before-parent drop order.
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) fn releases() -> anyhow::Result<Vec<u8>> {
    // Synchronous handles stay on this worker. Buffers live through each call.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            w!("Chrono-Update-Check"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            None,
            None,
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 5000, 5000, 5000, 8000)?;
        let host = Handle::new(WinHttpConnect(session.0, w!("api.github.com"), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            host.0,
            w!("GET"),
            w!("/repos/aviral2208/Chrono/releases?per_page=100"),
            None,
            None,
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&(WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS).to_ne_bytes()),
        )?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(req.0, null_mut())?;
        let mut status = 0u32;
        let mut size = 4;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            None,
            Some((&raw mut status).cast()),
            &mut size,
            null_mut(),
        )?;
        anyhow::ensure!(status == 200, "GitHub HTTP {status}");
        let mut data = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)?;
            if n == 0 {
                return Ok(data);
            }
            anyhow::ensure!(
                data.len() + n as usize <= 4 * 1024 * 1024,
                "Release list too large"
            );
            data.extend_from_slice(&buf[..n as usize]);
        }
    }
}
