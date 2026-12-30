use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use app::safe_http::{self, SafeHttpError, SafeResponse};
use laravel::http::Method;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

fn default_app() -> Application {
    app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).create()
}

fn private_app() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("SAFE_HTTP_ALLOW_PRIVATE", "true")])
        .create()
}

fn limit_app() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([
            ("SAFE_HTTP_ALLOW_PRIVATE", "true"),
            ("SAFE_HTTP_TIMEOUT", "1"),
            ("SAFE_HTTP_MAX_RESPONSE_BYTES", "32"),
        ])
        .create()
}

fn production_app() -> Application {
    app::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("APP_ENV", "production"), ("SAFE_HTTP_ALLOW_PRIVATE", "true")])
        .create()
}

type Handler = Arc<dyn Fn(String, u16, TcpStream) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

struct TestServer {
    port: u16,
    requests: mpsc::UnboundedReceiver<String>,
    handle: tokio::task::JoinHandle<()>,
}

impl TestServer {
    fn start<F, Fut>(handler: F) -> Self
    where
        F: Fn(String, u16, TcpStream) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test server");
        listener.set_nonblocking(true).expect("nonblocking");
        let listener = TcpListener::from_std(listener).expect("listener");
        let port = listener.local_addr().expect("local addr").port();
        let (sender, requests) = mpsc::unbounded_channel();
        let handler: Handler = Arc::new(move |line, port, stream| Box::pin(handler(line, port, stream)));

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    continue;
                };
                let sender = sender.clone();
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut buf = [0u8; 1024];
                    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut buf).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => head.extend_from_slice(&buf[..n]),
                        }
                    }
                    let text = String::from_utf8_lossy(&head);
                    let line = text.lines().next().unwrap_or("").to_string();
                    let _ = sender.send(line.clone());
                    handler(line, port, stream).await;
                });
            }
        });

        Self { port, requests, handle }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn lines(&mut self) -> Vec<String> {
        let mut lines = Vec::new();
        while let Ok(line) = self.requests.try_recv() {
            lines.push(line);
        }
        lines
    }

    async fn assert_no_request(&mut self) {
        if let Ok(Some(line)) = tokio::time::timeout(Duration::from_millis(200), self.requests.recv()).await {
            panic!("test server received a request: {line:?}");
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.handle.abort();
    }
}

async fn write_response(stream: &mut TcpStream, response: &str) {
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.flush().await;
}

fn expect_error(result: Result<SafeResponse, SafeHttpError>) -> SafeHttpError {
    match result {
        Ok(_) => panic!("expected an error, but the call returned a response"),
        Err(error) => error,
    }
}

fn expect_ok(result: Result<SafeResponse, SafeHttpError>) -> SafeResponse {
    match result {
        Ok(response) => response,
        Err(error) => panic!("expected a response, but the call failed: {error}"),
    }
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap_or_else(|_| panic!("not an IP address: {text}"))
}

const BLOCKED_IPV4: &[&str] = &[
    "0.0.0.0",
    "0.1.2.3",
    "10.0.0.1",
    "10.255.255.255",
    "100.64.0.1",
    "100.100.100.200",
    "127.0.0.1",
    "127.255.255.254",
    "169.254.0.1",
    "169.254.169.254",
    "172.16.0.1",
    "172.31.255.255",
    "192.0.0.1",
    "192.0.0.192",
    "192.0.2.1",
    "192.88.99.1",
    "192.168.1.1",
    "198.18.0.1",
    "198.19.255.255",
    "198.51.100.1",
    "203.0.113.1",
    "224.0.0.1",
    "240.0.0.1",
    "255.255.255.255",
];

const BLOCKED_IPV6: &[&str] = &[
    "::",
    "::1",
    "::127.0.0.1",
    "::ffff:127.0.0.1",
    "::ffff:10.0.0.1",
    "::ffff:169.254.169.254",
    "::ffff:100.100.100.200",
    "::ffff:192.0.0.192",
    "::ffff:0:127.0.0.1",
    "64:ff9b::10.0.0.1",
    "64:ff9b::169.254.169.254",
    "64:ff9b:1::1",
    "100::1",
    "2001::1",
    "2001:2::1",
    "2001:db8::1",
    "2002::1",
    "2002:c0a8:101::1",
    "3fff::1",
    "5f00::1",
    "fc00::1",
    "fd00:ec2::254",
    "fe80::1",
    "fec0::1",
    "ff02::1",
];

const ALLOWED_SAMPLES: &[&str] = &[
    "93.184.216.34",
    "8.8.8.8",
    "1.1.1.1",
    "2606:4700:4700::1111",
    "2001:4860:4860::8888",
    "::ffff:93.184.216.34",
    "::ffff:8.8.8.8",
    "::ffff:0:93.184.216.34",
    "64:ff9b::8.8.8.8",
];

#[laravel::test(app = default_app)]
async fn public_ipv4_url_is_sent_and_its_status_and_body_are_returned(_app: Application) {
    let http = client::fake()
        .with("http://93.184.216.34/*", client::response().status(201).body("hello"))
        .with("*", 200);

    let response = expect_ok(safe_http::get("http://93.184.216.34/hook").await);
    assert_eq!(response.status.as_u16(), 201);
    assert_eq!(response.body.as_slice(), b"hello");
    http.assert_sent_count(1);
    http.assert_sent(|r| r.method() == Method::GET && r.url() == "http://93.184.216.34/hook");

    let response = expect_ok(safe_http::get("https://93.184.216.34/hook").await);
    assert_eq!(response.status.as_u16(), 200);
    http.assert_sent_count(2);
}

#[laravel::test(app = default_app)]
async fn public_ipv4_mapped_ipv6_url_is_allowed(_app: Application) {
    let http = client::fake().with("*", 200);

    expect_ok(safe_http::get("http://[::ffff:93.184.216.34]/hook").await);
    http.assert_sent_count(1);
}

#[laravel::test]
fn all_addresses_allowed_is_true_for_public_lists_or_when_private_is_allowed() {
    assert!(safe_http::all_addresses_allowed(
        &[ip("93.184.216.34"), ip("8.8.8.8")],
        false
    ));
    assert!(safe_http::all_addresses_allowed(&[ip("127.0.0.1")], true));
    assert!(safe_http::all_addresses_allowed(&[], false));
    assert!(safe_http::all_addresses_allowed(&[], true));
}

#[laravel::test(app = default_app)]
async fn each_blocked_ipv4_range_is_refused(_app: Application) {
    let http = client::fake();

    for sample in BLOCKED_IPV4 {
        assert!(safe_http::is_blocked(ip(sample)), "{sample} must be blocked");

        let url = format!("http://{sample}/");
        let error = expect_error(safe_http::get(&url).await);
        assert_eq!(error, SafeHttpError::BlockedAddress, "{url}");
        assert_eq!(error.to_string(), "The URL is not allowed.", "{url}");
        assert!(!error.to_string().contains(sample), "{url}");
        http.assert_nothing_sent();
    }

    let error = expect_error(safe_http::get("http://169.254.169.254/latest/meta-data/").await);
    assert_eq!(error, SafeHttpError::BlockedAddress);
    http.assert_nothing_sent();
}

#[laravel::test(app = default_app)]
async fn each_blocked_ipv6_range_is_refused(_app: Application) {
    let http = client::fake();

    for sample in BLOCKED_IPV6 {
        assert!(safe_http::is_blocked(ip(sample)), "{sample} must be blocked");

        let url = format!("http://[{sample}]/");
        let error = expect_error(safe_http::get(&url).await);
        assert_eq!(error, SafeHttpError::BlockedAddress, "{url}");
        assert_eq!(error.to_string(), "The URL is not allowed.", "{url}");
        assert!(!error.to_string().contains(sample), "{url}");
        http.assert_nothing_sent();
    }

    let error = expect_error(safe_http::get("http://[fd00:ec2::254]/").await);
    assert_eq!(error, SafeHttpError::BlockedAddress);
    http.assert_nothing_sent();
}

#[laravel::test]
fn allowed_samples_are_not_blocked() {
    for sample in ALLOWED_SAMPLES {
        assert!(!safe_http::is_blocked(ip(sample)), "{sample} must be allowed");
    }
}

#[laravel::test(app = default_app)]
async fn a_name_that_resolves_to_a_private_address_is_refused(_app: Application) {
    let http = client::fake();

    let error = expect_error(safe_http::get("http://localhost/").await);
    assert_eq!(error, SafeHttpError::BlockedAddress);
    assert_eq!(error.to_string(), "The URL is not allowed.");
    assert!(!error.to_string().contains("127.0.0.1"));
    assert!(!error.to_string().contains("::1"));
    http.assert_nothing_sent();
}

#[laravel::test]
fn one_blocked_address_refuses_the_whole_host() {
    assert!(!safe_http::all_addresses_allowed(
        &[ip("93.184.216.34"), ip("10.0.0.1")],
        false
    ));
    assert!(safe_http::all_addresses_allowed(
        &[ip("93.184.216.34"), ip("8.8.8.8")],
        false
    ));
}

#[laravel::test(app = default_app)]
async fn ipv4_inside_ipv6_is_checked_by_the_ipv4_rules(_app: Application) {
    let http = client::fake();

    for sample in [
        "::ffff:127.0.0.1",
        "::ffff:169.254.169.254",
        "::ffff:0:127.0.0.1",
        "64:ff9b::10.0.0.1",
    ] {
        assert!(safe_http::is_blocked(ip(sample)), "{sample} must be blocked");

        let url = format!("http://[{sample}]/");
        let error = expect_error(safe_http::get(&url).await);
        assert_eq!(error, SafeHttpError::BlockedAddress, "{url}");
        http.assert_nothing_sent();
    }

    for sample in [
        "::ffff:93.184.216.34",
        "::ffff:8.8.8.8",
        "::ffff:0:93.184.216.34",
        "64:ff9b::8.8.8.8",
    ] {
        assert!(!safe_http::is_blocked(ip(sample)), "{sample} must be allowed");
    }
}

#[laravel::test(app = default_app)]
async fn non_canonical_ipv4_host_forms_are_refused(_app: Application) {
    let http = client::fake();

    for url in [
        "http://2130706433/",
        "http://0x7f000001/",
        "http://0177.0.0.1/",
        "http://127.1/",
    ] {
        let error = expect_error(safe_http::get(url).await);
        assert_eq!(error, SafeHttpError::BlockedAddress, "{url}");
        http.assert_nothing_sent();
    }
}

#[laravel::test(app = default_app)]
async fn only_http_and_https_urls_are_accepted(_app: Application) {
    let http = client::fake();

    for url in ["ftp://93.184.216.34/", "file:///etc/passwd", "mailto:ada@example.com"] {
        let error = expect_error(safe_http::get(url).await);
        assert_eq!(error, SafeHttpError::SchemeNotAllowed, "{url}");
        http.assert_nothing_sent();
    }
}

#[laravel::test(app = default_app)]
async fn invalid_urls_are_refused(_app: Application) {
    let http = client::fake();

    for url in ["not a url", "http://", "http://::1/"] {
        let error = expect_error(safe_http::get(url).await);
        assert_eq!(error, SafeHttpError::InvalidUrl, "{url}");
        http.assert_nothing_sent();
    }
}

#[laravel::test(app = production_app)]
async fn production_accepts_only_https(_app: Application) {
    let http = client::fake().with("*", 200);

    let error = expect_error(safe_http::get("http://93.184.216.34/").await);
    assert_eq!(error, SafeHttpError::HttpsRequired);
    http.assert_nothing_sent();

    expect_ok(safe_http::get("https://93.184.216.34/").await);
    http.assert_sent_count(1);

    let error = expect_error(safe_http::get("http://localhost/").await);
    assert_eq!(error, SafeHttpError::HttpsRequired);
}

#[laravel::test(app = default_app)]
async fn an_unresolvable_host_is_refused(_app: Application) {
    let http = client::fake();

    let error = expect_error(safe_http::get("http://does-not-exist.invalid/").await);
    assert_eq!(error, SafeHttpError::Unresolved);
    assert_eq!(error.to_string(), "The host of the URL could not be resolved.");
    http.assert_nothing_sent();
}

#[laravel::test(app = private_app)]
async fn redirects_are_not_followed(_app: Application) {
    let mut server = TestServer::start(|line, port, mut stream| async move {
        let path = line.split_whitespace().nth(1).unwrap_or("/");
        let status = path.strip_prefix("/r/").unwrap_or("302");
        let response = format!(
            "HTTP/1.1 {status} Redirect\r\nLocation: http://127.0.0.1:{port}/target\r\nContent-Length: 0\r\n\r\n"
        );
        write_response(&mut stream, &response).await;
    });

    for status in [301, 302, 303, 307, 308] {
        let url = server.url(&format!("/r/{status}"));
        let error = expect_error(safe_http::get(&url).await);
        assert_eq!(error, SafeHttpError::RedirectRefused, "{status}");
    }

    let lines = server.lines();
    assert_eq!(lines.len(), 5, "{lines:?}");
    for status in [301, 302, 303, 307, 308] {
        let expected = format!("GET /r/{status} HTTP/1.1");
        assert!(lines.iter().any(|line| line == &expected), "{lines:?}");
    }
    assert!(!lines.iter().any(|line| line.contains("/target")), "{lines:?}");
}

#[laravel::test(app = limit_app)]
async fn a_response_at_the_size_limit_is_accepted(_app: Application) {
    let body = "a".repeat(32);
    let server = TestServer::start(move |_line, _port, mut stream| {
        let response = format!("HTTP/1.1 200 OK\r\nContent-Length: 32\r\n\r\n{body}");
        async move { write_response(&mut stream, &response).await }
    });

    let response = expect_ok(safe_http::get(&server.url("/")).await);
    assert_eq!(response.status.as_u16(), 200);
    assert_eq!(response.body.len(), 32);
}

#[laravel::test(app = private_app)]
async fn a_non_successful_status_is_returned(_app: Application) {
    let server = TestServer::start(|_line, _port, mut stream| async move {
        write_response(
            &mut stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 7\r\n\r\nmissing",
        )
        .await;
    });

    let response = expect_ok(safe_http::get(&server.url("/")).await);
    assert_eq!(response.status.as_u16(), 404);
    assert_eq!(response.body.as_slice(), b"missing");
}

#[laravel::test(app = limit_app)]
async fn a_response_over_the_size_limit_is_refused(_app: Application) {
    let server = TestServer::start(|_line, _port, mut stream| async move {
        let response = format!("HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n{}", "a".repeat(33));
        write_response(&mut stream, &response).await;
    });

    let error = expect_error(safe_http::get(&server.url("/")).await);
    assert_eq!(error, SafeHttpError::TooLarge);
}

#[laravel::test(app = limit_app)]
async fn a_large_content_length_is_refused_before_the_body(_app: Application) {
    let server = TestServer::start(|_line, _port, mut stream| async move {
        write_response(&mut stream, "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n").await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    });

    let started = Instant::now();
    let error = expect_error(safe_http::get(&server.url("/")).await);
    let elapsed = started.elapsed();
    assert_eq!(error, SafeHttpError::TooLarge);
    assert!(elapsed < Duration::from_secs(1), "took {elapsed:?}");
}

#[laravel::test(app = limit_app)]
async fn a_slow_response_times_out(_app: Application) {
    let server = TestServer::start(|_line, _port, mut stream| async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        write_response(&mut stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
    });

    let started = Instant::now();
    let error = expect_error(safe_http::get(&server.url("/")).await);
    let elapsed = started.elapsed();
    assert_eq!(error, SafeHttpError::Timeout);
    assert!(elapsed < Duration::from_secs(4), "took {elapsed:?}");
}

#[laravel::test(app = private_app)]
async fn a_refused_connection_is_reported_without_the_address(_app: Application) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("local addr").port();
    drop(listener);

    let url = format!("http://127.0.0.1:{port}/");
    let error = expect_error(safe_http::get(&url).await);
    assert_eq!(error, SafeHttpError::Connection);
    assert_eq!(error.to_string(), "The request could not be sent.");
    assert!(!error.to_string().contains("127.0.0.1"));
}

#[laravel::test(app = limit_app)]
async fn a_slow_body_times_out_as_a_whole(_app: Application) {
    let server = TestServer::start(|_line, _port, mut stream| async move {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 31\r\n\r\n").await;
        let _ = stream.flush().await;
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(6) {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if stream.write_all(b"a").await.is_err() {
                return;
            }
            let _ = stream.flush().await;
        }
    });

    let started = Instant::now();
    let error = expect_error(safe_http::get(&server.url("/")).await);
    let elapsed = started.elapsed();
    assert_eq!(error, SafeHttpError::Timeout);
    assert!(elapsed < Duration::from_secs(4), "took {elapsed:?}");
}

#[laravel::test(app = private_app)]
async fn private_addresses_are_allowed_when_the_setting_is_on(_app: Application) {
    let mut server = TestServer::start(|_line, _port, mut stream| async move {
        write_response(&mut stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
    });

    let response = expect_ok(safe_http::get(&server.url("/")).await);
    assert_eq!(response.status.as_u16(), 200);
    assert_eq!(response.body.as_slice(), b"ok");

    let lines = server.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let parts: Vec<_> = lines[0].split_whitespace().collect();
    assert_eq!(parts.first().copied(), Some("GET"), "{lines:?}");
    assert_eq!(parts.get(1).copied(), Some("/"), "{lines:?}");
}

#[laravel::test(app = private_app)]
async fn a_name_that_resolves_to_a_private_address_connects_when_allowed(_app: Application) {
    let mut server = TestServer::start(|_line, _port, mut stream| async move {
        write_response(&mut stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
    });
    let url = format!("http://localhost:{}/", server.port);

    let response = expect_ok(safe_http::get(&url).await);
    assert_eq!(response.status.as_u16(), 200);
    assert_eq!(response.body.as_slice(), b"ok");

    let lines = server.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let parts: Vec<_> = lines[0].split_whitespace().collect();
    assert_eq!(parts.first().copied(), Some("GET"), "{lines:?}");
    assert_eq!(parts.get(1).copied(), Some("/"), "{lines:?}");
}

#[laravel::test(app = default_app)]
async fn the_settings_have_their_defaults(app: Application) {
    let settings = app.config().section::<app::config::services::SafeHttp>();
    assert!(!settings.allow_private);
    assert_eq!(settings.max_response_bytes, 1_048_576);
    assert_eq!(settings.timeout, 10.seconds());
}

#[laravel::test(app = default_app)]
async fn private_addresses_are_refused_by_default(_app: Application) {
    let mut server = TestServer::start(|_line, _port, mut stream| async move {
        write_response(&mut stream, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").await;
    });

    let url = server.url("/");
    let error = expect_error(safe_http::get(&url).await);
    assert_eq!(error, SafeHttpError::BlockedAddress);
    server.assert_no_request().await;
}
