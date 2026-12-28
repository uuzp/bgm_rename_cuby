use super::BangumiError;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(super) use windows::https_get_text;
#[cfg(not(windows))]
mod portable;
#[cfg(not(windows))]
pub(super) use portable::https_get_text;

fn parse_https_url(url: &str) -> Result<(String, u16, String), BangumiError> {
    let Some(rest) = url.strip_prefix("https://") else {
        return Err(BangumiError::InvalidInput("仅支持 https:// URL".into()));
    };

    let (host_port, path_part) = match rest.split_once('/') {
        Some((h, p)) => (h, format!("/{}", p)),
        None => (rest, "/".to_string()),
    };

    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => {
            let port: u16 = p
                .parse()
                .map_err(|_| BangumiError::InvalidInput("URL端口非法".into()))?;
            (h.to_string(), port)
        }
        None => (host_port.to_string(), 443u16),
    };

    if host.is_empty() {
        return Err(BangumiError::InvalidInput("URL主机为空".into()));
    }

    Ok((host, port, path_part))
}

fn resolve_redirect_url(current: &str, location: &str) -> String {
    if location.starts_with("https://") {
        return location.to_string();
    }

    if location.starts_with('/')
        && let Ok((host, port, _)) = parse_https_url(current)
    {
        if port == 443 {
            return format!("https://{}{}", host, location);
        }
        return format!("https://{}:{}{}", host, port, location);
    }

    location.to_string()
}
