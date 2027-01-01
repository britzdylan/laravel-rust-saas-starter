# #99 Add the billing provider on the Creem package

## Goal

The application can call Creem through one `BillingProvider` contract: create a checkout with the team id in metadata, make a customer portal link, cancel a subscription, list recent invoices and change the customer email. The implementation calls the `laravel-creem` package and contains no HTTP code. Tests replace Creem with an in-memory `FakeBilling` and never call Creem. A Creem error becomes 502 `E_BILLING` with a log line that has the operation, the Creem status and the trace id, and no key. The app starts without Creem keys, sets the package timeout to 10 seconds in `with_config`, and tells pages through the shared prop `billing_enabled` that billing is off or on.

Depends on #19, #92, #93 and #94 (all closed and in `master`; `laravel-creem` supplies the Creem service, client and resource types). Part of #89. This issue replaces #20. PR #88 is closed and not merged. Use its `BillingProvider`, `FakeBilling`, `E_BILLING`, `billing_enabled` and tests as the base. Do not use its HTTP code, response types or `Creem` config section.

Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. A "provider" is `dyn BillingProvider` resolved from the application container with `Inject<dyn BillingProvider>` or `app.resolve::<dyn BillingProvider>().await`. A "recorded request" is a request in `laravel::http::client::fake()`. `creem_test_key` is the test API key unless a case says otherwise. The package base URL is `https://test-api.creem.io/v1` when `CREEM_TEST_MODE` is true (the default) and `https://api.creem.io/v1` when it is false. All tests use `client::fake()` with `.prevent_stray_requests()` and never send a real request to Creem.

### US1: As an application developer, I can call the five Creem operations through one provider

- Good cases:
  - US1.1: The test app has `CREEM_API_KEY=creem_test_key` and `CREEM_TEST_MODE=true`; a fake HTTP client answers `POST https://test-api.creem.io/v1/checkouts` with `{ "id": "ch_123", "mode": "test", "object": "checkout", "checkout_url": "https://creem.io/checkout/abc" }`. `create_checkout(CheckoutRequest { product_id: "prod_pro_monthly", success_url: "https://app.test/teams/7/billing/return", customer_email: "owner@example.com", team_id: 7 })` returns `Ok(Checkout { id: "ch_123", url: "https://creem.io/checkout/abc" })`. The fake recorded exactly 1 request: method POST, URL `https://test-api.creem.io/v1/checkouts`, header `x-api-key: creem_test_key`, header `accept: application/json`, header `content-type: application/json`, and JSON body exactly `{ "product_id": "prod_pro_monthly", "success_url": "https://app.test/teams/7/billing/return", "customer": { "email": "owner@example.com" }, "metadata": { "team_id": "7" } }`. No other body field is present.
  - US1.2: With `CREEM_TEST_MODE=false`, the same `create_checkout` call sends its request to `https://api.creem.io/v1/checkouts` with the same headers and body. With `CREEM_TEST_MODE` unset/blank, the base URL is `https://test-api.creem.io/v1`.
  - US1.3: `customer_portal("cust_123")` sends `POST https://test-api.creem.io/v1/customers/billing` with body `{ "customer_id": "cust_123" }`. A `200` response with `{ "customer_portal_link": "https://creem.io/portal/xyz", "expires_at": "2027-01-01T00:00:00Z" }` returns `Ok("https://creem.io/portal/xyz")`.
  - US1.4: `cancel_subscription("sub_123")` sends `POST https://test-api.creem.io/v1/subscriptions/sub_123/cancel` with body `{ "mode": "immediate" }`. A `200` response with `{ "id": "sub_123", "mode": "test", "object": "subscription", "status": "canceled" }` returns `Ok(())`. A subscription id with a slash, such as `"sub/123"`, is encoded as one path segment `sub%2F123` and does not move to another path.
  - US1.5: `recent_invoices("cust_123", 3)` sends `GET https://test-api.creem.io/v1/transactions/search` with query `customer_id=cust_123`, `page_number=1` and `page_size=3` (in that order), and no body. A `200` response with two transactions whose `created_at` values are milliseconds `1767225600000` and `1767139200000` returns two `Invoice` values in that order, with `created_at` equal to `Timestamp::from_millisecond(1767225600000)` and `Timestamp::from_millisecond(1767139200000)` and the other fields as given.
  - US1.6: `recent_invoices` accepts a transaction without a `description` field. A `200` response with one transaction that has `id`, `mode`, `object`, `amount`, `currency`, `type`, `status` and `created_at` (milliseconds) but no `description` returns `Ok` with one `Invoice` whose `description` is `None` and whose other fields equal the transaction values. There is no error.
  - US1.7: `update_customer_email("cust_123", "new@example.com")` sends `PATCH https://test-api.creem.io/v1/customers` with body `{ "customer_id": "cust_123", "email": "new@example.com" }`. A `200` response with `{ "id": "cust_123", "mode": "test", "object": "customer", "email": "new@example.com" }` returns `Ok(())`.
  - US1.8: Every request has the API key in the `x-api-key` header only, one time, and sends `accept: application/json`. The key is not in the URL, the query string, the body, another header, the returned `Checkout`/`Invoice` values, the error text or a log line. The package sends the request with the app timeout set to 10 seconds (US5.2).
  - US1.9: A Creem non-2xx answer to any operation (401, 404, 422 or 500) returns an error whose `laravel::Error` status is 502 and whose envelope failure code is `E_BILLING`; its text is `E_BILLING` and contains no key or Creem response text. On the test-only API route `GET /api/test/billing/portal`, the answer is HTTP 502 with JSON `{ "success": false, "message": "E_BILLING", "status": 502 }`. The provider sends one request for `POST`/`PATCH` operations. The package retries `GET` on 500, so `recent_invoices` sends 3 requests for a 500 with the default `retry_times = 3`; a 401, 404 or 422 sends 1 request for every operation.
  - US1.10: The HTTP client fails to connect, a request times out, or a `200` response is invalid JSON, misses a package-required field, misses `checkout_url`, has a non-integer or unreadable `created_at`, or has an `amount` that does not fit `i64`. Result: the operation returns the same 502 `E_BILLING` error, without a panic, and the Creem body text never reaches the caller. A connection failure makes `recent_invoices` send 3 requests and each `POST`/`PATCH` operation send 1 request.
- Bad cases:
  - US1.11: Any operation runs while `CREEM_API_KEY` is unset, empty or only spaces. Result: every operation returns 502 `E_BILLING` and sends no HTTP request (the fake records zero requests). No warning line is required.

### US2: As a developer on a test, I can replace Creem with a fake provider

- Good cases:
  - US2.1: `FakeBilling::new()` (same as `FakeBilling::default()`) implements `BillingProvider`. Its default results are `Checkout { id: "ch_fake", url: "https://creem.test/checkout" }`, portal `"https://creem.test/portal"`, `Ok(())` for cancel and email update, and `[]` for recent invoices. `app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>)` makes `Inject<dyn BillingProvider>` in a handler resolve the fake and sends zero HTTP requests.
  - US2.2: `.checkout("ch_2", "https://creem.test/checkout/2")`, `.portal("https://creem.test/portal/2")` and `.invoices(vec![invoice])` set the results. The fake records each call: checkout requests in order, portal customer ids in order, canceled subscription ids in order, invoice `(customer_id, limit)` pairs in order, and email `(customer_id, email)` pairs in order. Accessors return a copy of each recorded list.
  - US2.3: `.fail(BillingOperation::RecentInvoices)` makes only `recent_invoices` return `Err` with status 502 and code `E_BILLING`; the other four operations keep their configured results. The failing call is still recorded. Multiple `.fail(..)` calls add operations to fail; repeating `.fail` for the same operation keeps it failing and does not duplicate the recorded calls.
- Bad cases:
  - US2.4: The application is built with `CREEM_API_KEY=creem_test_key`; the test swaps in `FakeBilling` before the request. Result: the request uses the fake, and the HTTP client fake records zero requests. Swapping the fake does not change the shared `billing_enabled` prop or `Creem::is_configured()`.
  - US2.5: A test swaps `FakeBilling::new().fail(BillingOperation::CreateCheckout)` and sends `GET /api/test/billing/portal`. Result: the portal operation is not configured to fail, so it answers 200 `{ "url": "https://creem.test/portal" }`; a checkout call through the same provider returns 502 `E_BILLING`. Only the configured operation fails.
  - US2.6: If the fake fails an operation that was not marked to fail, does not record a call, or sends an HTTP request, the case fails.

### US3: As an operator, a Creem error becomes 502 `E_BILLING` and logs the operation, status and trace id without the API key

- Good cases:
  - US3.1: With `CREEM_API_KEY=creem_test_key`, a provider call gets an HTTP `500` JSON response with `{ "error": "Internal Server Error", "message": ["try later"], "trace_id": "trace_500" }`. Result: the call returns 502 `E_BILLING`; the log has one `warn` line with message `Creem request failed` and structured fields `operation` equal to the operation name (`create_checkout`, `customer_portal`, `cancel_subscription`, `recent_invoices` or `update_customer_email`), `status` equal to `500` (the Creem response status, not 502) and `trace_id` equal to `"trace_500"`. No log field or error text contains the API key, the request body, the Creem response body or the customer email.
  - US3.2: A call fails with `client::failed_connection()` or times out. Result: the returned error is 502 `E_BILLING`; the `warn` line `Creem request failed` has only the `operation` field (no `status` and no `trace_id`). A `401` response with a non-JSON body (no `trace_id`) logs `Creem request failed` with `operation` and `status: 401` only (no `trace_id`). A successful call logs no `Creem request failed` line.
  - US3.3: Creem answers `401` with a body that repeats the API key, such as `bad key creem_test_key creem-secret-body owner@example.com`. Result: the returned error is 502 `E_BILLING`, the API route JSON has `"message": "E_BILLING"`, and the log has only the fields `operation` and `status: 401` (no `trace_id`) and no key, response text or email.
- Bad cases:
  - US3.4: If any log line contains `creem_test_key`, a response body text, a customer email, or a warning field other than `operation`, `status` and `trace_id`; if a `CreemError::Api` with a `trace_id` lacks `trace_id` or `status` in the log; or if the returned error or API JSON contains Creem text, the case fails.

### US4: As an operator, the app starts without Creem keys and pages know that billing is off

- Good cases:
  - US4.1: An app starts with `CREEM_API_KEY` unset, `""` or `"   "` (and `CREEM_WEBHOOK_SECRET` and `CREEM_TEST_MODE` blank). Result: the app starts; `GET /login` answers 200 and its shared props have `billing_enabled` equal to `false`; `app.resolve::<laravel_creem::Creem>().await.is_configured()` is `false`; no HTTP request is made at boot. A provider call in the same app returns 502 `E_BILLING` and sends no HTTP request.
  - US4.2: With `CREEM_API_KEY=creem_test_key`, the shared `billing_enabled` prop is `true` on `/login` and on a signed-in team dashboard. The package `CreemConfig` reads `CREEM_WEBHOOK_SECRET=whsec_test_secret` as `Some("whsec_test_secret")` and `CREEM_TEST_MODE=false` as `test_mode = false`. Without `CREEM_TEST_MODE`, `test_mode` is `true`. `billing_enabled` does not depend on `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE`, and does not change when a test swaps `BillingProvider`.
  - US4.3: `.env.example` contains `CREEM_API_KEY=`, `CREEM_WEBHOOK_SECRET=` and `CREEM_TEST_MODE=true` with the comment `# An empty CREEM_API_KEY turns billing off.`; `.env.production.example` contains `CREEM_API_KEY=`, `CREEM_WEBHOOK_SECRET=` and `CREEM_TEST_MODE=false` with the same comment. Both keep the existing `CREEM_WEBHOOK_PATH=/api/billing/webhook` and Creem product id entries. The app still starts and answers requests with no key.
  - US4.4: With no key (`CREEM_API_KEY` blank) and `CREEM_WEBHOOK_SECRET=whsec_test_secret`, `CREEM_TEST_MODE=false`, `GET /login` answers 200 with `billing_enabled` equal to `false`, and `Creem::is_configured()` is `false`.
- Bad cases:
  - US4.5: If the app fails to start without Creem keys, if `/login` answers anything other than 200, if `billing_enabled` is `true` without a usable key, or if a whitespace-only key turns billing on, the case fails.
  - US4.6: If either example environment file misses one of the three settings or the billing-off comment, the environment file test fails.

### US5: As a developer, the API key is read only in the package, the app has no HTTP code, and the package timeout is 10 seconds

- Good cases:
  - US5.1: No file under `src/` contains `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE`; `packages/laravel-creem/src/lib.rs` contains `CREEM_API_KEY`. `src/services/creem.rs` contains no HTTP code: no `laravel::http`, no `x-api-key`, no `creem.io` URL, no `.header(`, no `.base_url(`, and no timeout setting. There is no application `Creem` config section in `src/config/`.
  - US5.2: After `app::testing::configure().with_envs([...]).create()`, `app.config().section::<laravel_creem::CreemConfig>().timeout` equals `std::time::Duration::from_secs(10)`. The application sets this with `with_config` in `src/app.rs`; it does not change the package default retries, retry sleep or URLs.
  - US5.3: A test app sets `CREEM_API_KEY=creem_test_key`, `CREEM_TEST_MODE=true`, `CREEM_TEST_API_URL=http://127.0.0.1:<port>/v1` and overrides `CreemConfig.timeout` to 100 milliseconds in `with_config`, while a local TCP listener is bound and never answers. `customer_portal("cust_123")` returns 502 `E_BILLING` in at least 50 ms and in less than 3 seconds, so the configured timeout fires before an outer 3-second timeout; the error text contains no key.
- Bad cases:
  - US5.4: If a file under `src/` reads or names `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE`; if `src/services/creem.rs` contains HTTP code or URLs; or if `CreemConfig.timeout` is not 10 seconds, the source or configuration test fails.
  - US5.5: If a stalled request hangs past the outer timeout or returns an error other than 502 `E_BILLING`, the timeout test fails.

## Packages

### Requirements

1. A `BillingProvider` trait for create checkout (team id in metadata), customer portal link, cancel subscription, recent invoices and change customer email, callable through `dyn BillingProvider`.
2. A Creem implementation that calls the `laravel-creem` package services and contains no HTTP code.
3. A `FakeBilling` implementation for tests that records calls, returns configured results and can fail selected operations.
4. The message code `E_BILLING`, the shared prop `billing_enabled` from `Creem::is_configured()` of the package, and the error-to-502 mapping with safe logging.
5. `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` and `CREEM_TEST_MODE` in both example environment files; the app starts without keys.
6. The package timeout set to 10 seconds in `with_config` in the application.
7. Frontend type for `SharedProps.billing_enabled`; no new screen part.

### Search and candidates

Looked in the installed framework's `container.md`, `configuration.md`, `http-client.md`, `errors.md`, `logging.md`, `testing.md` and `inertia.md` (`laravel-rust` 0.7.0), root `Cargo.toml`, `Cargo.lock`, `packages/laravel-creem/` source and tests, `src/app.rs`, `src/config/`, `src/http/codes.rs`, `src/http/envelope.rs`, `src/http/middleware/handle_inertia_requests.rs`, `src/services/` (not present), `resources/js/types/index.ts`, and the `issue/20-creem-billing-client` branch of PR #88 (its spec, `src/services/billing.rs`, `src/services/creem.rs`, `tests/billing.rs`, `tests/billing_logs.rs`, `tests/unit/creem.rs`). Searched crates.io with `cargo search creem`, `cargo search 'laravel-rust billing'`, `cargo search 'creem billing'` and `cargo info rupirate-cashier`. No Rust Creem crate exists on crates.io. This issue adds no new screen part, so no npm package and no shadcn/ui `add` is needed; `resources/js/types/index.ts` only gets one boolean field.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed workspace `laravel-creem` (#90–#94) | Met: `Creem` service, `CreemConfig` (with `timeout`), `CreemClient`, `CreemError` with `Api { status, trace_id, .. }` and `#[derive(Status)]`, `Creem::is_configured()`, `client()` with `x-api-key`/spot base URLs/retries/timeouts, and the checkout, customer, subscription and transaction resource services. Not met: the app `BillingProvider` trait, `FakeBilling`, app error/log mapping, `E_BILLING`, `billing_enabled`, example env entries and `with_config` timeout. | Already in `master` as a workspace package. All Creem HTTP and key reading stay in the package; the application writes only the trait, adapter, fake, wiring, code, prop, env docs and tests. |
| Installed `laravel-rust` 0.7.0 | Met: `async-trait` pattern for trait contracts (needs the crate), `singleton_as`, `app.resolve`, `swap_as`, `with_config`/`section_mut`, `envelope::fail`, `codes`, `tracing`, Inertia shared props. Not met: the billing trait, fake or error code. | Already installed. The app layer is still ours. |
| Application code | Met: `envelope::Failure`/`fail`, `codes`, `HandleInertiaRequests`, `app.rs` builder, test helpers (`client::fake`, `app::testing::configure`). Not met: `src/services/`, trait and fake. | Build on these. |
| `rupirate-cashier` 0.7.0, `laravel-rust-subscriptions`, other crates.io billing crates | Not met: Stripe/Paddle or generic subscriptions, no Creem API, no this application's trait or fake. | MIT or similar but no Creem; more than 20% remains and the workspace package already supplies Creem. Ineligible. |
| `async-trait` 0.1 | Supporting utility, not a billing implementation: needed to call `async fn` trait methods through `dyn BillingProvider` (`container.md`). | MIT OR Apache-2.0, already in `Cargo.lock` as a transitive dependency. Add `async-trait = "0.1"` as a direct dependency; no feature work. |

Share of work that we must write: about 100% of the issue-specific application code (the trait, adapter, fake, code, shared prop, env docs, wiring, logging and tests); `laravel-creem` supplies the entire Creem API layer. **Decision: build on the installed workspace `laravel-creem` package and framework, and add `async-trait = "0.1"` to the root `Cargo.toml` for the trait contract. Add no external Rust package, no npm package and no shadcn/ui part.** Framework version check: `laravel-rust` 0.7.0 is up to date; no upgrade task.

## Backend tasks

- [ ] In root `Cargo.toml`, add `async-trait = "0.1"` under `[dependencies]`. Do not add a Creem crate, `reqwest`, `url` or any other dependency. A build may update `Cargo.lock`; do not edit `Cargo.lock` by hand.
- [ ] Add `src/services/mod.rs` with `pub mod billing; pub mod creem;` and add `pub mod services;` to `src/lib.rs`.
- [ ] Add `src/services/billing.rs` with `CheckoutRequest`, `Checkout`, `Invoice`, `BillingOperation`, `BillingProvider`, `unavailable` and `FakeBilling` exactly as in the contract. Put `#[async_trait]` on the trait and on both implementations (`FakeBilling` and `CreemBilling`). `unavailable()` returns `envelope::fail(502, codes::E_BILLING)`. Use `Invoice.description: Option<String>`, `Invoice.amount: i64` and `Invoice.created_at: laravel::time::Timestamp`. Re-export nothing from `src/config/plans.rs`. Do not add a billing error enum or error text to the trait.
- [ ] Add `src/services/creem.rs` with `CreemBilling` and `pub fn new(creem: Arc<laravel_creem::Creem>) -> Self`. `CreemBilling` holds the package `Creem` service and implements `BillingProvider`. It calls `self.creem.client()` and the package resource services (`checkouts().create`, `customers().create_portal_link`, `subscriptions().cancel(.., CancelMode::Immediate)`, `transactions().by_customer(.., TransactionListRequest { page_size: limit, ..Default::default() })`, `customers().update`). Build the package request types exactly as in the contract. Map responses and errors as in the contract. Do not import `laravel::http` or `client`; do not set headers, URLs, base URLs, timeouts, retries or environment variables in this file. Do not read `CREEM_*` in the application. Do not log the API key, request body, response body, customer email or `CreemError` `Display`. Do not add `with_endpoint`, a second constructor or a concrete service registration.
- [ ] In `src/app.rs`, add `.with_config(|config, _| { config.section_mut::<laravel_creem::CreemConfig>().timeout = 10.seconds().into(); })` to the `configure()` builder chain (add `use laravel::time::ToSpan;` or use an equivalent 10-second `ExactDuration`). This runs after the package provider's config hook and sets the timeout used by the package client. Do not change `retry_times`, `retry_sleep`, `api_url`, `test_api_url` or profiles.
- [ ] In `src/app.rs`, inside the existing `.with_services(|app| { ... })`, register the provider with `app.singleton_as(async |app| { let creem: Arc<laravel_creem::Creem> = app.resolve::<laravel_creem::Creem>().await?.into(); Ok(Arc::new(CreemBilling::new(creem)) as Arc<dyn BillingProvider>) });`. Add the `std::sync::Arc` and crate imports. Keep the existing services, providers, middleware, routes, logging and error setup unchanged. Do not resolve the provider or `Creem` at boot.
- [ ] In `src/http/codes.rs`, add `E_BILLING => "The billing service is not available."` to `codes![..]` in alphabetical order (after `E_BAD_REQUEST`, before `E_FORBIDDEN`). It is then in `codes::ALL` and `code_texts()`. Do not add a language file or a new `M_*` code.
- [ ] In `src/http/middleware/handle_inertia_requests.rs`, add the shared prop `billing_enabled` with value `laravel::resolve::<laravel_creem::Creem>().await?.is_configured()`. Keep every existing shared prop and its shape unchanged. Do not add an own page prop.
- [ ] In `.env.example`, add the block below above the Creem product ids:
  `# An empty CREEM_API_KEY turns billing off.` / `CREEM_API_KEY=` / `CREEM_WEBHOOK_SECRET=` / `CREEM_TEST_MODE=true`.
  In `.env.production.example`, add the same block with `CREEM_TEST_MODE=false`. Keep the existing `CREEM_WEBHOOK_PATH=/api/billing/webhook` and all `CREEM_PRODUCT_ID_*` entries in both files. Do not add `CREEM_API_URL` or `CREEM_TEST_API_URL`.
- [ ] Do not change `src/testing.rs`, `src/config/`, models, migrations, routes, limits, mail, mail views, notifications, language files, `PAGE_TEXTS`, `packages/laravel-creem/`, `src/actions/billing.rs`, `src/listeners/`, or any file under `resources/` (the frontend task edits `resources/js/types/index.ts` only). Do not add an application `Creem` config section, a production handler or route, a webhook change, a migration, a factory or a seeder. Do not edit test files; the tester writes the tests from the Test plan.

## Frontend tasks

- [ ] In `resources/js/types/index.ts`, add `billing_enabled: boolean;` to `SharedProps` (next to `plan`). Add no page, component, shadcn/ui part, npm package or visible text; no page reads `billing_enabled` in this issue. Run `npm run types:check`, `npm run check` and `npm run build`.

## Contract

### Routes

No production route is added or changed. The test file `tests/billing.rs` adds one test-only route inside `routing.api` (so its path is `/api/test/billing/portal`):

| Method and path | Handler | Middleware | Result |
| --- | --- | --- | --- |
| `GET /api/test/billing/portal` | test-only `async fn billing_portal(billing: Inject<dyn BillingProvider>) -> laravel::Result<Json<Value>>`: calls `billing.customer_portal("cust_123").await?` and returns `Json({ "url": url })` | none | With the default fake response, 200 `{ "url": "https://creem.test/portal" }`. With a Creem or fake `customer_portal` failure, HTTP 502 `{ "success": false, "message": "E_BILLING", "status": 502 }` by the existing `envelope::render_error`. With a swapped `FakeBilling`, the fake receives `customer_portal("cust_123")`. |

No other route, middleware, CSRF, auth or rate-limit rule is added or changed. No request fields or validation rules are added.

### Public API (app modules)

`app::services::billing`:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutRequest {
    pub product_id: String,
    pub success_url: String,
    pub customer_email: String,
    pub team_id: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkout {
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invoice {
    pub id: String,
    pub description: Option<String>,
    pub amount: i64,
    pub currency: String,
    pub status: String,
    pub created_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BillingOperation {
    CreateCheckout,
    CustomerPortal,
    CancelSubscription,
    RecentInvoices,
    UpdateCustomerEmail,
}
```

`BillingOperation::name(self) -> &'static str` returns exactly `create_checkout`, `customer_portal`, `cancel_subscription`, `recent_invoices` and `update_customer_email`.

```rust
#[async_trait]
pub trait BillingProvider: Send + Sync {
    async fn create_checkout(&self, request: CheckoutRequest) -> laravel::Result<Checkout>;
    async fn customer_portal(&self, customer_id: &str) -> laravel::Result<String>;
    async fn cancel_subscription(&self, subscription_id: &str) -> laravel::Result<()>;
    async fn recent_invoices(&self, customer_id: &str, limit: u32) -> laravel::Result<Vec<Invoice>>;
    async fn update_customer_email(&self, customer_id: &str, email: &str) -> laravel::Result<()>;
}

pub fn unavailable() -> laravel::Error {
    envelope::fail(502, codes::E_BILLING)
}
```

All methods return `laravel::Result`. `Invoice` serializes `description` as a string or JSON `null`, `amount` as a number, and `created_at` with the framework `Timestamp` serde behavior. The trait and both implementations have `#[async_trait]`.

`app::services::creem`: `CreemBilling` holds `creem: Arc<laravel_creem::Creem>` (the package service, not an application config section). It has only `pub fn new(creem: Arc<laravel_creem::Creem>) -> Self`, and implements `BillingProvider` with `#[async_trait]`. It contains no HTTP code: it does not import `laravel::http`, set headers, build URLs, set timeouts/retries or read environment variables.

### Creem implementation

The package from #90–#94 provides the active `default` profile (the `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` and `CREEM_TEST_MODE` settings), the base URLs, `x-api-key`/`accept` headers, retries for `GET` (`retry_times = 3`, `retry_sleep = 100 ms` on connection, 429 and 5xx), the timeout (`CreemConfig.timeout`, set to 10 seconds by `src/app.rs` for both per-attempt and total timeout) and `CreemError`. The app implementation makes no HTTP request itself.

Every operation first calls `self.creem.client()`. When that returns `Err(CreemError::MissingApiKey)`, return `Err(unavailable())` before calling any package resource method, so no request is built or sent. When `self.creem.client()` returns any other error (not expected for the default profile), log `Creem request failed` with `operation` only and return `Err(unavailable())`.

| Operation | Package call and request values | Success mapping |
| --- | --- | --- |
| `create_checkout` | `client.checkouts().create(CreateCheckoutRequest { product_id: Some(request.product_id), success_url: Some(request.success_url), customer: Some(CheckoutCustomer { email: Some(request.customer_email), ..Default::default() }), metadata: Some(BTreeMap::from([("team_id".to_owned(), json!(request.team_id.to_string()))])), ..Default::default() })`. Package body: `{ "product_id", "success_url", "customer": { "email" }, "metadata": { "team_id": "<u64 as decimal string>" } }`. | `Checkout` package value has `id` and `checkout_url: Option<String>`. `checkout_url` must be `Some(url)`; return `Checkout { id: checkout.id, url }`. If `checkout_url` is `None`, log `Creem request failed` with `operation` only and return `Err(unavailable())`. |
| `customer_portal` | `client.customers().create_portal_link(customer_id)`. Package body: `{ "customer_id": customer_id }`. | Return the decoded `customer_portal_link` string. |
| `cancel_subscription` | `client.subscriptions().cancel(subscription_id, CancelMode::Immediate)`. Package path uses `url_parameters` with `{id}`; body `{ "mode": "immediate" }` with no `onExecute`. | A decoded `Subscription` response gives `Ok(())`; the body value is ignored. A response that does not decode to `Subscription` is a package `Decode` error and gives 502 `E_BILLING`. |
| `recent_invoices` | `client.transactions().by_customer(customer_id, TransactionListRequest { page_size: limit, ..Default::default() })`. Query pairs in order: `customer_id`, `page_number=1`, `page_size=limit`. No body. | For each package `Transaction` in response order: `Invoice { id, description: transaction.description, amount: i64::try_from(transaction.amount)? -> i64, currency, status, created_at: transaction.created_at }`. `transaction.created_at` is the package `Timestamp` deserialized from Creem's integer milliseconds. A transaction without `description` gives `description: None`. If `i64::try_from(transaction.amount)` fails, log `Creem request failed` with `operation` only and return `Err(unavailable())` without returning a partial list. |
| `update_customer_email` | `client.customers().update(customer_id, UpdateCustomerRequest { email: Some(email.to_owned()), ..Default::default() })`. Package body: `{ "customer_id": customer_id, "email": email }`. | A decoded `Customer` response gives `Ok(())`; the body value is ignored. A response that does not decode to `Customer` is a package `Decode` error and gives 502 `E_BILLING`. |

The package decodes `Checkout` (`id`, `mode`, `object`, optional `checkout_url`), `Subscription` (`id`, `mode`, `object`, `status`), `Customer` (`id`, `mode`, `object`, `email`) and `Transaction` (`id`, `mode`, `object`, `amount`, `currency`, `type`, `status`, integer `created_at`) with typed required fields; a response missing a required field or with an unreadable `created_at` is a package `Decode` error and becomes 502 `E_BILLING`. Unknown response fields are kept in `extra` and do not cause an error.

### Error mapping and logging

The returned error for any failure is always `unavailable()`: `laravel::Error` status 502, `envelope::Failure(codes::E_BILLING)`, `Display` text `E_BILLING`. No `CreemError` `Display` or response body text is returned to the caller.

| Condition | Result | Log line |
| --- | --- | --- |
| `self.creem.client()` returns `Err(CreemError::MissingApiKey)` | 502 `E_BILLING`; no request | none |
| `self.creem.client()` returns any other `Err` | 502 `E_BILLING`; no request | `warn`, message `Creem request failed`, field `operation` only |
| Package operation returns `Err(CreemError::Api { status, trace_id: Some(trace_id), .. })` | 502 `E_BILLING` | `warn`, message `Creem request failed`, fields `operation`, `status` = Creem response HTTP status (`u16`), `trace_id` = the string |
| Package operation returns `Err(CreemError::Api { status, trace_id: None, .. })` | 502 `E_BILLING` | `warn`, message `Creem request failed`, fields `operation`, `status` = Creem response HTTP status; no `trace_id` field |
| Package operation returns `Err(CreemError::Connection | Decode | InvalidRequest | ProfileNotFound | MissingApiKey)` | 502 `E_BILLING` | `warn`, message `Creem request failed`, field `operation` only |
| Package operation returns `Ok(..)` but mapping fails (`checkout_url` is `None` or `amount` does not fit `i64`) | 502 `E_BILLING` | `warn`, message `Creem request failed`, field `operation` only |

`operation` is `BillingOperation::name()` (`create_checkout`, `customer_portal`, `cancel_subscription`, `recent_invoices`, `update_customer_email`). The log line has no other fields. No log line, error text, API JSON or response contains the API key, request body, Creem response body, customer email or `CreemError` `Display`. Do not log `error.to_string()`.

### `FakeBilling`

`app::services::billing::FakeBilling` implements `BillingProvider`, is `Send + Sync` (state in a `Mutex`), and makes no HTTP request.

| Item | Contract |
| --- | --- |
| `FakeBilling::new()` and `Default` | Checkout id `"ch_fake"`, checkout url `"https://creem.test/checkout"`, portal url `"https://creem.test/portal"`, invoices `[]`, no failing operations, all recorded lists empty. |
| `pub fn checkout(self, id: &str, url: &str) -> Self` | Set the `Checkout` result. |
| `pub fn portal(self, url: &str) -> Self` | Set the `customer_portal` result string. |
| `pub fn invoices(self, invoices: Vec<Invoice>) -> Self` | Set the `recent_invoices` result list. Return it as configured regardless of `limit`. |
| `pub fn fail(self, operation: BillingOperation) -> Self` | Add an operation whose method returns `Err(unavailable())`. Repeated calls add more operations; repeating the same operation keeps it failing. |
| `checkout_requests(&self) -> Vec<CheckoutRequest>` | Copy of recorded checkout requests in call order. |
| `portal_requests(&self) -> Vec<String>` | Copy of recorded portal customer ids in call order. |
| `cancellations(&self) -> Vec<String>` | Copy of recorded subscription ids in call order. |
| `invoice_requests(&self) -> Vec<(String, u32)>` | Copy of recorded `(customer_id, limit)` pairs in call order. |
| `email_updates(&self) -> Vec<(String, String)>` | Copy of recorded `(customer_id, email)` pairs in call order. |

Each method records its call before returning the result or `Err(unavailable())`. Swapping it with `app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>)` affects the provider only and does not change configuration, `billing_enabled` or package `Creem::is_configured()`.

### Package configuration and timeout

`src/app.rs::configure()` adds:

```rust
.with_config(|config, _| {
    config.section_mut::<laravel_creem::CreemConfig>().timeout = 10.seconds().into();
})
```

The framework runs app `with_config` callbacks after the package provider's `config` hook and before service registration. `CreemConfig.timeout` is therefore 10 seconds for the package client's `.timeout` and `.total_timeout`. The package defaults `retry_times = 3`, `retry_sleep = 100 ms`, `api_url = https://api.creem.io/v1`, `test_api_url = https://test-api.creem.io/v1` and `webhook_path = /creem/webhook` stay unchanged; the app's existing `CREEM_WEBHOOK_PATH=/api/billing/webhook` stays as configured by the package provider from the environment.

No application `src/config/` section for Creem is added. The app reads `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` and `CREEM_TEST_MODE` only through the package provider.

### Page props

| Page | Prop | Shape | Value |
| --- | --- | --- | --- |
| Every Inertia page | `billing_enabled` (shared) | boolean | `laravel::resolve::<laravel_creem::Creem>().await?.is_configured()`: `false` when `CREEM_API_KEY` is unset, empty or whitespace-only; `true` otherwise. Does not depend on `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE`, and does not change when a test swaps `BillingProvider`. |
| All pages | no new own prop | — | Existing props stay unchanged. |

No page in this issue reads `billing_enabled`. The billing page that shows the billing-off message is #22. `resources/js/types/index.ts` has `billing_enabled: boolean` in `SharedProps`.

### Message codes

| Code | English text | HTTP status | Use |
| --- | --- | --- | --- |
| `E_BILLING` | The billing service is not available. | 502 | New `src/http/codes.rs` entry in `codes::ALL` and `code_texts()`. Returned by `unavailable()` / `envelope::fail(502, codes::E_BILLING)` for every Creem failure, a response mapping failure and a provider call with no key. On API routes the JSON is `{ "success": false, "message": "E_BILLING", "status": 502 }`; on web pages it uses the existing error page with status 502. |

No new `M_*` code and no envelope shape change.

### Text keys

Each key is its English text. English is the source; no language file exists or is added in this issue.

#### Page texts (`PAGE_TEXTS` and `t()`)

None. No visible text or page is added. Do not put `E_BILLING` or the log message in `PAGE_TEXTS`.

#### Server, code and log texts (`lang::get!`, codes and logs; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `The billing service is not available.` | The billing service is not available. | new; `E_BILLING` in `src/http/codes.rs`, translated by `code_texts()` |
| `Creem request failed` | Creem request failed | new; `tracing::warn!` message for a failed Creem call, with structured fields `operation`, optional `status` and optional `trace_id`; not translated and not shown to a user |

`CreemConfig`, `CheckoutRequest`, `Checkout`, `Invoice`, `BillingOperation`, `BillingProvider`, `FakeBilling`, `CreemBilling` and `unavailable` have no user-facing text.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Shared prop | `billing_enabled` boolean on every Inertia page |
| TypeScript type | `SharedProps.billing_enabled: boolean` in `resources/js/types/index.ts` |
| Provider service | `Inject<dyn BillingProvider>`; concrete `CreemBilling`; fake `FakeBilling` swapped with `app.swap_as` |
| Error code | HTTP 502, JSON `{ "success": false, "message": "E_BILLING", "status": 502 }`; provider error is `envelope::Failure(codes::E_BILLING)` with status 502 |
| Log warning | JSON level `"warning"`, message `"Creem request failed"`, fields `operation` and, when the package error is `CreemError::Api`, numeric `status` and optional string `trace_id` |
| API key in tests | `creem_test_key`; never present in log lines, response bodies or error text |

## Test plan

Add `tests/billing.rs` for the provider, Creem request/response mapping, fake, error, prop, env and source tests. Add `tests/billing_logs.rs` with one test (`app.init_logging()` uses a process-wide logger), following the `tests/logs.rs` JSON daily-log pattern with `LOG_CHANNEL=daily`, `LOG_FORMAT=json`, `LOG_LEVEL=debug` and `OTEL_SDK_DISABLED=true`. Extend `tests/translations.rs` German test for the new code text. Do not edit existing test files except that German assertion; do not add a unit test under `tests/unit/`.

Test setup and exact expectations:

- Test app helpers start from `app::testing::configure()` and set every `CREEM_*` value they depend on with `with_envs`, including explicit blank values for `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` and `CREEM_TEST_MODE`, so a developer `.env` cannot change a result. `billing_app`: `CREEM_API_KEY=creem_test_key`, `CREEM_TEST_MODE=true`, blank `CREEM_WEBHOOK_SECRET`. `billing_live_app`: key, `CREEM_WEBHOOK_SECRET=whsec_test_secret`, `CREEM_TEST_MODE=false`. `billing_default_mode_app`: key, `CREEM_TEST_MODE` blank. No-key helpers: key blank (`""`), `"   "`, or blank for unset/empty combined with blank webhook secret and blank test mode. Add the test route with `.with_routing(routing)` as in the Contract.
- Every HTTP fake uses `client::fake()...prevent_stray_requests()` and stays alive until its assertions. Use `http.assert_sent_count(n)` and `http.assert_sent(|request| ...)` for method, exact `url()`, `headers()`, `data()` and the "key only in `x-api-key`" checks (one `x-api-key` value, `accept: application/json`, no key in URL/query/body/other headers, no `authorization` header). For errors use `client::response().status(<status>).json(body.clone())` or `.body("not json")`.
- Because the package's `CreemClient` retries `GET` on connection errors, 429 and 5xx with `retry_times = 3`, a failing `recent_invoices` (GET) sends 3 requests, while `create_checkout`, `customer_portal`, `cancel_subscription` and `update_customer_email` send 1 request. A 401/404/422 for `recent_invoices` sends 1 request. A connection failure for all five operations sends `1 + 1 + 1 + 3 + 1 = 7` requests; a 500 for all five sends 7 requests. Do not change package retry settings in the app.
- Package responses must include the required fields of the package types: `Checkout` needs `id`, `mode`, `object` (and `checkout_url` for success); `Subscription` for cancel needs `id`, `mode`, `object`, `status`; `Customer` for update needs `id`, `mode`, `object`, `email`; `Transaction` needs `id`, `mode`, `object`, `amount`, `currency`, `type`, `status`, integer `created_at`; `Page<Transaction>` needs `items` and `pagination` with `total_records`, `total_pages`, `current_page`, `next_page`, `prev_page`. `description` is optional. Unknown fields are ignored.
- Resolve the provider with `app.resolve::<dyn BillingProvider>().await` and the package service with `app.resolve::<laravel_creem::Creem>().await`. Use factory users and teams for the dashboard props test. No test calls Creem; the timeout test uses a local `127.0.0.1` TCP listener only.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/billing.rs`: `create_checkout_sends_the_contract_request_and_returns_the_checkout` with `billing_app`; fake `test-api.creem.io/v1/checkouts` response `{"id":"ch_123","mode":"test","object":"checkout","checkout_url":"https://creem.io/checkout/abc"}`; call `create_checkout(CheckoutRequest { product_id: "prod_pro_monthly", success_url: "https://app.test/teams/7/billing/return", customer_email: "owner@example.com", team_id: 7 })`; assert `Checkout { id: "ch_123", url: "https://creem.io/checkout/abc" }`, sent count 1, method POST, exact URL, headers and exact JSON body from US1.1. | None: no page or production route in this issue. | None |
| US1.2 | `tests/billing.rs`: `live_mode_sends_the_checkout_to_the_live_host` with `billing_live_app`; fake `api.creem.io/v1/checkouts`; assert URL `https://api.creem.io/v1/checkouts`, method, headers and body as US1.1, sent count 1. `test_mode_is_the_default_host` with `billing_default_mode_app`; fake `test-api.creem.io/v1/checkouts`; assert URL `https://test-api.creem.io/v1/checkouts`. | None | None |
| US1.3 | `tests/billing.rs`: `customer_portal_posts_the_customer_id_and_returns_the_link`; fake `*/v1/customers/billing` with `{"customer_portal_link":"https://creem.io/portal/xyz","expires_at":"2027-01-01T00:00:00Z"}`; assert result `https://creem.io/portal/xyz`, sent count 1, POST URL `https://test-api.creem.io/v1/customers/billing`, headers, body `{"customer_id":"cust_123"}`. | None | None |
| US1.4 | `tests/billing.rs`: `cancel_subscription_posts_immediate_mode_to_the_encoded_path`; fake `*/v1/subscriptions/*/cancel` with a valid Subscription JSON `{"id":"sub_123","mode":"test","object":"subscription","status":"canceled"}`; call with `"sub_123"` and `"sub/123"`; assert both `Ok(())`, sent count 2, first URL `https://test-api.creem.io/v1/subscriptions/sub_123/cancel`, second URL `https://test-api.creem.io/v1/subscriptions/sub%2F123/cancel`, method POST, headers, each body `{"mode":"immediate"}`. | None | None |
| US1.5 | `tests/billing.rs`: `recent_invoices_gets_the_transactions_page_and_maps_each_invoice_using_milliseconds`; fake `*/v1/transactions/search*` with `items` `[{"id":"t2","mode":"test","object":"transaction","description":"Pro yearly","amount":12000,"currency":"USD","type":"payment","status":"paid","created_at":1767225600000},{"id":"t1","mode":"test","object":"transaction","description":"Pro monthly","amount":1000,"currency":"USD","type":"payment","status":"paid","created_at":1767139200000}]` and pagination `{total_records:2,total_pages:1,current_page:1,next_page:null,prev_page:null}`; call `recent_invoices("cust_123", 3)`; assert two `Invoice` values in order with `description == Some(..)`, `amount` 12000 and 1000, `created_at` `Timestamp::from_millisecond(1_767_225_600_000)` and `Timestamp::from_millisecond(1_767_139_200_000)`, fields equal; sent count 1, method GET, base URL `https://test-api.creem.io/v1/transactions/search`, query pairs `customer_id=cust_123`, `page_number=1`, `page_size=3`, headers, empty/no body. | None | None |
| US1.6 | `tests/billing.rs`: `recent_invoices_accepts_a_transaction_without_a_description`; fake `*/v1/transactions/search*` with one transaction `{"id":"t1","mode":"test","object":"transaction","amount":1000,"currency":"USD","type":"invoice","status":"paid","created_at":1767139200000}` and pagination; call `recent_invoices("cust_123", 3)`; assert `Ok` with one `Invoice` whose `description == None`, `amount == 1000`, `currency == "USD"`, `status == "paid"`, `created_at == Timestamp::from_millisecond(1_767_139_200_000)`; sent count 1. | None | None |
| US1.7 | `tests/billing.rs`: `update_customer_email_patches_the_customer`; fake `test-api.creem.io/v1/customers` with `{"id":"cust_123","mode":"test","object":"customer","email":"new@example.com"}`; call `update_customer_email("cust_123", "new@example.com")`; assert `Ok(())`, sent count 1, method PATCH, exact URL, headers, body `{"customer_id":"cust_123","email":"new@example.com"}`. | None | None |
| US1.8 | Covered by the `assert_common` request checks in all US1.1–US1.7 tests: one `x-api-key` header equal to `creem_test_key`, `accept: application/json`, key absent from URL/query/body/other headers, no `authorization`; returned values and error text contain no key. | None | None |
| US1.9 | `tests/billing.rs`: `a_non_success_status_is_ebilling_for_every_operation`; for each of 401, 404 and 422 fake all `*` with that status (empty body), assert all five operations return status 502 with `Failure(codes::E_BILLING)` and sent count 5; for 500 fake all `*` with status 500 (empty body), assert all five operations return 502 `E_BILLING` and sent count 7 (GET retried to 3 attempts); for the API route fake `*` with status 500 body `Creem error creem-secret-body owner@example.com`, assert `GET /api/test/billing/portal` returns 502 JSON `{"success":false,"message":"E_BILLING","status":502}` and sent count 1, and the JSON contains none of the body text. | None | None |
| US1.10 | `tests/billing.rs`: `a_transport_failure_or_bad_response_is_ebilling`; connection failure for all five operations asserts each 502 `E_BILLING` and sent count 7; then separate fakes assert 502 `E_BILLING` and sent count 1 for: `customer_portal` 200 body `"not json"`, `customer_portal` 200 `{"expires_at":"2027-01-01T00:00:00Z"}` (no link), `create_checkout` 200 missing `id`, `create_checkout` 200 missing `checkout_url`, `recent_invoices` 200 whose transaction misses `currency` (or `type`), `recent_invoices` 200 with `created_at` as a string `"2024-10-12T11:58:47.109Z"`, and `recent_invoices` 200 with `amount` `9223372036854775808` (larger than `i64::MAX`). Assert no panic and no key or body text in the error. | None | None |
| US1.11 | `tests/billing.rs`: `an_empty_key_makes_every_operation_unavailable_without_a_request`, `an_unset_key_makes_every_operation_unavailable_without_a_request` and `a_spaces_only_key_makes_every_operation_unavailable_without_a_request`; each builds the corresponding no-key app, calls all five operations, asserts 502 `E_BILLING` for each and `http.assert_nothing_sent()`. | None | None |
| US2.1 | `tests/billing.rs`: `the_default_fake_answers_every_operation_and_records_them`; assert `FakeBilling::new()` and `FakeBilling::default()` defaults (checkout `{id:"ch_fake",url:"https://creem.test/checkout"}`, portal `"https://creem.test/portal"`, cancel/update `Ok(())`, invoices empty); swap via `app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>)`; `GET /api/test/billing/portal` returns 200 `{"url":"https://creem.test/portal"}`; direct calls record `checkout_requests`, `portal_requests`, `cancellations`, `invoice_requests`, `email_updates` in order; `http.assert_nothing_sent()`. | None | None |
| US2.2 | `tests/billing.rs`: `the_fake_builders_set_results_and_record_each_call_in_order`; fake with `.checkout("ch_2","https://creem.test/checkout/2").portal("https://creem.test/portal/2").invoices(vec![invoice])`; call each operation twice with distinct values; assert configured results and each recorded list in call order. | None | None |
| US2.3 | `tests/billing.rs`: `a_fake_can_fail_only_the_selected_operations`; fake `.fail(RecentInvoices).fail(CancelSubscription).fail(RecentInvoices)`; assert `recent_invoices` and `cancel_subscription` return 502 `E_BILLING` and record their calls; the other three operations still return configured results; repeated `.fail` did not duplicate records. | None | None |
| US2.4 | `tests/billing.rs`: `swapping_the_fake_uses_it_without_changing_billing_enabled`; app with key, `client::fake()`, swap fake; portal route answers 200 with the fake URL, the fake records the portal call, `http.assert_nothing_sent()`; `GET /login` has `billing_enabled === true`; `app.resolve::<laravel_creem::Creem>().await.is_configured()` is `true`. | None | None |
| US2.5 | `tests/billing.rs`: `a_failing_checkout_does_not_fail_the_portal_route`; fake `.fail(CreateCheckout)`; portal route returns 200 `{"url":"https://creem.test/portal"}`; direct `create_checkout` returns 502 `E_BILLING`; both calls are recorded; `http.assert_nothing_sent()`. | None | None |
| US2.6 | Same tests as US2.1–US2.5: they assert exact recorded lists, only selected failures and zero HTTP requests; any unmarked failure, missing record or sent request fails. | None | None |
| US3.1 / US3.2 / US3.3 / US3.4 | `tests/billing_logs.rs`: `creem_failures_log_a_safe_warning_and_never_the_key` (one test, JSON daily logger, debug level). Successful `customer_portal` with `{"customer_portal_link":"https://creem.io/portal/xyz"}` logs no `Creem request failed`. Failing calls for all five operations against a fake 500 JSON body `{"error":"Internal Server Error","message":["try later"],"trace_id":"trace_500","extra":"creem-secret-body"}` return 502 `E_BILLING`, send 7 requests total, and produce one warning per operation with exact fields `{"operation": <name>, "status": 500, "trace_id": "trace_500"}`. A direct `customer_portal` and the portal route against fake `401` body `bad key creem_test_key creem-secret-body owner@example.com` return 502 `E_BILLING` / 502 JSON `{"success":false,"message":"E_BILLING","status":502}` and log fields exactly `{"operation":"customer_portal","status":401}` (no `trace_id`). A `customer_portal` connection failure returns 502 `E_BILLING` and logs fields exactly `{"operation":"customer_portal"}`. Assert there are exactly 8 `Creem request failed` warnings (5 from the 500 block, 2 from the 401 block, 1 from the connection block), each has only keys from `operation`, `status`, `trace_id`, every `Api` 500 line has all three, the 401 and connection lines have the exact fields above, no log line contains `creem_test_key`, `creem-secret-body`, `owner@example.com` or `new@example.com`, and no returned error text contains them. | None: logging is server-side. | None |
| US4.1 | `tests/billing.rs`: `a_fresh_app_starts_without_a_key_and_billing_is_off` with the blank-key app; `GET /login` returns 200 Inertia with `billing_enabled === false`; `app.resolve::<laravel_creem::Creem>().await.is_configured()` is `false`; `http.assert_nothing_sent()`; all five operations return 502 `E_BILLING` with nothing sent. `an_empty_key_keeps_billing_off` (`CREEM_API_KEY=""`) and `a_blank_key_keeps_billing_off` (`"   "`) assert the same `/login` result and package config; `a_page_still_answers_when_billing_is_off_and_a_provider_call_fails` asserts the page still returns 200 while provider calls fail 502 with nothing sent. | None | None |
| US4.2 | `tests/billing.rs`: `a_key_turns_billing_on_and_reads_the_settings` with `billing_live_app`; assert package `CreemConfig`'s `default` profile has `api_key == Some("creem_test_key")`, `webhook_secret == Some("whsec_test_secret")`, `test_mode == false`; package `Creem::is_configured()` true; `GET /login` has `billing_enabled === true`; a factory user's `GET /teams/{current_team_id}/dashboard` has `billing_enabled === true`. `test_mode_is_true_when_the_setting_is_missing` with `billing_default_mode_app` (key, blank `CREEM_TEST_MODE`) asserts `test_mode == true` and `billing_enabled === true`. | None | None |
| US4.3 | `tests/billing.rs`: `the_example_env_files_document_the_creem_settings` (plain `#[test]`) reads both example files and asserts each has the trimmed lines `CREEM_API_KEY=`, `CREEM_WEBHOOK_SECRET=`, `CREEM_TEST_MODE=true` (`.env.example`) or `CREEM_TEST_MODE=false` (`.env.production.example`), the comment line matching `# An empty CREEM_API_KEY turns billing off.` (or a line containing empty, `CREEM_API_KEY`, billing and off), and keeps `CREEM_WEBHOOK_PATH=/api/billing/webhook` and the product id entries. | None: file content check. | None |
| US4.4 | `tests/billing.rs`: `webhook_secret_and_test_mode_do_not_turn_billing_on` with blank `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET=whsec_test_secret`, `CREEM_TEST_MODE=false`; `GET /login` has `billing_enabled === false` and `Creem::is_configured()` is `false`. | None | None |
| US4.5 / US4.6 | Same tests as US4.1–US4.4: any failed start, non-200 `/login`, wrong `billing_enabled`, or missing env entry/comment fails. | None | None |
| US5.1 | `tests/billing.rs`: `the_api_key_is_read_only_in_the_package_and_the_billing_adapter_has_no_http_code` (plain `#[test]`) walks every `.rs` file under `src/` and asserts none contains `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE`; asserts `packages/laravel-creem/src/lib.rs` contains `CREEM_API_KEY`; reads `src/services/creem.rs` and asserts it contains no `laravel::http`, `x-api-key`, `creem.io`, `.header(`, `.base_url(` or `.timeout(`; asserts no file in `src/config/` defines a `Creem` config section (`pub struct Creem`). | None | None |
| US5.2 | `tests/billing.rs`: `the_package_timeout_is_ten_seconds`; create an app with blank Creem env values and assert `app.config().section::<laravel_creem::CreemConfig>().timeout == std::time::Duration::from_secs(10)`; repeat with `CREEM_API_KEY=creem_test_key` and assert the same. | None | None |
| US5.3 | `tests/billing.rs`: `a_stalled_creem_request_times_out_as_ebilling`; bind `std::net::TcpListener` on `127.0.0.1:0`, keep it alive and do not accept; create an app with `CREEM_API_KEY=creem_test_key`, `CREEM_TEST_MODE=true`, `CREEM_TEST_API_URL=http://127.0.0.1:<port>/v1` and `with_config` setting `CreemConfig.timeout = 100.milliseconds().into()`; call `customer_portal("cust_123")` inside a 3-second tokio timeout; assert the call returns 502 `E_BILLING` before the outer timeout (elapsed at least 50 ms and less than 3 s) and its error text contains no key. | None | None: `CREEM_TEST_API_URL` points the app at the local listener, so no unit-only constructor is needed. |
| US5.4 / US5.5 | Same tests as US5.1–US5.3: any env read or HTTP code in `src/`, non-10-second timeout, hung request or non-`E_BILLING` timeout result fails. | None | None |
| Translation | `tests/translations.rs`: extend the German test `the_api_key_codes_use_the_language` to assert `codes["E_BILLING"] == "[de] The billing service is not available."` (or add a sibling German test with the same assertion). | None: browser runs in English. | None |

### Acceptance criteria mapping

| Acceptance criterion | User story | Test |
| --- | --- | --- |
| No test calls Creem | US1, US2, US3, US4, US5 | Every billing test uses `client::fake().prevent_stray_requests()`, test keys only through env overrides, and no real Creem host; the timeout test uses a local `127.0.0.1` listener. |
| A Creem error becomes 502 `E_BILLING`; the log has the operation, the status and the trace id, and no key | US1.9, US1.10, US3.1–US3.4 | `tests/billing.rs`: `a_non_success_status_is_ebilling_for_every_operation`, `a_transport_failure_or_bad_response_is_ebilling`; `tests/billing_logs.rs`: `creem_failures_log_a_safe_warning_and_never_the_key` |
| `CREEM_API_KEY` is read in one place only: the package | US5.1, US5.4 | `tests/billing.rs`: `the_api_key_is_read_only_in_the_package_and_the_billing_adapter_has_no_http_code` |
| The app starts without Creem keys, and `billing_enabled` is `false` | US4.1, US4.4, US4.5 | `tests/billing.rs`: `a_fresh_app_starts_without_a_key_and_billing_is_off`, `an_empty_key_keeps_billing_off`, `a_blank_key_keeps_billing_off`, `a_page_still_answers_when_billing_is_off_and_a_provider_call_fails`, `webhook_secret_and_test_mode_do_not_turn_billing_on` |
| `recent_invoices` reads a `created_at` in milliseconds, and accepts a transaction without a `description` | US1.5, US1.6, US1.10 | `tests/billing.rs`: `recent_invoices_gets_the_transactions_page_and_maps_each_invoice_using_milliseconds`, `recent_invoices_accepts_a_transaction_without_a_description`, `a_transport_failure_or_bad_response_is_ebilling` |
| Set the package timeout to 10 seconds in `with_config` | US5.2, US5.3 | `tests/billing.rs`: `the_package_timeout_is_ten_seconds`, `a_stalled_creem_request_times_out_as_ebilling` |
| `BillingProvider` trait has the five operations; implementation calls the package and has no HTTP code | US1.1–US1.8, US5.1 | `tests/billing.rs`: all US1 request/response tests; `the_api_key_is_read_only_in_the_package_and_the_billing_adapter_has_no_http_code` |
| `FakeBilling` for tests | US2.1–US2.6 | `tests/billing.rs`: default, builders, fail, swap and selected-failure tests |
| `E_BILLING` and shared prop `billing_enabled` | US3, US4 | `tests/billing_logs.rs`; `tests/billing.rs` US4 tests; `tests/translations.rs` German code test |
| Example environment files contain the three settings | US4.3, US4.6 | `tests/billing.rs`: `the_example_env_files_document_the_creem_settings` |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cargo test -p laravel-creem`, `npm run types:check`, `npm run check`, `npm run build` and `npm run test:e2e` before the pull request. `npm run test:e2e` has no new browser test; run it to confirm existing browser tests still pass with the new shared prop.

## Out of scope

- The billing page, checkout UI, plan cards and return page (#22); usage counts and `E_PLAN_LIMIT_REACHED` (#23); limit warnings (#24); wiring cancellation and customer email updates to team deletion, account deletion and email change (#25).
- A production route, API route, handler or page that uses the billing provider; only the test-only route in `tests/billing.rs`.
- Changes to `packages/laravel-creem`: its `Creem` service, `CreemConfig`, `CreemClient`, HTTP requests, base URLs, retries, error variants/parsing, resource types and services, webhook features or package tests. The application only sets `CreemConfig.timeout` to 10 seconds in `with_config`.
- An application `Creem` config section in `src/config/`; reading `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE` outside the package; an HTTP client in `src/services/creem.rs`; `with_endpoint`; `reqwest` or `url` dependencies.
- Retries, idempotency keys, caching, Creem product listing, checkout/session retrieval, subscription retrieval, invoice PDF download or refund methods beyond the five trait operations.
- Webhook secret use or verification; webhook route/event changes (already #21/#95/#96).
- Authentication around billing operations; callers add authorization in later issues.
- A migration, model, factory, seeder, rate limit, mail, notification, language file, new `PAGE_TEXTS` entry, page, component, shadcn/ui part or npm package.
- Changing `src/config/plans.rs`, `src/actions/billing.rs`, `src/listeners/billing.rs`, `src/testing.rs` or the existing routes, limits, envelope shape or error rendering.
- Restoring PR #88's HTTP code, response types or `Creem` config section; PR #88 is closed and not merged.

## Open questions

1. **What type is `Invoice.description`?** Resolved: `Option<String>`, matching the package `Transaction.description: Option<String>`, so a transaction without a description gives `None` and the frontend can distinguish no description from an empty one. The contract and test plan are unchanged.
2. **Are there other open questions?** No. The timeout is a fixed 10 seconds in `with_config`; the key is read only in the package; the package retry defaults stay; no screen part is added.
