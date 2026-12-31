# #91 Creem package: add the HTTP client and the API errors

## Goal

An application can send Creem API requests through `CreemClient` with the active profile's key and base URL, receive the decoded JSON response, and get one `CreemError` for API, connection and decode failures. The error has a response status from `#[derive(Status)]` and its `Display` and `Debug` output never contains the API key or the response body.

Depends on #90 (`laravel-creem` package on master). Part of #89. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. Each case is a Rust value, an error or a captured fake HTTP request that a package test reads. Package tests build an application with `common::configure().with_envs([..]).create()` (see `packages/laravel-creem/tests/common/mod.rs`), resolve `Creem` with `app.resolve::<Creem>().await`, get the client with `creem.client()`, and run `client::fake()` and the request inside `app.scope(async move || { ... }).await`. `client::fake()` needs an application context and panics outside one. Fakes use `prevent_stray_requests()`.

### US1: As an application developer, I can send a request through `CreemClient` to the Creem API

- Good cases:
  - US1.1: The app has `CREEM_API_KEY=creem_key_123`, `CREEM_TEST_MODE=true`, `CREEM_TEST_API_URL=https://test-api.example.test/v1` and `CREEM_API_URL=https://api.example.test/v1`. A fake answers `POST https://test-api.example.test/v1/products` with `{"id":"prod_1"}`. `client.post::<serde_json::Value>("products", &[], json!({"name":"Desk lamp","price":1999}))` runs. Result: `Ok(json!({"id":"prod_1"}))`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.example.test/v1/products`, header `x-api-key: creem_key_123`, header `accept: application/json`, header `content-type: application/json`, JSON body `{"name":"Desk lamp","price":1999}`, and no `authorization` header. The key appears only in the `x-api-key` header: it is not in the URL, the query, the body or another header.
  - US1.2: The app has `CREEM_API_KEY=live_key_456`, `CREEM_TEST_MODE=false`, `CREEM_TEST_API_URL=https://test-api.example.test/v1` and `CREEM_API_URL=https://api.example.test/v1`. A fake answers `POST https://api.example.test/v1/products` with `{"id":"prod_2"}`. The same `POST` with body `{"name":"Desk"}` runs. Result: `Ok(json!({"id":"prod_2"}))`; the fake recorded exactly 1 request with URL `https://api.example.test/v1/products`, header `x-api-key: live_key_456`, header `accept: application/json`, header `content-type: application/json`, JSON body `{"name":"Desk"}`, and no `authorization` header. No request went to `test-api.example.test`.
  - US1.3: The app uses the default test URL `https://test-api.creem.io/v1`. A fake answers `GET` with `{}`. `client.get::<serde_json::Value>("products/{id}", &[("id", "../products")], &[])` runs. Result: `Ok(json!({}))`; the fake recorded exactly 1 request with URL `https://test-api.creem.io/v1/products/..%2Fproducts`. The id is one path segment (`..%2Fproducts`); it did not move to `/v1/products` or another path.
  - US1.4: The app uses the default test URL. A fake answers `GET` with `{"items":[]}`. `client.get::<serde_json::Value>("products/search", &[], &[("page_size", "10"), ("page_number", "1")])` runs. Result: `Ok(json!({"items":[]}))`; the fake recorded exactly 1 request with URL `https://test-api.creem.io/v1/products/search?page_size=10&page_number=1`.
- Bad cases:
  - US1.5: A fake answers `GET` `products` with status `200` and body `not json`. `client.get::<serde_json::Value>("products", &[], &[])` runs. Result: `Err(CreemError::Decode)`; `to_string()` is `Creem API response could not be decoded.`; the fake recorded 1 request. A `200` with valid JSON of the wrong shape for `T` gives the same error.
  - US1.6: The app has no API key (`CREEM_API_KEY` blank or unset). `creem.is_configured()` is `false`; `creem.client()` runs. Result: `Err(CreemError::MissingApiKey)`; `to_string()` is `Creem API key is required but not configured.`; no HTTP request is sent. `creem` and `CreemConfig` do not change.

### US2: As an application developer, the client retries only a `GET` after a connection error, a `429` or a `5xx`

- Good cases:
  - US2.1: The app uses the default config (`retry_times = 3`, `retry_sleep = 100 ms`, `timeout = 30 s`). A fake answers `GET` `products` with the sequence `503`, `503`, `{"ok":true}`. `client.get::<serde_json::Value>("products", &[], &[])` runs. Result: `Ok(json!({"ok":true}))`; the fake recorded exactly 3 requests.
  - US2.2: A fake answers `GET` `products` with the sequence `client::failed_connection()`, `{"ok":true}`. The `GET` runs. Result: `Ok(json!({"ok":true}))`; the fake recorded exactly 2 requests. In a second app, a fake answers with the sequence `429`, `{"ok":true}`. The `GET` runs. Result: `Ok(json!({"ok":true}))`; the fake recorded exactly 2 requests.
  - US2.3: The app sets `CreemConfig.timeout` to 10 ms and keeps `retry_sleep = 100 ms`. A fake answers `GET` `products` with the sequence `503`, `{"ok":true}`. The `GET` runs. Result: `Err(CreemError::Api)` with `status == 503`; the fake recorded exactly 1 request, because the 100 ms backoff does not fit in the 10 ms `total_timeout`, which has the same value as `timeout`.
- Bad cases:
  - US2.4: A fake answers `GET` `products/{id}` with status `404` and body `{"error":"Bad Request","message":["Product not found"],"trace_id":"trace_123"}`. The app keeps `retry_times = 3`. The `GET` runs. Result: `Err(CreemError::Api)` with the fields of US3.1; the fake recorded exactly 1 request.
  - US2.5: A fake answers `GET` `products` with status `503` and an empty body for all attempts. The `GET` runs with `retry_times = 3`. Result: `Err(CreemError::Api { status: 503, error: "Error", messages: ["Unknown error"], trace_id: None, body: None })`; the fake recorded exactly 3 requests.
  - US2.6: A fake answers `POST` `products` with status `503` and body `{"error":"Service Unavailable","message":["try later"],"trace_id":"trace_503"}`. `client.post::<serde_json::Value>("products", &[], json!({"name":"Desk"}))` runs with `retry_times = 3`. Result: `Err(CreemError::Api)` with `status == 503` and the body fields; the fake recorded exactly 1 request.
  - US2.7: A fake answers `PATCH` and `DELETE` with status `503`. `client.patch::<serde_json::Value>("products/{id}", &[("id", "prod_1")], json!({"name":"Desk"}))` runs, then `client.delete::<serde_json::Value>("products/{id}", &[("id", "prod_1")])` runs. Result: each call gives `Err(CreemError::Api)` with `status == 503`; after the `PATCH` the fake count is 1 and after the `DELETE` the fake count is 2.

### US3: As an application developer, any Creem API error becomes `CreemError::Api` with the response fields and no panic

- Good cases:
  - US3.1: A fake answers `GET` `products/{id}` with status `404` and body `{"error":"Bad Request","message":["Product not found"],"trace_id":"trace_123"}`; `retry_times = 3`. The `GET` runs. Result: `Err(CreemError::Api { status: 404, error: "Bad Request".to_owned(), messages: vec!["Product not found".to_owned()], trace_id: Some("trace_123".to_owned()), body: Some(json!({"error":"Bad Request","message":["Product not found"],"trace_id":"trace_123"})) })`. The fake recorded exactly 1 request.
  - US3.2: A fake answers `GET` `products` with status `400` and body `{"error":"Bad Request","message":"Product not found","trace_id":"trace_str"}`. The `GET` runs. Result: `Err(CreemError::Api)` with `status == 400`, `error == "Bad Request"`, `messages == vec!["Product not found".to_owned()]`, `trace_id == Some("trace_str".to_owned())`, `body == Some(json!({"error":"Bad Request","message":"Product not found","trace_id":"trace_str"}))`.
  - US3.3: A fake answers `GET` `products` with status `403` and body `{"trace_id":"trace_403","status":403,"error":"Forbidden","timestamp":1706889600000}` (no `message`). The `GET` runs. Result: `Err(CreemError::Api)` with `status == 403`, `error == "Forbidden"`, `messages == vec!["Unknown error".to_owned()]`, `trace_id == Some("trace_403".to_owned())`, `body == Some(json!({"trace_id":"trace_403","status":403,"error":"Forbidden","timestamp":1706889600000}))`.
- Bad cases:
  - US3.4: A fake answers `GET` `products` with status `400` and body `not json` (via `client::response().status(400).body("not json")`). The `GET` runs. Result: `Err(CreemError::Api)` with `status == 400`, `error == "Error"`, `messages == vec!["Unknown error".to_owned()]`, `trace_id == None`, `body == None`. It does not panic. A JSON body that is not an object, or that has no `error` and no `trace_id`, gives `error == "Error"` and `trace_id == None` with `body == Some(..)` and does not panic.

### US4: As an application developer, each error has the right response status and its `Display` and `Debug` output never contains the key or the response body

- Good cases:
  - US4.1: Each error is converted to `laravel::Error` with `let error: laravel::Error = creem_error.into();`. Result: `error.status().as_u16()` is `502` for `CreemError::Api { status: 404, error: "Bad Request".to_owned(), messages: vec![], trace_id: None, body: None }`, `CreemError::Connection` and `CreemError::Decode`; it is `500` for `CreemError::ProfileNotFound("missing".to_owned())` and `CreemError::MissingApiKey`.
  - US4.2: For each of those errors, `to_string()` is: `ProfileNotFound` → `Creem profile 'missing' not found in configuration.`; `MissingApiKey` → `Creem API key is required but not configured.`; `Api` with `status` 404 → `Creem API error with status 404.`; `Connection` → `Creem API connection failed.`; `Decode` → `Creem API response could not be decoded.`.
  - US4.3: An app has `CREEM_API_KEY=key_sentinel_xyz`. A fake answers `GET` `products` with status `404` and body `{"error":"error_sentinel","message":["message_sentinel"],"trace_id":"trace_sentinel","extra":"body_sentinel"}`. The `GET` gives `Err(CreemError::Api)`. Result: `format!("{}", error)` is `Creem API error with status 404.` and does not contain `key_sentinel_xyz`, `error_sentinel`, `message_sentinel`, `trace_sentinel` or `body_sentinel`; `format!("{:?}", error)` is `Api { status: 404 }` and does not contain those sentinels. `format!("{:?}", creem.client().expect("a configured client"))` starts with `CreemClient` and does not contain `key_sentinel_xyz`. `Display` and `Debug` of `Connection`, `Decode`, `ProfileNotFound("message_sentinel")` and `MissingApiKey` do not contain `key_sentinel_xyz` or `body_sentinel`. A non-JSON error body `body_sentinel` gives `Err(CreemError::Api)` whose `Display` and `Debug` do not contain `body_sentinel`.
- Bad cases:
  - US4.4: An error whose `Display` or `Debug` contains the API key or the response body (for example, a derived `Debug` on `CreemError::Api` that prints `body`, `messages`, `error` or `trace_id`, or a `#[error(".. {body:?}")]` text) fails US4.3. `CreemError::Connection` and `CreemError::Decode` are unit variants and carry no response body.

## Packages

### Requirements

1. A `CreemClient` type built on the installed framework's `laravel::http::client`, with `get`, `post`, `patch` and `delete`.
2. Base URL from the active profile's `test_mode`; `x-api-key` only in that header; `accept: application/json`; path ids via `url_parameters`, not `format!`.
3. Retry only `GET`, and only after `client::Error::Connection`, a `429` or a `5xx`; no retry for `POST`, `PATCH` or `DELETE`. `timeout` and `total_timeout` both use `CreemConfig.timeout`.
4. `CreemError::Api { status, error, messages, trace_id, body }`, `CreemError::Connection` and `CreemError::Decode`; API error parsing for an array, a string, a missing `message` and a non-JSON body; response status through `#[derive(Status)]` (502 for `Api`, `Connection`, `Decode`, 500 for the configuration errors).
5. Error `Display` and `Debug` do not contain the API key or the response body.
6. Package integration tests under `packages/laravel-creem/tests/` with `client::fake()` and `prevent_stray_requests()`; no test calls Creem.

### Search and candidates

Looked in the installed framework's `docs/http-client.md`, `docs/errors.md`, `docs/packages.md` and source (`laravel-rust` 0.7.0, `laravel-rust-client` 0.7.0: `client/pending.rs`, `client/sending.rs`, `client/retry.rs`, `client/error.rs`, `client/response.rs`, `client/request.rs`, `client/fake.rs`, `client/template.rs`; `laravel-rust-http` 0.7.0 `errors`; `laravel-rust-macros` 0.7.0 `src/status.rs`), root `Cargo.toml`, `packages/laravel-creem/` source and tests. Searched crates.io with `cargo search creem`, `cargo search 'creem rust'` and `cargo info laravel-creem` (only the local path package exists); npm with `npm search creem` (only the TypeScript Creem SDK and helper packages; this issue has no frontend).

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 `laravel::http::client` | Met for requests: `client::get/post/patch/delete`, `base_url`, `header`, `accept_json`, `url_parameters`, `query`, `json`, `timeout`, `total_timeout`, `retry`, `retry_when`, `ensure_successful`, `Response::json`, `client::Error::Status/Connection/Decode`, `client::fake()` with `sequence()`, `failed_connection()`, `response()`. | Already installed. Gives every HTTP primitive; the package client wrapper and error mapping are ours. |
| Installed `laravel::errors::Status` derive (`laravel-rust-http` / `laravel-rust-macros` 0.7.0) | Met: per-variant `#[status(500)]`/`#[status(502)]` on an error enum, resolved through `laravel::Error::status()`. | Already installed. No new package. |
| Existing root dependencies `serde` 1 (with `derive`) and `serde_json` 1 | Met for `Serialize`, `DeserializeOwned` and `serde_json::Value`. | Already in the root `Cargo.toml`; add them to the package's `[dependencies]`. These are not feature packages. |
| crates.io candidates | Not met: no Creem Rust crate and no HTTP client/error crate for this package; the framework already includes retry, timeout and error status. | No candidate is eligible; more than 20% remains. |

Share of work that we must write: about 100% of the issue-specific code (the `CreemClient` wrapper, request construction, retry predicate, API error parsing, error variants and statuses, tests). **Decision: build on the installed `laravel::http::client` and `#[derive(Status)]`; add `serde` and `serde_json` to the package dependencies. Add no external package, no frontend package and no shadcn/ui part.** Framework version check: `node .agents/skills/checking-framework-version/scripts/check.mjs` gave `RESULT: up-to-date` for `laravel-rust` 0.7.0.

## Backend tasks

- [ ] In `packages/laravel-creem/Cargo.toml`, add `serde = { version = "1", features = ["derive"] }` and `serde_json = "1"` under `[dependencies]`. Keep `laravel-rust = { version = "0.7", default-features = false }` and `thiserror = "2"`. Do not enable a framework feature (no `database`, `inertia`, `minijinja` or other). Do not add a README, LICENSE, `build.rs` or database table.
- [ ] Export `CreemClient` from `packages/laravel-creem/src/lib.rs` (you may split the client and error code into modules; keep the crate-root exports `Creem`, `CreemConfig`, `CreemProfile`, `CreemError`, `CreemServiceProvider`, `CreemClient`). Define `CreemClient` with private fields `config: CreemConfig` and `profile: CreemProfile`, derive `Clone`, and give it a manual `fmt::Debug` that never prints the API key or webhook secret (reuse the redacted `CreemProfile`/`CreemConfig` debug output, or print only `CreemClient`, the base URL and `test_mode`).
- [ ] Add `Creem::client(&self) -> Result<CreemClient, CreemError>`. When the active profile's `api_key` is absent or only spaces, return `Err(CreemError::MissingApiKey)`. Otherwise return `Ok(CreemClient)` with a copy of the config and the normalized active profile. It must not mutate `self`, the service singleton or `CreemConfig`.
- [ ] Implement `CreemClient::get`, `post`, `patch` and `delete` with the exact signatures and request rules of the contract:
  - Base URL `config.test_api_url` when `profile.test_mode` is `true`, else `config.api_url`; join the relative `path` to the base URL with the framework `base_url` (and keep `path` as a template, never `format!` an id into it).
  - `.header("x-api-key", api_key)` and `.accept_json()` (or `.accept("application/json")`) on every request; never `.token()`, `.basic_auth()` or an `Authorization` header; never put the key in the URL, query, body or a log.
  - `.url_parameters(url_parameters)` on every request. `get` also calls `.query(query)`. `post` and `patch` call `.json(body)`. `delete` has no body.
  - `.timeout(config.timeout)` and `.total_timeout(config.timeout)` on every request (both use the same `ExactDuration`).
  - Call `.ensure_successful()` on every request. Add `.retry(config.retry_times, config.retry_sleep)` and `.retry_when(..)` only for `GET`. The predicate returns `true` only for `client::Error::Connection(_)` or `client::Error::Status(response)` where `response.status().as_u16()` is `429` or in `500..=599`; it returns `false` for every other error and status. Do not call `.retry(..)` for `POST`, `PATCH` or `DELETE`.
- [ ] Map the client outcome to `Result<T, CreemError>`: `Ok(response)` → `response.json::<T>()` with any error mapped to `CreemError::Decode`; `Err(client::Error::Status(response))` → `CreemError::Api` parsed from `response`; `Err(client::Error::Decode(_))` → `CreemError::Decode`; `Err(client::Error::Connection(_))` and any other `client::Error` (including `Invalid`) → `CreemError::Connection`. Parse `Api` exactly as the contract says: `status = response.status().as_u16()`, `body = serde_json::from_slice::<serde_json::Value>(response.bytes()).ok()`, `error` from a JSON string field `error` or `"Error"`, `messages` from a JSON string or array field `message` or `["Unknown error"]`, `trace_id` from a JSON string field `trace_id` or `None`. Do not panic on any body shape.
- [ ] Extend `CreemError` in `packages/laravel-creem/src/lib.rs` with `Api { status: u16, error: String, messages: Vec<String>, trace_id: Option<String>, body: Option<serde_json::Value> }`, `Connection` and `Decode`. Keep `ProfileNotFound(String)` and `MissingApiKey` unchanged. Derive `Clone, PartialEq, Eq, thiserror::Error` and `laravel::errors::Status`; put `#[status(500)]` on `ProfileNotFound` and `MissingApiKey` and `#[status(502)]` on `Api`, `Connection` and `Decode`. Implement the exact `Display` texts and the manual `fmt::Debug` of the contract. Do not add other variants. Do not derive `Debug` on `CreemError`.
- [ ] Keep the existing tests in `packages/laravel-creem/tests/config.rs` and `packages/laravel-creem/tests/service.rs` passing. Do not edit any test file under `packages/laravel-creem/tests/`; the `tester` agent owns them and writes the tests from the Test plan.
- [ ] Do not change `src/app.rs`, `src/config/`, routes, middleware, rate limits, message codes, language files, `.env.example`, `.env.production.example`, `README.md`, database migrations, mail views, commands, webhook handling or any file under `resources/`. Do not add an application-level `Creem` config section, a `BillingProvider`, a route or a page. Do not edit `Cargo.lock` by hand; a build may update it.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Routes, request fields, page props, message codes and text keys

None. This issue adds no route, request field, validation rule, page prop, Inertia shared prop, message code, text key, language file, email, notification or frontend change.

### Public API and package wiring

| Item | Contract |
| --- | --- |
| Package exports | `laravel_creem::{Creem, CreemConfig, CreemProfile, CreemError, CreemServiceProvider, CreemClient}`. Existing exports keep their behavior from #90. |
| `Creem::client(&self) -> Result<CreemClient, CreemError>` | The active profile has no key (absent, empty after trimming, or whitespace-only) → `Err(CreemError::MissingApiKey)`. Otherwise → `Ok(CreemClient)` with `config` cloned from `self.config` and `profile` equal to the normalized active profile (trimmed key and secret, same `test_mode`). Does not mutate `self`, the singleton or the config. |
| `CreemClient` | Private fields `config: CreemConfig`, `profile: CreemProfile`. Derives `Clone`. Manual `fmt::Debug`: prints `CreemClient`; must not contain the API key or webhook secret (redacted `CreemProfile`/`CreemConfig` output is allowed). `Send + Sync`. No public constructor or field in this issue other than `Creem::client`. |
| `laravel-creem` dependencies | `laravel-rust = { version = "0.7", default-features = false }`, `thiserror = "2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`. No framework feature, no external HTTP or error package. |

### `CreemClient` methods

All methods are `async` and return `Result<T, CreemError>` where `T: serde::de::DeserializeOwned`. `path` is a path relative to the base URL and may contain `{name}` placeholders for `url_parameters`; a leading `/` on `path` is allowed and trimmed by the base URL join. `url_parameters` and `query` are slices of `(&str, &str)` pairs; pass `&[]` when there are none. `body` is any `serde::Serialize` value and is sent as JSON.

| Method | Signature |
| --- | --- |
| Get | `pub async fn get<T: DeserializeOwned>(&self, path: &str, url_parameters: &[(&str, &str)], query: &[(&str, &str)]) -> Result<T, CreemError>` |
| Post | `pub async fn post<T: DeserializeOwned>(&self, path: &str, url_parameters: &[(&str, &str)], body: impl Serialize) -> Result<T, CreemError>` |
| Patch | `pub async fn patch<T: DeserializeOwned>(&self, path: &str, url_parameters: &[(&str, &str)], body: impl Serialize) -> Result<T, CreemError>` |
| Delete | `pub async fn delete<T: DeserializeOwned>(&self, path: &str, url_parameters: &[(&str, &str)]) -> Result<T, CreemError>` |

### Request construction

| Item | Contract |
| --- | --- |
| Base URL | `profile.test_mode == true` → `config.test_api_url`; `profile.test_mode == false` → `config.api_url`. With the #90 defaults: test `https://test-api.creem.io/v1`, live `https://api.creem.io/v1`. The final URL is `{base_url without trailing /}/{path without leading /}` with placeholders expanded and the query appended. |
| Headers | Every request sends `x-api-key: <trimmed profile api_key>` and `accept: application/json` (`.accept_json()`). `POST` and `PATCH` send `content-type: application/json` through `.json(body)`. No `authorization`, `proxy-authorization` or `cookie` header. The key appears only in the `x-api-key` header value. |
| Path parameters | Every method passes `url_parameters` to `.url_parameters(url_parameters)`. A `{name}` placeholder takes the value for `name` from the pairs. The framework percent-encodes the value as one path segment: for path `products/{id}` with `("id", "../products")` the URL is `https://test-api.creem.io/v1/products/..%2Fproducts`. A value that is empty, `.` or `..` makes the framework return `client::Error::Invalid`, which maps to `CreemError::Connection`. Never build the path with `format!`. |
| Query | `GET` only: `.query(query)` appends the pairs in order after the path (for example `products/search` with `[("page_size","10"),("page_number","1")]` → `.../products/search?page_size=10&page_number=1`). |
| Body | `POST` and `PATCH`: `.json(body)`, which sends the serialized JSON body with `content-type: application/json`. `GET` and `DELETE` send no body. |
| Timeouts | Every request calls `.timeout(config.timeout)` and `.total_timeout(config.timeout)`. Both take the same `CreemConfig.timeout` value (`ExactDuration`, default 30 seconds). Do not add a `total_timeout` config field. `config.timeout` is the limit for one attempt and the limit for all attempts with backoff together. |
| Retries | `GET` only: `.retry(config.retry_times, config.retry_sleep)` then `.retry_when(predicate)`. `retry_times` is the maximum number of attempts (framework `PendingRequest::retry` semantics): default 3 means at most 3 requests (1 initial and 2 retries); 0 means 1 attempt. The predicate returns `true` only when the error is `client::Error::Connection(_)`, or `client::Error::Status(response)` with `response.status().as_u16()` equal to `429` or in `500..=599`; it returns `false` for `400..=499` other than `429`, `3xx`, `Decode` and `Invalid`. `POST`, `PATCH` and `DELETE` call no `.retry(..)` and make 1 attempt. |
| Success check | Every request calls `.ensure_successful()` (already set by `.retry(..)` for `GET`) so a non-2xx response becomes `client::Error::Status(response)`. |
| Fake and logging | The client uses the framework `laravel::http::client` helpers (`client::get/post/patch/delete`), so `client::fake()` intercepts requests in tests and retries run without sleeping. Do not log the key, headers, request body or response body. |

### Response and error mapping

| Condition | Result |
| --- | --- |
| `2xx` response and body decodes to `T` | `Ok(T)`. |
| `2xx` response and body does not decode to `T` (invalid JSON, empty body, wrong shape) | `Err(CreemError::Decode)`. |
| `client::Error::Status(response)` (non-2xx after the retry decision for `GET`, or after 1 attempt for `POST`/`PATCH`/`DELETE`) | `Err(CreemError::Api { .. })` parsed from `response`. |
| `client::Error::Decode(_)` | `Err(CreemError::Decode)`. |
| `client::Error::Connection(_)` or any other `client::Error` (including `Invalid`) | `Err(CreemError::Connection)`. |

### `CreemError`

| Variant | Fields | `Display` text, exact | Response status | When |
| --- | --- | --- | --- | --- |
| `ProfileNotFound` | one `String` (the requested name) | `Creem profile '{0}' not found in configuration.` | 500 | `profile(name)` for a name not in `profiles` (unchanged from #90). |
| `MissingApiKey` | none | `Creem API key is required but not configured.` | 500 | `profile(name)` for a known profile with no usable key; `with_config(profile)` with an empty or whitespace-only key; `Creem::client()` when the active profile has no usable key. |
| `Api` | `status: u16`, `error: String`, `messages: Vec<String>`, `trace_id: Option<String>`, `body: Option<serde_json::Value>` | `Creem API error with status {status}.` (for example `Creem API error with status 404.`) | 502 | A non-2xx response from a `CreemClient` method. |
| `Connection` | none | `Creem API connection failed.` | 502 | `client::Error::Connection(_)` after any `GET` retries, or any other non-`Status`/non-`Decode` `client::Error`. |
| `Decode` | none | `Creem API response could not be decoded.` | 502 | A `2xx` response whose body does not decode to `T`, or `client::Error::Decode(_)`. |

`CreemError` derives `Clone, PartialEq, Eq, thiserror::Error` and `laravel::errors::Status`, and does not derive `Debug`. Each variant has its `#[status(..)]` attribute as in the table: `ProfileNotFound` and `MissingApiKey` are `500`; `Api`, `Connection` and `Decode` are `502`. Converted with `let error: laravel::Error = creem_error.into();`, `error.status()` returns that status.

Manual `fmt::Debug` output:

| Variant | `Debug` output | Rules |
| --- | --- | --- |
| `ProfileNotFound(name)` | `ProfileNotFound("missing")` | Same as a derived tuple variant. |
| `MissingApiKey` | `MissingApiKey` | Name only. |
| `Api { status, .. }` | `Api { status: 404 }` | Prints only `status`. Never prints `error`, `messages`, `trace_id` or `body`. |
| `Connection` | `Connection` | Name only. |
| `Decode` | `Decode` | Name only. |

No `Display` or `Debug` output of `CreemError` contains the API key or any part of the response body (`body`, `error`, `messages`, `trace_id` values from the response).

### API error parsing

From the `Response` in `client::Error::Status(response)`:

- `status`: `response.status().as_u16()`.
- `body`: `serde_json::from_slice::<serde_json::Value>(response.bytes()).ok()`. `Some(value)` when the body is valid JSON, including a non-object value; `None` when the body is empty or not valid JSON.
- `error`: when `body` is an object with a JSON string `error`, that string; otherwise `"Error"`.
- `messages`: when the body object has `message` as a JSON string, a one-element vector with that string; when `message` is a JSON array, the string elements in order (non-string elements are ignored); when `message` is missing or another JSON type, `vec!["Unknown error".to_owned()]`.
- `trace_id`: when the body object has `trace_id` as a JSON string, `Some(that string)`; otherwise `None`.
- No body shape causes a panic. A non-JSON body still gives `CreemError::Api` with `status`, `error = "Error"`, `messages = ["Unknown error"]`, `trace_id = None`, `body = None`.

## Test plan

Add package integration tests under `packages/laravel-creem/tests/`: `tests/client.rs` for request construction, retries, timeouts and decode errors, and `tests/errors.rs` for API error parsing, statuses, `Display`/`Debug` and redaction. Reuse `tests/common/mod.rs` (`configure()` sets all six `CREEM_*` variables blank; each test adds the values it needs with `.with_envs([..])`). Each test creates its own application with `#[laravel::test]`, resolves `Creem` with `app.resolve::<Creem>().await`, and runs `client::fake()` and the requests inside `app.scope(async move || { ... }).await`. Every fake uses `.prevent_stray_requests()` and stays alive until its assertions. Use `http.assert_sent_count(n)` for request counts and `http.assert_sent(|request| ...)` for method, `url()`, `header(..)`/`headers()`, `data()` and the key-not-elsewhere checks. Package tests need no database, network or extra fakes. There are no browser tests because this issue has no page, route or HTTP response. There are no unit tests because the package integration tests with `client::fake()` reach every case.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/client.rs`: `test_mode_request_sends_base_url_headers_and_body` builds the app with `CREEM_API_KEY=creem_key_123`, `CREEM_TEST_MODE=true` and the two example URLs; fakes `POST https://test-api.example.test/v1/products` with `{"id":"prod_1"}`; calls `client.post::<Value>("products", &[], json!({"name":"Desk lamp","price":1999}))`; asserts the returned value, sent count 1, method `POST`, exact URL, `x-api-key: creem_key_123`, `accept: application/json`, `content-type: application/json`, decoded JSON body, no `authorization` header, and that the key is in no other header, query or URL. | None: no screen or route in this issue. | None |
| US1.2 | `tests/client.rs`: `live_mode_request_sends_base_url_headers_and_body` builds the app with `CREEM_API_KEY=live_key_456`, `CREEM_TEST_MODE=false` and the two example URLs; fakes `POST https://api.example.test/v1/products`; asserts the returned value, sent count 1, exact live URL, `x-api-key: live_key_456`, `accept: application/json`, `content-type: application/json`, JSON body `{"name":"Desk"}`, no `authorization` header, and no request to `test-api.example.test`. | None | None |
| US1.3 | `tests/client.rs`: `an_id_with_a_slash_stays_in_one_path_segment` uses the default test URL, fakes `{}` for a `GET`, calls `client.get::<Value>("products/{id}", &[("id", "../products")], &[])`, and asserts the sent URL is exactly `https://test-api.creem.io/v1/products/..%2Fproducts` and sent count is 1. | None | None |
| US1.4 | `tests/client.rs`: `a_get_sends_query_parameters` fakes `{"items":[]}`, calls `client.get::<Value>("products/search", &[], &[("page_size","10"),("page_number","1")])`, and asserts the returned value, sent count 1 and exact URL `https://test-api.creem.io/v1/products/search?page_size=10&page_number=1`. | None | None |
| US1.5 | `tests/client.rs`: `a_200_with_an_unreadable_body_is_a_decode_error` fakes `client::response().status(200).body("not json")`; asserts `Err(CreemError::Decode)`, exact `Display` text, sent count 1; repeats with a valid JSON body of the wrong type for a typed `T` and asserts `Err(CreemError::Decode)`. | None | None |
| US1.6 | `tests/client.rs`: `client_requires_an_api_key` creates the app with blank `CREEM_API_KEY`; asserts `creem.is_configured()` is `false`, `creem.client()` is `Err(CreemError::MissingApiKey)`, exact `Display` text, and the config and service are unchanged. | None | None |
| US2.1 | `tests/client.rs`: `a_get_retries_503_until_it_succeeds` fakes the sequence `503`, `503`, `{"ok":true}`; calls `client.get::<Value>("products", &[], &[])`; asserts `Ok(json!({"ok":true}))` and sent count 3. | None | None |
| US2.2 | `tests/client.rs`: `a_get_retries_a_connection_error_and_a_429` runs one app with the sequence `client::failed_connection()`, `{"ok":true}` and asserts `Ok` and sent count 2; runs a second app with the sequence `429`, `{"ok":true}` and asserts `Ok` and sent count 2. | None | None |
| US2.3 | `tests/client.rs`: `timeout_and_total_timeout_use_the_config_timeout` sets `CreemConfig.timeout` to `10.milliseconds().into()`, keeps `retry_sleep` at 100 ms, fakes the sequence `503`, `{"ok":true}`, calls the `GET`, and asserts `Err(CreemError::Api)` with `status == 503` and sent count 1. | None | None |
| US2.4 | `tests/errors.rs`: `api_error_keeps_status_error_messages_trace_id_and_body` (also used for US3.1) fakes `GET` `products/{id}` with 404 and the JSON body; keeps `retry_times = 3`; asserts the exact `CreemError::Api` values and sent count 1. | None | None |
| US2.5 | `tests/client.rs`: `a_get_that_keeps_failing_returns_an_api_error_after_three_requests` fakes `GET` `products` with status `503` for every attempt, calls the `GET`, and asserts `Err(CreemError::Api)` with `status == 503`, `error == "Error"`, `messages == ["Unknown error"]`, `trace_id == None`, `body == None`, and sent count 3. | None | None |
| US2.6 | `tests/client.rs`: `a_post_does_not_retry_a_503` fakes `POST` `products` with status 503 and a JSON error body; asserts `Err(CreemError::Api)` with status 503 and the parsed fields, and sent count 1. | None | None |
| US2.7 | `tests/client.rs`: `patch_and_delete_do_not_retry` fakes status 503 for a `PATCH` and a `DELETE`; calls each with `products/{id}` and id `prod_1`; asserts `Err(CreemError::Api)` with status 503 for each, sent count 1 after the `PATCH` and 2 after the `DELETE`. | None | None |
| US3.1 | `tests/errors.rs`: `api_error_keeps_status_error_messages_trace_id_and_body` fakes 404 with `{"error":"Bad Request","message":["Product not found"],"trace_id":"trace_123"}`; asserts `Err(CreemError::Api { status: 404, error: "Bad Request".to_owned(), messages: vec!["Product not found".to_owned()], trace_id: Some("trace_123".to_owned()), body: Some(json!({..})) })` and sent count 1. | None | None |
| US3.2 | `tests/errors.rs`: `a_string_message_is_one_message` fakes 400 with `message` as a string; asserts `messages == vec!["Product not found".to_owned()]` and the other fields equal the body values. | None | None |
| US3.3 | `tests/errors.rs`: `a_missing_message_uses_unknown_error` fakes 403 with the Creem example body without `message`; asserts `error == "Forbidden"`, `messages == vec!["Unknown error".to_owned()]`, `trace_id == Some("trace_403".to_owned())` and `body == Some(the body)`. | None | None |
| US3.4 | `tests/errors.rs`: `a_non_json_error_body_is_still_an_api_error` fakes 400 with `client::response().status(400).body("not json")`; asserts `Err(CreemError::Api)` with `status == 400`, `error == "Error"`, `messages == vec!["Unknown error".to_owned()]`, `trace_id == None`, `body == None`; also checks a JSON body without `error` uses `"Error"` and without `trace_id` uses `None`, with no panic. | None | None |
| US4.1 | `tests/errors.rs`: `errors_have_their_response_status` converts each of the five variants to `laravel::Error` and asserts `error.status().as_u16()` is `500` for `ProfileNotFound` and `MissingApiKey` and `502` for `Api`, `Connection` and `Decode`. | None | None |
| US4.2 | `tests/errors.rs`: `display_texts_are_exact` asserts the exact `to_string()` of all five variants from the contract. | None | None |
| US4.3 / US4.4 | `tests/errors.rs`: `error_display_and_debug_do_not_leak_the_key_or_response_body` builds an app with `CREEM_API_KEY=key_sentinel_xyz`, fakes a 404 with body `{"error":"error_sentinel","message":["message_sentinel"],"trace_id":"trace_sentinel","extra":"body_sentinel"}`, gets `Err(CreemError::Api)`, and asserts `Display` is `Creem API error with status 404.`, `Debug` is `Api { status: 404 }`, and neither contains any sentinel; checks `Display`/`Debug` of `Connection`, `Decode`, `ProfileNotFound("message_sentinel")` and `MissingApiKey` contain no key or body sentinel; checks `format!("{:?}", creem.client().unwrap())` starts with `CreemClient` and contains no `key_sentinel_xyz`; checks a non-JSON error body `body_sentinel` gives `Api` whose `Display` and `Debug` do not contain `body_sentinel`. | None | None |

### Acceptance criteria mapping

| Acceptance criterion | User story | Test |
| --- | --- | --- |
| URL, headers and body for test mode and live mode | US1.1, US1.2 | `tests/client.rs`: `test_mode_request_sends_base_url_headers_and_body`, `live_mode_request_sends_base_url_headers_and_body` |
| 404 with `error`, `message` and `trace_id` gives `CreemError::Api` with the same values, also with retries on | US3.1 (and US2.4) | `tests/errors.rs`: `api_error_keeps_status_error_messages_trace_id_and_body` |
| Error body with string `message`, without `message`, or without JSON gives `CreemError::Api` and no panic | US3.2, US3.3, US3.4 | `tests/errors.rs`: `a_string_message_is_one_message`, `a_missing_message_uses_unknown_error`, `a_non_json_error_body_is_still_an_api_error` |
| `GET` 503, 503, 200 succeeds after 3 requests; `GET` 404 sends 1 request | US2.1, US2.4 | `tests/client.rs`: `a_get_retries_503_until_it_succeeds`; `tests/errors.rs`: `api_error_keeps_status_error_messages_trace_id_and_body` (sent count 1) |
| `POST` 503 sends 1 request | US2.6 | `tests/client.rs`: `a_post_does_not_retry_a_503` |
| Id `../products` stays in one path segment | US1.3 | `tests/client.rs`: `an_id_with_a_slash_stays_in_one_path_segment` |
| 200 with unreadable body gives `CreemError::Decode` | US1.5 | `tests/client.rs`: `a_200_with_an_unreadable_body_is_a_decode_error` |
| `Display` and `Debug` of each error do not contain the key or the response body | US4.3, US4.4 | `tests/errors.rs`: `error_display_and_debug_do_not_leak_the_key_or_response_body` |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo test -p laravel-creem` before the pull request. No frontend commands are needed because no frontend file changes.

## Out of scope

- Product, customer, checkout, subscription, transaction, discount and license resource types and methods (#92 to #94).
- Webhook signature verification, webhook route registration, webhook events, `GrantAccess` and `RevokeAccess` (#95, #96, #21).
- The `creem:test-webhook` command (#97), package README, LICENSE and PHP comparison (#98), the `BillingProvider` trait, fake, `E_BILLING` and `billing_enabled` (#99), and local webhook CLI work (#100, #101).
- Adding `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET`, `CREEM_TEST_MODE`, `CREEM_API_URL`, `CREEM_TEST_API_URL` or `CREEM_WEBHOOK_PATH` to `.env.example`, `.env.production.example` or `README.md` (#99).
- a new `total_timeout` config field; `CreemConfig.timeout` is used for both per-attempt and total timeout.
- Retries of `POST`, `PATCH` or `DELETE`; an idempotency key; retry of `408` or `409`; a backoff change from #90 defaults.
- A public `CreemClient` constructor, a public field, a `ServiceProvider` registration for `CreemClient`, or an application `src/config/` section for Creem.
- Framework changes (header redaction for `x-api-key` in `PendingRequest`, client logging changes) and custom logs, tracing spans or metrics for Creem requests.
- Any route, middleware, rate limit, message code, page, page text, language file, email, notification, database table, migration, browser test or frontend change.

## Open questions

1. **How does a caller get a `CreemClient`?** Resolved: `Creem::client(&self) -> Result<CreemClient, CreemError>`. The contract is unchanged.
2. **Does `get` take query parameters in this issue?** Resolved: yes, `get` takes `query: &[(&str, &str)]` now. The contract and US1.4 are unchanged.
3. **Do `Display` and `Debug` of `CreemError::Api` show the parsed `error`, `messages` or `trace_id`?** Resolved: no. `Display` and `Debug` print only the variant and `status` (for example `Creem API error with status 404.` and `Api { status: 404 }`). The contract is unchanged.
