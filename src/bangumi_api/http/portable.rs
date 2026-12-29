use super::{BangumiError, parse_https_url, resolve_redirect_url};
use std::io::{Read, Write};
use std::time::Duration;

use std::net::TcpStream;

use native_tls::TlsConnector;

fn request_error(error: std::io::Error) -> BangumiError {
    use std::io::ErrorKind::*;
    match error.kind() {
        TimedOut | WouldBlock | ConnectionReset | ConnectionAborted | BrokenPipe
        | UnexpectedEof => BangumiError::Transient(error.to_string().into()),
        _ => BangumiError::Network(error.to_string().into()),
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
        let bytes = https_get_bytes(&host, port, &path_and_query, user_agent, timeout)?;
        let response = parse_http_response(&bytes)?;

        match response.status_code {
            200 => {
                return String::from_utf8(response.body)
                    .map_err(|e| BangumiError::Parse(format!("响应文本编码错误: {}", e).into()));
            }
            301 | 302 | 303 | 307 | 308 => {
                let Some(location) = response.location() else {
                    return Err(BangumiError::Network("HTTP重定向但缺少Location头".into()));
                };
                current = resolve_redirect_url(&current, location);
                continue;
            }
            404 => return Err(BangumiError::NotFound),
            429 => return Err(BangumiError::RateLimit),
            code => return Err(BangumiError::Network(format!("HTTP错误: {}", code).into())),
        }
    }

    Err(BangumiError::Network("重定向次数过多".into()))
}

fn https_get_bytes(
    host: &str,
    port: u16,
    path_and_query: &str,
    user_agent: &str,
    timeout: Duration,
) -> Result<Vec<u8>, BangumiError> {
    let addr = (host, port);
    let stream = TcpStream::connect(addr).map_err(request_error)?;
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| BangumiError::Network(format!("设置读取超时失败: {}", e).into()))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| BangumiError::Network(format!("设置写入超时失败: {}", e).into()))?;

    let connector = TlsConnector::new()
        .map_err(|e| BangumiError::Network(format!("TLS初始化失败: {}", e).into()))?;
    let mut tls = connector
        .connect(host, stream)
        .map_err(|e| BangumiError::Network(format!("TLS握手失败: {}", e).into()))?;

    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: {ua}\r\nAccept: application/json\r\nConnection: close\r\n\r\n",
        path = path_and_query,
        host = host,
        ua = user_agent
    );
    tls.write_all(request.as_bytes()).map_err(request_error)?;

    let mut buf = Vec::new();
    tls.read_to_end(&mut buf).map_err(request_error)?;
    Ok(buf)
}

struct HttpResponse {
    status_code: u16,
    location: Option<String>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn location(&self) -> Option<&str> {
        self.location.as_deref()
    }
}

fn parse_http_response(bytes: &[u8]) -> Result<HttpResponse, BangumiError> {
    let header_end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| BangumiError::Parse("HTTP响应头不完整".into()))?;
    let (header_bytes, body_bytes) = bytes.split_at(header_end + 4);

    let header_text = std::str::from_utf8(header_bytes)
        .map_err(|e| BangumiError::Parse(format!("HTTP头编码错误: {}", e).into()))?;
    let mut lines = header_text.split("\r\n");
    let status_line = lines
        .next()
        .ok_or_else(|| BangumiError::Parse("HTTP状态行缺失".into()))?;
    let mut status_parts = status_line.split_whitespace();
    let _http_version = status_parts
        .next()
        .ok_or_else(|| BangumiError::Parse("HTTP版本缺失".into()))?;
    let code_str = status_parts
        .next()
        .ok_or_else(|| BangumiError::Parse("HTTP状态码缺失".into()))?;
    let status_code: u16 = code_str
        .parse()
        .map_err(|_| BangumiError::Parse("HTTP状态码非法".into()))?;

    let mut location: Option<String> = None;
    let mut transfer_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let value = v.trim();
            if key.eq_ignore_ascii_case("location") {
                location = Some(value.to_string());
                continue;
            }
            if key.eq_ignore_ascii_case("transfer-encoding") {
                transfer_chunked = value
                    .split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case("chunked"));
                continue;
            }
            if key.eq_ignore_ascii_case("content-length") {
                content_length = value.parse::<usize>().ok();
                continue;
            }
        }
    }

    let body = if transfer_chunked {
        decode_chunked(body_bytes)?
    } else if let Some(len) = content_length {
        body_bytes
            .get(..len)
            .ok_or_else(|| BangumiError::Parse("HTTP响应内容不完整".into()))?
            .to_vec()
    } else {
        body_bytes.to_vec()
    };

    Ok(HttpResponse {
        status_code,
        location,
        body,
    })
}

fn decode_chunked(mut input: &[u8]) -> Result<Vec<u8>, BangumiError> {
    let mut out = Vec::new();

    loop {
        let line_end = input
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(|| BangumiError::Parse("chunked长度行不完整".into()))?;
        let (size_line, rest) = input.split_at(line_end);
        let rest = &rest[2..];

        let size_str = std::str::from_utf8(size_line)
            .map_err(|e| BangumiError::Parse(format!("chunked长度编码错误: {}", e).into()))?;
        let size_str = size_str.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| BangumiError::Parse("chunked长度非法".into()))?;

        if size == 0 {
            break;
        }

        if rest
            .get(size..)
            .is_none_or(|tail| !tail.starts_with(b"\r\n"))
        {
            return Err(BangumiError::Parse("chunked数据不完整".into()));
        }

        out.extend_from_slice(&rest[..size]);
        input = &rest[size + 2..];
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_decode_chunked() {
        let chunked = b"4\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\n";
        let decoded = decode_chunked(chunked).expect("decode chunked");
        assert_eq!(decoded, b"Wikipedia");
    }

    #[test]
    fn test_parse_http_response_content_length() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhelloEXTRA";
        let resp = parse_http_response(raw).expect("parse http");
        assert_eq!(resp.status_code, 200);
        assert_eq!(resp.body, b"hello");
    }
}
