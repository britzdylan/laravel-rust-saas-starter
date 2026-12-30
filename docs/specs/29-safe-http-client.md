# #29 Add a safe HTTP client for URLs that users give

## Goal

A URL that a user gives the application cannot make the server send a request to its private network, its loopback interface or a cloud metadata service. The application sends a GET to an allowed public URL with a timeout and a response size limit. This issue adds the client only: no page and no route use it yet (#30 and #31 are the first users). Results below are the values that `app::safe_http::get` returns and the requests that a test server receives.

## User stories

There is no screen in this issue. A "test server" is a local HTTP server that the test starts on `127.0.0.1` with a port that the operating system gives it. A "fake" is `laravel::http::client::fake()`, which answers framework HTTP client requests and records them. An IP literal inside an `is_blocked` or `all_addresses_allowed` call is an `IpAddr` value.

### US1: As a user of a feature that takes my URL, my URL cannot make the server reach its private network or cloud metadata

- Good cases:
  - US1.1: `app::safe_http::get("http://93.184.216.34/hook")` runs with a fake that answers `201` with the body `hello`, and a subscription for `93.184.216.34/*`. Result: `Ok(SafeResponse)` with `status` 201 and `body` equal to the bytes `hello`. The fake recorded one request, with method GET and URL `http://93.184.216.34/hook`.
  - US1.2: `get("https://93.184.216.34/hook")` runs with a fake that answers `200`. Result: `Ok(SafeResponse)` and the fake recorded one request. The URL scheme `https` is accepted outside production.
  - US1.3: `get("http://[::ffff:93.184.216.34]/hook")` runs with a fake that answers `200` (any URL pattern). Result: `Ok(SafeResponse)` and the fake recorded one request. An IPv4 address inside an IPv6 address is checked by the IPv4 rules, and this IPv4 address is public.
  - US1.4: `all_addresses_allowed(&[93.184.216.34, 8.8.8.8], false)` runs. Result: `true`. With `allow_private` equal to `true`, `all_addresses_allowed(&[127.0.0.1], true)` is `true`. With an empty slice, it is `true`.
- Bad cases:
  - US1.5: `get` receives a URL whose host is an IPv4 or IPv6 address in one of the blocked ranges of the contract (for example `http://10.0.0.1/`, `http://169.254.169.254/latest/meta-data/`, `http://[fd00:ec2::254]/`), while `SAFE_HTTP_ALLOW_PRIVATE` is false. Result: `Err(SafeHttpError::BlockedAddress)`. The fake recorded no request. `error.to_string()` is `The URL is not allowed.` and contains no part of the address.
  - US1.6: `is_blocked` receives each sample address of the blocked range tables in the contract. Result: `true` for every sample. For each allowed sample address in the contract, it is `false`.
  - US1.7: `get("http://localhost/")` runs while `SAFE_HTTP_ALLOW_PRIVATE` is false, with a fake. Result: `Err(SafeHttpError::BlockedAddress)`. The fake recorded no request. `error.to_string()` does not contain `127.0.0.1` and does not contain `::1`.
  - US1.8: A host name resolves to several addresses and one of them is blocked: `all_addresses_allowed(&[93.184.216.34, 10.0.0.1], false)`. Result: `false`. One blocked address refuses the whole host.
  - US1.9: `get` receives `http://[::ffff:127.0.0.1]/`, `http://[::ffff:169.254.169.254]/` or `http://[::ffff:0:127.0.0.1]/` while `SAFE_HTTP_ALLOW_PRIVATE` is false. Result: `Err(SafeHttpError::BlockedAddress)` and the fake recorded no request. An IPv4 address inside an IPv6 address is checked by the IPv4 rules.
  - US1.10: `get` receives `http://2130706433/`, `http://0x7f000001/`, `http://0177.0.0.1/` or `http://127.1/` while `SAFE_HTTP_ALLOW_PRIVATE` is false. Result: `Err(SafeHttpError::BlockedAddress)` and the fake recorded no request. All four URLs parse to the host `127.0.0.1`.
  - US1.11: `get` receives a URL whose scheme is not `http` or `https`, such as `ftp://93.184.216.34/`, `file:///etc/passwd` or `mailto:ada@example.com`. Result: `Err(SafeHttpError::SchemeNotAllowed)` and the fake recorded no request.
  - US1.12: `get` receives `not a url`, `http://` or `http://::1/`. Result: `Err(SafeHttpError::InvalidUrl)` and the fake recorded no request.
  - US1.13: `APP_ENV` is `production` and `SAFE_HTTP_ALLOW_PRIVATE` is true. `get("http://93.184.216.34/")` runs with a fake. Result: `Err(SafeHttpError::HttpsRequired)` and the fake recorded no request. In the same application, `get("https://93.184.216.34/")` with a fake that answers `200` returns `Ok(SafeResponse)`.
  - US1.14: `get("http://does-not-exist.invalid/")` runs with a fake. Result: `Err(SafeHttpError::Unresolved)` and the fake recorded no request. `error.to_string()` is `The host of the URL could not be resolved.`.
  - US1.15: `SAFE_HTTP_ALLOW_PRIVATE` is true and a test server answers `/r/302` with status `302` and a `Location` header that points to `/target` on the same server. The test repeats this for the statuses 301, 302, 303, 307 and 308. `get` requests `/r/<status>` with `http://127.0.0.1:<port>/r/<status>`. Result: `Err(SafeHttpError::RedirectRefused)` for every status. The server receives no request for `/target`. No other host receives a request.

### US2: As a user, a slow or large response stops, so my URL cannot hold the server

- Good cases:
  - US2.1: `SAFE_HTTP_ALLOW_PRIVATE` is true and `SAFE_HTTP_MAX_RESPONSE_BYTES` is 32. The test server answers `200` with a body of exactly 32 bytes and `Content-Length: 32`. Result: `Ok(SafeResponse)` with `status` 200 and `body` of 32 bytes.
  - US2.2: The test server answers `404` with the body `missing`. Result: `Ok(SafeResponse)` with `status` 404 and `body` equal to the bytes `missing`. A 4xx or 5xx status is a result, not an error.
- Bad cases:
  - US2.3: `SAFE_HTTP_ALLOW_PRIVATE` is true and `SAFE_HTTP_MAX_RESPONSE_BYTES` is 32. The test server sends 33 bytes of body without a `Content-Length` header, then closes the connection. Result: `Err(SafeHttpError::TooLarge)`.
  - US2.4: The test server sends `200` with `Content-Length: 100` and then sends no body. The limit is 32 and the timeout is 1 second. Result: `Err(SafeHttpError::TooLarge)`. The error comes from the header, so it is not `Timeout`.
  - US2.5: `SAFE_HTTP_ALLOW_PRIVATE` is true and `SAFE_HTTP_TIMEOUT` is 1. The test server accepts the connection and sends no response for 5 seconds. Result: `Err(SafeHttpError::Timeout)` in less than 4 seconds.
  - US2.6: `SAFE_HTTP_ALLOW_PRIVATE` is true. `get("http://127.0.0.1:<port>/")` uses a port on which a listener was bound and then dropped. Result: `Err(SafeHttpError::Connection)`. `error.to_string()` is `The request could not be sent.` and does not contain `127.0.0.1`.
  - US2.7: `SAFE_HTTP_ALLOW_PRIVATE` is true, `SAFE_HTTP_TIMEOUT` is 1 and `SAFE_HTTP_MAX_RESPONSE_BYTES` is 32. The test server sends `200` with `Content-Length: 31`, then sends one body byte every 200 milliseconds for 6 seconds. Result: `Err(SafeHttpError::Timeout)` in less than 4 seconds. The timeout covers the whole call, not only the wait for the next byte.

### US3: As a developer on my machine, I can permit private addresses for local development, and the address never shows in an error

- Good cases:
  - US3.1: `SAFE_HTTP_ALLOW_PRIVATE` is true. A test server answers `200` with the body `ok`. `get("http://127.0.0.1:<port>/")` runs. Result: `Ok(SafeResponse)` with `status` 200 and `body` equal to the bytes `ok`. The server received one GET request.
  - US3.2: `SAFE_HTTP_ALLOW_PRIVATE` is true. A test server listens on `127.0.0.1:<port>` and answers `200` with the body `ok`. `get("http://localhost:<port>/")` runs. Result: `Ok(SafeResponse)` with `status` 200 and `body` equal to the bytes `ok`. The server received one request. The host name is looked up one time, and the connection goes to the checked address.
  - US3.3: A fresh test application reads its `SafeHttp` settings. Result: `allow_private` is `false`, `max_response_bytes` is `1048576`, and `timeout` equals `10.seconds()`.
- Bad cases:
  - US3.4: `SAFE_HTTP_ALLOW_PRIVATE` is false. A test server listens on `127.0.0.1:<port>`. `get("http://127.0.0.1:<port>/")` runs. Result: `Err(SafeHttpError::BlockedAddress)`. The server receives no connection in 200 milliseconds.
  - US3.5: `SAFE_HTTP_ALLOW_PRIVATE` is true and `APP_ENV` is `production`. The result is the same as US1.13: `http` gives `HttpsRequired`.
  - US3.6: The error of a blocked name does not show the address. This is US1.7.

## Packages

### Requirements

1. Accept only `http` and `https`; in production accept only `https`.
2. Resolve the host name one time, check every address against the blocked ranges (IPv4, IPv6, IPv4 inside IPv6), and connect to a checked address.
3. Follow no redirects (`configure_transport` with `redirect(Policy::none())`).
4. Set a timeout and a response size limit.
5. Let a setting permit private addresses for local development.
6. Send through the framework HTTP client, so `configure_transport`, `.timeout`, streaming bodies and `client::fake()` work.
7. There is no new screen part, so no shadcn/ui or npm package is needed.

Looked in the installed Laravel for Rust 0.7.0 docs (`http-client.md`, `configuration.md`, `testing.md`), the source of `laravel-rust-client` 0.7.0 (`src/http/client/service.rs`, `pending.rs`), `reqwest` 0.13.5 (`ClientBuilder::redirect`, `resolve_to_addrs`, `dns_resolver`, `no_proxy`, `dns::Resolve`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/config/`, `src/http/`, and the source of each candidate below. Searched crates.io with `cargo search ssrf`, `cargo search 'safe url'` and `cargo search 'url filter'`.

| Candidate | Requirements 1, 2, 5 | Requirement 3 | Requirement 4 | Requirement 6 | Eligibility, license and release | Work left |
| --- | --- | --- | --- | --- | --- | --- |
| Installed `laravel-rust` 0.7.0 HTTP client [`laravel::http::client`] | Not met: no scheme rule, no address check, no production rule, no setting. It supplies `configure_transport`, `resolve_to_addrs`, `dns_resolver`, connection reuse and a one-time lookup design. | Met: `configure_transport(\|t\| t.redirect(Policy::none()))` and per-request transport. | Partly: `.timeout` exists. No body size cap; `stream()` and `chunks()` let us count bytes. | Met. Also supplies logging and `client::fake()`. | Installed. Framework version check: 0.7.0 is installed and is the latest on crates.io (2026-12-27). | About half the module: range table, scheme and production rules, resolution and pinning wiring, body cap, error type, settings and tests. This is 20% or more. |
| [`ssrf-guard` 0.1.0](https://crates.io/crates/ssrf-guard) | Met: a complete fetcher with range checks, pinning, `PolicyBuilder::allow` and a resolver. | Not met: it follows redirects by hand (3 by default), not `Policy::none()`. | Met: timeout and `max_body`. | Not met: it builds its own `reqwest` client, so the framework's `client::fake()`, hooks and `configure_transport` do not apply. | MIT OR Apache-2.0, released 2026-10-31. Eligible as a crate. | Using it with the framework client means writing the client ourselves; using it instead breaks requirement 6 and the issue's redirect instruction. More than 20% or a broken requirement. |
| [`reqwest-ssrf-guard` 0.3.0](https://crates.io/crates/reqwest-ssrf-guard) | Partly: an ACL resolver and `validate_url`; no production scheme rule and no setting of ours. | Not met: it validates redirect hops and follows them; we must not follow redirects. | Partly: timeout is reqwest's; no body cap. | Not met: a `reqwest` resolver/ACL and `reqwest-middleware` client bypass the framework's client and fake. | MIT, released 2026-12-09. Eligible as a crate. | More than 20%: we still write the request, cap, errors, settings and tests; and requirement 6 fails. |
| [`url_jail` 0.3.1](https://crates.io/crates/url_jail) | Partly: URL validation and IP policy, with its own DNS resolver (`hickory-resolver`). | Not met: redirect chain validation only with `fetch`; no request policy of ours. | Not met. | Not met: it returns a validated address for a caller's `reqwest` client; no framework client integration. | MIT OR Apache-2.0, released 2026-12-03. Eligible as a crate. | About 60%: we still write the resolution wiring, pinning, request, body cap, errors, settings and tests, and add a second DNS stack. More than 20%. |
| [`jeffersongoncalves-laravel-rust-ssrf-guard` 0.2.0](https://crates.io/crates/jeffersongoncalves-laravel-rust-ssrf-guard) | Partly: a complete fetcher with settings and ranges. | Not met: it follows redirects and checks each hop. | Met. | Not met: it uses `reqwest` directly. | MIT, but its manifest requires `laravel-rust` 0.2.0, not 0.7. Ineligible. | Not counted. |

**Decision: build the feature in `src/safe_http.rs` on the framework HTTP client. Add no Cargo or npm package.** The framework supplies the transport hooks (`configure_transport`, `resolve_to_addrs`, `redirect(Policy::none())`, `no_proxy`), per-request timeout, streamed body reading and the test fake. The address ranges, scheme and production rules, one-time resolution and pinning wiring, size cap, error type, settings and tests are ours; that is more than 20% of the feature, so the skill says build. No new screen part exists.

## Backend tasks

- [ ] Add `src/safe_http.rs`, and `pub mod safe_http;` in `src/lib.rs`, with exactly these public items:
  - `pub struct SafeResponse { pub status: StatusCode, pub body: Vec<u8> }`, where `StatusCode` is `laravel::http::StatusCode`.
  - `pub enum SafeHttpError { InvalidUrl, SchemeNotAllowed, HttpsRequired, BlockedAddress, Unresolved, RedirectRefused, TooLarge, Timeout, Connection }` with `#[derive(Debug, Clone, Copy, PartialEq, Eq)]`, `impl std::fmt::Display` and `impl std::error::Error`. Use the exact text of the contract. No variant stores an address, a host or a source error. Do not use `lang::get!`.
  - `pub fn is_blocked(ip: IpAddr) -> bool` and `pub fn all_addresses_allowed(addrs: &[IpAddr], allow_private: bool) -> bool`.
  - `pub async fn get(url: &str) -> Result<SafeResponse, SafeHttpError>`.
- [ ] In `get`, apply the contract steps in this order: parse the URL; check the scheme and the production rule; require a host; get the addresses (an IP literal needs no lookup; a domain name uses `tokio::net::lookup_host((name, port))` exactly one time, with `port = url.port_or_known_default()`); check every address with `all_addresses_allowed` unless `allow_private`; then send the request. Put the whole of steps 2 to 7 under one limit of `settings.timeout` (`tokio::time::timeout` or `laravel::task::timeout`); when it elapses, return `Timeout`. Do not rely on the request's `.timeout(..)` alone, because for a streamed response it limits only each wait for more of the body.
- [ ] Send with the framework client: `laravel::http::client::get(url.as_str())`, `.timeout(settings.timeout)`, and `.configure_transport(..)` that sets `.redirect(Policy::none())`, `.no_proxy()` and, for a domain host, `.resolve_to_addrs(url.host_str(), &checked_socket_addrs)` with the addresses from the single lookup. Use `laravel::http::client::reqwest::{redirect::Policy, Url}` and add no `reqwest` or `url` dependency to `Cargo.toml`. The transport closure must not do a lookup.
- [ ] Read the response with `.stream().await` and `chunks()` (with `laravel::stream::TryStreamExt`). Map the framework error: `client::Error::Connection(e)` with `e.is_timeout()` gives `Timeout`; other `client::Error::Connection` gives `Connection`; `client::Error::Invalid` gives `InvalidUrl`; the other variants give `Connection`. A status in 300..=399 gives `RedirectRefused` before reading the body. A `Content-Length` header larger than `max_response_bytes` gives `TooLarge` before reading the body. Sum the chunk lengths; when the sum would go over `max_response_bytes`, stop and return `TooLarge`. Do not call `ensure_successful`, so 4xx and 5xx return `Ok(SafeResponse)`.
- [ ] Implement the blocked ranges exactly as the contract tables say. `is_blocked` is true for each range; for the prefixes that carry an IPv4 address, apply the IPv4 ranges to the IPv4 address inside. `all_addresses_allowed` is `allow_private || !addrs.iter().any(|ip| is_blocked(*ip))`.
- [ ] `src/config/services.rs`: add the `Section` struct `SafeHttp` with the three fields of the contract (`SAFE_HTTP_ALLOW_PRIVATE`, `SAFE_HTTP_TIMEOUT`, `SAFE_HTTP_MAX_RESPONSE_BYTES`). Read it in `get` with `laravel::config().section::<SafeHttp>()`. Do not add a config file; the `Section` derive registers the struct.
- [ ] `.env.example`: add `SAFE_HTTP_ALLOW_PRIVATE=false`, `SAFE_HTTP_TIMEOUT=10` and `SAFE_HTTP_MAX_RESPONSE_BYTES=1048576` with a one-line comment that `SAFE_HTTP_ALLOW_PRIVATE` is for local development only. `README.md` says `.env.example` lists the settings, so no other doc changes.
- [ ] No route, middleware, limit, message code, text key, language file, migration, mail view or frontend change.

## Frontend tasks

None. No page, component or npm package changes in this issue.

## Contract

### Module API and error texts

`src/safe_http.rs`, module path `app::safe_http`:

| Item | Rule |
| --- | --- |
| `SafeResponse` | `pub status: StatusCode`, `pub body: Vec<u8>`. Both public. No other fields. |
| `SafeHttpError` | Unit variants `InvalidUrl`, `SchemeNotAllowed`, `HttpsRequired`, `BlockedAddress`, `Unresolved`, `RedirectRefused`, `TooLarge`, `Timeout`, `Connection`. Derives `Debug, Clone, Copy, PartialEq, Eq`. Implements `Display` and `std::error::Error`. |
| `is_blocked(ip: IpAddr) -> bool` | `true` when `ip` is in a blocked range. |
| `all_addresses_allowed(addrs: &[IpAddr], allow_private: bool) -> bool` | `true` when `allow_private` is `true` or no address is blocked. An empty slice gives `true`. |
| `get(url: &str) -> Result<SafeResponse, SafeHttpError>` | Does the steps below and returns the response or the error. |

`Display` text of each variant, exactly:

| Variant | `Display` |
| --- | --- |
| `InvalidUrl` | `The URL is not valid.` |
| `SchemeNotAllowed` | `The URL must use http or https.` |
| `HttpsRequired` | `The URL must use https.` |
| `BlockedAddress` | `The URL is not allowed.` |
| `Unresolved` | `The host of the URL could not be resolved.` |
| `RedirectRefused` | `The URL redirected, and redirects are not followed.` |
| `TooLarge` | `The response was too large.` |
| `Timeout` | `The request timed out.` |
| `Connection` | `The request could not be sent.` |

No error text contains the host name, a resolved address or a port. These texts are not API message codes and no page shows them in this issue.

### Settings

`src/config/services.rs`:

| Field | Env | Attribute and type | Default | Meaning |
| --- | --- | --- | --- | --- |
| `allow_private` | `SAFE_HTTP_ALLOW_PRIVATE` | `#[env("SAFE_HTTP_ALLOW_PRIVATE", default = false)] pub allow_private: bool` | `false` | When true, skip the address range check. Local development only. |
| `timeout` | `SAFE_HTTP_TIMEOUT` | `#[env("SAFE_HTTP_TIMEOUT", seconds, default = 10)] pub timeout: ExactDuration` | 10 seconds | Limit for the whole call: the lookup, connect, response head and the reading of the body. Also passed to the request's `.timeout(..)`. |
| `max_response_bytes` | `SAFE_HTTP_MAX_RESPONSE_BYTES` | `#[env("SAFE_HTTP_MAX_RESPONSE_BYTES", default = 1_048_576)] pub max_response_bytes: u64` | 1048576 | Largest body in bytes that `get` accepts. A body of exactly this size is accepted. |

### Steps of `get`

A limit of `settings.timeout` covers steps 2 to 7 as one call: the lookup, the connect, the response head and the reading of the body. When the limit elapses, `get` gives `Timeout`. With the framework client's `stream()`, the request's own `.timeout(..)` limits only each wait for more of the body, so the whole-call limit is required as well (use `tokio::time::timeout` or `laravel::task::timeout`).

1. Parse `url` as a URL (`laravel::http::client::reqwest::Url`). A parse error gives `InvalidUrl`.
2. Scheme: `http` or `https`. Any other scheme gives `SchemeNotAllowed`. This check runs before any other check. Then, when `laravel::config().app.env.is_production()` and the scheme is `http`, give `HttpsRequired`. (`APP_ENV` unset means production in Laravel for Rust, so an unset `APP_ENV` also gives `HttpsRequired` for `http`.)
3. Host: the URL must have a host. A URL without a host gives `InvalidUrl`. The port is `url.port_or_known_default()`.
4. Addresses:
   - Host is an IPv4 or IPv6 literal: the address list has that one address with the port. No lookup.
   - Host is a domain name: call `tokio::net::lookup_host((name, port))` one time and collect every returned `SocketAddr`. A lookup error or an empty result gives `Unresolved`.
5. Address check: when `allow_private` is false, check every address of the list with `is_blocked`. One blocked address gives `BlockedAddress` and the request is not sent. No second lookup happens.
6. Send: `laravel::http::client::get(url.as_str()).timeout(timeout)` with a per-request `configure_transport` that sets `redirect(Policy::none())` and `no_proxy()`, and for a domain host also `resolve_to_addrs(url.host_str(), &checked_socket_addrs)` with the addresses of step 4. Do not call `ensure_successful`.
7. Result:
   - Framework `Error::Connection(e)` with `e.is_timeout()` gives `Timeout`.
   - Other framework `Error::Connection` gives `Connection`.
   - Framework `Error::Invalid` gives `InvalidUrl`.
   - Framework `Error::Decode` or `Error::Status` gives `Connection`.
   - Status 300..=399 gives `RedirectRefused`; do not read the body.
   - A `Content-Length` header that parses to a number greater than `max_response_bytes` gives `TooLarge` before reading the body.
   - Read chunks with `stream()` and `chunks()`. When the total would exceed `max_response_bytes`, stop and give `TooLarge`.
   - Otherwise return `SafeResponse { status, body }` for every status outside 300..=399, including 4xx and 5xx.

### Blocked ranges

An address is blocked when it matches any row. The lists follow the IANA special-purpose address registries. Ports are not restricted.

IPv4:

| Range | Use | Sample addresses (blocked) |
| --- | --- | --- |
| `0.0.0.0/8` | this network | `0.0.0.0`, `0.1.2.3` |
| `10.0.0.0/8` | private | `10.0.0.1`, `10.255.255.255` |
| `100.64.0.0/10` | shared address space (CGNAT); includes Alibaba metadata `100.100.100.200` | `100.64.0.1`, `100.100.100.200` |
| `127.0.0.0/8` | loopback | `127.0.0.1`, `127.255.255.254` |
| `169.254.0.0/16` | link-local; includes cloud metadata `169.254.169.254` | `169.254.0.1`, `169.254.169.254` |
| `172.16.0.0/12` | private | `172.16.0.1`, `172.31.255.255` |
| `192.0.0.0/24` | IETF protocol assignments; includes Oracle metadata `192.0.0.192` | `192.0.0.1`, `192.0.0.192` |
| `192.0.2.0/24` | documentation | `192.0.2.1` |
| `192.88.99.0/24` | 6to4 relay anycast (deprecated) | `192.88.99.1` |
| `192.168.0.0/16` | private | `192.168.1.1` |
| `198.18.0.0/15` | benchmarking | `198.18.0.1`, `198.19.255.255` |
| `198.51.100.0/24` | documentation | `198.51.100.1` |
| `203.0.113.0/24` | documentation | `203.0.113.1` |
| `224.0.0.0/4` | multicast | `224.0.0.1` |
| `240.0.0.0/4` | reserved; includes `255.255.255.255` | `240.0.0.1`, `255.255.255.255` |

IPv6:

| Range | Use | Sample addresses (blocked) |
| --- | --- | --- |
| `::/96` | unspecified, loopback and IPv4-compatible (deprecated) | `::`, `::1`, `::127.0.0.1` |
| `::ffff:0:0/96` | IPv4-mapped: check the IPv4 address in the last 32 bits with the IPv4 table | `::ffff:127.0.0.1`, `::ffff:10.0.0.1`, `::ffff:169.254.169.254`, `::ffff:100.100.100.200`, `::ffff:192.0.0.192` |
| `::ffff:0:0:0/96` | SIIT (RFC 2765): check the IPv4 address in the last 32 bits with the IPv4 table | `::ffff:0:127.0.0.1` |
| `64:ff9b::/96` | NAT64 well-known prefix: check the IPv4 address in the last 32 bits with the IPv4 table | `64:ff9b::10.0.0.1`, `64:ff9b::169.254.169.254` |
| `64:ff9b:1::/48` | local-use NAT64 | `64:ff9b:1::1` |
| `100::/64` | discard-only | `100::1` |
| `2001::/32` | Teredo | `2001::1` |
| `2001:2::/48` | benchmarking | `2001:2::1` |
| `2001:db8::/32` | documentation | `2001:db8::1` |
| `2002::/16` | 6to4 | `2002::1`, `2002:c0a8:101::1` |
| `3fff::/20` | documentation | `3fff::1` |
| `5f00::/16` | SRv6 segment IDs | `5f00::1` |
| `fc00::/7` | unique local; includes AWS IPv6 metadata `fd00:ec2::254` | `fc00::1`, `fd00:ec2::254` |
| `fe80::/10` | link-local | `fe80::1` |
| `fec0::/10` | site-local (deprecated) | `fec0::1` |
| `ff00::/8` | multicast | `ff02::1` |

Allowed samples (`is_blocked` is `false`): `93.184.216.34`, `8.8.8.8`, `1.1.1.1`, `2606:4700:4700::1111`, `2001:4860:4860::8888`, `::ffff:93.184.216.34`, `::ffff:8.8.8.8`, `::ffff:0:93.184.216.34`, `64:ff9b::8.8.8.8`.

URL host text for a blocked address test: an IPv4 address is `http://<address>/`; an IPv6 address is `http://[<address>]/` (for example `http://[::ffff:127.0.0.1]/`).

### Routes, request fields, page props, message codes and text keys

No change. No route, request field, page prop, message code, translation text or language file is added or changed in this issue.

## Test plan

All tests are unit tests in the new file `tests/unit/safe_http.rs`; add `mod safe_http;` to `tests/unit/main.rs`. No functional or browser test can reach the client, because no route or page uses it in this issue; #30 and #31 add the first routes. That is the reason for the unit tests.

Test rules:

- Use `#[laravel::test(app = <factory>)]` or `#[laravel::test]` with `app: Application` as in `tests/unit/team_policy.rs`. Build each factory from `app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_envs([..]).create()` and do not call `refresh_database()`, so these tests do not need Postgres. `for_testing` sets `APP_ENV=testing` and the in-memory fallbacks; `with_envs` adds or replaces the `SAFE_HTTP_*` values (and sets `APP_ENV=production` in `production_app`).
- Factories: `default_app` (`SAFE_HTTP_ALLOW_PRIVATE` unset), `private_app` (`SAFE_HTTP_ALLOW_PRIVATE=true`), `limit_app` (`SAFE_HTTP_ALLOW_PRIVATE=true`, `SAFE_HTTP_TIMEOUT=1`, `SAFE_HTTP_MAX_RESPONSE_BYTES=32`), `production_app` (`APP_ENV=production`, `SAFE_HTTP_ALLOW_PRIVATE=true`).
- Fakes: use `let http = client::fake()` (from `laravel::testing::prelude::*`) for tests that expect `Ok`, `BlockedAddress`, `SchemeNotAllowed`, `InvalidUrl`, `HttpsRequired`, `Unresolved`, and for "no request sent" assertions. A fake does not build the transport, so the redirect test and the local server tests must not use a fake.
- Local test server: `tokio::net::TcpListener::bind("127.0.0.1:0")` in a spawned task that accepts connections in a loop until the test drops it. For each connection, read the request head, send the fixed HTTP/1.1 response from the case, and record each request line in a `Vec` behind a `tokio::sync::mpsc` or `Arc<Mutex<..>>` that the test reads after the call. Close the connection after the response or after the stated bytes. Ignore write errors when the client closed the connection.
- For "no request reaches the server" (US1.15, US3.4), wait up to 200 milliseconds on the server's request channel and assert that it is empty or times out.
- Each test must finish in under 5 seconds.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1, US1.2 | None: no route uses the client in this issue | None | `public_ipv4_url_is_sent_and_its_status_and_body_are_returned`: fake with `.with("93.184.216.34/*", client::response().status(201).body("hello"))`; `get("http://93.184.216.34/hook")` gives `Ok` with `status == 201` and `body == b"hello"`; `http.assert_sent_count(1)`; `http.assert_sent(\|r\| r.method() == Method::GET && r.url() == "http://93.184.216.34/hook")`. Then `get("https://93.184.216.34/hook")` gives `Ok` and the fake recorded 2 requests. |
| US1.3 | None | None | `public_ipv4_mapped_ipv6_url_is_allowed`: fake with `.with("*", 200)`; `get("http://[::ffff:93.184.216.34]/hook")` gives `Ok` and `http.assert_sent_count(1)`. |
| US1.4 | None | None | `all_addresses_allowed_is_true_for_public_lists_or_when_private_is_allowed`: the four calls of US1.4. |
| US1.5 | None | None | `each_blocked_ipv4_range_is_refused` and `each_blocked_ipv6_range_is_refused`: loop over every sample address in the two blocked tables; assert `is_blocked(sample)` is `true`; with a fake, `get("http://<host>/")` gives `Err(SafeHttpError::BlockedAddress)`, its `to_string()` equals `The URL is not allowed.` and does not contain the sample text; `http.assert_nothing_sent()` after each call. Include the cloud metadata URLs `http://169.254.169.254/latest/meta-data/` and `http://[fd00:ec2::254]/`. |
| US1.6 | None | None | `allowed_samples_are_not_blocked`: loop over every allowed sample and assert `is_blocked(sample)` is `false`. |
| US1.7 | None | None | `a_name_that_resolves_to_a_private_address_is_refused`: fake; `get("http://localhost/")` gives `Err(SafeHttpError::BlockedAddress)`; `http.assert_nothing_sent()`; the error text does not contain `127.0.0.1` and does not contain `::1`; `error.to_string()` equals `The URL is not allowed.`. |
| US1.8 | None | None | `one_blocked_address_refuses_the_whole_host`: `all_addresses_allowed(&[93.184.216.34, 10.0.0.1], false)` is `false`; `all_addresses_allowed(&[93.184.216.34, 8.8.8.8], false)` is `true`. |
| US1.9 | None | None | `ipv4_inside_ipv6_is_checked_by_the_ipv4_rules`: loop over `::ffff:127.0.0.1`, `::ffff:169.254.169.254`, `::ffff:0:127.0.0.1`, `64:ff9b::10.0.0.1`: `is_blocked` is `true`, `get("http://[<address>]/")` with a fake gives `BlockedAddress`, and `http.assert_nothing_sent()`. Loop over `::ffff:93.184.216.34`, `::ffff:8.8.8.8`, `::ffff:0:93.184.216.34`, `64:ff9b::8.8.8.8`: `is_blocked` is `false`. |
| US1.10 | None | None | `non_canonical_ipv4_host_forms_are_refused`: for each of `http://2130706433/`, `http://0x7f000001/`, `http://0177.0.0.1/`, `http://127.1/`, with a fake, `get` gives `Err(SafeHttpError::BlockedAddress)` and `http.assert_nothing_sent()`. |
| US1.11 | None | None | `only_http_and_https_urls_are_accepted`: for each of `ftp://93.184.216.34/`, `file:///etc/passwd`, `mailto:ada@example.com`, with a fake, `get` gives `Err(SafeHttpError::SchemeNotAllowed)` and `http.assert_nothing_sent()`. |
| US1.12 | None | None | `invalid_urls_are_refused`: for each of `not a url`, `http://`, `http://::1/`, with a fake, `get` gives `Err(SafeHttpError::InvalidUrl)` and `http.assert_nothing_sent()`. |
| US1.13, US3.5 | None | None | `production_accepts_only_https`: with `production_app` and a fake that answers `200` for `*`: `get("http://93.184.216.34/")` gives `Err(SafeHttpError::HttpsRequired)` and `http.assert_nothing_sent()`. Then `get("https://93.184.216.34/")` gives `Ok` and `http.assert_sent_count(1)`. Also with `production_app`, `get("http://localhost/")` gives `HttpsRequired`. |
| US1.14 | None | None | `an_unresolvable_host_is_refused`: fake; `get("http://does-not-exist.invalid/")` gives `Err(SafeHttpError::Unresolved)`; `error.to_string()` equals `The host of the URL could not be resolved.`; `http.assert_nothing_sent()`. |
| US1.15 | None | None | `redirects_are_not_followed`: with `private_app`, start a local test server whose response status is taken from the path `/r/<status>`, with a `Location: http://127.0.0.1:<port>/target` header and a `Content-Length: 0` header. For each status in 301, 302, 303, 307, 308, `get("http://127.0.0.1:<port>/r/<status>")` gives `Err(SafeHttpError::RedirectRefused)`. After all five calls, the recorded request lines are exactly the five `/r/<status>` requests; `/target` is not among them. |
| US2.1 | None | None | `a_response_at_the_size_limit_is_accepted`: with `limit_app`, the test server answers `200` with `Content-Length: 32` and a body of 32 `a` bytes; `get` gives `Ok` with `status == 200` and `body.len() == 32`. |
| US2.2 | None | None | `a_non_successful_status_is_returned`: with `private_app`, the test server answers `404` with the body `missing` and `Content-Length: 7`; `get` gives `Ok` with `status == 404` and `body == b"missing"`. |
| US2.3 | None | None | `a_response_over_the_size_limit_is_refused`: with `limit_app`, the test server sends `HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n` followed by 33 bytes and closes; `get` gives `Err(SafeHttpError::TooLarge)`. |
| US2.4 | None | None | `a_large_content_length_is_refused_before_the_body`: with `limit_app`, the test server sends `HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n` and no body; `get` gives `Err(SafeHttpError::TooLarge)` in under 1 second (if the client read the body instead, it would give `Timeout`). |
| US2.5 | None | None | `a_slow_response_times_out`: with `limit_app`, the test server accepts the connection and sleeps 5 seconds before it answers; measure from before `get` to after it; `get` gives `Err(SafeHttpError::Timeout)` and the elapsed time is less than 4 seconds. |
| US2.6 | None | None | `a_refused_connection_is_reported_without_the_address`: with `private_app`, bind `TcpListener::bind("127.0.0.1:0")`, read its port, drop it; `get("http://127.0.0.1:<port>/")` gives `Err(SafeHttpError::Connection)`; `error.to_string()` equals `The request could not be sent.` and does not contain `127.0.0.1`. |
| US2.7 | None | None | `a_slow_body_times_out_as_a_whole`: with `limit_app` (timeout 1, limit 32), the test server sends `HTTP/1.1 200 OK\r\nContent-Length: 31\r\n\r\n`, then one `a` byte every 200 milliseconds for 6 seconds; measure from before `get` to after it; `get` gives `Err(SafeHttpError::Timeout)` and the elapsed time is less than 4 seconds. |
| US3.1 | None | None | `private_addresses_are_allowed_when_the_setting_is_on`: with `private_app`, the test server answers `200` with the body `ok` and `Content-Length: 2`; `get("http://127.0.0.1:<port>/")` gives `Ok` with `status == 200` and `body == b"ok"`; the recorded request is exactly one GET for `/`. |
| US3.2 | None | None | `a_name_that_resolves_to_a_private_address_connects_when_allowed`: with `private_app`, the test server listens on `127.0.0.1:<port>` and answers `200` with the body `ok`; `get("http://localhost:<port>/")` gives `Ok` with `status == 200` and `body == b"ok"`; the recorded request is exactly one GET for `/`. |
| US3.3 | None | None | `the_settings_have_their_defaults`: with `default_app`, `let settings = app.config().section::<app::config::services::SafeHttp>();`; `settings.allow_private` is `false`, `settings.max_response_bytes` is `1048576`, and `settings.timeout == 10.seconds()` (`laravel::time::ToSpan`). |
| US3.4 | None | None | `private_addresses_are_refused_by_default`: with `default_app`, start the local test server on `127.0.0.1:<port>`; `get("http://127.0.0.1:<port>/")` gives `Err(SafeHttpError::BlockedAddress)`; no request arrives at the server in 200 milliseconds. |
| US3.6 | None | None | Covered by US1.7. |

Notes for the tester:

- `client::fake()` skips building the transport, so a fake cannot show a redirect or a second lookup. US1.15 and US3.1 to US3.4 use the real local test server and `private_app` or `limit_app`.
- `localhost` in the test environment resolves to `127.0.0.1` and `::1` through `/etc/hosts`. The server in US3.2 listens on `127.0.0.1` with the port of the URL; the request reaches it through the checked address list.
- Compare `SafeResponse.status` with a number (for example `status == 200`) or with `status.as_u16()`.
- `error.to_string()` is the `Display` text of the contract. Do not assert on `Debug`.
- An IP literal in an `is_blocked` or `all_addresses_allowed` call is an `IpAddr` (`"10.0.0.1".parse().unwrap()`). The samples in brackets in the range tables are URL host text only.
- `Method` in the fake assertion is `laravel::http::Method`.

## Out of scope

- Any page, route, API endpoint, request field, message code, translation text or language file.
- POST, request bodies, request headers, authentication and reusable base URLs. #30 and #31 add the request methods they need.
- Following redirects, or returning a 3xx response as `Ok`.
- A test with a DNS answer that changes between check and connect (DNS rebinding); `resolve_to_addrs` pins the checked addresses, and US3.2 covers the pinned path.
- Blocking a non-default port, a host allow list, userinfo in the URL, or a proxy setting. `no_proxy()` disables the system proxy for this client only.
- A `From<SafeHttpError> for laravel::Error` conversion, an API message code for each error, and `redact_url()` for URLs with secrets. The first user of the errors maps them to codes.
- A readiness check entry, a log line or a metric for outbound requests.
- Requiring `https` outside `APP_ENV=production` (for example in staging).

## Open questions

None.

### Resolved decisions

1. The timeout and the size limit stay as settings with the defaults `SAFE_HTTP_TIMEOUT=10` (seconds), `SAFE_HTTP_MAX_RESPONSE_BYTES=1048576` and `SAFE_HTTP_ALLOW_PRIVATE=false`.
2. `SAFE_HTTP_ALLOW_PRIVATE=true` skips the whole address range check. It is for local development only.
3. Every 3xx status returns `Err(SafeHttpError::RedirectRefused)`.
