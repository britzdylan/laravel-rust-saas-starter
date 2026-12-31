use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use laravel::http::StatusCode;
use laravel::http::client;
use laravel::http::client::reqwest::{Url, redirect::Policy};
use laravel::stream::TryStreamExt;

use crate::config::services::SafeHttp;

pub struct SafeResponse {
    pub status: StatusCode,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafeHttpError {
    InvalidUrl,
    SchemeNotAllowed,
    HttpsRequired,
    BlockedAddress,
    Unresolved,
    RedirectRefused,
    TooLarge,
    Timeout,
    Connection,
}

impl fmt::Display for SafeHttpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidUrl => "The URL is not valid.",
            Self::SchemeNotAllowed => "The URL must use http or https.",
            Self::HttpsRequired => "The URL must use https.",
            Self::BlockedAddress => "The URL is not allowed.",
            Self::Unresolved => "The host of the URL could not be resolved.",
            Self::RedirectRefused => "The URL redirected, and redirects are not followed.",
            Self::TooLarge => "The response was too large.",
            Self::Timeout => "The request timed out.",
            Self::Connection => "The request could not be sent.",
        })
    }
}

impl std::error::Error for SafeHttpError {}

pub async fn get(url: &str) -> Result<SafeResponse, SafeHttpError> {
    request(url, None).await
}

pub async fn post(url: &str, body: &[u8], headers: &[(&str, &str)]) -> Result<SafeResponse, SafeHttpError> {
    request(url, Some(PostPayload { body, headers })).await
}

struct PostPayload<'a> {
    body: &'a [u8],
    headers: &'a [(&'a str, &'a str)],
}

async fn request(url: &str, payload: Option<PostPayload<'_>>) -> Result<SafeResponse, SafeHttpError> {
    let url = Url::parse(url).map_err(|_| SafeHttpError::InvalidUrl)?;
    let settings = laravel::config().section::<SafeHttp>().clone();
    let limit = Duration::from(settings.timeout);

    match tokio::time::timeout(limit, send(url, settings, payload)).await {
        Ok(result) => result,
        Err(_) => Err(SafeHttpError::Timeout),
    }
}

async fn send(url: Url, settings: SafeHttp, payload: Option<PostPayload<'_>>) -> Result<SafeResponse, SafeHttpError> {
    let scheme = url.scheme();
    if !matches!(scheme, "http" | "https") {
        return Err(SafeHttpError::SchemeNotAllowed);
    }
    if laravel::config().app.env.is_production() && scheme == "http" {
        return Err(SafeHttpError::HttpsRequired);
    }

    let host = url
        .host_str()
        .filter(|host| !host.is_empty())
        .ok_or(SafeHttpError::InvalidUrl)?;
    let port = url.port_or_known_default().ok_or(SafeHttpError::InvalidUrl)?;

    let literal = host
        .strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host)
        .parse::<IpAddr>()
        .ok();

    let (addresses, is_domain) = match literal {
        Some(ip) => (vec![SocketAddr::new(ip, port)], false),
        None => {
            let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host, port))
                .await
                .map_err(|_| SafeHttpError::Unresolved)?
                .collect();
            if addresses.is_empty() {
                return Err(SafeHttpError::Unresolved);
            }
            (addresses, true)
        }
    };

    let ips: Vec<IpAddr> = addresses.iter().map(SocketAddr::ip).collect();
    if !all_addresses_allowed(&ips, settings.allow_private) {
        return Err(SafeHttpError::BlockedAddress);
    }

    let domain = is_domain.then(|| host.to_owned());
    let request = match payload {
        Some(PostPayload { body, headers }) => client::post(url.as_str())
            .body(body.to_vec(), "application/json")
            .headers(headers.iter().copied()),
        None => client::get(url.as_str()),
    }
    .timeout(settings.timeout)
    .configure_transport(move |transport| {
        let transport = transport.redirect(Policy::none()).no_proxy();
        match &domain {
            Some(domain) => transport.resolve_to_addrs(domain, &addresses),
            None => transport,
        }
    });

    let response = request.stream().await.map_err(map_error)?;

    let status = response.status();
    if (300..=399).contains(&status.as_u16()) {
        return Err(SafeHttpError::RedirectRefused);
    }
    if let Some(length) = response
        .header("content-length")
        .and_then(|value| value.trim().parse::<u64>().ok())
        && length > settings.max_response_bytes
    {
        return Err(SafeHttpError::TooLarge);
    }

    let mut chunks = response.chunks();
    let mut body = Vec::new();
    while let Some(chunk) = chunks.try_next().await.map_err(map_error)? {
        if body.len() as u64 + chunk.len() as u64 > settings.max_response_bytes {
            return Err(SafeHttpError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }

    Ok(SafeResponse { status, body })
}

fn map_error(error: client::Error) -> SafeHttpError {
    match error {
        client::Error::Connection(error) if error.is_timeout() => SafeHttpError::Timeout,
        client::Error::Invalid(_) => SafeHttpError::InvalidUrl,
        _ => SafeHttpError::Connection,
    }
}

pub fn all_addresses_allowed(addrs: &[IpAddr], allow_private: bool) -> bool {
    allow_private || !addrs.iter().any(|ip| is_blocked(*ip))
}

pub fn is_blocked(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => blocked_ipv4(ip),
        IpAddr::V6(ip) => blocked_ipv6(ip),
    }
}

fn blocked_ipv4(ip: Ipv4Addr) -> bool {
    let bits = u32::from(ip);
    const RANGES: &[(u32, u8)] = &[
        (0x0000_0000, 8),
        (0x0A00_0000, 8),
        (0x6440_0000, 10),
        (0x7F00_0000, 8),
        (0xA9FE_0000, 16),
        (0xAC10_0000, 12),
        (0xC000_0000, 24),
        (0xC000_0200, 24),
        (0xC058_6300, 24),
        (0xC0A8_0000, 16),
        (0xC612_0000, 15),
        (0xC633_6400, 24),
        (0xCB00_7100, 24),
        (0xE000_0000, 4),
        (0xF000_0000, 4),
    ];

    RANGES.iter().any(|&(network, prefix)| {
        let mask = !0u32 << (32 - prefix);
        bits & mask == network
    })
}

fn blocked_ipv6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    let embedded_ipv4 = |high: u16, low: u16| Ipv4Addr::new((high >> 8) as u8, high as u8, (low >> 8) as u8, low as u8);

    if segments[..6] == [0, 0, 0, 0, 0, 0xffff]
        || segments[..6] == [0, 0, 0, 0, 0xffff, 0]
        || segments[..6] == [0x0064, 0xff9b, 0, 0, 0, 0]
    {
        return blocked_ipv4(embedded_ipv4(segments[6], segments[7]));
    }

    segments[..6] == [0, 0, 0, 0, 0, 0]
        || (segments[0] == 0x0064 && segments[1] == 0xff9b && segments[2] == 0x0001)
        || segments[..4] == [0x0100, 0, 0, 0]
        || (segments[0] == 0x2001 && segments[1] == 0)
        || (segments[0] == 0x2001 && segments[1] == 0x0002 && segments[2] == 0)
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
        || segments[0] == 0x2002
        || (segments[0] == 0x3fff && segments[1] < 0x1000)
        || segments[0] == 0x5f00
        || (segments[0] & 0xfe00) == 0xfc00
        || (segments[0] & 0xffc0) == 0xfe80
        || (segments[0] & 0xffc0) == 0xfec0
        || (segments[0] & 0xff00) == 0xff00
}
