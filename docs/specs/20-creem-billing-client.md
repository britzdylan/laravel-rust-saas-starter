# #20 Add the Creem billing client

## Goal

The application can call Creem through one billing-provider contract: create a checkout with the team id in its metadata, make a customer portal link, cancel a subscription, list recent invoices and change the customer email. Tests replace Creem with an in-memory fake and never call Creem. The app starts without Creem keys, and tells pages that billing is off.

Depends on #19 (in `master`): `Plans`, `Subscription`, `SubscriptionStatus`, `PlanLimit`, `E_PLAN_REQUIRED` and the shared props of `HandleInertiaRequests`. Framework version check: installed `laravel-rust` 0.7.0 is up to date. This issue adds no page and no production route. There is no screen part.

## User stories

A "provider" is `dyn BillingProvider` resolved from the application container. A "recorded request" is a request in `laravel::http::client::fake()`. `creem_test_key` is the test API key unless a case says otherwise. The Creem base URL is `https://test-api.creem.io` when `CREEM_TEST_MODE` is true (the default) and `https://api.creem.io` when it is false.

### US1: As a developer, I can call the five Creem operations through one provider

- Good cases:
  - US1.1: A test app has `CREEM_API_KEY=creem_test_key` and `CREEM_TEST_MODE=true`; a fake HTTP client answers `POST https://test-api.creem.io/v1/checkouts` with `{ "id": "ch_123", "checkout_url": "https://creem.io/checkout/abc" }`. `create_checkout(CheckoutRequest { product_id: "prod_pro_monthly", success_url: "https://app.test/teams/7/billing/return", customer_email: "owner@example.com", team_id: 7 })` returns `Ok(Checkout { id: "ch_123", url: "https://creem.io/checkout/abc" })`. The fake recorded one request: method POST, URL `https://test-api.creem.io/v1/checkouts`, header `x-api-key` = `creem_test_key`, header `accept` = `application/json`, and JSON body `{ "product_id": "prod_pro_monthly", "success_url": "https://app.test/teams/7/billing/return", "customer": { "email": "owner@example.com" }, "metadata": { "team_id": "7" } }`.
  - US1.2: With `CREEM_TEST_MODE=false`, the same call sends its request to `https://api.creem.io/v1/checkouts` and keeps the same path, headers and body. With `CREEM_TEST_MODE` unset, the base URL is `https://test-api.creem.io`.
  - US1.3: `customer_portal("cust_123")` sends `POST .../v1/customers/billing` with body `{ "customer_id": "cust_123" }`. A `200` response with `{ "customer_portal_link": "https://creem.io/portal/xyz", "expires_at": "2027-01-01T00:00:00Z" }` returns `Ok("https://creem.io/portal/xyz")`.
  - US1.4: `cancel_subscription("sub_123")` sends `POST .../v1/subscriptions/sub_123/cancel` with body `{ "mode": "immediate" }`. A `200` response with `{}` returns `Ok(())`. The subscription id is encoded as one path segment with `.url_parameters`.
  - US1.5: `recent_invoices("cust_123", 3)` sends `GET .../v1/transactions/search` with query parameters `customer_id=cust_123`, `page_number=1` and `page_size=3`. A `200` response with `{ "items": [{ "id": "t2", "description": "Pro yearly", "amount": 12000, "currency": "USD", "status": "paid", "created_at": 1767225600 }, { "id": "t1", "description": "Pro monthly", "amount": 1000, "currency": "USD", "status": "paid", "created_at": 1767139200 }], "pagination": { "total_records": 2, "total_pages": 1, "current_page": 1, "next_page": null, "prev_page": null } }` returns two `Invoice` values in that order, with `created_at` equal to `Timestamp` values for 1767225600 and 1767139200 UTC and the other fields as given.
  - US1.6: `update_customer_email("cust_123", "new@example.com")` sends `PATCH .../v1/customers` with body `{ "customer_id": "cust_123", "email": "new@example.com" }`. A `200` response with a customer object returns `Ok(())`.
  - US1.7: Every request sends the API key only in header `x-api-key`, sends `accept: application/json`, and uses a 10-second timeout. No request puts the key in the URL, query string, body or a log field.
- Bad cases:
  - US1.8: Creem answers a non-2xx status for any operation (for example `401`, `404`, `422` or `500`). Result: the operation returns `Err` whose status is 502 and whose rendered API code is `E_BILLING`; the fake recorded the one request. The API route `GET /api/test/billing/portal` answers HTTP 502 with JSON `{ "success": false, "message": "E_BILLING", "status": 502 }`.
  - US1.9: The HTTP client fails to connect (`client::failed_connection()`), times out, or a `200` response has invalid JSON or misses a required field (`id`, `checkout_url`, `customer_portal_link`, `items`, a transaction field, or a valid Unix-second `created_at`). Result: the operation returns the same 502 `E_BILLING` error, without a panic; a chatty or malformed Creem response never reaches the caller as text.
  - US1.10: The operation runs while `CREEM_API_KEY` is unset or blank. Result: it returns the same 502 `E_BILLING` error and sends no HTTP request (the HTTP fake recorded zero requests).

### US2: As a developer on a test, I can replace Creem with a fake provider

- Good cases:
  - US2.1: `FakeBilling::new()` (same as `Default`) implements `BillingProvider`. Its default results are `Checkout { id: "ch_fake", url: "https://creem.test/checkout" }`, portal `"https://creem.test/portal"`, `Ok(())` for cancel and email update, and `[]` for invoices. `app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>)` makes `Inject<dyn BillingProvider>` in a handler resolve the fake and sends zero HTTP requests.
  - US2.2: `.checkout("ch_2", "https://creem.test/checkout/2")`, `.portal("https://creem.test/portal/2")`, `.invoices(vec![invoice])` set the results. The fake records each call: checkout requests in order, portal customer ids in order, canceled subscription ids in order, invoice `(customer_id, limit)` pairs in order, and email `(customer_id, email)` pairs in order. Accessors return a copy of each recorded list.
  - US2.3: `.fail(BillingOperation::RecentInvoices)` makes only `recent_invoices` return `Err` with status 502 and code `E_BILLING`; the other four operations keep their configured results. The call that fails is still recorded. Multiple `.fail(..)` calls add operations to fail.
- Bad cases:
  - US2.4: The application is built with `CREEM_API_KEY` set to a real-looking key; the test swaps in `FakeBilling` before the request. Result: the request uses the fake, and the HTTP client fake records zero requests. Swapping the fake does not change the shared `billing_enabled` prop or `Creem::is_configured()`.
  - US2.5: A test swaps `FakeBilling::new().fail(BillingOperation::CreateCheckout)` and sends `GET /api/test/billing/portal`. Result: the portal operation is not configured to fail, so it answers 200; a checkout call through the same provider returns 502 `E_BILLING`. Only the configured operation fails.

### US3: As an operator, a Creem error becomes an `E_*` code and logs never contain the API key

- Good cases:
  - US3.1: With `CREEM_API_KEY=creem_test_key`, a provider call fails with HTTP `500` or `401`. Result: the response is 502 `E_BILLING`; the error logs a `warn` line with message `Creem request failed`, field `operation` equal to the operation name (`create_checkout`, `customer_portal`, `cancel_subscription`, `recent_invoices` or `update_customer_email`) and field `status` equal to the HTTP status as a number. No log field contains the API key, request body, response body or customer email.
  - US3.2: The provider calls a logging app with `LOG_CHANNEL=daily`, `LOG_FORMAT=json` and `LOG_LEVEL=debug`, performs a successful call and a failing call, then drops the logger. Result: no log line in the daily file contains the string `creem_test_key`, and no API response body or error text contains it. The failing call has a `warn` line `Creem request failed` with the operation field. A transport or timeout failure logs that same message without a `status` field.
- Bad cases:
  - US3.3: Creem answers `401` with a body that repeats the API key (or any text), or the client returns an error whose message contains the key. Result: the returned error is still only the 502 `E_BILLING` failure, the API JSON has `"message": "E_BILLING"`, and the warning log has only `operation` and `status`; the key and Creem's body are absent.

### US4: As an operator, the app starts without Creem keys, and pages know that billing is off

- Good cases:
  - US4.1: A fresh app starts with no `CREEM_API_KEY` and no `CREEM_WEBHOOK_SECRET`; `GET /login` answers 200 and its shared props have `billing_enabled` equal to `false`. `app.config().section::<Creem>().is_configured()` is `false`. The same holds when `CREEM_API_KEY` is an empty string or only spaces. No HTTP request is made at boot.
  - US4.2: With `CREEM_API_KEY=creem_test_key`, the shared `billing_enabled` prop is `true` on `/login` and on a signed-in team dashboard. The config section also reads `CREEM_WEBHOOK_SECRET=whsec_test_secret` as `Some("whsec_test_secret")` and `CREEM_TEST_MODE=false` as `test_mode = false`. Without `CREEM_TEST_MODE`, `test_mode` is `true`.
  - US4.3: `.env.example` contains `CREEM_API_KEY=`, `CREEM_WEBHOOK_SECRET=` and `CREEM_TEST_MODE=true` with a comment that an empty key turns billing off; `.env.production.example` contains `CREEM_API_KEY=`, `CREEM_WEBHOOK_SECRET=` and `CREEM_TEST_MODE=false` with the same comment. The app still starts and answers requests with no key.
- Bad cases:
  - US4.4: With no key or a blank key, a call through the provider returns 502 `E_BILLING` and makes no request (US1.10). A page request in the same app still answers 200; `billing_enabled` is `false`, not an error.

## Packages

### Requirements and search

1. A billing-provider trait for create checkout (team id in metadata), customer portal link, cancel subscription, recent invoices and change customer email.
2. A Creem implementation using the framework HTTP client, with test/live base URLs, `x-api-key` authentication, a 10-second timeout and errors mapped to an `E_*` code without key leakage.
3. A fake provider for tests that records calls, returns configured results and can fail selected operations, swappable with `swap_as`.
4. Settings for API key, webhook secret and test mode in both example environment files; the app starts without keys and reports billing off.
5. No screen part.

Looked in the installed Laravel for Rust 0.7.0 docs (`container.md`, `http-client.md`, `configuration.md`, `testing.md`, `logging.md`, `errors.md`), `Cargo.toml`, `Cargo.lock`, `package.json`, `packages/` (empty), `src/config/services.rs`, `src/app.rs`, `src/http/codes.rs`, `src/http/envelope.rs`, `src/http/middleware/handle_inertia_requests.rs`, `src/safe_http.rs` and the current Creem API documentation (`docs.creem.io`: create checkout, generate customer links, cancel subscription, search transactions, update a customer, test mode). Searched crates.io with `cargo search creem`, `cargo search 'laravel-rust billing'`, `cargo search billing`, `cargo search 'payment creem'` and `cargo search 'billing client'`, and read candidate manifests with `cargo info`. There is no new screen part, so no shadcn/ui `add` or npm package is needed.

| Candidate | Requirements 1–4 | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Partly: the framework HTTP client with `.header`, `.json`, `.query`, `.url_parameters`, `.timeout` and `client::fake()`, container trait contracts with `singleton_as`/`swap_as`, `Section` config, `envelope::fail` and `codes`, and logging. It has no Creem client, billing trait or fake. | Already installed. The request shapes, response mapping, error mapping, fake, settings and tests are ours; well over 20% remains. |
| Application code | Partly: `Envelope`, `codes`, `HandleInertiaRequests` shared props, `Team` and `Subscription` exist. No services module exists. | Build on these. |
| [`rupirate-cashier` 0.7.0](https://crates.io/crates/rupirate-cashier) | Not met: Stripe/Paddle customers, subscriptions, checkout, portal and invoices; no Creem provider, no `x-api-key` Creem API, no Creem response shapes. | MIT, supports `laravel-rust` 0.7. Using it still leaves the Creem implementation, trait, fake, settings and tests; more than 20% remains. Ineligible. |
| [`rullst-capital` 13.1.0](https://crates.io/crates/rullst-capital) | Not met: provider-neutral Stripe/InfinitePay adapters on its own axum/actix stack; no Creem, no framework container or HTTP-client integration. | MIT, no `laravel-rust` 0.7 integration. Ineligible. |
| No Rust Creem SDK | Not met | `cargo search creem` returns only unrelated crates; `cargo info creem` finds no crate. |
| [`async-trait` 0.1.92](https://crates.io/crates/async-trait) | Supporting utility, not a billing implementation: the framework's `container.md` requires it to make `async fn` methods callable through `dyn Trait`. | MIT OR Apache-2.0, already in `Cargo.lock` 0.1.92 as a transitive dependency. Add `async-trait = "0.1"` to `Cargo.toml` as a direct dependency; it adds no feature work. |

**Decision: build the trait, Creem provider, fake and settings on the installed framework and add `async-trait = "0.1"` to `Cargo.toml` for the trait contract. Add no Creem package, no other Cargo package and no npm package.** No package supplies Creem and more than 20% of the issue remains. Framework version check: `node .agents/skills/checking-framework-version/scripts/check.mjs` gives `RESULT: up-to-date` for `laravel-rust` 0.7.0.

## Backend tasks

- [ ] In `Cargo.toml`, add `async-trait = "0.1"` under `[dependencies]`. Do not add a Creem package, `reqwest` or `url`; import reqwest types only from `laravel::http::client::reqwest` when needed.
- [ ] In `src/config/services.rs`, add the `Creem` section from the contract: `api_key: Option<String>` (`CREEM_API_KEY`), `webhook_secret: Option<String>` (`CREEM_WEBHOOK_SECRET`), `test_mode: bool` (`CREEM_TEST_MODE`, default `true`), and `pub fn is_configured(&self) -> bool` that trims `api_key` and is true only for a non-empty value. Do not make any field required. Do not add a `CREEM_TIMEOUT` setting; the client uses 10 seconds.
- [ ] Add `src/services/mod.rs` with `pub mod billing; pub mod creem;` and `pub mod services;` in `src/lib.rs`.
- [ ] Add `src/services/billing.rs` with `BillingProvider`, `CheckoutRequest`, `Checkout`, `Invoice`, `BillingOperation`, `FakeBilling` and `pub fn unavailable() -> laravel::Error` exactly as the contract says. Put `#[async_trait]` on the trait and on both implementations (`FakeBilling` and `CreemBilling`). `unavailable()` returns `envelope::fail(502, codes::E_BILLING)`. Derive the types and their traits as in the contract; re-export nothing from `src/config/plans.rs`.
- [ ] Add `src/services/creem.rs` with `CreemBilling` and the constructors `from_config(&Creem) -> Self` and `with_endpoint(api_key: &str, base_url: &str, timeout: ExactDuration) -> Self` from the contract. `from_config` trims and stores `api_key` as `None` when absent or blank, chooses the base URL from `test_mode`, and uses 10 seconds. `with_endpoint` is for a local test server. Implement the five methods with the exact paths, methods, bodies, query values, headers, 10-second `.timeout(..)`, response mapping and error handling of the contract. Do not use `app::safe_http` (Creem is a fixed host, not a user URL) and do not use retries.
- [ ] In every Creem method, check `api_key` first: when it is `None`, return `unavailable()` before building or sending a request. Send through `laravel::http::client` (`post`, `get`, `patch`) so `client::fake()` intercepts it. Use `.header("x-api-key", key)`, `.accept_json()`, and `.json(..)` for bodies. Do not call `ensure_successful`; check `response.successful()` after await. Map every transport/timeout error, non-2xx status, JSON decode error and invalid `created_at` to `unavailable()` and log the warning of the contract with only `operation` and, when an HTTP status exists, `status`. Never log the API key, request or response body, or email. `error.to_string()` and the failure must not include the key.
- [ ] In `src/services/billing.rs`, implement `FakeBilling` with `Mutex` state so `&self` methods record calls. Use the builder methods and accessors of the contract. A failed operation records the call, then returns `Err(unavailable())`. Swapping the fake must not alter config or `billing_enabled`.
- [ ] In `src/app.rs`, inside the existing `with_services(|app| { .. })`, register the provider with `app.singleton_as(async |app| { let settings = app.config().section::<Creem>().clone(); Ok(Arc::new(CreemBilling::from_config(&settings)) as Arc<dyn BillingProvider>) })`. Add the needed `std::sync::Arc` and crate imports. Do not register a concrete `CreemBilling` name separately.
- [ ] In `src/http/codes.rs`, add `E_BILLING => "The billing service is not available."` to `codes![..]` in alphabetical order. It is then in `codes::ALL` and `code_texts()`.
- [ ] In `src/http/middleware/handle_inertia_requests.rs`, add the shared prop `billing_enabled => laravel::config().section::<Creem>().is_configured()` alongside the other shared props. Keep every existing shared prop and its shape unchanged. Do not add an own page prop.
- [ ] In `.env.example`, add `CREEM_API_KEY=`, `CREEM_WEBHOOK_SECRET=` and `CREEM_TEST_MODE=true` near the Creem product ids, with a one-line comment that an empty `CREEM_API_KEY` turns billing off. In `.env.production.example`, add the same three with `CREEM_TEST_MODE=false` and the same comment.
- [ ] Do not change `src/testing.rs`, `team.rs`, `subscription.rs`, `plans.rs`, migrations, routes, limits, rate limits, mail, language files or `PAGE_TEXTS`.
- [ ] Add the functional tests and the single logging test in the test plan. The test-only route `GET /api/test/billing/portal` lives only in `tests/billing.rs` and is added with `with_routing`; no production handler or route uses billing.

## Frontend tasks

- [ ] In `resources/js/types/index.ts`, add `billing_enabled: boolean` to `SharedProps`. Add no page, component, shadcn/ui part, npm package or visible text; no page reads `billing_enabled` in this issue. Run `npm run types:check`, `npm run check` and `npm run build`.

## Contract

### Routes

No production route is added or changed. The test file `tests/billing.rs` may add a test-only route inside `routing.api`:

| Method and path | Handler | Middleware | Result |
| --- | --- | --- | --- |
| `GET /api/test/billing/portal` | test-only `async fn billing_portal(billing: Inject<dyn BillingProvider>) -> laravel::Result<Json<Value>>`: calls `billing.customer_portal("cust_123").await?` and returns `Json({ "url": url })` | none | With the default fake response, 200 `{ "url": "https://creem.test/portal" }`. With a Creem or fake `customer_portal` failure, HTTP 502 and `{ "success": false, "message": "E_BILLING", "status": 502 }` by the existing `envelope::render_error`. With a swapped `FakeBilling`, the fake receives `customer_portal("cust_123")`. |

No other route is added. No CSRF, auth or rate-limit rule changes.

### Config section

`src/config/services.rs`:

| Field | Env | Attribute and type | Default | Meaning |
| --- | --- | --- | --- | --- |
| `api_key` | `CREEM_API_KEY` | `#[env("CREEM_API_KEY")] pub api_key: Option<String>` | `None` | Creem API key sent in `x-api-key`. Unset or blank means billing is off. |
| `webhook_secret` | `CREEM_WEBHOOK_SECRET` | `#[env("CREEM_WEBHOOK_SECRET")] pub webhook_secret: Option<String>` | `None` | Creem webhook signing secret, for #21. This issue only reads and stores it. |
| `test_mode` | `CREEM_TEST_MODE` | `#[env("CREEM_TEST_MODE", default = true)] pub test_mode: bool` | `true` | `true` uses `https://test-api.creem.io`; `false` uses `https://api.creem.io`. |

`Creem::is_configured(&self) -> bool`: `self.api_key.as_deref().map(str::trim).is_some_and(|key| !key.is_empty())`. No field is `required`. The timeout is not a setting; every request has a 10-second timeout (`ExactDuration` from `10.seconds()`), and the framework client's default 10-second connect timeout remains.

### Provider trait and types

`src/services/billing.rs`, module path `app::services::billing`:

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
    pub description: String,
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

All methods return `laravel::Result`. There is no separate billing error enum and no error text in the trait.

### Creem implementation

`src/services/creem.rs`, module path `app::services::creem`. `CreemBilling` implements `BillingProvider` with `#[async_trait]`.

| Constructor | Rule |
| --- | --- |
| `pub fn from_config(settings: &Creem) -> Self` | `api_key` = trimmed non-empty `settings.api_key` as `Some(String)`, otherwise `None`. `base_url` = `https://test-api.creem.io` when `settings.test_mode` is true, otherwise `https://api.creem.io` (no trailing slash). `timeout` = 10 seconds. Never returns an error, so the app starts without keys. |
| `pub fn with_endpoint(api_key: &str, base_url: &str, timeout: ExactDuration) -> Self` | Stores the given API key (trimmed; empty gives `None`), the base URL with any trailing `/` removed, and the timeout. For tests against a local server; production code registers `from_config`. |

Every method first checks `api_key`. When it is `None`, return `Err(unavailable())` and send no request.

Common request rules: method and URL as in the table; header `x-api-key: <key>`; header `accept: application/json` (`.accept_json()`); JSON bodies via `.json(..)`; `.timeout(self.timeout)` with 10 seconds in production; no retry; no `ensure_successful`; success means `response.successful()` (2xx).

| Operation | Request | Success response mapping |
| --- | --- | --- |
| `create_checkout` | `POST {base}/v1/checkouts`, JSON body `{ "product_id": request.product_id, "success_url": request.success_url, "customer": { "email": request.customer_email }, "metadata": { "team_id": request.team_id.to_string() } }` | Deserialize `{ "id": String, "checkout_url": String }`; return `Checkout { id, url: checkout_url }`. Extra fields are ignored. |
| `customer_portal` | `POST {base}/v1/customers/billing`, JSON body `{ "customer_id": customer_id }` | Deserialize `{ "customer_portal_link": String }`; return that string. Extra fields are ignored. |
| `cancel_subscription` | `POST {base}/v1/subscriptions/{id}/cancel` with `.url_parameters([("id", subscription_id)])`, JSON body `{ "mode": "immediate" }` | Any 2xx status returns `Ok(())`; body is not decoded. |
| `recent_invoices` | `GET {base}/v1/transactions/search` with query pairs `[("customer_id", customer_id), ("page_number", "1"), ("page_size", limit.to_string())]`; no body | Deserialize `{ "items": [ { "id": String, "description": String, "amount": i64, "currency": String, "status": String, "created_at": i64 } ] }`; extra fields are ignored. Map each item in order: `created_at` becomes `Timestamp::from_second(created_at)` in UTC. A `created_at` that cannot convert fails the whole call. |
| `update_customer_email` | `PATCH {base}/v1/customers`, JSON body `{ "customer_id": customer_id, "email": email }` | Any 2xx status returns `Ok(())`; body is not decoded. |

Error rules for every operation:

| Condition | Result | Log |
| --- | --- | --- |
| `api_key` is `None` | `Err(unavailable())`; no request | No warning required |
| Client cannot send, times out, or is cancelled | `Err(unavailable())` | One `tracing::warn!(operation = operation.name(), "Creem request failed")`, with no `status` field |
| Response status is not 2xx (4xx or 5xx; includes 401, 404, 409, 422, 500) | `Err(unavailable())` | One `tracing::warn!(operation = operation.name(), status = u16, "Creem request failed")` |
| 2xx response body is not valid JSON, is missing a required field, or `created_at` cannot convert to a Timestamp | `Err(unavailable())` | One `tracing::warn!(operation = operation.name(), status = u16, "Creem request failed")` |

No log line, error message or response contains the API key, the request body, the Creem response body or the customer email. Do not log the client error's `Display`, because it may contain response text.

### Fake provider

`src/services/billing.rs`, module path `app::services::billing::FakeBilling`. `FakeBilling` implements `BillingProvider` and is `Send + Sync`.

| Item | Contract |
| --- | --- |
| `FakeBilling::new()` and `Default` | State: checkout id `"ch_fake"`, checkout url `"https://creem.test/checkout"`, portal url `"https://creem.test/portal"`, invoices `[]`, no failing operations, all recorded lists empty. |
| `pub fn checkout(self, id: &str, url: &str) -> Self` | Set the `Checkout` result. |
| `pub fn portal(self, url: &str) -> Self` | Set the `customer_portal` result string. |
| `pub fn invoices(self, invoices: Vec<Invoice>) -> Self` | Set the `recent_invoices` result list. Return it as configured regardless of `limit`. |
| `pub fn fail(self, operation: BillingOperation) -> Self` | Add an operation whose method returns `Err(unavailable())`. Repeated calls add more operations. |
| `checkout_requests(&self) -> Vec<CheckoutRequest>` | Copy of recorded checkout requests in call order. |
| `portal_requests(&self) -> Vec<String>` | Copy of recorded portal customer ids in call order. |
| `cancellations(&self) -> Vec<String>` | Copy of recorded subscription ids in call order. |
| `invoice_requests(&self) -> Vec<(String, u32)>` | Copy of recorded `(customer_id, limit)` pairs in call order. |
| `email_updates(&self) -> Vec<(String, String)>` | Copy of recorded `(customer_id, email)` pairs in call order. |

Each method records its call before returning the result or `Err(unavailable())`. `FakeBilling` makes no HTTP request. Swapping it with `app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>)` affects the provider only.

### Page props

| Page | Prop | Shape | Value |
| --- | --- | --- | --- |
| Every Inertia page | `billing_enabled` (shared) | boolean | `laravel::config().section::<Creem>().is_configured()`: `false` when `CREEM_API_KEY` is unset, empty or whitespace; `true` otherwise. Does not depend on `CREEM_WEBHOOK_SECRET` or `CREEM_TEST_MODE`, and does not change when a test swaps `BillingProvider`. |
| All pages | no new own prop | — | Existing props stay unchanged. |

No page in this issue reads `billing_enabled`. The billing page that shows the billing-off message is #22.

### Message codes

| Code | English text | HTTP status | Use |
| --- | --- | --- | --- |
| `E_BILLING` | The billing service is not available. | 502 | New `src/http/codes.rs` entry in `codes::ALL` and `code_texts()`. Returned by `unavailable()` / `envelope::fail(502, codes::E_BILLING)` for every Creem failure and for a provider call with no key. On API routes the JSON is `{ "success": false, "message": "E_BILLING", "status": 502 }`; on web pages it uses the existing error page with status 502. |

No new `M_*` code and no envelope shape change.

### Text keys

Each key is its English text. English is the source, and no language file is added.

#### Page texts (`PAGE_TEXTS` and `t()`)

None. No visible text or page is added. Do not put `E_BILLING` or the log message in `PAGE_TEXTS`.

#### Server, code and log texts (`lang::get!`, codes and logs; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `Your plan does not include this feature.` | (existing) | no change |
| `The billing service is not available.` | The billing service is not available. | new; `E_BILLING` in `src/http/codes.rs`, translated by `code_texts()` |
| `Creem request failed` | Creem request failed | new; `tracing::warn!` message for a failed Creem call, with structured fields `operation` and optional `status`; not translated and not shown to a user |

`Creem` config, `CheckoutRequest`, `Checkout`, `Invoice`, `BillingOperation`, `BillingProvider`, `FakeBilling`, `CreemBilling` and `unavailable` have no user-facing text.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Shared prop | `billing_enabled` boolean, on every Inertia page |
| TypeScript type | `SharedProps.billing_enabled: boolean` |
| Provider service | `Inject<dyn BillingProvider>`; concrete `CreemBilling`; fake `FakeBilling` swapped with `app.swap_as` |
| Error code | HTTP 502, JSON `{ "success": false, "message": "E_BILLING", "status": 502 }` |
| Log warning | JSON level `"warning"`, message `"Creem request failed"`, fields `operation` and (when an HTTP response exists) numeric `status` |
| API key in tests | `creem_test_key`; never present in log lines, response bodies or error text |

## Test plan

Add `tests/billing.rs` for the provider, Creem request/response and fake functional tests. Add `tests/billing_logs.rs` with one test that calls `app.init_logging()` (the logger belongs to the process) following the `tests/logs.rs` JSON daily-log pattern, using `LOG_CHANNEL=daily`, `LOG_FORMAT=json`, `LOG_LEVEL=debug`. Add `tests/unit/creem.rs` with `mod creem;` in `tests/unit/main.rs` for the timeout test only; a unit test is needed because the production base URL is fixed to Creem hosts, so a local test server can only be reached with `CreemBilling::with_endpoint`. Extend `tests/translations.rs` German test to assert `codes["E_BILLING"] == "[de] The billing service is not available."`. Use `app::testing::configure().with_envs([...])` for the key/test-mode variants; do not change `src/testing.rs`. Use `client::fake()` with URL patterns matching `test-api.creem.io/*` or `api.creem.io/*`. No test calls Creem. No browser test is added: this issue has no page; #22 adds the billing page and its browser test for the billing-off message.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/billing.rs`: `billing_app` with the key and test mode; `client::fake().with("test-api.creem.io/v1/checkouts", client::response().status(200).json(json!({ "id": "ch_123", "checkout_url": "https://creem.io/checkout/abc" })))`; resolve the provider with `app.resolve::<dyn BillingProvider>().await` and call `create_checkout`; assert the returned `Checkout`, the one recorded request's method, URL, `x-api-key` header, `accept` header and `data()` JSON equal to the contract body. | None: no page. | None |
| US1.2 | `tests/billing.rs`: same fake with `CREEM_TEST_MODE=false`; assert the checkout request URL is `https://api.creem.io/v1/checkouts`; a separate app without `CREEM_TEST_MODE` sends to `https://test-api.creem.io/v1/checkouts`. | None: no page. | None |
| US1.3 | `tests/billing.rs`: fake `.with("*/v1/customers/billing", client::response().status(200).json(json!({ "customer_portal_link": "https://creem.io/portal/xyz", "expires_at": "2027-01-01T00:00:00Z" })))`; call `customer_portal("cust_123")`; assert result string, recorded POST URL, method, header and body `{ "customer_id": "cust_123" }`. | None: no page. | None |
| US1.4 | `tests/billing.rs`: fake `.with("*/v1/subscriptions/sub_123/cancel", client::response().status(200).json(json!({})))`; call `cancel_subscription("sub_123")`; assert `Ok(())`, recorded POST URL `.../v1/subscriptions/sub_123/cancel`, method, header and body `{ "mode": "immediate" }`. | None: no page. | None |
| US1.5 | `tests/billing.rs`: fake `.with("*/v1/transactions/search*", client::response().status(200).json(json!({ "items": [...two transactions...], "pagination": { ... } })))`; call `recent_invoices("cust_123", 3)`; assert two `Invoice` values in order with fields and `Timestamp` values; parse the recorded request URL and assert method GET, path `/v1/transactions/search`, query pairs `customer_id=cust_123`, `page_number=1`, `page_size=3`, and header `x-api-key`. | None: no page. | None |
| US1.6 | `tests/billing.rs`: fake `.with("*/v1/customers", client::response().status(200).json(json!({ "id": "cust_123", "email": "new@example.com" })))`; call `update_customer_email("cust_123", "new@example.com")`; assert `Ok(())`, recorded PATCH URL, method, header and body `{ "customer_id": "cust_123", "email": "new@example.com" }`. | None: no page. | None |
| US1.7 | Covered by the recorded-request assertions of US1.1–US1.6: every recorded request has `x-api-key` only in that header, `accept: application/json`, and no key in its URL or body; no key is in the serialized `Checkout`/`Invoice` or in error text. | None: no page. | None |
| US1.8 | `tests/billing.rs`: for the portal route and for direct provider calls, fake answers `500`, `401`, `404`, `422`; assert each call returns `Err` with `Failure(codes::E_BILLING)` and status 502; `app.get("/api/test/billing/portal")` returns 502 JSON `{ "success": false, "message": "E_BILLING", "status": 502 }`. | None: no page. | None |
| US1.9 | `tests/billing.rs`: fake with `client::failed_connection()` and with a `200` response whose body is `"not json"` or misses `customer_portal_link`; assert each call returns status 502 `E_BILLING`, no panic. | None: no page. | `tests/unit/creem.rs`: start a local TCP listener that accepts and never answers; `CreemBilling::with_endpoint("creem_test_key", "http://127.0.0.1:<port>", 1.seconds().into())`; call `customer_portal("cust_123")` under a 3-second tokio timeout and assert it returns `E_BILLING` before the outer timeout. Reason: production base URL is fixed to Creem and cannot point to a local server. |
| US1.10 | `tests/billing.rs`: app with `CREEM_API_KEY=""` (and another with it unset); resolve provider, call each operation, assert 502 `E_BILLING` and `http.assert_nothing_sent()`. | None: no page. | None |
| US2.1 | `tests/billing.rs`: `let fake = Arc::new(FakeBilling::new()); app.swap_as(Arc::clone(&fake) as Arc<dyn BillingProvider>);` with `client::fake()`; assert `GET /api/test/billing/portal` returns `{ "url": "https://creem.test/portal" }`, `portal_requests()` is `["cust_123"]`, and `http.assert_nothing_sent()`. Resolve the fake through the container and call each default method; assert the defaults and recorded lists of the contract. | None: no page. | None |
| US2.2 | `tests/billing.rs`: fake with `.checkout("ch_2", "https://creem.test/checkout/2")`, `.portal("https://creem.test/portal/2")` and `.invoices(vec![invoice])`; call each method; assert configured results and each recorded list accessor in call order. | None: no page. | None |
| US2.3 / US2.5 | `tests/billing.rs`: fake `.fail(BillingOperation::RecentInvoices)`; assert `recent_invoices` returns 502 `E_BILLING` and is recorded, while `create_checkout`, `customer_portal`, `cancel_subscription` and `update_customer_email` still return their configured results. Another fake `.fail(BillingOperation::CreateCheckout)` answers 200 on the portal route and 502 on a checkout call. | None: no page. | None |
| US2.4 | `tests/billing.rs`: app with `CREEM_API_KEY=creem_test_key`, `client::fake()`, then `app.swap_as(FakeBilling::new())`; call the portal route; assert 200 with the fake portal URL and `http.assert_nothing_sent()`; assert `billing_enabled` stays `true` and `Creem::is_configured()` stays `true`. | None: no page. | None |
| US3.1 | `tests/billing_logs.rs`: one test with `app.init_logging()?`, JSON daily logger and debug level; perform a successful `customer_portal` and a failing one with the fake answering `500`; after `drop(logger)`, read every JSON line from the log directory; assert no line contains `"creem_test_key"`; assert the failing call has a line with level `"warning"`, message `"Creem request failed"`, `fields.operation == "customer_portal"` and `fields.status == 500`; assert no log line contains request/response body or email values; also assert the HTTP route error body has no key. | None: logging is server-side. | None |
| US3.2 | Same test as US3.1: assert a transport failure (`client::failed_connection()`) logs `"Creem request failed"` with `fields.operation` and no `status` field, and no line contains the key. | None: logging is server-side. | None |
| US3.3 | `tests/billing_logs.rs` or `tests/billing.rs`: fake answers `401` with body text containing `creem_test_key`, and direct provider call error text/route JSON contains no key; only `E_BILLING` and the warning fields of the contract appear. | None: logging is server-side. | None |
| US4.1 | `tests/billing.rs`: app with `CREEM_API_KEY` unset and another with `""`/spaces; assert app starts, `GET /login` 200 with `billing_enabled === false`, `app.config().section::<Creem>().is_configured() == false`, and no HTTP request at boot. | None: no page. | None |
| US4.2 | `tests/billing.rs`: app with `CREEM_API_KEY=creem_test_key`, `CREEM_WEBHOOK_SECRET=whsec_test_secret`, `CREEM_TEST_MODE=false`; assert `GET /login` shared `billing_enabled === true`, config fields read the values, and a default app without `CREEM_TEST_MODE` has `test_mode == true`; signed-in dashboard has `billing_enabled === true`. | None: no page. | None |
| US4.3 | `tests/billing.rs` (or a plain test): read `.env.example` and `.env.production.example`; assert both contain the three setting names, the exact values of the contract and the billing-off comment. | None: file content check. | None |
| US4.4 | `tests/billing.rs`: app with no key; `GET /login` returns 200 with `billing_enabled === false`; provider call returns 502 `E_BILLING`; `http.assert_nothing_sent()`. | None: no page. | None |
| Translation | Extend `tests/translations.rs` German test: `GET /login` with `accept-language: de` has `codes["E_BILLING"] == "[de] The billing service is not available."` (API JSON keeps the code name, not the translated text). | None: browser runs in English. | None |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check` and `npm run build`. `npm run test:e2e` has no new browser test; run it to confirm existing browser tests still pass with the new shared prop.

## Out of scope

- Receiving Creem webhooks, signature verification and subscription state updates (#21); the billing page, checkout UI, plan cards and return page (#22); usage counts and `E_PLAN_LIMIT_REACHED` (#23); limit warnings (#24); wiring cancellation to team/account deletion and email change to the customer email (#25).
- A production route, API route, handler or page that uses the billing provider; only the test-only route in `tests/billing.rs`.
- A migration, model, factory, seeder, rate limit, mail, notification, language file or new `PAGE_TEXTS` entry.
- Webhook secret use or verification; the secret is only a config field in #20.
- Retries, idempotency keys, caching, Creem product listing, checkout session retrieval, subscription retrieval, invoice PDF download or refund methods.
- Authentication around billing operations; callers add their own authorization in later issues.
- Changing the plan catalog, subscription model, invitation/member rules or `team_permissions`.

## Decisions

1. **Billing off:** #20 adds the shared `billing_enabled` prop (true when `CREEM_API_KEY` is non-blank) and `Creem::is_configured()`; #22 renders the billing-off message and adds its browser test.
2. **Error code:** a Creem failure becomes the new `E_BILLING` code with text `The billing service is not available.` and HTTP 502.
3. **Cancel mode:** `cancel_subscription` sends `{"mode": "immediate"}`, so a deleted team cannot be charged again (#25).
4. **Checkout metadata:** the team is linked with `metadata: { "team_id": "<team id as decimal string>" }` and the customer by `email`; #21 reads the string from the webhook metadata.
5. **Timeout:** the request timeout is a fixed 10 seconds, with the framework's default 10-second connect timeout and no new environment variable. The only settings are API key, webhook secret and test mode.
6. **Recent invoices:** `recent_invoices` calls `GET /v1/transactions/search` with `customer_id`, `page_number=1` and `page_size=limit` without a status filter, and maps the response order to `Invoice { id, description, amount, currency, status, created_at }`. Creem has no separate invoices endpoint.
