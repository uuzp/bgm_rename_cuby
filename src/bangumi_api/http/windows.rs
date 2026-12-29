use super::{BangumiError, parse_https_url, resolve_redirect_url};
use std::time::Duration;
use windows_sys::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CONNECTION_ERROR, ERROR_WINHTTP_RESEND_REQUEST, ERROR_WINHTTP_TIMEOUT,
    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};

const METHOD_GET_W: [u16; 4] = ['G' as u16, 'E' as u16, 'T' as u16, 0];

type InternetHandle = *mut core::ffi::c_void;

fn request_error(stage: &str) -> BangumiError {
    let error = std::io::Error::last_os_error();
    match error.raw_os_error().map(|code| code as u32) {
        Some(ERROR_WINHTTP_TIMEOUT) => BangumiError::Transient(format!("{stage}超时").into()),
        Some(ERROR_WINHTTP_CONNECTION_ERROR | ERROR_WINHTTP_RESEND_REQUEST) => {
            BangumiError::Transient(format!("{stage}时连接中断").into())
        }
        _ => BangumiError::Network(format!("{stage}失败：{error}").into()),
    }
}

struct WinHttpHandle(InternetHandle);

impl WinHttpHandle {
    fn new(handle: InternetHandle) -> Option<Self> {
        if handle.is_null() {
            None
        } else {
            Some(Self(handle))
        }
    }

    fn get(&self) -> InternetHandle {
        self.0
    }
}

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
#[inline(never)]
pub(in crate::bangumi_api) fn https_get_text(
    url: &str,
    user_agent: &str,
    timeout: Duration,
    max_redirects: usize,
) -> Result<String, BangumiError> {
    let mut current = url.to_string();
    for _ in 0..=max_redirects {
        let (host, port, path_and_query) = parse_https_url(&current)?;

        let host_w = wide_null(&host);
        let path_w = wide_null(&path_and_query);
        let user_agent_w = wide_null(user_agent);

        let session = WinHttpHandle::new(unsafe {
            WinHttpOpen(
                user_agent_w.as_ptr(),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        })
        .ok_or_else(|| BangumiError::Network("WinHttpOpen失败".into()))?;

        let timeout_ms = timeout.as_millis().min(u32::MAX as u128) as i32;
        let _ = unsafe {
            WinHttpSetTimeouts(
                session.get(),
                timeout_ms,
                timeout_ms,
                timeout_ms,
                timeout_ms,
            )
        };

        let connect =
            WinHttpHandle::new(unsafe { WinHttpConnect(session.get(), host_w.as_ptr(), port, 0) })
                .ok_or_else(|| BangumiError::Network("WinHttpConnect失败".into()))?;

        let request = WinHttpHandle::new(unsafe {
            WinHttpOpenRequest(
                connect.get(),
                METHOD_GET_W.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            )
        })
        .ok_or_else(|| BangumiError::Network("WinHttpOpenRequest失败".into()))?;

        let ok: i32 = unsafe {
            WinHttpSendRequest(
                request.get(),
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                0,
                0,
            )
        };
        if ok == 0 {
            return Err(request_error("发送请求"));
        }

        let ok: i32 = unsafe { WinHttpReceiveResponse(request.get(), std::ptr::null_mut()) };
        if ok == 0 {
            return Err(request_error("接收响应"));
        }

        let status_code = unsafe { query_status_code(request.get()) }
            .ok_or_else(|| BangumiError::Network("读取HTTP状态码失败".into()))?;

        if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
            if let Some(location) =
                unsafe { query_header_string(request.get(), WINHTTP_QUERY_LOCATION) }
            {
                current = resolve_redirect_url(&current, &location);
                continue;
            }

            return Err(BangumiError::Network("HTTP重定向但缺少Location头".into()));
        }

        if status_code == 404 {
            return Err(BangumiError::NotFound);
        }
        if status_code == 429 {
            return Err(BangumiError::RateLimit);
        }
        if status_code != 200 {
            return Err(BangumiError::Network(
                format!("HTTP错误: {}", status_code).into(),
            ));
        }

        let mut body = Vec::new();
        let mut chunk = Vec::new();
        loop {
            let mut available: u32 = 0;
            let ok: i32 = unsafe { WinHttpQueryDataAvailable(request.get(), &mut available) };
            if ok == 0 {
                return Err(request_error("查询响应长度"));
            }
            if available == 0 {
                break;
            }

            let available_usize = available as usize;
            if chunk.len() < available_usize {
                chunk.resize(available_usize, 0);
            }

            let mut read: u32 = 0;
            let ok: i32 = unsafe {
                WinHttpReadData(
                    request.get(),
                    chunk.as_mut_ptr() as *mut _,
                    available,
                    &mut read,
                )
            };
            if ok == 0 {
                return Err(request_error("读取响应"));
            }
            if read == 0 {
                return Err(BangumiError::Transient("响应意外中断".into()));
            }
            body.extend_from_slice(&chunk[..read as usize]);
        }

        return String::from_utf8(body)
            .map_err(|e| BangumiError::Parse(format!("响应文本编码错误: {}", e).into()));
    }

    Err(BangumiError::Network("重定向次数过多".into()))
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn query_status_code(request: InternetHandle) -> Option<u32> {
    let mut status: u32 = 0;
    let mut len: u32 = std::mem::size_of::<u32>() as u32;
    let ok: i32 = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut _ as *mut _,
            &mut len,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 { None } else { Some(status) }
}

unsafe fn query_header_string(request: InternetHandle, query: u32) -> Option<String> {
    let mut len: u32 = 0;
    let ok: i32 = unsafe {
        WinHttpQueryHeaders(
            request,
            query,
            std::ptr::null(),
            std::ptr::null_mut(),
            &mut len,
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        return None;
    }
    if len == 0 {
        return None;
    }

    let mut buf: Vec<u16> = vec![0u16; (len as usize).div_ceil(2)];
    let ok: i32 = unsafe {
        WinHttpQueryHeaders(
            request,
            query,
            std::ptr::null(),
            buf.as_mut_ptr() as *mut _,
            &mut len,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }

    if let Some(end) = buf.iter().position(|&c| c == 0) {
        buf.truncate(end);
    }
    Some(String::from_utf16_lossy(&buf))
}
