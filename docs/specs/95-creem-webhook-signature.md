# #95 Creem package: verify the webhook signature

## Goal

The `laravel-creem` package supplies the middleware `verify_creem_webhook(profile)` and the public signing function `sign_creem_webhook(secret, body)`. A request with a correct HMAC-SHA256 signature in `creem-signature` reaches the handler, and the handler can read the raw body again. A request with no signature gets 401. A request with an incorrect or non-hex signature gets 403. A profile with no webhook secret gets 500 and an error log with the profile name. No log contains the secret or the body.

Depends on #90 (`laravel-creem` package, configuration profiles and `CreemError` on master). #91–#94 are on master. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. The result of each case is an HTTP status, a response body, a log line or the value of the signing function that a package integration test reads. A package test application is built from `common::configure()` in `packages/laravel-creem/tests/common/mod.rs` with `.with_routing(..)` to add test routes and with `with_envs` or `with_config` to set profile secrets. A test route is a `POST` route with no `web` middleware group (use `routing.routes(..)`), and its handler returns 200 with the raw request body from `request.content()` as the response text. The tests send requests with `app.post(path).header("content-type", "application/json").header("creem-signature", ..).body(raw_body).await`. A log line is a captured JSON line from a `tracing_subscriber` layer (see Test plan).

### US1: As a Creem webhook sender, a request with a correct signature reaches the handler and the handler can read the body again

- Good cases:
  - US1.1: The `default` profile has `webhook_secret = Some("secret_default")`. The test app has `POST /creem-webhook/default` with `verify_creem_webhook("default")`. A request sends the raw body `b"{\"id\":\"evt_1\",\"eventType\":\"checkout.completed\"}"` with `creem-signature` equal to `sign_creem_webhook("secret_default", body)`. Result: HTTP 200; the response text equals the raw body exactly; the handler ran; the captured logs contain no error line.
  - US1.2: The same route receives the body `b"{\"id\": \"evt_1\", \"eventType\": \"checkout.completed\"}"` with a signature computed over those exact bytes, including both spaces. Result: HTTP 200; the response text equals the body with both spaces. A signature computed over the body without the spaces gives 403 (US2.4). The handler reads the body again through `request.content()` after the middleware read it.
- Bad cases:
  - US1.3: A middleware that consumes the body so the handler's `request.content()` returns `None` or an empty body, instead of the exact raw body, fails US1.1 and US1.2. The good cases US1.1 and US1.2 assert that the response text equals the exact raw body sent, so a handler that cannot read the body again does not pass them.

### US2: As a Creem webhook sender, a request without a valid signature is rejected and the handler does not run

- Good cases:
  - US2.1: The `default` profile has `webhook_secret = Some("secret_default")` and the route uses `verify_creem_webhook("default")`. A request sends a JSON body and no `creem-signature` header. Result: HTTP 401; the handler did not run (the response is not 200 and does not contain the body); the captured logs contain no error line (a 4xx is not reported).
  - US2.2: The same route receives a JSON body with `creem-signature` equal to the 64 lowercase hex signature of that body with a different secret, and then with a valid signature changed in one hex character. Result: HTTP 403 each time; the handler did not run; no error log line.
  - US2.3: The same route receives `creem-signature` values `"not-hex"`, `"z"` repeated 64 times, `"a"` repeated 63 times, `"A"` repeated 64 times (uppercase), and an empty header value. Result: HTTP 403 for `"not-hex"`, `"z"`×64 and `"a"`×63; HTTP 403 for `"A"`×64 (only lowercase hex is accepted); HTTP 401 for the empty header value (the header has no signature). The handler did not run in each case.
  - US2.4: The route receives the body `b"{\"id\":\"evt_1\",\"eventType\":\"checkout.completed\"}"` signed with `secret_default`, but the sent raw body has one space added between the first two keys (`b"{\"id\":\"evt_1\", \"eventType\":\"checkout.completed\"}"`), and then the body has one byte changed inside a string (`b"{\"id\":\"evt_2\",\"eventType\":\"checkout.completed\"}"`) with the original signature. Result: HTTP 403 each time; the handler did not run. Both tampered bodies are valid JSON, so the middleware reaches the signature check.
- Bad cases:
  - US2.5: A middleware that lets a request through when the signature is missing, wrong, non-hex or changed fails US2.1 to US2.4. A middleware that returns 200 with the handler ran fails those cases.
  - US2.6: A middleware that runs `request.load_input().await?` before the signature comparison returns the framework 400 for a body that is not valid JSON instead of 403. That is the contract order: a tampered body in US2.4 is valid JSON.

### US3: As an application developer, a profile without a webhook secret gets 500, logs the profile name and never logs a secret or the body

- Good cases:
  - US3.1: `CREEM_WEBHOOK_SECRET` is blank (the `default` profile has `webhook_secret = None`). The route uses `verify_creem_webhook("default")`. A request sends a JSON body containing `evt_body_sentinel` and `creem-signature: "0"` repeated 64 times. Result: HTTP 500; the handler did not run. Captured logs contain an `ERROR` line with target `laravel::errors` and message `Creem webhook secret is required but not configured for profile 'default'.`; no log line contains `evt_body_sentinel`.
  - US3.2: The `default` profile has `webhook_secret = Some("   ")`, then `Some("")`, and the `product_a` profile has `webhook_secret = Some("   ")` on a route with `verify_creem_webhook("product_a")`. Result: each request gives HTTP 500 and an error log message with the route's profile name (`default` or `product_a`); the handler did not run.
  - US3.3: A route uses `verify_creem_webhook("missing")`, and `CreemConfig.profiles` has no `missing` profile. Result: HTTP 500 and an error log message `Creem webhook secret is required but not configured for profile 'missing'.`; the handler did not run.
  - US3.4: The `default` profile has `webhook_secret = Some("secret_default_sentinel_xyz")` and the `product_a` profile has `webhook_secret = Some("secret_product_sentinel_xyz")`. The test sends (a) a correctly signed request with body `body_sentinel_xyz`, (b) a request with a wrong signature and body `body_sentinel_xyz`, and (c) a request to a profile without a secret with body `body_sentinel_xyz`. Result: the captured log lines of all three requests contain none of `secret_default_sentinel_xyz`, `secret_product_sentinel_xyz` or `body_sentinel_xyz`.
  - US3.5: The `default` profile has no webhook secret and the request has no `creem-signature` header. Result: HTTP 500 with the profile-name error log, not 401. The secret lookup runs before the header check.
- Bad cases:
  - US3.6: A missing webhook secret gives 401 or 403, or gives 500 without the profile name in the error text, or logs the secret, the signature header or the body, fails US3.1 to US3.5.

### US4: As an application developer, a route with profile `product_a` accepts only the secret of `product_a`

- Good cases:
  - US4.1: `CreemConfig` has `default` with `webhook_secret = Some("secret_default")` and `product_a` with `webhook_secret = Some("secret_product_a")`. The test app has `POST /creem-webhook/default` with `verify_creem_webhook("default")` and `POST /creem-webhook/product-a` with `verify_creem_webhook("product_a")`. A request to `/creem-webhook/product-a` signed with `secret_product_a` gives HTTP 200 and the response text equals the body. The handler ran.
  - US4.2: A request to `/creem-webhook/product-a` signed with `secret_default` gives HTTP 403. A request to `/creem-webhook/default` signed with `secret_product_a` gives HTTP 403. The handler did not run in either case.
- Bad cases:
  - US4.3: A middleware that uses the `default` secret for every profile, or falls back from `product_a` to `default`, fails US4.2.

### US5: As the test-webhook command author or an application test author, I can sign a body with the public function

- Good cases:
  - US5.1: `sign_creem_webhook("Jefe", b"what do ya want for nothing?")` returns the string `5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843` (the RFC 4231 HMAC-SHA256 test vector). The string has 64 characters, and every character is a lowercase ASCII hex digit.
  - US5.2: `sign_creem_webhook("secret", b"{}")` equals the signature for the same secret and body, and differs from `sign_creem_webhook("secret", b"{} ")` (one trailing space) and from `sign_creem_webhook("other", b"{}")` (another secret). The value is accepted by `verify_creem_webhook` in US1.1.
- Bad cases:
  - US5.3: A signing function that returns uppercase hex, a `sha256=` prefix, a timestamp prefix (`timestamp.body` signing as in `src/actions/webhooks.rs`), or signs the parsed and re-serialized JSON instead of the raw bytes fails US5.1, US5.2 or US1.2.

## Packages

### Requirements

1. The `laravel-creem` package exports a middleware `verify_creem_webhook(profile)` that reads the webhook secret of the named profile from `CreemConfig`, reads the raw request body, computes HMAC-SHA256 and compares the result in constant time with the `creem-signature` header.
2. The statuses are 401 for no signature header, 403 for a wrong signature or a non-hex value, and 500 with an error log that names the profile for a profile with no webhook secret. The handler does not run on 401, 403 or 500. A correct signature passes the raw body to the handler, and the handler can read the body again.
3. The package exports a public signing function for a body and secret, with the same signature format as the middleware. The `creem:test-webhook` command (#97) and application tests use it.
4. No log line contains the webhook secret or the request body.
5. The package uses the same `hmac` and `sha2` major versions as the root application (`hmac = "0.13"`, `sha2 = "0.11"`). It does not share the function in `src/actions/webhooks.rs`; that function signs `timestamp.body` and is different.

### Search and candidates

Looked in the installed framework's `middleware.md`, `requests.md` (`The raw body and JSON`, `Input in middleware`), `configuration.md`, `errors.md`, `logging.md`, `testing.md` and `packages.md`, and in the framework source (`laravel-rust` 0.7.0, `laravel-rust-http` 0.7.0 `Request::load_input`/`Request::content`, `laravel-rust-http-macros` `#[middleware]`, `laravel-rust-core` error reporting). Looked in root `Cargo.toml` (`hmac = "0.13"`, `sha2 = "0.11"`, `tracing = "0.1"`), `packages/laravel-creem/` source and tests, `src/actions/webhooks.rs` (`sign` uses `hmac`/`sha2` with a timestamp), and `packages/` (only `laravel-creem`). Searched crates.io with `cargo search creem`, `cargo search "webhook signature"`, `cargo search "laravel webhook"`, and `cargo info` on the candidates. This issue has no frontend, so no shadcn/ui or npm search was needed.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 plus `hmac` 0.13 and `sha2` 0.11 | Partly: the framework gives `#[middleware]`, `#[middleware]` parameters, `Section<CreemConfig>`, `Request::load_input`, `Request::content`, framework error pages, 5xx error logging and `tracing`; `hmac`/`sha2` are in the root `Cargo.toml` but not yet in the package. Not met: `verify_creem_webhook`, `sign_creem_webhook` and `CreemError::MissingWebhookSecret` do not exist. | Already installed or in the workspace. The package middleware, signing function, error variant and tests are ours. |
| Package `packages/laravel-creem` | Partly: `CreemConfig.profiles` holds `webhook_secret`, `CreemError` has the `Status` derive and manual `Debug`, and package tests have `common::configure()`. Not met: no middleware, signer or webhook error variant. | Build in the existing package. About 100% of the issue-specific code remains; more than 20%. |
| [`laravel-webhook-client` 0.6.0](https://crates.io/crates/laravel-webhook-client) | Not met: a port of spatie/laravel-webhook-client with its own stored webhook calls, routes and processors; no Creem `creem-signature` middleware, no `CreemConfig` profile secret, no `sign_creem_webhook`. | MIT, `rust-version = 1.99`, supports Laravel for Rust 0.6.0; brings storage, migrations and routes that this issue does not ask for. More than 20% remains. Build. |
| [`jeffersongoncalves-laravel-rust-webhook-signatures` 0.2.0](https://crates.io/crates/jeffersongoncalves-laravel-rust-webhook-signatures) | Not met: signatures and middleware for GitHub, Mailgun, Postmark, Resend/Svix, SendGrid and AWS SNS; no Creem raw-body hex signature or `CreemConfig` profile. | MIT, `rust-version = 1.99`; not a Creem package. More than 20% remains. Build. |
| [`philiprehberger-webhook-signature` 0.6.0](https://crates.io/crates/philiprehberger-webhook-signature) | Partly: HMAC-SHA256 signing and verification for Rust. Not met: no Laravel middleware, `CreemConfig` profile lookup, `creem-signature` header or framework statuses. | MIT, `rust-version = 1.70`. The issue requires the workspace `hmac` 0.13 / `sha2` 0.11; the integration is still ours. More than 20% remains. Build. |
| [`laravel-rust-webhooks` 0.4.0](https://crates.io/crates/laravel-rust-webhooks), [`webhooks-for-rust-laravel` 0.2.0](https://crates.io/crates/webhooks-for-rust-laravel) | Not met: Standard Webhooks / RFC 9421 formats, not this issue's raw-body lowercase hex `creem-signature`; #30 already found them ineligible or feature-mismatched. | Not used. Build. |

**Decision: build the middleware, signing function and error variant in `packages/laravel-creem` on the installed framework, and add the workspace's `hmac = "0.13"` and `sha2 = "0.11"` to the package dependencies. Add `tracing` and `tracing-subscriber` (with the `json` feature) as package dev-dependencies for the log-capture test helper. Add no external package, no frontend package and no shadcn/ui part.** Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`).

## Backend tasks

- [ ] In `packages/laravel-creem/Cargo.toml`, add `hmac = "0.13"` and `sha2 = "0.11"` under `[dependencies]` (the same versions as the root `Cargo.toml`). Keep `laravel-rust = { version = "0.7", default-features = false }`, `serde` and `serde_json` and `thiserror` unchanged. Add a `[dev-dependencies]` section with `tracing = "0.1"` and `tracing-subscriber = { version = "0.3", features = ["json"] }` for the package log-capture tests. Do not enable a framework feature and do not add `tracing` to `[dependencies]` (the middleware writes no logs itself).
- [ ] Add `packages/laravel-creem/src/webhooks.rs` and in `packages/laravel-creem/src/lib.rs` add `mod webhooks;` and `pub use webhooks::{sign_creem_webhook, verify_creem_webhook};`. Keep all existing exports and behavior.
  - Add `pub fn sign_creem_webhook(secret: &str, body: &[u8]) -> String` as the contract says: HMAC-SHA256 with the secret's UTF-8 bytes as the key and `body` as the exact message, using `hmac::{Hmac, KeyInit, Mac}` and `sha2::Sha256` as `src/actions/webhooks.rs` does; return 64 lowercase hex characters with no prefix. Do not trim `secret` or `body`. Do not call or change `src/actions/webhooks.rs::sign`.
  - Add the middleware exactly as the contract says:
    `#[middleware] pub async fn verify_creem_webhook(config: Section<CreemConfig>, mut request: Request, next: Next, profile: &'static str) -> laravel::Result<Response>`.
    Resolve the secret first; when the profile is absent or its trimmed `webhook_secret` is absent or empty, return `CreemError::MissingWebhookSecret(profile.to_owned())` (this becomes HTTP 500 and an error log with the profile name). Then read `request.header("creem-signature")`; when the header is absent or empty, return `laravel::abort(401)`. Then call `request.load_input().await?` and read `request.content()`; when `content()` is `None`, return `laravel::abort(400)`. Then verify the header and body as the contract says; when the header is not 64 lowercase hex characters or the signature does not match, return `laravel::abort(403)`. On success call `next.run(request).await` and return the response. Do not write a `tracing`/log call in the middleware; do not put the secret, the body, the signature header or any header value in an error or log.
  - Add a private helper for the strict lowercase-hex decode (`[0-9a-f]`, exactly 64 characters, 32 bytes) and compare with `Mac::verify_slice`; do not compare strings with `==`. A value that is not lowercase hex or has another length gives 403 without a signature comparison.
- [ ] In `packages/laravel-creem/src/lib.rs`, add `MissingWebhookSecret(String)` to `CreemError` with `#[error("Creem webhook secret is required but not configured for profile '{0}'.")]` and `#[status(500)]`, keep the other variants unchanged, and add the `Debug` arm `MissingWebhookSecret(profile)` that prints `MissingWebhookSecret("<profile>")` (name and profile only; never a secret). Do not change the existing `CreemError` variants, `Display` texts, statuses or `Debug` output.
- [ ] Do not edit `src/actions/webhooks.rs`, `src/routes/web.rs`, `src/app.rs`, `src/config/`, `src/lang.rs`, language files, `README.md`, `.env.example`, `.env.production.example`, `tests/translations.rs` or any file under `resources/`. Do not register a route in the application (#96 registers `POST` on `webhook_path`), do not add a command (#97), and do not add a message code or text key. Do not edit `Cargo.lock` by hand; a build may update it. Do not edit existing package tests; the tester adds the tests of the Test plan.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Routes, request fields, validation rules, page props, message codes and text keys

None in the application. This issue adds no application route, handler, request struct, validation rule, page prop, Inertia shared prop, API message code, `PAGE_TEXTS` key, language file, email or notification. Route registration for `POST` on `CreemConfig.webhook_path` is #96.

Package test routes (added by the tester with `.with_routing(|routing, _| routing.routes(|route: &mut Router| { .. }))`, not by the application):

| Method and path | Handler | Middleware |
| --- | --- | --- |
| `POST /creem-webhook/default` | Returns 200 with the raw request body from `request.content()` as the response text | `route.post("/creem-webhook/default", echo_body).middleware(verify_creem_webhook("default"))` |
| `POST /creem-webhook/product-a` | Same handler | `.middleware(verify_creem_webhook("product_a"))` |
| `POST /creem-webhook/missing` | Same handler | `.middleware(verify_creem_webhook("missing"))` |

The test handler calls `request.content()` (and can parse JSON with `request.json::<serde_json::Value>()`); a status of 200 with the exact body proves the handler ran and read the body again. The test app uses `routing.routes(..)` directly, so the routes have no `web` middleware group, no session and no CSRF check.

### Package API and middleware

| Item | Contract |
| --- | --- |
| Exports | `laravel_creem::{sign_creem_webhook, verify_creem_webhook}` in addition to the existing exports. `verify_creem_webhook` is the middleware type generated by `#[middleware]`; `verify_creem_webhook("product_a")` constructs it with the profile parameter. |
| Middleware signature | `#[middleware] pub async fn verify_creem_webhook(config: Section<CreemConfig>, mut request: Request, next: Next, profile: &'static str) -> laravel::Result<Response>`. `Section<CreemConfig>` is extracted before `request`; `profile` is the parameter after `next`, of type `&'static str` (Clone). A route passes the literal `verify_creem_webhook("product_a")`; #96 uses `verify_creem_webhook("default")` for the default route. |
| Secret lookup | `config.profiles.get(profile)`, then `webhook_secret.as_deref().map(str::trim).filter(|s| !s.is_empty())`. An absent profile, an absent secret, an empty secret or a whitespace-only secret returns `Err(CreemError::MissingWebhookSecret(profile.to_owned()))`, which the error handler turns into HTTP 500 and an `ERROR` log at target `laravel::errors` whose message is `Creem webhook secret is required but not configured for profile '<profile>'.`. The handler does not run. This check runs before the header and body checks. |
| Signature header | Header name `creem-signature` (HTTP header names are case-insensitive). Absent header or a header value of `""` returns `laravel::abort(401)`. The accepted value is exactly 64 ASCII lowercase hex characters `[0-9a-f]{64}`, which decode to 32 bytes. |
| Raw body | After the secret and header checks, call `request.load_input().await?`, then `let body = request.content().ok_or_else(|| laravel::abort(400))?;`. `content()` is the exact bytes the client sent, including spaces and newlines; it is never re-serialized. A framework input error from `load_input` (for example 413 or 400 for invalid JSON) propagates with its framework status before the signature comparison; a multipart body gives `content() == None` and 400. After `next.run(request)`, the handler can call `request.content()`, `request.parse()` or `request.json()` again because the loaded body stays on the request. |
| Verification | Compute HMAC-SHA256 of `body` with the trimmed profile secret's UTF-8 bytes as the key, compare the 32-byte digest with the 32 bytes decoded from the header using `Mac::verify_slice` (constant time). A header that is not exactly 64 lowercase hex characters, or a digest that does not match, returns `laravel::abort(403)`. A match calls `next.run(request).await`. The handler does not run on 401, 403 or 500. |
| Signing function | `pub fn sign_creem_webhook(secret: &str, body: &[u8]) -> String`. HMAC-SHA256 with key `secret.as_bytes()` and message `body` (exact bytes, no timestamp, no prefix, no trimming); returns exactly 64 lowercase hex characters. `sign_creem_webhook("Jefe", b"what do ya want for nothing?") == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"`. Uses the workspace `hmac = "0.13"` and `sha2 = "0.11"`; does not share `src/actions/webhooks.rs::sign`. |
| Error variant | `CreemError::MissingWebhookSecret(String)`: fields one `String` (the profile name), `Display` text `Creem webhook secret is required but not configured for profile '{0}'.` (for example `Creem webhook secret is required but not configured for profile 'default'.`), response status `500`, `Debug` output `MissingWebhookSecret("default")`. `CreemError` keeps `Clone, PartialEq, Eq, thiserror::Error, Status`; no derived `Debug`. No `Display` or `Debug` output contains a secret or a body. |
| Log server error | The only new log line on 500 is the framework's reported error: target `laravel::errors`, level `ERROR`, message the error's `Display` text with the profile name. The middleware writes no `tracing` call. No log line contains the webhook secret, the raw body or the signature header value. |

### Statuses and order

| Condition | Response | Handler runs | Log |
| --- | --- | --- | --- |
| Profile absent, or profile `webhook_secret` absent, empty or whitespace-only | 500 | No | One `ERROR` line at `laravel::errors`, message `Creem webhook secret is required but not configured for profile '<profile>'.`; no secret or body |
| `creem-signature` absent or empty | 401 | No | No error log (client error) |
| Body cannot be loaded by `load_input` (invalid JSON, too large, multipart) | Framework status (400/413) | No | No error log |
| `creem-signature` is not 64 lowercase hex characters, or the body changed by one byte or one space | 403 | No | No error log (client error) |
| Correct signature | 200 from the handler | Yes | No error log |

The checks run in this order: profile secret (500) → signature header (401) → load raw body → signature verify (403) → handler. A request with no secret and no signature gives 500, not 401.

### Header and body rules

| Item | Rule |
| --- | --- |
| `creem-signature` | Header name `creem-signature`; accepted value exactly `[0-9a-f]{64}` (lowercase hex of the 32-byte HMAC-SHA256 digest). No `sha256=` prefix, no uppercase hex, no timestamp inside the header. |
| Body | The exact raw request bytes. `sign_creem_webhook` and `verify_creem_webhook` use the same bytes; one added space or one changed byte gives 403. |
| Secret | The named profile's `webhook_secret`, trimmed, used as UTF-8 bytes. An absent profile or empty/whitespace secret gives 500. `sign_creem_webhook` uses its `secret` argument as given. |

### Message codes and text keys

No new message code in `src/http/codes.rs`. No new translation text or `PAGE_TEXTS` key. The only new English text is the `CreemError::MissingWebhookSecret` `Display` text `Creem webhook secret is required but not configured for profile '{0}'.` and the `Debug` form in the table above; neither is a `lang::get!` text.

## Test plan

Add `packages/laravel-creem/tests/webhook_signature.rs` (auto-discovered package integration tests; `mod common;`). Use `common::configure()` with `.with_envs([..])`, `.with_config(|config, _| { config.section_mut::<CreemConfig>().profiles.insert(..) or get_mut("default").. })` and `.with_routing(|routing, _| { routing.routes(|route: &mut Router| { .. }) })`, then `.create()` inside the test or pass the builder to `#[laravel::test(app = ..)]`. Send requests with `app.post(path).header("content-type", "application/json").body(raw_bytes)` and `.header("creem-signature", value)` (omit the header for a missing header). Assert `response.assert_status(401)` / `(403)` / `(500)` / `(200)`, and for good cases `assert_eq!(response.text(), raw_body)` or compare `response.bytes()` with the raw body bytes. Assert that a bad case is not 200 and its response text is not the handler's echo of the body. Use `sign_creem_webhook` to make valid signatures in tests.

For log assertions, add a small capture helper in `tests/common/mod.rs` (or the new test file) with a `tracing_subscriber` JSON `fmt` layer writing to `Arc<Mutex<Vec<u8>>>` and `tracing::subscriber::set_default` (the same approach as the framework's `tests/support/mod.rs` `Lines::capture`), with a `tracing::subscriber::NoSubscriber` dispatcher registered once in a `LazyLock` so disabled events are not cached. Parse each captured line as JSON; a reported error line has `target == "laravel::errors"`, `level == "ERROR"` and `fields.message` equal to the error's `Display` text. The test holds the guard until the assertions finish.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/webhook_signature.rs`: `a_valid_signature_reaches_the_handler_and_the_handler_reads_the_body_again` sets the default secret `secret_default`, adds the `/creem-webhook/default` route with `verify_creem_webhook("default")`, signs the JSON body with `sign_creem_webhook`, sends it, asserts HTTP 200 and response text equal to the exact body; captures logs and asserts no error line. | None: no page or screen in this issue. | None: the package HTTP test reaches it. |
| US1.2 | `tests/webhook_signature.rs`: `a_signature_over_the_exact_body_with_spaces_is_accepted` sends the body with spaces and its exact signature; asserts 200 and the response text keeps both spaces; sends the body with the signature of the no-space body and asserts 403. | None | None |
| US2.1 | `tests/webhook_signature.rs`: `a_missing_signature_returns_401_and_the_handler_does_not_run` sends a body with no `creem-signature` header; asserts 401, response not the handler echo, and no error log line. | None | None |
| US2.2 | `tests/webhook_signature.rs`: `a_wrong_signature_returns_403_and_the_handler_does_not_run` sends a 64-lowercase-hex signature made with another secret and then a valid signature with one hex character changed; asserts 403 each time, no handler echo and no error log. | None | None |
| US2.3 | `tests/webhook_signature.rs`: `a_non_hex_or_uppercase_signature_returns_403` sends `"not-hex"`, 64×`"z"`, 63×`"a"`, 64×`"A"` and `""`; asserts 403 for the first four and 401 for the empty header, with no handler echo. | None | None |
| US2.4 | `tests/webhook_signature.rs`: `a_one_byte_or_one_space_body_change_returns_403` signs one valid JSON body and sends (a) the body with one space added between keys and (b) the body with one byte changed inside `"evt_1"`; asserts 403 each time and no handler echo. | None | None |
| US2.6 | `tests/webhook_signature.rs`: `a_non_json_body_with_a_signature_header_returns_400` sends `not json` with a 64-lowercase-hex header; asserts 400 from `load_input` and no handler echo (documents the check order). | None | None |
| US3.1 | `tests/webhook_signature.rs`: `a_profile_without_a_webhook_secret_returns_500_and_logs_the_profile_name` uses the blank default secret, sends a body with `evt_body_sentinel` and a 64×`"0"` header, asserts 500 and no handler echo; finds an `ERROR` line at `laravel::errors` with message `Creem webhook secret is required but not configured for profile 'default'.`; asserts no line contains `evt_body_sentinel`. | None | None |
| US3.2 | `tests/webhook_signature.rs`: `a_whitespace_only_or_empty_webhook_secret_returns_500` sets the default secret to `Some("   ")` and `Some("")`, and the `product_a` secret to `Some("   ")` on the product route; asserts 500 and the matching profile name in the error log message each time. | None | None |
| US3.3 | `tests/webhook_signature.rs`: `an_unknown_profile_returns_500_with_its_name` uses `/creem-webhook/missing`; asserts 500 and the log message with `missing`. | None | None |
| US3.4 | `tests/webhook_signature.rs`: `logs_never_contain_the_secret_or_the_body` sets secret sentinels on `default` and `product_a`, sends a correct request, a wrong-signature request and a no-secret request with `body_sentinel_xyz`, captures all log lines and asserts no line contains `secret_default_sentinel_xyz`, `secret_product_sentinel_xyz` or `body_sentinel_xyz`. | None | None |
| US3.5 | `tests/webhook_signature.rs`: `the_secret_check_comes_before_the_signature_header_check` has no default secret and no `creem-signature` header; asserts 500 and the profile-name error log, not 401. | None | None |
| US4.1 / US4.2 | `tests/webhook_signature.rs`: `a_product_a_route_accepts_only_the_product_a_secret` configures `default` and `product_a` secrets and both routes; asserts `/creem-webhook/product-a` with the `product_a` signature gives 200 and the exact body, `/creem-webhook/product-a` with the `default` signature gives 403, and `/creem-webhook/default` with the `product_a` signature gives 403. | None | None |
| US5.1 / US5.2 | `tests/webhook_signature.rs`: `the_signing_function_matches_the_known_hmac_sha256_vector` asserts `sign_creem_webhook("Jefe", b"what do ya want for nothing?") == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"`, length 64 and every character in `0-9a-f`; asserts the same secret/body repeats the value and differs for a trailing space or another secret. | None | None |

No browser tests: there is no page, screen or route in the application in this issue (the route arrives in #96). No unit tests: all cases, including the known HMAC vector, are reached by the package integration tests with HTTP requests and the log-capture helper. The tests run with `cargo test` at the root and `cargo test -p laravel-creem`.

## Out of scope

- The application webhook route registration on `CreemConfig.webhook_path`, the default webhook handler, `CreemEvent`, typed events, `GrantAccess` and `RevokeAccess` (#96).
- The `creem:test-webhook` command (#97), and package README, LICENSE and PHP comparison (#98).
- The `BillingProvider` trait, fake, `E_BILLING` and `billing_enabled` (#99), and local webhook CLI work (#100, #101).
- Changing `src/actions/webhooks.rs::sign` or sharing it; its signed input is `timestamp.body` and its format is different.
- Any application handler, middleware registration in `src/app.rs`, route, rate limit, message code, page, page text, language file, email, notification, migration, database table, browser test or frontend change.
- Adding secret/body redaction to framework logs, tracing spans or metrics; this issue only ensures the middleware writes no secret/body and the new error text holds only the profile name.
- Changing the signature header format (no `sha256=` prefix, no timestamp, lowercase hex only), changing the statuses 401/403/500, or changing the error `Display` text.

## Open questions

1. **What does an empty `creem-signature` header give?** Resolved: 401, as a missing signature. The contract is unchanged; a non-empty non-hex value gives 403.
2. **What does an unknown profile name give?** Resolved: 500 with `CreemError::MissingWebhookSecret(profile)` and the profile name in the error log. The contract is unchanged.
3. **What are the public names and parameter types?** Resolved: signing function `sign_creem_webhook(secret: &str, body: &[u8]) -> String`; middleware `verify_creem_webhook(profile: &'static str)`, used as `verify_creem_webhook("product_a")`. The contract is unchanged.
