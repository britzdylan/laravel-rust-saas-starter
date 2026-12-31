# #93 Creem package: add checkouts and subscriptions

## Goal

An application can create and find a checkout, and can find, list, cancel, pause, resume, upgrade and update a subscription through the `laravel-creem` package. Checkout creation supports the product id, units, discount code, customer, custom fields, success URL, request id and metadata, and rejects the two ambiguous pricing payloads before anything is sent to Creem. A new `CreemError::InvalidRequest` reports those two rejections. Subscription status is a typed value with an unknown variant, `cancel` has scheduled and immediate modes, and `upgrade` has an `UpdateBehavior`. This issue adds no route, database table, page or translation text.

Depends on #92 (`Checkout` and `Subscription` build on the #92 `Product`, `Customer`, `Page`, `Mode` and `Expandable` types and the #92 package test setup). Part of #89. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. Each case is a Rust value, an error or a captured fake HTTP request that a package test reads. Package tests build an application with `common::configure().with_envs([..]).create()` (see `packages/laravel-creem/tests/common/mod.rs`), resolve `Creem` with `app.resolve::<Creem>().await`, get the client with `creem.client().expect("a configured client")`, and run `client::fake()` and the calls inside `app.scope(async move || { ... }).await`. `client::fake()` needs an application context and panics outside one. Fakes use `prevent_stray_requests()`. The default test base URL is `https://test-api.creem.io/v1`; tests set `CREEM_API_KEY=creem_key_123` unless a case says otherwise.

### US1: As an application developer, I can create and find a checkout, and the two bad pricing payloads send nothing

- Good cases:
  - US1.1: A fake answers `POST https://test-api.creem.io/v1/checkouts` with `{"id":"chk_123","mode":"test","object":"checkout","status":"pending","checkout_url":"https://checkout.creem.io/chk_123","product":"prod_1","units":2,"request_id":"req_1","future_response":"kept"}`. `client.checkouts().create(CreateCheckoutRequest { product_id: Some("prod_1".to_owned()), units: Some(2), discount_code: Some("SUMMER2024".to_owned()), customer: Some(CheckoutCustomer { id: Some("cust_1".to_owned()), email: Some("user@example.com".to_owned()), name: Some("John Doe".to_owned()), ..Default::default() }), custom_fields: Some(vec![json!({"type":"text","key":"company","label":"Company","optional":true})]), success_url: Some("https://example.com/return".to_owned()), request_id: Some("req_1".to_owned()), metadata: Some(BTreeMap::from([("plan".to_owned(), json!("pro"))])), extra: BTreeMap::from([("affiliate_code".to_owned(), json!("aff_abc123"))]), ..Default::default() })` runs. Result: `Ok(Checkout)` with `id == "chk_123"`, `status == Some("pending".to_owned())`, `checkout_url == Some("https://checkout.creem.io/chk_123".to_owned())`, `product == Some(Expandable::Id("prod_1".to_owned()))` and `extra["future_response"] == json!("kept")`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/checkouts` (no query), header `content-type: application/json`, header `accept: application/json`, header `x-api-key: creem_key_123`, and JSON body exactly `{"product_id":"prod_1","units":2,"discount_code":"SUMMER2024","customer":{"id":"cust_1","email":"user@example.com","name":"John Doe"},"custom_fields":[{"type":"text","key":"company","label":"Company","optional":true}],"success_url":"https://example.com/return","request_id":"req_1","metadata":{"plan":"pro"},"affiliate_code":"aff_abc123"}`. No optional field that the caller did not set is in the body.
  - US1.2: A fake answers `GET` with `{"id":"chk_123","mode":"test","object":"checkout","checkout_url":"https://checkout.creem.io/chk_123"}`. `client.checkouts().find("chk_123")` runs. Result: `Ok(Checkout)` with `id == "chk_123"` and `checkout_url == Some("https://checkout.creem.io/chk_123".to_owned())`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/checkouts?checkout_id=chk_123`, and no body (`request.data() == Value::Null`).
  - US1.3: A fake answers `POST https://test-api.creem.io/v1/checkouts` with a Checkout JSON. `client.checkouts().create(CreateCheckoutRequest { extra: BTreeMap::from([("price_id".to_owned(), json!("pprice_1")), ("payment_method_id".to_owned(), json!("pm_1")), ("off_session".to_owned(), json!(true))]), ..Default::default() })` runs. Result: `Ok(Checkout)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/checkouts`, and JSON body exactly `{"price_id":"pprice_1","payment_method_id":"pm_1","off_session":true}`. A direct charge with a price id and no product id passes the checks.
- Bad cases:
  - US1.4: `CreateCheckoutRequest { product_id: Some("prod_1".to_owned()), extra: BTreeMap::from([("price_id".to_owned(), json!("pprice_1"))]), ..Default::default() }` is passed to `client.checkouts().create(..)`. Result: `Err(CreemError::InvalidRequest)`; `to_string()` is `Creem request is invalid.`; converted to `laravel::Error`, `status().as_u16() == 500`; the fake recorded exactly 0 requests.
  - US1.5: `CreateCheckoutRequest { product_id: Some("prod_1".to_owned()), extra: BTreeMap::from([("payment_method_id".to_owned(), json!("pm_1"))]), ..Default::default() }` is passed to `client.checkouts().create(..)`. Result: `Err(CreemError::InvalidRequest)`; the fake recorded exactly 0 requests. A direct charge by `payment_method_id` with a product id and no price id sends nothing.
  - US1.6: `CreateCheckoutRequest { product_id: Some("prod_1".to_owned()), extra: BTreeMap::from([("off_session".to_owned(), json!(true))]), ..Default::default() }` is passed to `client.checkouts().create(..)`. Result: `Err(CreemError::InvalidRequest)`; the fake recorded exactly 0 requests. A direct charge by `off_session: true` with a product id and no price id sends nothing.

### US2: As an application developer, I can find, list, pause, resume, upgrade and update subscriptions

- Good cases:
  - US2.1: A fake answers `GET` with `{"id":"sub_123","mode":"test","object":"subscription","status":"active","product":"prod_1","customer":"cust_1","future_field":"kept"}`. `client.subscriptions().find("sub_123")` runs. Result: `Ok(Subscription)` with `id == "sub_123"`, `status == SubscriptionStatus::Active`, `product == Some(Expandable::Id("prod_1".to_owned()))`, `customer == Some(Expandable::Id("cust_1".to_owned()))` and `extra["future_field"] == json!("kept")`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/subscriptions?subscription_id=sub_123`, and no body.
  - US2.2: A fake answers `GET` on `subscriptions/search` with `{"items":[{"id":"sub_1","mode":"test","object":"subscription","status":"active"}],"pagination":{"total_records":1,"total_pages":1,"current_page":1,"next_page":null,"prev_page":null}}`. `client.subscriptions().list(SubscriptionListRequest::default())` runs. Result: `Ok(Page<Subscription>)` with 1 item and `total() == 1`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/subscriptions/search?page_number=1&page_size=20`, and no body.
  - US2.3: A fake answers `GET` on `subscriptions/search*` with an empty page. `client.subscriptions().list(SubscriptionListRequest { page: 2, page_size: 15, extra: BTreeMap::from([("product_id".to_owned(), json!("prod_1")), ("status".to_owned(), json!("active")), ("page_number".to_owned(), json!(9)), ("page_size".to_owned(), json!(99)), ("tag".to_owned(), json!("")), ("note".to_owned(), Value::Null)]) })` runs. Result: `Ok(Page<Subscription>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/subscriptions/search?product_id=prod_1&status=active&page_number=2&page_size=15`, and no body.
  - US2.4: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/pause` with a Subscription JSON. `client.subscriptions().pause("sub_123")` runs. Result: `Ok(Subscription)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123/pause`, header `content-type: application/json`, and JSON body exactly `{}`.
  - US2.5: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/resume` with a Subscription JSON. `client.subscriptions().resume("sub_123")` runs. Result: `Ok(Subscription)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123/resume`, header `content-type: application/json`, and JSON body exactly `{}`.
  - US2.6: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/upgrade` with a Subscription JSON. `client.subscriptions().upgrade("sub_123", "prod_2", UpdateBehavior::default())` runs. Result: `Ok(Subscription)`; `UpdateBehavior::default() == UpdateBehavior::ProrationChargeImmediately`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123/upgrade`, header `content-type: application/json`, and JSON body exactly `{"product_id":"prod_2","update_behavior":"proration-charge-immediately"}`.
  - US2.7: Two fakes answer `POST` on `subscriptions/sub_123/upgrade` with a Subscription JSON. `client.subscriptions().upgrade("sub_123", "prod_2", UpdateBehavior::ProrationCharge)` then `client.subscriptions().upgrade("sub_123", "prod_2", UpdateBehavior::ProrationNone)` run. Result: each is `Ok(Subscription)`; the recorded bodies are exactly `{"product_id":"prod_2","update_behavior":"proration-charge"}` and `{"product_id":"prod_2","update_behavior":"proration-none"}`.
  - US2.8: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123` with a Subscription JSON. `client.subscriptions().update("sub_123", UpdateSubscriptionRequest { items: Some(vec![UpdateSubscriptionItem { id: "sub_item_1".to_owned(), product_id: Some("prod_2".to_owned()), price_id: Some("pprice_2".to_owned()), units: Some(3), extra: BTreeMap::new() }]), update_behavior: Some(UpdateBehavior::ProrationNone), extra: BTreeMap::from([("metadata".to_owned(), json!({"plan":"pro"}))]) })` runs. Result: `Ok(Subscription)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123`, header `content-type: application/json`, and JSON body exactly `{"items":[{"id":"sub_item_1","product_id":"prod_2","price_id":"pprice_2","units":3}],"update_behavior":"proration-none","metadata":{"plan":"pro"}}`. `metadata` is sent through `extra`, not through a typed field.
  - US2.9: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123` with a Subscription JSON. `client.subscriptions().update("sub_123", UpdateSubscriptionRequest::default())` runs. Result: `Ok(Subscription)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123`, and JSON body exactly `{}`. No unset field is in the body.
- Bad cases:
  - US2.10: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/upgrade` with status `402` and body `{"error":"Payment Required","message":["subscription_change_payment_declined"],"trace_id":"trace_402"}`. `client.subscriptions().upgrade("sub_123", "prod_2", UpdateBehavior::ProrationChargeImmediately)` runs. Result: `Err(CreemError::Api { status: 402, error: "Payment Required".to_owned(), messages: vec!["subscription_change_payment_declined".to_owned()], trace_id: Some("trace_402".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `POST` does not retry.

### US3: As an application developer, cancel schedules an end-of-period cancel by default and cancels immediately on request

- Good cases:
  - US3.1: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/cancel` with a Subscription JSON. `CancelMode::default() == CancelMode::Scheduled`; `client.subscriptions().cancel("sub_123", CancelMode::default())` runs. Result: `Ok(Subscription)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123/cancel`, header `content-type: application/json`, and JSON body exactly `{"mode":"scheduled","onExecute":"cancel"}`.
  - US3.2: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/cancel` with a Subscription JSON. `client.subscriptions().cancel("sub_123", CancelMode::Immediate)` runs. Result: `Ok(Subscription)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/subscriptions/sub_123/cancel`, and JSON body exactly `{"mode":"immediate"}`. `onExecute` is absent.
- Bad cases:
  - US3.3: A fake answers `POST https://test-api.creem.io/v1/subscriptions/sub_123/cancel` with status `400` and body `{"error":"Bad Request","message":["Invalid cancel mode"],"trace_id":"trace_400"}`. `client.subscriptions().cancel("sub_123", CancelMode::Scheduled)` runs. Result: `Err(CreemError::Api { status: 400, error: "Bad Request".to_owned(), messages: vec!["Invalid cancel mode".to_owned()], trace_id: Some("trace_400".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `POST` does not retry.

### US4: As an application developer, I read every known subscription status and keep an unknown status text

- Good cases:
  - US4.1: `serde_json::from_value::<SubscriptionStatus>(json!("active"))`, `"trialing"`, `"past_due"`, `"unpaid"`, `"paused"`, `"scheduled_cancel"` and `"canceled"` run. Result: each is `Ok` with `Active`, `Trialing`, `PastDue`, `Unpaid`, `Paused`, `ScheduledCancel` and `Canceled`; serializing each variant back gives the same JSON string.
  - US4.2: A fake answers `GET` on `subscriptions?subscription_id=sub_123` with `{"id":"sub_123","mode":"test","object":"subscription","status":"incomplete"}`. `client.subscriptions().find("sub_123")` runs. Result: `Ok(Subscription)` with `status == SubscriptionStatus::Unknown("incomplete".to_owned())`; `serde_json::to_value(&subscription.status)` is `json!("incomplete")`. No error.
  - US4.3: `serde_json::from_value::<SubscriptionStatus>(json!("future_status"))` runs. Result: `Ok(SubscriptionStatus::Unknown("future_status".to_owned()))`; `serde_json::to_value(..)` is `json!("future_status")`.
- Bad cases:
  - US4.4: A fake answers `GET` on `subscriptions?subscription_id=sub_123` with `{"id":"sub_123","mode":"test","object":"subscription","status":123}`. `client.subscriptions().find("sub_123")` runs. Result: `Err(CreemError::Decode)`; the fake recorded exactly 1 request. A missing `status` field also gives `Err(CreemError::Decode)`.

## Packages

### Requirements

1. `checkouts()` with `create` and `find`, using `Checkout` and `CreateCheckoutRequest` types with an `extra` map.
2. `subscriptions()` with `find`, `list`, `cancel`, `pause`, `resume`, `upgrade` and `update`, using `Subscription`, `SubscriptionListRequest` and `UpdateSubscriptionRequest` types with an `extra` map.
3. `CreateCheckoutRequest` typed fields for product id, units, discount code, customer, custom fields, success URL, request id and metadata; `price_id`, `payment_method_id` and `off_session` only through `extra`.
4. The two pre-create checks return `CreemError::InvalidRequest` and send no HTTP request.
5. `CancelMode` with `scheduled` (default, sends `onExecute: "cancel"`) and `immediate` (omits `onExecute`); `UpdateBehavior` with `proration-charge-immediately` (default), `proration-charge` and `proration-none`.
6. `SubscriptionStatus` with `active`, `trialing`, `past_due`, `unpaid`, `paused`, `scheduled_cancel`, `canceled` and `Unknown(String)`.
7. Package integration tests under `packages/laravel-creem/tests/` with `client::fake()` and `prevent_stray_requests()`; no test calls Creem.

### Search and candidates

Looked in the installed framework's `docs/http-client.md`, `docs/packages.md` and source (`laravel-rust` 0.7.0, `laravel-rust-client` 0.7.0), root `Cargo.toml`, `packages/laravel-creem/` source and tests (`src/lib.rs`, `src/types.rs`, `src/products.rs`, `src/customers.rs`), the PHP package sources `CheckoutService.php`, `SubscriptionService.php`, `CreemClient.php` at commit `960c32f`, and the Creem API pages for create checkout, get checkout, cancel, pause, resume, search subscriptions, upgrade and update subscriptions. Searched crates.io with `cargo search creem`, `cargo search 'creem rust'` and `cargo info laravel-creem`; the only `laravel-creem` result is the local path package, and no Creem Rust crate exists. Searched npm earlier for #92; only the TypeScript Creem SDK and helper packages exist, and this issue has no frontend.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 `laravel::http::client` | Met for requests and tests: `get/post`, `url_parameters`, `query`, `json`, `client::fake()`, `response()`, request assertions. Not met: checkout and subscription types, services, pre-create checks, enum serialization and response decoding. | Already installed. Gives every HTTP primitive; the checkout and subscription layer is ours. |
| Existing package dependencies `serde` 1 (with `derive`) and `serde_json` 1 | Met for `Serialize`, `Deserialize`, `Value`, `json!` and `BTreeMap` extra maps. | Already in `packages/laravel-creem/Cargo.toml` since #91. No new dependency. |
| crates.io candidates | Not met: no Creem Rust crate and no crate for these Creem request and response types. | No candidate is eligible; more than 20% remains. |

Share of work that we must write: about 100% of the issue-specific code (request and response types, the two services, the pre-create checks, enum serialization, the new `CreemError` variant and tests). **Decision: build on the installed framework client and the existing `serde`, `serde_json` and `thiserror` dependencies. Add no external package, no frontend package and no shadcn/ui part.** Framework version check: `laravel-rust` 0.7.0 is up-to-date, so there is no upgrade task.

## Backend tasks

- [ ] Keep `packages/laravel-creem/Cargo.toml` dependencies unchanged: `laravel-rust = { version = "0.7", default-features = false }`, `thiserror = "2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`. Do not add a framework feature, database table, migration, `build.rs`, README or LICENSE.
- [ ] Export these new public items from `packages/laravel-creem/src/lib.rs` (you may split the code into modules such as `checkouts.rs`, `subscriptions.rs` and additions to `types.rs`): `CheckoutService`, `SubscriptionService`, `Checkout`, `CreateCheckoutRequest`, `CheckoutCustomer`, `Subscription`, `SubscriptionItem`, `SubscriptionListRequest`, `SubscriptionStatus`, `CancelMode`, `UpdateBehavior`, `UpdateSubscriptionRequest`, `UpdateSubscriptionItem`. Keep the existing exports `Creem`, `CreemConfig`, `CreemProfile`, `CreemError`, `CreemServiceProvider`, `CreemClient`, `ProductService`, `CustomerService`, `Product`, `Customer`, `CreateProductRequest`, `UpdateCustomerRequest`, `ProductListRequest`, `CustomerListRequest`, `Page`, `Pagination`, `Mode` and `Expandable` and their behavior from #90, #91 and #92 unchanged. Use `BTreeMap<String, serde_json::Value>` as the `extra` map type everywhere.
- [ ] Add `CreemError::InvalidRequest` to `CreemError` with no fields, `#[error("Creem request is invalid.")]` and `#[status(500)]`, and add the manual `Debug` arm `InvalidRequest` that prints only the name. Keep the five existing variants, their `Display` texts, statuses and `Debug` output unchanged. Do not add any other `CreemError` variant.
- [ ] Add `CreemClient::checkouts(&self) -> CheckoutService<'_>` and `CreemClient::subscriptions(&self) -> SubscriptionService<'_>`. `CheckoutService<'a>` and `SubscriptionService<'a>` hold `client: &'a CreemClient`, derive `Clone, Copy`, and expose the exact method signatures of the contract. Each method calls the existing `CreemClient::get` or `post` with the paths, queries and bodies of the contract, so #91 headers, base URL, retries, errors and `client::fake()` work unchanged. Do not add a public constructor for the services and do not put the service methods on `Creem` itself.
- [ ] Define the enum types exactly as in the contract:
  - `CancelMode` with `Scheduled` and `Immediate`, `Default = Scheduled`, serializing and deserializing `"scheduled"` and `"immediate"`. Derive `Clone, Copy, Debug, PartialEq, Eq`.
  - `UpdateBehavior` with `ProrationChargeImmediately`, `ProrationCharge` and `ProrationNone`, `Default = ProrationChargeImmediately`, serializing and deserializing `"proration-charge-immediately"`, `"proration-charge"` and `"proration-none"`. Derive `Clone, Copy, Debug, PartialEq, Eq`. Any other string is a deserialize error.
  - `SubscriptionStatus` with `Active`, `Trialing`, `PastDue`, `Unpaid`, `Paused`, `ScheduledCancel`, `Canceled` and `Unknown(String)`, deriving `Clone, Debug, PartialEq, Eq`. Deserialize `"active"`, `"trialing"`, `"past_due"`, `"unpaid"`, `"paused"`, `"scheduled_cancel"` and `"canceled"` to the matching variants; any other JSON string becomes `Unknown(that string)`. Serialize the known variants to their string and `Unknown(s)` to `s`. A non-string JSON value is a decode error.
- [ ] Define the response types `Checkout`, `Subscription` and `SubscriptionItem` with public fields and the exact field names and types of the contract. All derive `Clone, Debug, PartialEq, Serialize, Deserialize` and have `#[serde(flatten)] pub extra: BTreeMap<String, Value>`. Every optional field is `Option<..>` and becomes `None` when absent or JSON `null`. An unknown JSON field goes into `extra` and does not cause an error. A missing required field (`Checkout.id`, `Checkout.mode`, `Checkout.object`, `Subscription.id`, `Subscription.mode`, `Subscription.object`, `Subscription.status`, `SubscriptionItem.id`, `SubscriptionItem.mode`, `SubscriptionItem.object`) is a decode error.
- [ ] Define the request types `CreateCheckoutRequest`, `CheckoutCustomer`, `UpdateSubscriptionRequest`, `UpdateSubscriptionItem` and `SubscriptionListRequest` with public fields and the exact field names and types of the contract. `CreateCheckoutRequest`, `CheckoutCustomer`, `UpdateSubscriptionRequest` and `UpdateSubscriptionItem` derive `Serialize, Clone, Debug, Default, PartialEq`; each optional field has `#[serde(skip_serializing_if = "Option::is_none")]`, and `extra` has `#[serde(flatten)]`. A key in `extra` that has the same name as a declared typed field does not override or duplicate the typed field in the serialized JSON. Do not derive `Deserialize` on these request types. `SubscriptionListRequest` derives `Clone, Debug, PartialEq` and implements `Default` with `page = 1`, `page_size = 20` and an empty `extra`.
- [ ] Implement `checkouts().create(request)` with `POST "checkouts"` and the serialized `CreateCheckoutRequest` as the JSON body. Before sending, serialize the request to a JSON object and run the two checks of the contract on that body, matching the PHP `CheckoutService::validateCreatePayload` semantics without trimming: for `product_id`, `price_id` and `payment_method_id`, a key is present when it exists in the body map and its value is neither JSON `null` nor the JSON empty string `""` (any other value, including a whitespace-only string or a non-string value, counts as present); `off_session` is true only when the value is JSON `true`. On either failing check return `Err(CreemError::InvalidRequest)` and send no HTTP request. Otherwise send the body with `client.post("checkouts", &[], body)` and return the decoded `Checkout`. Do not add typed fields for `price_id`, `payment_method_id` or `off_session`, do not add extra checks, and do not trim or drop `extra` keys other than the declared-name rule.
- [ ] Implement `checkouts().find(checkout_id)` with `GET "checkouts"` and query `[("checkout_id", checkout_id)]`, returning `Checkout`.
- [ ] Implement `subscriptions().find(subscription_id)` with `GET "subscriptions"` and query `[("subscription_id", subscription_id)]`, returning `Subscription`. Implement `subscriptions().list(request)` with `GET "subscriptions/search"` and the list query built by the existing `build_list_query` helper with no typed filters, using its `extra`, `page` and `page_size` rules (extra keys ascending, skip `page_number`, `page_size`, JSON `null`, empty or blank strings, arrays and objects; then `page_number`, then `page_size`), returning `Page<Subscription>`.
- [ ] Implement `subscriptions().cancel(subscription_id, mode)` with `POST "subscriptions/{id}/cancel"`, url parameter `[("id", subscription_id)]`, and a JSON body from `mode`: `Scheduled` sends exactly `{"mode":"scheduled","onExecute":"cancel"}`; `Immediate` sends exactly `{"mode":"immediate"}` with no `onExecute` key. Return `Subscription`.
- [ ] Implement `subscriptions().pause(subscription_id)` with `POST "subscriptions/{id}/pause"`, url parameter `[("id", subscription_id)]`, JSON body `{}`, returning `Subscription`. Implement `subscriptions().resume(subscription_id)` with `POST "subscriptions/{id}/resume"`, url parameter `[("id", subscription_id)]`, JSON body `{}`, returning `Subscription`.
- [ ] Implement `subscriptions().upgrade(subscription_id, product_id, update_behavior)` with `POST "subscriptions/{id}/upgrade"`, url parameter `[("id", subscription_id)]`, and JSON body exactly `{"product_id": product_id, "update_behavior": update_behavior}` using the enum's string value (always send `update_behavior`, including the default). Return `Subscription`.
- [ ] Implement `subscriptions().update(subscription_id, request)` with `POST "subscriptions/{id}"`, url parameter `[("id", subscription_id)]`, and the serialized `UpdateSubscriptionRequest` as the JSON body (an empty request sends `{}`). Do not put `subscription_id` in the body. Do not add a typed `metadata` field; `metadata` goes through `extra`. Return `Subscription`.
- [ ] Implement path building with the framework's `url_parameters` (template `subscriptions/{id}/...`, pair `("id", subscription_id)`), never with `format!`. Use no leading `/` on paths.
- [ ] Keep the existing tests in `packages/laravel-creem/tests/config.rs`, `tests/service.rs`, `tests/client.rs`, `tests/errors.rs`, `tests/products.rs`, `tests/customers.rs` and `tests/types.rs` passing. Do not edit any existing test file under `packages/laravel-creem/tests/`; the `tester` agent owns the new tests and writes them from the Test plan.
- [ ] Do not change `src/app.rs`, `src/config/`, routes, middleware, rate limits, message codes, language files, `.env.example`, `.env.production.example`, `README.md`, database migrations, mail views, commands, webhook handling or any file under `resources/`. Do not add an application-level `Creem` config section, a route, a page, a `BillingProvider` or a new framework dependency.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Routes, request fields, page props, message codes and text keys

None. This issue adds no route, request field, validation rule, page prop, Inertia shared prop, message code, text key, language file, email, notification or frontend change.

### Public API

| Item | Contract |
| --- | --- |
| Package exports | Add `CheckoutService`, `SubscriptionService`, `Checkout`, `CreateCheckoutRequest`, `CheckoutCustomer`, `Subscription`, `SubscriptionItem`, `SubscriptionListRequest`, `SubscriptionStatus`, `CancelMode`, `UpdateBehavior`, `UpdateSubscriptionRequest`, `UpdateSubscriptionItem` to the crate root. Keep all existing exports from #90 to #92. |
| `CreemClient::checkouts(&self)` | Returns `CheckoutService<'_>` that borrows the client. No result and no allocation of a client. |
| `CreemClient::subscriptions(&self)` | Returns `SubscriptionService<'_>` that borrows the client. No result and no allocation of a client. |
| `CheckoutService` methods | `pub async fn create(&self, request: CreateCheckoutRequest) -> Result<Checkout, CreemError>`; `pub async fn find(&self, checkout_id: &str) -> Result<Checkout, CreemError>`. |
| `SubscriptionService` methods | `pub async fn find(&self, subscription_id: &str) -> Result<Subscription, CreemError>`; `pub async fn list(&self, request: SubscriptionListRequest) -> Result<Page<Subscription>, CreemError>`; `pub async fn cancel(&self, subscription_id: &str, mode: CancelMode) -> Result<Subscription, CreemError>`; `pub async fn pause(&self, subscription_id: &str) -> Result<Subscription, CreemError>`; `pub async fn resume(&self, subscription_id: &str) -> Result<Subscription, CreemError>`; `pub async fn upgrade(&self, subscription_id: &str, product_id: &str, update_behavior: UpdateBehavior) -> Result<Subscription, CreemError>`; `pub async fn update(&self, subscription_id: &str, request: UpdateSubscriptionRequest) -> Result<Subscription, CreemError>`. |
| `CreemError::InvalidRequest` | Unit variant (no fields). `Display` text exact: `Creem request is invalid.`. Response status `500` through `#[derive(Status)]`. `Debug` output: `InvalidRequest`. |

### Request paths, queries and bodies

All paths are relative to the base URL from #91 (default test `https://test-api.creem.io/v1`). Query pairs are passed to the framework `.query(..)` in the listed order. JSON bodies are passed to `.json(..)`. Path parameters use the template `{id}` and are passed to `.url_parameters(&[("id", subscription_id)])`; the framework percent-encodes the value as one path segment.

| Method | HTTP | Path | Query | Body | Success result |
| --- | --- | --- | --- | --- | --- |
| `checkouts().create` | `POST` | `checkouts` | none | JSON of `CreateCheckoutRequest` after the pre-create checks | `Checkout` |
| `checkouts().find` | `GET` | `checkouts` | `[("checkout_id", checkout_id)]` | none | `Checkout` |
| `subscriptions().find` | `GET` | `subscriptions` | `[("subscription_id", subscription_id)]` | none | `Subscription` |
| `subscriptions().list` | `GET` | `subscriptions/search` | `extra` filters ascending, then `("page_number", page)`, `("page_size", page_size)` | none | `Page<Subscription>` |
| `subscriptions().cancel` scheduled | `POST` | `subscriptions/{id}/cancel` | none | `{"mode":"scheduled","onExecute":"cancel"}` | `Subscription` |
| `subscriptions().cancel` immediate | `POST` | `subscriptions/{id}/cancel` | none | `{"mode":"immediate"}` | `Subscription` |
| `subscriptions().pause` | `POST` | `subscriptions/{id}/pause` | none | `{}` | `Subscription` |
| `subscriptions().resume` | `POST` | `subscriptions/{id}/resume` | none | `{}` | `Subscription` |
| `subscriptions().upgrade` | `POST` | `subscriptions/{id}/upgrade` | none | `{"product_id": product_id, "update_behavior": behavior}` | `Subscription` |
| `subscriptions().update` | `POST` | `subscriptions/{id}` | none | JSON of `UpdateSubscriptionRequest` | `Subscription` |

List query rules for `SubscriptionListRequest`: `page` and `page_size` default to `1` and `20` and are always the last two pairs (`page_number`, `page_size`). `extra` keys are sent in ascending key order. Skip keys `page_number` and `page_size`. Skip a value that is JSON `null`, a string whose trimmed value is empty, an array or an object. Send a string as its text, a number as its JSON text and a bool as `true` or `false`. No filter replaces `page_number` or `page_size`.

### Pre-create checks

Compute these from the serialized body map (declared fields of `CreateCheckoutRequest` plus `extra`, after the declared-name rule), matching the PHP `CheckoutService::validateCreatePayload` semantics without trimming:

- A key is present when it exists in the body map, its value is not JSON `null` and its value is not the JSON empty string `""`. Any non-null, non-`""` value counts as present, including a whitespace-only string and a non-string value (PHP `isset($data[key]) && $data[key] !== ''`). `product_id`, `price_id` and `payment_method_id` are checked this way. A key that is absent or JSON `null` is not present.
- `off_session` is true only when the value is JSON `true`.
- `has_product_id` is whether `product_id` is present. `has_price_id` is whether `price_id` is present. `is_direct_charge` is `payment_method_id` present or `off_session` true.

| Condition | Result |
| --- | --- |
| `has_product_id` and `has_price_id` | `Err(CreemError::InvalidRequest)`; no HTTP request. |
| `has_product_id` and not `has_price_id` and `is_direct_charge` | `Err(CreemError::InvalidRequest)`; no HTTP request. |
| Any other combination | Send the request body to `POST checkouts`. |

`price_id`, `payment_method_id` and `off_session` have no typed fields in `CreateCheckoutRequest`; they are accepted only through `extra` and the checks read them there.

### Enum types

| Type | Variants | JSON strings | Rules |
| --- | --- | --- | --- |
| `CancelMode` | `Scheduled` (default), `Immediate` | `"scheduled"`, `"immediate"` | Derives `Clone, Copy, Debug, PartialEq, Eq`; implements `Default` as `Scheduled`; serializes and deserializes only these strings. |
| `UpdateBehavior` | `ProrationChargeImmediately` (default), `ProrationCharge`, `ProrationNone` | `"proration-charge-immediately"`, `"proration-charge"`, `"proration-none"` | Derives `Clone, Copy, Debug, PartialEq, Eq`; implements `Default` as `ProrationChargeImmediately`; serializes and deserializes only these strings. |
| `SubscriptionStatus` | `Active`, `Trialing`, `PastDue`, `Unpaid`, `Paused`, `ScheduledCancel`, `Canceled`, `Unknown(String)` | `"active"`, `"trialing"`, `"past_due"`, `"unpaid"`, `"paused"`, `"scheduled_cancel"`, `"canceled"` | Derives `Clone, Debug, PartialEq, Eq`. Any other JSON string becomes `Unknown(original)`; serializing `Unknown(s)` gives `s`. A non-string JSON value is a decode error. |

### Response types

All fields are public. All types derive `Clone, Debug, PartialEq, Serialize, Deserialize`, and unknown JSON fields go into `extra` without error. `extra` is always `BTreeMap<String, serde_json::Value>`.

`Checkout`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `status` | `Option<String>` |
| `request_id` | `Option<String>` | `product` | `Option<Expandable<Product>>` |
| `units` | `Option<u32>` | `custom_price` | `Option<u64>` |
| `trial_period_days` | `Option<u32>` | `order` | `Option<Value>` |
| `subscription` | `Option<Expandable<Subscription>>` | `customer` | `Option<Expandable<Customer>>` |
| `custom_fields` | `Option<Vec<Value>>` | `checkout_url` | `Option<String>` |
| `success_url` | `Option<String>` | `license_keys` | `Option<Vec<Value>>` |
| `feature` | `Option<Value>` | `metadata` | `Option<BTreeMap<String, Value>>` |
| `discount` | `Option<Value>` | `extra` | `BTreeMap<String, Value>` |

`Subscription`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `status` | `SubscriptionStatus` (required) |
| `product` | `Option<Expandable<Product>>` | `customer` | `Option<Expandable<Customer>>` |
| `items` | `Option<Vec<SubscriptionItem>>` | `collection_method` | `Option<String>` |
| `last_transaction_id` | `Option<String>` | `last_transaction` | `Option<Value>` |
| `last_transaction_date` | `Option<String>` | `next_transaction_date` | `Option<String>` |
| `current_period_start_date` | `Option<String>` | `current_period_end_date` | `Option<String>` |
| `canceled_at` | `Option<String>` | `created_at` | `Option<String>` |
| `updated_at` | `Option<String>` | `discount` | `Option<Value>` |
| `metadata` | `Option<BTreeMap<String, Value>>` | `recovered` | `Option<bool>` |
| `next_charge` | `Option<Value>` | `extra` | `BTreeMap<String, Value>` |

`SubscriptionItem`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `product_id` | `Option<String>` |
| `price_id` | `Option<String>` | `units` | `Option<u32>` |
| `extra` | `BTreeMap<String, Value>` | | |

Missing required fields are `CreemError::Decode` through the client. Every other listed field is optional and becomes `None` when absent or `null`.

### Request types

All fields are public. `CreateCheckoutRequest`, `CheckoutCustomer`, `UpdateSubscriptionRequest` and `UpdateSubscriptionItem` derive `Serialize, Clone, Debug, Default, PartialEq`; an `Option` field is omitted from the JSON when `None`; `extra` is flattened into the JSON body and a key equal to a declared field name is ignored.

`CreateCheckoutRequest`:

| Field | Type | JSON when set |
| --- | --- | --- |
| `product_id` | `Option<String>` | string |
| `units` | `Option<u32>` | number |
| `discount_code` | `Option<String>` | string |
| `customer` | `Option<CheckoutCustomer>` | object |
| `custom_fields` | `Option<Vec<Value>>` | array |
| `success_url` | `Option<String>` | string |
| `request_id` | `Option<String>` | string |
| `metadata` | `Option<BTreeMap<String, Value>>` | object |
| `extra` | `BTreeMap<String, Value>` | flattened; declared fields: `product_id`, `units`, `discount_code`, `customer`, `custom_fields`, `success_url`, `request_id`, `metadata` |

`CreateCheckoutRequest` has no typed field for `price_id`, `payment_method_id` or `off_session`. They go through `extra`.

`CheckoutCustomer`:

| Field | Type | JSON when set |
| --- | --- | --- |
| `id` | `Option<String>` | string |
| `email` | `Option<String>` | string |
| `name` | `Option<String>` | string |
| `extra` | `BTreeMap<String, Value>` | flattened; declared fields: `id`, `email`, `name` |

`UpdateSubscriptionRequest`:

| Field | Type | JSON when set |
| --- | --- | --- |
| `items` | `Option<Vec<UpdateSubscriptionItem>>` | array |
| `update_behavior` | `Option<UpdateBehavior>` | enum string |
| `extra` | `BTreeMap<String, Value>` | flattened; declared fields: `items`, `update_behavior` |

`UpdateSubscriptionRequest` has no typed `metadata` field. `metadata` goes through `extra`.

`UpdateSubscriptionItem`:

| Field | Type | JSON when set |
| --- | --- | --- |
| `id` | `String` | string (always sent) |
| `product_id` | `Option<String>` | string |
| `product_external_id` | `Option<String>` | string |
| `price_id` | `Option<String>` | string |
| `units` | `Option<u32>` | number |
| `extra` | `BTreeMap<String, Value>` | flattened; declared fields: `id`, `product_id`, `product_external_id`, `price_id`, `units` |

`SubscriptionListRequest` derives `Clone, Debug, PartialEq` and implements `Default` with `page: 1`, `page_size: 20`, `extra` empty:

| Field | Type |
| --- | --- |
| `page` | `u32` |
| `page_size` | `u32` |
| `extra` | `BTreeMap<String, Value>` |

## Test plan

Add package integration tests under `packages/laravel-creem/tests/`: `tests/checkouts.rs` for `checkouts().create` and `find` and the pre-create checks, `tests/subscriptions.rs` for all subscription methods and the cancel and upgrade payloads, and `tests/subscription_types.rs` for `SubscriptionStatus`, `CancelMode` and `UpdateBehavior` serialization. Reuse `tests/common/mod.rs` (`configure()` sets all six `CREEM_*` variables blank; each test adds the values it needs with `.with_envs([..])`). Each test creates its own application with `#[laravel::test]`, resolves `Creem` with `app.resolve::<Creem>().await`, gets the client with `creem.client().expect(..)`, and runs `client::fake()` and the calls inside `app.scope(async move || { ... }).await`. Every fake uses `.prevent_stray_requests()` and stays alive until its assertions. Use `http.assert_sent_count(n)` and `http.assert_sent(|request| ...)` to assert the method, exact `url()` (path and query), `request.data()` (body; `Value::Null` for no body), and `x-api-key`, `accept` and `content-type` where a body is sent. For the pre-create checks, assert `http.assert_sent_count(0)`. For US2.7 use a sequence fake for the two upgrade calls, or two applications. Package tests need no database, network or extra fakes. There are no browser tests because this issue has no page, route or HTTP response. There are no unit tests because the package integration tests with `client::fake()` and direct serde parsing reach every case.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/checkouts.rs`: `create_checkout_sends_post_body_and_returns_checkout` builds the app with `CREEM_API_KEY=creem_key_123`, fakes `POST /checkouts` with the Checkout JSON including `checkout_url`, `product` as `"prod_1"` and `future_response`, calls `checkouts().create(..)` with all typed fields and `affiliate_code` in `extra`, and asserts `Ok(Checkout)` with `id == "chk_123"`, `status`, `checkout_url == Some("https://checkout.creem.io/chk_123")`, `product == Some(Expandable::Id("prod_1"))` and `extra["future_response"] == json!("kept")`, sent count 1, method `POST`, exact URL `https://test-api.creem.io/v1/checkouts`, `content-type`, `accept`, `x-api-key`, and body exactly the full JSON in US1.1 with no unset key. | None: no screen or route in this issue. | None |
| US1.2 | `tests/checkouts.rs`: `find_checkout_sends_get_with_checkout_id_query` fakes `GET` with a Checkout, calls `checkouts().find("chk_123")`, and asserts `Ok(Checkout)` with `id` and `checkout_url`, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/checkouts?checkout_id=chk_123`, and `request.data() == Value::Null`. | None | None |
| US1.3 | `tests/checkouts.rs`: `create_checkout_allows_price_only_extra` fakes `POST /checkouts` with a Checkout, calls `checkouts().create` with only `extra` keys `price_id`, `payment_method_id`, `off_session`, and asserts `Ok(Checkout)`, sent count 1, method `POST`, exact URL, and body exactly `{"price_id":"pprice_1","payment_method_id":"pm_1","off_session":true}`. | None | None |
| US1.4 | `tests/checkouts.rs`: `create_checkout_rejects_product_and_price_ids` calls `checkouts().create` with `product_id = Some("prod_1")` and extra `price_id = "pprice_1"`, and asserts `Err(CreemError::InvalidRequest)`, `to_string() == "Creem request is invalid."`, `laravel::Error` status 500, and sent count 0. | None | None |
| US1.5 | `tests/checkouts.rs`: `create_checkout_rejects_direct_charge_with_product_id` calls `checkouts().create` with `product_id = Some("prod_1")` and extra `payment_method_id = "pm_1"`, and asserts `Err(CreemError::InvalidRequest)` and sent count 0. | None | None |
| US1.6 | `tests/checkouts.rs`: `create_checkout_rejects_off_session_with_product_id` calls `checkouts().create` with `product_id = Some("prod_1")` and extra `off_session = true`, and asserts `Err(CreemError::InvalidRequest)` and sent count 0. | None | None |
| US2.1 | `tests/subscriptions.rs`: `find_subscription_sends_get_with_subscription_id_query` fakes `GET` with the full Subscription JSON, calls `subscriptions().find("sub_123")`, and asserts `Ok(Subscription)` with `id`, `status == Active`, `product`, `customer` and `extra["future_field"]`, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/subscriptions?subscription_id=sub_123`, and no body. | None | None |
| US2.2 | `tests/subscriptions.rs`: `list_subscriptions_uses_default_pagination` fakes `GET subscriptions/search` with one Subscription and pagination `total_records = 1`, calls `subscriptions().list(SubscriptionListRequest::default())`, and asserts `total() == 1`, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/subscriptions/search?page_number=1&page_size=20`, and no body. | None | None |
| US2.3 | `tests/subscriptions.rs`: `list_subscriptions_sends_filters_and_ignores_reserved_keys` fakes an empty page, calls `subscriptions().list` with page 2, page_size 15 and the `extra` map of US2.3, and asserts sent count 1, method `GET` and exact URL `https://test-api.creem.io/v1/subscriptions/search?product_id=prod_1&status=active&page_number=2&page_size=15`. | None | None |
| US2.4 | `tests/subscriptions.rs`: `pause_subscription_sends_post_with_empty_body` fakes `POST /subscriptions/sub_123/pause` with a Subscription, calls `subscriptions().pause("sub_123")`, and asserts `Ok(Subscription)`, sent count 1, method `POST`, exact URL, `content-type: application/json`, and body exactly `{}`. | None | None |
| US2.5 | `tests/subscriptions.rs`: `resume_subscription_sends_post_with_empty_body` fakes `POST /subscriptions/sub_123/resume` with a Subscription, calls `subscriptions().resume("sub_123")`, and asserts `Ok(Subscription)`, sent count 1, method `POST`, exact URL, `content-type: application/json`, and body exactly `{}`. | None | None |
| US2.6 | `tests/subscriptions.rs`: `upgrade_subscription_defaults_to_proration_charge_immediately` fakes `POST /subscriptions/sub_123/upgrade` with a Subscription, calls `subscriptions().upgrade("sub_123", "prod_2", UpdateBehavior::default())`, and asserts `UpdateBehavior::default() == UpdateBehavior::ProrationChargeImmediately`, `Ok(Subscription)`, sent count 1, method `POST`, exact URL, `content-type: application/json`, and body exactly `{"product_id":"prod_2","update_behavior":"proration-charge-immediately"}`. | None | None |
| US2.7 | `tests/subscriptions.rs`: `upgrade_subscription_sends_each_update_behavior` runs the two calls with `UpdateBehavior::ProrationCharge` and `UpdateBehavior::ProrationNone` against faked Subscription responses, and asserts each body is exactly `{"product_id":"prod_2","update_behavior":"proration-charge"}` and `{"product_id":"prod_2","update_behavior":"proration-none"}` and each sent count is 1 (use a sequence fake). | None | None |
| US2.8 | `tests/subscriptions.rs`: `update_subscription_sends_items_behavior_and_extra` fakes `POST /subscriptions/sub_123` with a Subscription, calls `subscriptions().update("sub_123", UpdateSubscriptionRequest { .. })` with the item and `metadata` in `extra`, and asserts `Ok(Subscription)`, sent count 1, method `POST`, exact URL, `content-type: application/json`, and body exactly `{"items":[{"id":"sub_item_1","product_id":"prod_2","price_id":"pprice_2","units":3}],"update_behavior":"proration-none","metadata":{"plan":"pro"}}`. | None | None |
| US2.9 | `tests/subscriptions.rs`: `update_subscription_with_empty_request_sends_empty_object` fakes `POST /subscriptions/sub_123` with a Subscription, calls `subscriptions().update("sub_123", UpdateSubscriptionRequest::default())`, and asserts sent count 1, method `POST`, exact URL, and body exactly `{}`. | None | None |
| US2.10 | `tests/subscriptions.rs`: `upgrade_subscription_payment_declined_is_an_api_error` fakes `POST /subscriptions/sub_123/upgrade` with status `402` and the JSON error body, calls `subscriptions().upgrade("sub_123", "prod_2", UpdateBehavior::ProrationChargeImmediately)`, and asserts the exact `CreemError::Api` fields with `status == 402` and sent count 1. | None | None |
| US3.1 | `tests/subscriptions.rs`: `cancel_subscription_defaults_to_scheduled` fakes `POST /subscriptions/sub_123/cancel` with a Subscription, asserts `CancelMode::default() == CancelMode::Scheduled`, calls `subscriptions().cancel("sub_123", CancelMode::default())`, and asserts `Ok(Subscription)`, sent count 1, method `POST`, exact URL, `content-type: application/json`, and body exactly `{"mode":"scheduled","onExecute":"cancel"}`. | None | None |
| US3.2 | `tests/subscriptions.rs`: `cancel_subscription_immediate_omits_on_execute` fakes `POST /subscriptions/sub_123/cancel` with a Subscription, calls `subscriptions().cancel("sub_123", CancelMode::Immediate)`, and asserts `Ok(Subscription)`, sent count 1, method `POST`, exact URL, and body exactly `{"mode":"immediate"}` with no `onExecute` key. | None | None |
| US3.3 | `tests/subscriptions.rs`: `cancel_subscription_error_is_an_api_error` fakes `POST /subscriptions/sub_123/cancel` with status `400` and the JSON error body, calls `subscriptions().cancel("sub_123", CancelMode::Scheduled)`, and asserts the exact `CreemError::Api` fields with `status == 400` and sent count 1. | None | None |
| US4.1 | `tests/subscription_types.rs`: `subscription_status_reads_every_known_value` deserializes each of the seven JSON strings with `serde_json::from_value::<SubscriptionStatus>`, asserts the matching variant, and asserts serializing the variant back gives the same JSON string. | None | None |
| US4.2 | `tests/subscription_types.rs`: `subscription_response_keeps_unknown_status_text` fakes `GET subscriptions?subscription_id=sub_123` with status `"incomplete"`, calls `subscriptions().find("sub_123")`, and asserts `Ok(Subscription)` with `status == SubscriptionStatus::Unknown("incomplete".to_owned())` and `serde_json::to_value(&subscription.status) == json!("incomplete")`. | None | None |
| US4.3 | `tests/subscription_types.rs`: `subscription_status_unknown_round_trips` deserializes `json!("future_status")` into `SubscriptionStatus`, asserts `Unknown("future_status".to_owned())`, and asserts serialize gives `json!("future_status")`. | None | None |
| US4.4 | `tests/subscription_types.rs`: `a_non_string_subscription_status_is_a_decode_error` fakes `GET subscriptions?subscription_id=sub_123` with `status = 123`, calls `subscriptions().find("sub_123")`, and asserts `Err(CreemError::Decode)` and sent count 1; also fakes a Subscription without `status` and asserts `Err(CreemError::Decode)`. | None | None |

### Acceptance criteria mapping

| Acceptance criterion | User story | Test |
| --- | --- | --- |
| A test for each method shows the method, the path and the body | US1.1, US1.2, US1.3, US2.1 to US2.9, US3.1, US3.2 | `tests/checkouts.rs`: `create_checkout_sends_post_body_and_returns_checkout`, `find_checkout_sends_get_with_checkout_id_query`, `create_checkout_allows_price_only_extra`; `tests/subscriptions.rs`: `find_subscription_sends_get_with_subscription_id_query`, `list_subscriptions_uses_default_pagination`, `list_subscriptions_sends_filters_and_ignores_reserved_keys`, `pause_subscription_sends_post_with_empty_body`, `resume_subscription_sends_post_with_empty_body`, `upgrade_subscription_defaults_to_proration_charge_immediately`, `upgrade_subscription_sends_each_update_behavior`, `update_subscription_sends_items_behavior_and_extra`, `update_subscription_with_empty_request_sends_empty_object`, `cancel_subscription_defaults_to_scheduled`, `cancel_subscription_immediate_omits_on_execute` |
| `create` returns the checkout id and `checkout_url` | US1.1 | `tests/checkouts.rs`: `create_checkout_sends_post_body_and_returns_checkout` (asserts `id` and `checkout_url`) |
| A request that fails a check sends nothing to Creem | US1.4, US1.5, US1.6 | `tests/checkouts.rs`: `create_checkout_rejects_product_and_price_ids`, `create_checkout_rejects_direct_charge_with_product_id`, `create_checkout_rejects_off_session_with_product_id` (each asserts sent count 0) |
| `cancel` sends `{"mode":"scheduled","onExecute":"cancel"}` by default and `{"mode":"immediate"}` for immediate | US3.1, US3.2 | `tests/subscriptions.rs`: `cancel_subscription_defaults_to_scheduled`, `cancel_subscription_immediate_omits_on_execute` |
| An `upgrade` that gets 402 gives `CreemError::Api` with status 402 | US2.10 | `tests/subscriptions.rs`: `upgrade_subscription_payment_declined_is_an_api_error` |
| An unknown subscription status is read without an error, and its text is kept | US4.2, US4.3 | `tests/subscription_types.rs`: `subscription_response_keeps_unknown_status_text`, `subscription_status_unknown_round_trips` |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo test -p laravel-creem` before the pull request. No frontend commands are needed because no frontend file changes.

## Out of scope

- Transactions, discounts and licenses (#94).
- Webhook signature verification, webhook route registration, webhook events, `GrantAccess` and `RevokeAccess` (#95, #96, #21).
- The `creem:test-webhook` command (#97), package README, LICENSE and PHP comparison (#98), the `BillingProvider` trait, fake, `E_BILLING` and `billing_enabled` (#99), and local webhook CLI work (#100, #101).
- Typed request fields for `price_id`, `payment_method_id` or `off_session`; typed request field for subscription `metadata`; typed request fields beyond those in the contract (such as `custom_price`, `trial_period_days`, `three_ds`, `product_external_id` on checkout or `product_external_id` on upgrade).
- Subscription end-trial, checkout status enums, subscription retrieval by email, a subscription cancel with `onExecute: "pause"`, or a subscription status list filter as a repeated query parameter.
- Any change to the #91 HTTP client, retries, headers, base URL or existing error parsing; any new `CreemError` variant other than `InvalidRequest`.
- Adding `CREEM_*` entries to `.env.example`, `.env.production.example` or `README.md` (#99).
- Any application route, handler, middleware, rate limit, message code, page, page text, language file, email, notification, database table, migration, browser test or frontend change.

## Open questions

1. **What is the shape and status of `CreemError::InvalidRequest`?** Resolved: a unit variant with `Display` text `Creem request is invalid.`, response status `500` and `Debug` output `InvalidRequest`. The contract is unchanged.
2. **Is `CreateCheckoutRequest.product_id` optional?** Resolved: `product_id: Option<String>` (omitted when `None`), so a price-only checkout is expressible without an empty string. The contract is unchanged.
3. **How are the cancel and upgrade defaults expressed in Rust?** Resolved: `CancelMode` and `UpdateBehavior` implement `Default` (`Scheduled` and `ProrationChargeImmediately`) and are method arguments. The contract is unchanged.
4. **What body do pause and resume send?** Resolved: send `{}` as JSON, which `CreemClient::post` supports without a client change. The contract is unchanged.
5. **Does the update endpoint accept `metadata`?** Resolved: keep `metadata` out of the typed `UpdateSubscriptionRequest`; it goes through `extra`. The contract is unchanged.
