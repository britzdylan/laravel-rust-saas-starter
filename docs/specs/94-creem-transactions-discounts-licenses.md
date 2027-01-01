# #94 Creem package: add transactions, discounts and licenses

## Goal

An application can find and list transactions, create and find and delete discount codes, and validate and activate and deactivate license keys through the `laravel-creem` package. Transaction times are `Timestamp` values read from Creem's millisecond integers. A fixed discount request always carries an amount and a currency, and a percentage discount request always carries a percentage and no amount or currency field. An expired or disabled license is a normal `Ok(License)` result. This issue adds no route, database table, page or translation text.

Depends on #92 and #93 (`Transaction`, `Discount`, `License` and their services build on the #90–#93 package exports, `Page`, `Mode`, `build_list_query`, `client::fake()` and the package test setup). Part of #89. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. Each case is a Rust value, an error or a captured fake HTTP request that a package test reads. Package tests build an application with `common::configure().with_envs([..]).create()` (see `packages/laravel-creem/tests/common/mod.rs`), resolve `Creem` with `app.resolve::<Creem>().await`, get the client with `creem.client().expect("a configured client")`, and run `client::fake()` and the calls inside `app.scope(async move || { ... }).await`. `client::fake()` needs an application context and panics outside one. Fakes use `prevent_stray_requests()`. The default test base URL is `https://test-api.creem.io/v1`; tests set `CREEM_API_KEY=creem_key_123` unless a case says otherwise. A fake response is JSON; an error response uses `client::response().status(<status>).json(body)`.

### US1: As an application developer, I can find and list transactions, and a transaction time is a `Timestamp`

- Good cases:
  - US1.1: A fake answers `GET` on `https://test-api.creem.io/v1/transactions?transaction_id=txn_123` with `{"id":"txn_123","mode":"test","object":"transaction","amount":2000,"amount_paid":2000,"discount_amount":500,"currency":"USD","type":"payment","tax_country":"NL","tax_amount":210,"status":"paid","refunded_amount":null,"order":"ord_123","subscription":null,"customer":"cust_123","description":"Subscription payment","period_start":1728734318000,"period_end":1731412718000,"created_at":1728734327109,"future_field":"kept"}`. `client.transactions().find("txn_123")` runs. Result: `Ok(Transaction)` with `id == "txn_123"`, `mode == Mode::Test`, `object == "transaction"`, `amount == 2000`, `amount_paid == Some(2000)`, `discount_amount == Some(500)`, `currency == "USD"`, `transaction_type == "payment"`, `tax_country == Some("NL".to_owned())`, `tax_amount == Some(210)`, `status == "paid"`, `refunded_amount == None`, `order == Some("ord_123".to_owned())`, `subscription == None`, `customer == Some("cust_123".to_owned())`, `description == Some("Subscription payment".to_owned())`, `period_start == Some(Timestamp::from_millisecond(1728734318000).expect("period start"))`, `period_end == Some(Timestamp::from_millisecond(1731412718000).expect("period end"))`, `created_at == Timestamp::from_millisecond(1728734327109).expect("created at")`, and `extra["future_field"] == json!("kept")`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/transactions?transaction_id=txn_123`, and no body (`request.data() == Value::Null`).
  - US1.2: A fake answers `GET` on `transactions/search` with `{"items":[],"pagination":{"total_records":0,"total_pages":0,"current_page":1,"next_page":null,"prev_page":null}}`. `client.transactions().list(TransactionListRequest::default())` runs. Result: `Ok(Page<Transaction>)` with `items` empty and `total() == 0`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/transactions/search?page_number=1&page_size=20`, and no body.
  - US1.3: A fake answers `GET` on `transactions/search*` with an empty page. `client.transactions().list(TransactionListRequest { page: 2, page_size: 15, extra: BTreeMap::from([("created_after".to_owned(), json!("2024-10-01")), ("status".to_owned(), json!("paid")), ("page_number".to_owned(), json!(9)), ("page_size".to_owned(), json!(99)), ("tag".to_owned(), json!("")), ("note".to_owned(), Value::Null), ("ids".to_owned(), json!(["a"]))]) })` runs. Result: `Ok(Page<Transaction>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/transactions/search?created_after=2024-10-01&status=paid&page_number=2&page_size=15`, and no body. `page_number` and `page_size` from `extra` do not replace the request values, and the blank, null and array values are not in the query.
  - US1.4: A fake answers `GET` on `transactions/search*` with an empty page. `client.transactions().by_customer("cust_123", TransactionListRequest::default())` runs. Result: `Ok(Page<Transaction>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/transactions/search?customer_id=cust_123&page_number=1&page_size=20`, and no body.
  - US1.5: A fake answers `GET` on `transactions/search*` with an empty page. `client.transactions().by_order("ord_456", TransactionListRequest::default())` runs. Result: `Ok(Page<Transaction>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/transactions/search?order_id=ord_456&page_number=1&page_size=20`, and no body.
  - US1.6: A fake answers `GET` on `transactions/search*` with an empty page. `client.transactions().by_product("prod_789", TransactionListRequest::default())` runs. Result: `Ok(Page<Transaction>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/transactions/search?product_id=prod_789&page_number=1&page_size=20`, and no body.
  - US1.7: A fake answers `GET` on `transactions?transaction_id=txn_1` with `{"id":"txn_1","mode":"test","object":"transaction","amount":1000,"currency":"USD","type":"invoice","status":"paid","created_at":1728734327109}` (no `description`). `client.transactions().find("txn_1")` runs. Result: `Ok(Transaction)` with `description == None`, `period_start == None`, `period_end == None`, `amount_paid == None` and `created_at == Timestamp::from_millisecond(1728734327109).expect("created at")`; no error.
  - US1.8: A fake answers `GET` on `transactions?transaction_id=txn_123` with the transaction JSON of US1.1. `client.transactions().find("txn_123")` runs. Result: `created_at == "2024-10-12T11:58:47.109Z".parse::<Timestamp>().expect("a timestamp")`, which is in October 2024; `period_start == "2024-10-12T11:58:38.000Z".parse::<Timestamp>().expect("a timestamp")` and `period_end == "2024-11-12T11:58:38.000Z".parse::<Timestamp>().expect("a timestamp")`; `serde_json::to_value(&transaction).expect("a serialized transaction")["created_at"] == json!(1728734327109)`.
- Bad cases:
  - US1.9: A fake answers `GET` on `transactions?transaction_id=missing` with status `404` and body `{"error":"Not Found","message":["Transaction not found"],"trace_id":"trace_404"}`. `client.transactions().find("missing")` runs. Result: `Err(CreemError::Api { status: 404, error: "Not Found".to_owned(), messages: vec!["Transaction not found".to_owned()], trace_id: Some("trace_404".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `GET` does not retry on 404.
  - US1.10: A fake answers `GET` on `transactions?transaction_id=txn_1` with `{"id":"txn_1","mode":"test","object":"transaction","amount":1000,"currency":"USD","type":"invoice","status":"paid","created_at":"2024-10-12T11:58:47.109Z"}` (a string, not milliseconds). `client.transactions().find("txn_1")` runs. Result: `Err(CreemError::Decode)`; the fake recorded exactly 1 request. A missing `created_at` or JSON `null` is also `Err(CreemError::Decode)`.

### US2: As an application developer, I can create, find and delete discount codes, with separate percentage and fixed request types

- Good cases:
  - US2.1: A fake answers `POST` on `https://test-api.creem.io/v1/discounts` with `{"id":"disc_123","mode":"test","object":"discount","status":"active","name":"Summer Sale","code":"SUMMER50","type":"percentage","amount":50,"percentage":50,"expiry_date":"2024-12-31T23:59:59Z","max_redemptions":100,"duration":"repeating","duration_in_months":6,"applies_to_products":["prod_1"],"redeem_count":0,"external_id":"summer-2024","write_result":{"result":"created","dry_run":false,"changes":[],"warnings":[]},"future_field":"kept"}`. `client.discounts().create(CreatePercentageDiscountRequest { name: "Summer Sale".to_owned(), code: Some("SUMMER50".to_owned()), percentage: 50, expiry_date: Some("2024-12-31T23:59:59Z".to_owned()), max_redemptions: Some(100), duration: "repeating".to_owned(), duration_in_months: Some(6), applies_to_products: Some(vec!["prod_1".to_owned()]), external_id: Some("summer-2024".to_owned()), extra: BTreeMap::from([("applies_to_product_external_ids".to_owned(), json!(["pro-monthly"])), ("type".to_owned(), json!("fixed")), ("percentage".to_owned(), json!(99))]) })` runs. Result: `Ok(Discount)` with `id == "disc_123"`, `mode == Mode::Test`, `object == "discount"`, `status == Some("active".to_owned())`, `name == Some("Summer Sale".to_owned())`, `code == Some("SUMMER50".to_owned())`, `discount_type == Some("percentage".to_owned())`, `amount == Some(50)`, `percentage == Some(50)`, `expiry_date == Some("2024-12-31T23:59:59Z".to_owned())`, `max_redemptions == Some(100)`, `duration == Some("repeating".to_owned())`, `duration_in_months == Some(6)`, `applies_to_products == Some(vec!["prod_1".to_owned()])`, `redeem_count == Some(0)`, `external_id == Some("summer-2024".to_owned())`, `extra["write_result"]["result"] == json!("created")` and `extra["future_field"] == json!("kept")`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/discounts` (no query), header `content-type: application/json`, header `accept: application/json`, header `x-api-key: creem_key_123`, and JSON body exactly `{"name":"Summer Sale","code":"SUMMER50","type":"percentage","percentage":50,"expiry_date":"2024-12-31T23:59:59Z","max_redemptions":100,"duration":"repeating","duration_in_months":6,"applies_to_products":["prod_1"],"external_id":"summer-2024","applies_to_product_external_ids":["pro-monthly"]}`. The extra `type` and `percentage` keys do not override the typed values. No optional field that the caller did not set is in the body.
  - US2.2: A fake answers `POST` on `https://test-api.creem.io/v1/discounts` with `{"id":"disc_456","mode":"test","object":"discount","status":"active","name":"Welcome Bonus","code":"WELCOME20","type":"fixed","amount":2000,"currency":"USD","duration":"once","external_id":null}`. `client.discounts().create(CreateFixedDiscountRequest { name: "Welcome Bonus".to_owned(), code: Some("WELCOME20".to_owned()), amount: 2000, currency: "USD".to_owned(), duration: "once".to_owned(), extra: BTreeMap::from([("type".to_owned(), json!("percentage")), ("amount".to_owned(), json!(1)), ("currency".to_owned(), json!("EUR")), ("note".to_owned(), json!("welcome"))]) })` runs. Result: `Ok(Discount)` with `id == "disc_456"`, `discount_type == Some("fixed".to_owned())`, `amount == Some(2000)`, `currency == Some("USD".to_owned())`, `external_id == None`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/discounts` (no query), header `content-type: application/json`, and JSON body exactly `{"name":"Welcome Bonus","code":"WELCOME20","type":"fixed","amount":2000,"currency":"USD","duration":"once","note":"welcome"}`. No unset optional field (`expiry_date`, `max_redemptions`, `duration_in_months`, `applies_to_products`, `external_id`) is in the body.
  - US2.3: A fake answers `GET` on `https://test-api.creem.io/v1/discounts?discount_id=disc_123` with `{"id":"disc_123","mode":"test","object":"discount","status":"active","name":"Summer Sale","code":"SUMMER50","type":"percentage","percentage":50,"external_id":null}`. `client.discounts().find("disc_123")` runs. Result: `Ok(Discount)` with `id == "disc_123"`, `code == Some("SUMMER50".to_owned())` and `percentage == Some(50)`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/discounts?discount_id=disc_123`, and no body.
  - US2.4: A fake answers `GET` on `https://test-api.creem.io/v1/discounts?discount_code=SUMMER50` with the Discount JSON of US2.3. `client.discounts().find_by_code("SUMMER50")` runs. Result: `Ok(Discount)` with `id == "disc_123"` and `code == Some("SUMMER50".to_owned())`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/discounts?discount_code=SUMMER50`, and no body. `find` sends `discount_id` and `find_by_code` sends `discount_code`.
  - US2.5: A fake answers `DELETE` on `https://test-api.creem.io/v1/discounts/disc_123/delete` with `{"id":"disc_123","mode":"test","object":"discount","status":"deleted","name":"Summer Sale","code":"SUMMER50","type":"percentage","external_id":null}`. `client.discounts().delete("disc_123")` runs. Result: `Ok(Discount)` with `id == "disc_123"` and `status == Some("deleted".to_owned())`; the fake recorded exactly 1 request with method `DELETE`, URL `https://test-api.creem.io/v1/discounts/disc_123/delete` (no query), and no body (`request.data() == Value::Null`).
- Bad cases:
  - US2.6: A fake answers `POST` on `https://test-api.creem.io/v1/discounts` with status `400` and body `{"error":"Bad Request","message":["The code has already been taken."],"trace_id":"trace_400"}`. `client.discounts().create(CreateFixedDiscountRequest { name: "Welcome Bonus".to_owned(), code: Some("WELCOME20".to_owned()), amount: 2000, currency: "USD".to_owned(), duration: "once".to_owned(), ..Default::default() })` runs. Result: `Err(CreemError::Api { status: 400, error: "Bad Request".to_owned(), messages: vec!["The code has already been taken.".to_owned()], trace_id: Some("trace_400".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `POST` does not retry.
  - US2.7: A fake answers `GET` on `discounts?discount_id=disc_123` with `{"mode":"test","object":"discount","status":"active"}` (no `id`). `client.discounts().find("disc_123")` runs. Result: `Err(CreemError::Decode)`; the fake recorded exactly 1 request.

### US3: As an application developer, I can validate, activate and deactivate license keys, and an expired or disabled license is a normal result

- Good cases:
  - US3.1: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/validate` with `{"id":"lic_123","mode":"test","object":"license","product_id":"prod_abc123","status":"active","key":"ABC123-XYZ456-XYZ456-XYZ456","activation":1,"activation_limit":5,"expires_at":"2025-12-31T23:59:59Z","created_at":"2024-01-01T00:00:00Z","instance":{"id":"inst_123","mode":"test","object":"license-instance","name":"John's MacBook Pro","status":"active","created_at":"2024-01-01T00:00:00Z"},"future_field":"kept"}`. `client.licenses().validate("ABC123-XYZ456-XYZ456-XYZ456", Some("inst_123"))` runs. Result: `Ok(License)` with `id == "lic_123"`, `mode == Mode::Test`, `object == "license"`, `status == LicenseStatus::Active`, `product_id == Some("prod_abc123".to_owned())`, `key == Some("ABC123-XYZ456-XYZ456-XYZ456".to_owned())`, `activation == Some(1)`, `activation_limit == Some(5)`, `expires_at == Some("2025-12-31T23:59:59Z".to_owned())`, `created_at == Some("2024-01-01T00:00:00Z".to_owned())`, `instance == Some(LicenseInstance { id: "inst_123".to_owned(), mode: Mode::Test, object: "license-instance".to_owned(), name: Some("John's MacBook Pro".to_owned()), status: Some("active".to_owned()), created_at: Some("2024-01-01T00:00:00Z".to_owned()), extra: BTreeMap::new() })` and `extra["future_field"] == json!("kept")`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/licenses/validate` (no query), header `content-type: application/json`, header `accept: application/json`, header `x-api-key: creem_key_123`, and JSON body exactly `{"key":"ABC123-XYZ456-XYZ456-XYZ456","instance_id":"inst_123"}`.
  - US3.2: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/validate` with `{"id":"lic_123","mode":"test","object":"license","status":"inactive"}`. `client.licenses().validate("ABC123-XYZ456-XYZ456-XYZ456", None)` runs. Result: `Ok(License)` with `status == LicenseStatus::Inactive` and `instance == None`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/licenses/validate`, header `content-type: application/json`, and JSON body exactly `{"key":"ABC123-XYZ456-XYZ456-XYZ456"}`. No `instance_id` key is in the body.
  - US3.3: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/activate` with `{"id":"lic_123","mode":"test","object":"license","status":"active","key":"ABC123-XYZ456-XYZ456-XYZ456","activation":1,"instance":{"id":"inst_new","mode":"test","object":"license-instance","name":"johns-macbook-pro","status":"active"}}`. `client.licenses().activate("ABC123-XYZ456-XYZ456-XYZ456", "johns-macbook-pro")` runs. Result: `Ok(License)` with `status == LicenseStatus::Active`, `activation == Some(1)` and `instance` with `id == "inst_new"` and `name == Some("johns-macbook-pro".to_owned())`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/licenses/activate` (no query), header `content-type: application/json`, and JSON body exactly `{"key":"ABC123-XYZ456-XYZ456-XYZ456","instance_name":"johns-macbook-pro"}`.
  - US3.4: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/deactivate` with `{"id":"lic_123","mode":"test","object":"license","status":"active","key":"ABC123-XYZ456-XYZ456-XYZ456","activation":0}`. `client.licenses().deactivate("ABC123-XYZ456-XYZ456-XYZ456", "inst_123")` runs. Result: `Ok(License)` with `id == "lic_123"` and `activation == Some(0)`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/licenses/deactivate` (no query), header `content-type: application/json`, and JSON body exactly `{"key":"ABC123-XYZ456-XYZ456-XYZ456","instance_id":"inst_123"}`.
  - US3.5: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/validate` with status `200` and `{"id":"lic_123","mode":"test","object":"license","status":"expired"}`. `client.licenses().validate("EXPIRED-KEY", Some("inst_123"))` runs. Result: `Ok(License)` with `status == LicenseStatus::Expired`; not an error.
  - US3.6: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/validate` with status `200` and `{"id":"lic_123","mode":"test","object":"license","status":"disabled"}`. `client.licenses().validate("DISABLED-KEY", None)` runs. Result: `Ok(License)` with `status == LicenseStatus::Disabled`; not an error.
  - US3.7: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/validate` with status `200` and `{"id":"lic_123","mode":"test","object":"license","status":"revoked"}`. `client.licenses().validate("KEY", None)` runs. Result: `Ok(License)` with `status == LicenseStatus::Unknown("revoked".to_owned())`; `serde_json::to_value(&license.status) == json!("revoked")`; no error.
  - US3.8: `serde_json::from_value::<LicenseStatus>(json!("inactive"))`, `"active"`, `"expired"` and `"disabled"` run. Result: each is `Ok` with `Inactive`, `Active`, `Expired` and `Disabled`; serializing each variant back gives the same JSON string.
- Bad cases:
  - US3.9: A fake answers `POST` on `https://test-api.creem.io/v1/licenses/validate` with status `404` and body `{"error":"Not Found","message":["License key not found"],"trace_id":"trace_404"}`. `client.licenses().validate("UNKNOWN-KEY", None)` runs. Result: `Err(CreemError::Api { status: 404, error: "Not Found".to_owned(), messages: vec!["License key not found".to_owned()], trace_id: Some("trace_404".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `POST` does not retry.
  - US3.10: A fake answers `POST` on `licenses/validate` with status `200` and `{"id":"lic_123","mode":"test","object":"license","status":123}`. `client.licenses().validate("KEY", None)` runs. Result: `Err(CreemError::Decode)`; the fake recorded exactly 1 request. A License JSON without `status` is also `Err(CreemError::Decode)`.

## Packages

### Requirements

1. `transactions()` with `find`, `list`, `by_customer`, `by_order` and `by_product`, using `Transaction` and `TransactionListRequest` types with an `extra` map.
2. Transaction `created_at`, `period_start` and `period_end` as `Timestamp` values read from Creem's integer milliseconds.
3. `discounts()` with `create`, `find`, `find_by_code` and `delete`, using `Discount` and separate `CreatePercentageDiscountRequest` and `CreateFixedDiscountRequest` types with an `extra` map.
4. `licenses()` with `validate`, `activate` and `deactivate`; `validate` takes `instance_id` as optional; `LicenseStatus` keeps an unknown value; expired and disabled licenses are `Ok(License)` results.
5. Package integration tests under `packages/laravel-creem/tests/` with `client::fake()` and `prevent_stray_requests()`; no test calls Creem.

### Search and candidates

Looked in the installed framework's `docs/http-client.md`, `docs/time.md` where relevant, source (`laravel-rust` 0.7.0 `src/time.rs`, `laravel-rust-client` 0.7.0 `client/pending.rs`; `jiff` 1.1.1 timestamp serde implementation), root `Cargo.toml`, `packages/laravel-creem/` source and tests (`src/lib.rs`, `src/types.rs`, `src/subscriptions.rs`, `src/checkouts.rs`, `tests/common/mod.rs`, `tests/subscriptions.rs`, `tests/subscription_types.rs`), the PHP package sources `TransactionService.php`, `DiscountService.php`, `LicenseService.php` and their unit tests at commit `960c32f`, and the current Creem API pages for get transaction, list transactions, create discount, get discount, delete discount, validate, activate and deactivate license, plus the webhook examples and discount and license feature pages. Searched crates.io with `cargo search creem`, `cargo search 'creem rust'` and `cargo info laravel-creem`; the only `laravel-creem` result is the local path package, and no Creem Rust crate exists. Searched npm with `npm search creem`; only the TypeScript Creem SDK and related helper packages exist, and this issue has no frontend.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 `laravel::http::client` | Met for requests and tests: `get/post/delete`, `url_parameters`, `query`, `json`, `client::fake()`, `response()`, request assertions. Not met: transaction, discount and license types, services, query construction and response decoding. | Already installed. Gives every HTTP primitive; the new resource layer is ours. |
| Existing package dependencies `serde` 1 (with `derive`), `serde_json` 1 and `thiserror` 2 | Met for `Serialize`, `Deserialize`, `Value`, `json!` and `BTreeMap` extra maps. `Timestamp` is re-exported by `laravel::time`; `jiff`'s `serde` feature is already enabled by `laravel-rust`, so no new dependency is needed. | Already in `packages/laravel-creem/Cargo.toml`. Only the small millisecond serde helper is ours. |
| crates.io candidates | Not met: no Creem Rust crate and no crate for these Creem request and response types. | No candidate is eligible; more than 20% remains. |

Share of work that we must write: about 100% of the issue-specific code (the new services, request and response types, list query calls, millisecond timestamp serde and tests). **Decision: build on the installed framework client, the existing `serde`, `serde_json` and `thiserror` dependencies, and `laravel::time::Timestamp`. Add no external package, no `jiff` entry, no frontend package and no shadcn/ui part.** Framework version check: `laravel-rust` 0.7.0 is up-to-date, so there is no upgrade task.

## Backend tasks

- [ ] Keep `packages/laravel-creem/Cargo.toml` dependencies unchanged: `laravel-rust = { version = "0.7", default-features = false }`, `thiserror = "2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`. Do not add `jiff` or any other dependency, framework feature, database table, migration, `build.rs`, README or LICENSE.
- [ ] Export these new public items from `packages/laravel-creem/src/lib.rs` (you may split the code into modules such as `transactions.rs`, `discounts.rs`, `licenses.rs` and additions to `types.rs`): `TransactionService`, `DiscountService`, `LicenseService`, `Transaction`, `TransactionListRequest`, `Discount`, `CreatePercentageDiscountRequest`, `CreateFixedDiscountRequest`, `License`, `LicenseInstance`, `LicenseStatus`. Keep all existing exports from #90 to #93 and their behavior unchanged. Use `BTreeMap<String, serde_json::Value>` as the `extra` map type everywhere.
- [ ] Add `CreemClient::transactions(&self) -> TransactionService<'_>`, `CreemClient::discounts(&self) -> DiscountService<'_>` and `CreemClient::licenses(&self) -> LicenseService<'_>`. `TransactionService<'a>`, `DiscountService<'a>` and `LicenseService<'a>` hold `client: &'a CreemClient`, derive `Clone, Copy`, have no public constructor, and expose the exact method signatures of the contract. Each method calls the existing `CreemClient::get`, `post` or `delete` with the paths, queries and bodies of the contract, so #91 headers, base URL, retries, errors and `client::fake()` work unchanged. Do not put the service methods on `Creem` itself and do not add an `all()` alias.
- [ ] Define `Transaction`, `TransactionListRequest`, `Discount`, `License`, `LicenseInstance` and `LicenseStatus` exactly as in the contract. Response types derive `Clone, Debug, PartialEq, Serialize, Deserialize` and have `#[serde(flatten)] pub extra: BTreeMap<String, Value>`. `TransactionListRequest` derives `Clone, Debug, PartialEq` and implements `Default` with `page = 1`, `page_size = 20` and an empty `extra`. Every optional field is `Option<..>` and becomes `None` when absent or JSON `null`; an unknown JSON field goes into `extra` and does not cause an error; a missing required field is a decode error through the client.
- [ ] Implement transaction timestamp serde as in the contract: `created_at: Timestamp` (required), `period_start: Option<Timestamp>`, `period_end: Option<Timestamp>`, using `laravel::time::Timestamp` (do not add `jiff`). Deserialize from JSON integer milliseconds only with `Timestamp::from_millisecond`; serialize as JSON integer milliseconds with `as_millisecond` (and JSON `null` for `None`). For the options, a missing key or JSON `null` is `None`; any other JSON value than an integer is a decode error. A required `created_at` that is missing, `null` or any non-integer is a decode error.
- [ ] Define `Discount.discount_type: Option<String>` and `Transaction.transaction_type: String`, each with `#[serde(rename = "type")]`, so the JSON key is `type`. Define all other fields of the response types with the exact names, types and required status in the contract; `Transaction.description` is `Option<String>`. `LicenseStatus` has `Inactive`, `Active`, `Expired`, `Disabled` and `Unknown(String)`, derives `Clone, Debug, PartialEq, Eq`, serializes and deserializes `"inactive"`, `"active"`, `"expired"` and `"disabled"` to the matching variants, maps any other JSON string to `Unknown(original)`, serializes `Unknown(s)` to `s`, and turns a non-string JSON value into a decode error. `License.instance.status` stays `Option<String>`; it is not a `LicenseStatus`.
- [ ] Define `CreatePercentageDiscountRequest` and `CreateFixedDiscountRequest` with public fields and the exact field names and types of the contract. Both derive `Clone, Debug, Default, PartialEq` and implement `Serialize` manually (do not derive `Deserialize`); each optional field is omitted from the JSON when `None`, `extra` is flattened, and an `extra` key equal to any declared field name of that request type (including `"type"`) is skipped and does not override or duplicate the typed value. `CreatePercentageDiscountRequest` always serializes `"type": "percentage"`, `"name"`, `"percentage"` and `"duration"`; `CreateFixedDiscountRequest` always serializes `"type": "fixed"`, `"name"`, `"amount"`, `"currency"` and `"duration"`. A fixed request has non-optional `amount` and `currency`; a percentage request has non-optional `percentage`. Unknown `extra` keys, such as `applies_to_product_external_ids`, are sent.
- [ ] Implement `transactions().find(transaction_id)` with `GET "transactions"` and query `[("transaction_id", transaction_id)]`, returning `Transaction`.
- [ ] Implement `transactions().list(request)` with `GET "transactions/search"` and the list query built by the existing `build_list_query(&[], &request.extra, request.page, request.page_size)` helper, returning `Page<Transaction>`. Implement `by_customer(customer_id, request)` with `GET "transactions/search"` using `build_list_query(&[("customer_id", Some(customer_id))], &request.extra, request.page, request.page_size)`. Implement `by_order(order_id, request)` the same way with the typed filter `("order_id", Some(order_id))`, and `by_product(product_id, request)` with `("product_id", Some(product_id))`. Return `Page<Transaction>` from each. Keep the existing list query rules: typed filter first (omitted when trimmed empty), then `extra` keys ascending, skip `page_number`, `page_size` and the typed filter names, skip JSON `null`, blank strings, arrays and objects, then `page_number`, then `page_size`.
- [ ] Implement `discounts().create(request)` as `pub async fn create(&self, request: impl Serialize) -> Result<Discount, CreemError>`, with `POST "discounts"` and the serialized request as the JSON body, returning the decoded `Discount`. Do not add pre-checks or validation on the request fields. Implement `discounts().find(discount_id)` with `GET "discounts"` and query `[("discount_id", discount_id)]`. Implement `discounts().find_by_code(code)` with `GET "discounts"` and query `[("discount_code", code)]`. Implement `discounts().delete(discount_id)` with `DELETE` via `self.client.delete("discounts/{id}/delete", &[("id", discount_id)])`, no query and no body, returning `Discount`.
- [ ] Implement `licenses().validate(key, instance_id)` with `POST "licenses/validate"` and a JSON body of exactly `{"key": key}` when `instance_id` is `None`, or exactly `{"key": key, "instance_id": instance_id}` when `Some(instance_id)`; omit the `instance_id` key when `None`. Implement `licenses().activate(key, instance_name)` with `POST "licenses/activate"` and JSON body `{"key": key, "instance_name": instance_name}`. Implement `licenses().deactivate(key, instance_id)` with `POST "licenses/deactivate"` and JSON body `{"key": key, "instance_id": instance_id}`. Each returns the decoded `License`. Do not turn an expired or disabled status into an error; the client returns `Ok(License)` for any 200 response that decodes, and `CreemError::Api` only for a non-2xx status through the existing client.
- [ ] Build paths with no leading `/`. Use the framework's `url_parameters` with template `discounts/{id}/delete` and pair `[("id", discount_id)]` for delete, never `format!`.
- [ ] Keep the existing tests in `packages/laravel-creem/tests/` passing. Do not edit any existing test file; the `tester` agent writes the new tests from the Test plan.
- [ ] Do not change `src/app.rs`, `src/config/`, routes, middleware, rate limits, message codes, language files, `.env.example`, `.env.production.example`, `README.md`, database migrations, mail views, commands, webhook handling or any file under `resources/`. Do not add an application-level `Creem` config section, a route, a page, a `BillingProvider`, a new `CreemError` variant or a new framework dependency.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Routes, request fields, page props, message codes and text keys

None. This issue adds no route, request field, validation rule, page prop, Inertia shared prop, message code, text key, language file, email, notification or frontend change.

### Public API

| Item | Contract |
| --- | --- |
| Package exports | Add `TransactionService`, `DiscountService`, `LicenseService`, `Transaction`, `TransactionListRequest`, `Discount`, `CreatePercentageDiscountRequest`, `CreateFixedDiscountRequest`, `License`, `LicenseInstance`, `LicenseStatus` to the crate root. Keep all existing exports from #90 to #93. |
| `CreemClient::transactions(&self)` | Returns `TransactionService<'_>` that borrows the client. |
| `CreemClient::discounts(&self)` | Returns `DiscountService<'_>` that borrows the client. |
| `CreemClient::licenses(&self)` | Returns `LicenseService<'_>` that borrows the client. |
| `TransactionService` methods | `pub async fn find(&self, transaction_id: &str) -> Result<Transaction, CreemError>`; `pub async fn list(&self, request: TransactionListRequest) -> Result<Page<Transaction>, CreemError>`; `pub async fn by_customer(&self, customer_id: &str, request: TransactionListRequest) -> Result<Page<Transaction>, CreemError>`; `pub async fn by_order(&self, order_id: &str, request: TransactionListRequest) -> Result<Page<Transaction>, CreemError>`; `pub async fn by_product(&self, product_id: &str, request: TransactionListRequest) -> Result<Page<Transaction>, CreemError>`. |
| `DiscountService` methods | `pub async fn create(&self, request: impl serde::Serialize) -> Result<Discount, CreemError>`; `pub async fn find(&self, discount_id: &str) -> Result<Discount, CreemError>`; `pub async fn find_by_code(&self, code: &str) -> Result<Discount, CreemError>`; `pub async fn delete(&self, discount_id: &str) -> Result<Discount, CreemError>`. |
| `LicenseService` methods | `pub async fn validate(&self, key: &str, instance_id: Option<&str>) -> Result<License, CreemError>`; `pub async fn activate(&self, key: &str, instance_name: &str) -> Result<License, CreemError>`; `pub async fn deactivate(&self, key: &str, instance_id: &str) -> Result<License, CreemError>`. |

### Request paths, queries and bodies

All paths are relative to the base URL from #91 (default test `https://test-api.creem.io/v1`). Query pairs are passed to the framework `.query(..)` in the listed order. JSON bodies are passed to `.json(..)`. Path parameters use the template `{id}` and are passed to `.url_parameters(&[("id", discount_id)])`; the framework percent-encodes the value as one path segment.

| Method | HTTP | Path | Query | Body | Success result |
| --- | --- | --- | --- | --- | --- |
| `transactions().find` | `GET` | `transactions` | `[("transaction_id", transaction_id)]` | none | `Transaction` |
| `transactions().list` | `GET` | `transactions/search` | `extra` filters ascending, then `("page_number", page)`, `("page_size", page_size)` | none | `Page<Transaction>` |
| `transactions().by_customer` | `GET` | `transactions/search` | `("customer_id", customer_id)`, then `extra` filters (skip `customer_id`), then `("page_number", page)`, `("page_size", page_size)` | none | `Page<Transaction>` |
| `transactions().by_order` | `GET` | `transactions/search` | `("order_id", order_id)`, then `extra` filters (skip `order_id`), then pagination | none | `Page<Transaction>` |
| `transactions().by_product` | `GET` | `transactions/search` | `("product_id", product_id)`, then `extra` filters (skip `product_id`), then pagination | none | `Page<Transaction>` |
| `discounts().create` | `POST` | `discounts` | none | JSON of `CreatePercentageDiscountRequest` or `CreateFixedDiscountRequest` | `Discount` |
| `discounts().find` | `GET` | `discounts` | `[("discount_id", discount_id)]` | none | `Discount` |
| `discounts().find_by_code` | `GET` | `discounts` | `[("discount_code", code)]` | none | `Discount` |
| `discounts().delete` | `DELETE` | `discounts/{id}/delete` | none | none | `Discount` |
| `licenses().validate` without instance | `POST` | `licenses/validate` | none | `{"key": key}` | `License` |
| `licenses().validate` with instance | `POST` | `licenses/validate` | none | `{"key": key, "instance_id": instance_id}` | `License` |
| `licenses().activate` | `POST` | `licenses/activate` | none | `{"key": key, "instance_name": instance_name}` | `License` |
| `licenses().deactivate` | `POST` | `licenses/deactivate` | none | `{"key": key, "instance_id": instance_id}` | `License` |

List query rules for `TransactionListRequest`: `page` defaults to `1`, `page_size` defaults to `20`, and `extra` is empty by default. Build the query with the existing `build_list_query` helper. For `list` the typed filter slice is empty; for `by_customer`, `by_order` and `by_product` it has the one matching pair. Typed filters come first and are omitted when the value trims to empty. Then `extra` keys are sent in ascending order; skip `page_number`, `page_size` and keys equal to a typed filter name; skip JSON `null`, a string whose trimmed value is empty, an array and an object; send a string as its text, a number as its JSON text and a bool as `true`/`false`. `page_number` and `page_size` are always the last two pairs. No empty filter is in the query, and no filter replaces `page_number` or `page_size`.

### Timestamp rules

`created_at`, `period_start` and `period_end` use `laravel::time::Timestamp` (the framework's Jiff `Timestamp` re-export). Do not add `jiff` to `Cargo.toml`.

| Field | Type | JSON input | JSON output |
| --- | --- | --- | --- |
| `created_at` | `Timestamp` (required) | JSON integer milliseconds since the Unix epoch; missing, `null` or any non-integer value is a decode error | JSON integer milliseconds (`as_millisecond()`) |
| `period_start` | `Option<Timestamp>` | missing or `null` is `None`; JSON integer milliseconds is `Some(Timestamp)`; any other value is a decode error | JSON integer milliseconds for `Some`, JSON `null` for `None` |
| `period_end` | `Option<Timestamp>` | same as `period_start` | same as `period_start` |

Use `Timestamp::from_millisecond(value)` for input; an integer that does not fit `i64` or a Jiff timestamp is a decode error, which the client returns as `CreemError::Decode`. Examples: `1728734327109` is `2024-10-12T11:58:47.109Z`; `1728734318000` is `2024-10-12T11:58:38.000Z`; `1731412718000` is `2024-11-12T11:58:38.000Z`.

### Response types

All fields are public. All types derive `Clone, Debug, PartialEq, Serialize, Deserialize`, and unknown JSON fields go into `extra` without error. `extra` is always `BTreeMap<String, serde_json::Value>`. Missing required fields are `CreemError::Decode` through the client. Every optional field becomes `None` when absent or JSON `null`.

`Transaction`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `amount` | `u64` (required) |
| `currency` | `String` (required) | `transaction_type` | `String` (required, JSON key `type`) |
| `status` | `String` (required) | `created_at` | `Timestamp` (required) |
| `amount_paid` | `Option<u64>` | `discount_amount` | `Option<u64>` |
| `tax_country` | `Option<String>` | `tax_amount` | `Option<u64>` |
| `refunded_amount` | `Option<u64>` | `order` | `Option<String>` |
| `subscription` | `Option<String>` | `customer` | `Option<String>` |
| `description` | `Option<String>` | `period_start` | `Option<Timestamp>` |
| `period_end` | `Option<Timestamp>` | `extra` | `BTreeMap<String, Value>` |

`status` and `transaction_type` are plain strings; any string is accepted and a non-string is a decode error. `description` is optional; a transaction without `description` reads without an error.

`Discount`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `status` | `Option<String>` |
| `name` | `Option<String>` | `code` | `Option<String>` |
| `discount_type` | `Option<String>` (JSON key `type`) | `amount` | `Option<u64>` |
| `currency` | `Option<String>` | `percentage` | `Option<u32>` |
| `expiry_date` | `Option<String>` | `max_redemptions` | `Option<u32>` |
| `duration` | `Option<String>` | `duration_in_months` | `Option<u32>` |
| `applies_to_products` | `Option<Vec<String>>` | `redeem_count` | `Option<u32>` |
| `external_id` | `Option<String>` | `extra` | `BTreeMap<String, Value>` |

`write_result` is not a typed field; it stays in `extra`. `discount_type` is the JSON `type` key.

`License`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `status` | `LicenseStatus` (required) |
| `product_id` | `Option<String>` | `key` | `Option<String>` |
| `activation` | `Option<u32>` | `activation_limit` | `Option<u32>` |
| `expires_at` | `Option<String>` | `created_at` | `Option<String>` |
| `instance` | `Option<LicenseInstance>` | `extra` | `BTreeMap<String, Value>` |

`LicenseStatus`: variants `Inactive`, `Active`, `Expired`, `Disabled` and `Unknown(String)`; derives `Clone, Debug, PartialEq, Eq`. Deserialize `"inactive"`, `"active"`, `"expired"` and `"disabled"` to the matching variant; any other JSON string becomes `Unknown(that string)`; serialize the known variants to their string and `Unknown(s)` to `s`; a non-string JSON value is a decode error. An expired or disabled license is `Ok(License)` with `LicenseStatus::Expired` or `LicenseStatus::Disabled`, not an error.

`LicenseInstance`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` (required) | `mode` | `Mode` (required) |
| `object` | `String` (required) | `name` | `Option<String>` |
| `status` | `Option<String>` | `created_at` | `Option<String>` |
| `extra` | `BTreeMap<String, Value>` | | |

`LicenseInstance.status` is a plain string (`"active"` or `"deactivated"` in the API); an unknown text is accepted and a non-string is a decode error.

### Request types

All fields are public. Both discount request types derive `Serialize` manually plus `Clone, Debug, Default, PartialEq`; do not derive `Deserialize`. An `Option` field is omitted from the JSON when `None`. `extra` is flattened into the JSON body; an `extra` key equal to a declared field name of that request type (including `"type"`) is skipped, so the typed value wins and no duplicate key is sent.

`CreatePercentageDiscountRequest`:

| Field | Type | JSON when set |
| --- | --- | --- |
| `name` | `String` | string (always sent) |
| `code` | `Option<String>` | string |
| `percentage` | `u32` | number (always sent) |
| `expiry_date` | `Option<String>` | string |
| `max_redemptions` | `Option<u32>` | number |
| `duration` | `String` | string (always sent) |
| `duration_in_months` | `Option<u32>` | number |
| `applies_to_products` | `Option<Vec<String>>` | array |
| `external_id` | `Option<String>` | string |
| `extra` | `BTreeMap<String, Value>` | flattened; declared fields: `name`, `code`, `type`, `percentage`, `expiry_date`, `max_redemptions`, `duration`, `duration_in_months`, `applies_to_products`, `external_id` |

Always sends `"type": "percentage"`, `"name"`, `"percentage"` and `"duration"`. It has no typed `amount` or `currency` field; any other key, such as `applies_to_product_external_ids`, may be sent through `extra`.

`CreateFixedDiscountRequest`:

| Field | Type | JSON when set |
| --- | --- | --- |
| `name` | `String` | string (always sent) |
| `code` | `Option<String>` | string |
| `amount` | `u64` | number (always sent) |
| `currency` | `String` | string (always sent) |
| `expiry_date` | `Option<String>` | string |
| `max_redemptions` | `Option<u32>` | number |
| `duration` | `String` | string (always sent) |
| `duration_in_months` | `Option<u32>` | number |
| `applies_to_products` | `Option<Vec<String>>` | array |
| `external_id` | `Option<String>` | string |
| `extra` | `BTreeMap<String, Value>` | flattened; declared fields: `name`, `code`, `type`, `amount`, `currency`, `expiry_date`, `max_redemptions`, `duration`, `duration_in_months`, `applies_to_products`, `external_id` |

Always sends `"type": "fixed"`, `"name"`, `"amount"`, `"currency"` and `"duration"`. `amount` and `currency` are non-optional, so a fixed discount request always has both.

`TransactionListRequest` derives `Clone, Debug, PartialEq` and implements `Default` with `page: 1`, `page_size: 20`, `extra` empty:

| Field | Type |
| --- | --- |
| `page` | `u32` |
| `page_size` | `u32` |
| `extra` | `BTreeMap<String, Value>` |

`TransactionListRequest` has no typed filters; filters such as `status`, `created_after`, `created_before`, `customer_id`, `order_id` and `product_id` go through `extra` for `list`, and `by_customer`, `by_order` and `by_product` add their one typed filter from the method argument.

`discounts().create` takes either request type through `impl serde::Serialize` and sends it as the JSON body to `POST discounts`. `licenses().validate` sends no `instance_id` key when the argument is `None`; `licenses().activate` always sends `key` and `instance_name`; `licenses().deactivate` always sends `key` and `instance_id`.

## Test plan

Add package integration tests under `packages/laravel-creem/tests/`: `tests/transactions.rs` for transaction methods, list queries and transaction decoding and timestamps, `tests/discounts.rs` for discount create, find, find_by_code and delete, and `tests/licenses.rs` for license methods, license statuses and expired and disabled results. Reuse `tests/common/mod.rs` (`configure()` sets all six `CREEM_*` variables blank; each test adds the values it needs with `.with_envs([..])`). Each test creates its own application with `#[laravel::test]`, resolves `Creem` with `app.resolve::<Creem>().await`, gets the client with `creem.client().expect(..)`, and runs `client::fake()` and the calls inside `app.scope(async move || { ... }).await`. Every fake uses `.prevent_stray_requests()` and stays alive until its assertions. Use `http.assert_sent_count(n)` and `http.assert_sent(|request| ...)` to assert the method, exact `url()` (path and query), `request.data()` (body; `Value::Null` for no body), and `x-api-key`, `accept` and `content-type` where a body is sent. For error responses use `client::response().status(<status>).json(body.clone())`. Package tests need no database, network or extra fakes. There are no browser tests because this issue has no page, route or HTTP response. There are no unit tests because the package integration tests with `client::fake()` and direct serde parsing reach every case.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/transactions.rs`: `find_transaction_sends_get_with_transaction_id_query` builds the app with `CREEM_API_KEY=creem_key_123`, fakes `GET /transactions?transaction_id=txn_123` with the full Transaction JSON of US1.1, calls `transactions().find("txn_123")`, and asserts every `Transaction` field, the `Timestamp` values and `extra["future_field"]`, sent count 1, method `GET`, exact URL, and `request.data() == Value::Null`. | None: no screen or route in this issue. | None |
| US1.2 | `tests/transactions.rs`: `list_transactions_uses_default_pagination` fakes an empty page on `GET transactions/search`, calls `transactions().list(TransactionListRequest::default())`, and asserts `total() == 0`, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/transactions/search?page_number=1&page_size=20`, and no body. | None | None |
| US1.3 | `tests/transactions.rs`: `list_transactions_sends_extra_filters_and_ignores_reserved_keys` fakes an empty page, calls `transactions().list` with page 2, page_size 15 and the `extra` map of US1.3, and asserts sent count 1, method `GET`, and exact URL `https://test-api.creem.io/v1/transactions/search?created_after=2024-10-01&status=paid&page_number=2&page_size=15`. | None | None |
| US1.4 | `tests/transactions.rs`: `transactions_by_customer_sends_customer_id_filter` fakes an empty page, calls `transactions().by_customer("cust_123", TransactionListRequest::default())`, and asserts sent count 1, method `GET`, and exact URL `https://test-api.creem.io/v1/transactions/search?customer_id=cust_123&page_number=1&page_size=20`. | None | None |
| US1.5 | `tests/transactions.rs`: `transactions_by_order_sends_order_id_filter` fakes an empty page, calls `transactions().by_order("ord_456", TransactionListRequest::default())`, and asserts sent count 1, method `GET`, and exact URL `https://test-api.creem.io/v1/transactions/search?order_id=ord_456&page_number=1&page_size=20`. | None | None |
| US1.6 | `tests/transactions.rs`: `transactions_by_product_sends_product_id_filter` fakes an empty page, calls `transactions().by_product("prod_789", TransactionListRequest::default())`, and asserts sent count 1, method `GET`, and exact URL `https://test-api.creem.io/v1/transactions/search?product_id=prod_789&page_number=1&page_size=20`. | None | None |
| US1.7 | `tests/transactions.rs`: `transaction_without_description_is_read` fakes the transaction JSON without `description`, calls `transactions().find("txn_1")`, and asserts `Ok(Transaction)` with `description == None`, optional fields `None`, and the `created_at` `Timestamp`. | None | None |
| US1.8 | `tests/transactions.rs`: `transaction_created_at_is_a_timestamp_in_october_2024` fakes the US1.1 transaction, calls `transactions().find("txn_123")`, and asserts `created_at == "2024-10-12T11:58:47.109Z".parse::<Timestamp>()`, the `period_start` and `period_end` values, and `serde_json::to_value(&transaction)["created_at"] == json!(1728734327109)`. | None | None |
| US1.9 | `tests/transactions.rs`: `find_transaction_not_found_is_an_api_error` fakes status `404` with the JSON error body, calls `transactions().find("missing")`, and asserts the exact `CreemError::Api` fields and sent count 1. | None | None |
| US1.10 | `tests/transactions.rs`: `a_non_integer_transaction_time_is_a_decode_error` fakes `created_at` as a string (and also a missing `created_at`), calls `transactions().find("txn_1")`, and asserts `Err(CreemError::Decode)` and sent count 1 for each. | None | None |
| US2.1 | `tests/discounts.rs`: `create_percentage_discount_sends_type_percentage_body` fakes `POST /discounts` with the Discount JSON of US2.1, calls `discounts().create(CreatePercentageDiscountRequest { .. })` with the fields and extra of US2.1, and asserts the `Discount` fields and extras, sent count 1, method `POST`, exact URL `https://test-api.creem.io/v1/discounts`, `content-type`, `accept`, `x-api-key`, and the exact JSON body of US2.1. | None | None |
| US2.2 | `tests/discounts.rs`: `create_fixed_discount_sends_type_fixed_amount_and_currency` fakes `POST /discounts` with the Discount JSON of US2.2, calls `discounts().create(CreateFixedDiscountRequest { .. })` with the fields and extra of US2.2, and asserts the `Discount` fields, sent count 1, method `POST`, exact URL, `content-type`, and the exact JSON body of US2.2 with no unset optional key. | None | None |
| US2.3 | `tests/discounts.rs`: `find_discount_sends_get_with_discount_id_query` fakes `GET /discounts?discount_id=disc_123` with the Discount JSON, calls `discounts().find("disc_123")`, and asserts `Ok(Discount)` fields, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/discounts?discount_id=disc_123`, and no body. | None | None |
| US2.4 | `tests/discounts.rs`: `find_discount_by_code_sends_get_with_discount_code_query` fakes `GET /discounts?discount_code=SUMMER50` with the Discount JSON, calls `discounts().find_by_code("SUMMER50")`, and asserts `Ok(Discount)` fields, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/discounts?discount_code=SUMMER50`, and no body. | None | None |
| US2.5 | `tests/discounts.rs`: `delete_discount_sends_delete_with_id_path` fakes `DELETE /discounts/disc_123/delete` with the deleted Discount JSON, calls `discounts().delete("disc_123")`, and asserts `Ok(Discount)` with `status == Some("deleted")`, sent count 1, method `DELETE`, exact URL `https://test-api.creem.io/v1/discounts/disc_123/delete`, and `request.data() == Value::Null`. | None | None |
| US2.6 | `tests/discounts.rs`: `create_discount_error_is_an_api_error` fakes `POST /discounts` with status `400` and the JSON error body, calls `discounts().create(CreateFixedDiscountRequest { .. })`, and asserts the exact `CreemError::Api` fields and sent count 1. | None | None |
| US2.7 | `tests/discounts.rs`: `a_discount_response_without_id_is_a_decode_error` fakes `GET discounts?discount_id=disc_123` without `id`, calls `discounts().find("disc_123")`, and asserts `Err(CreemError::Decode)` and sent count 1. | None | None |
| US3.1 | `tests/licenses.rs`: `validate_license_with_instance_sends_key_and_instance_id` fakes `POST /licenses/validate` with the License JSON of US3.1, calls `licenses().validate("ABC123-XYZ456-XYZ456-XYZ456", Some("inst_123"))`, and asserts the `License`, `LicenseInstance` and `extra` fields, sent count 1, method `POST`, exact URL, `content-type`, `accept`, `x-api-key`, and the exact JSON body `{"key":"ABC123-XYZ456-XYZ456-XYZ456","instance_id":"inst_123"}`. | None | None |
| US3.2 | `tests/licenses.rs`: `validate_license_without_instance_sends_only_key` fakes `POST /licenses/validate` with the License JSON of US3.2, calls `licenses().validate("ABC123-XYZ456-XYZ456-XYZ456", None)`, and asserts `Ok(License)` with `LicenseStatus::Inactive` and `instance == None`, sent count 1, method `POST`, exact URL, `content-type`, and the exact JSON body `{"key":"ABC123-XYZ456-XYZ456-XYZ456"}` with no `instance_id` key. | None | None |
| US3.3 | `tests/licenses.rs`: `activate_license_sends_key_and_instance_name` fakes `POST /licenses/activate` with the License JSON of US3.3, calls `licenses().activate("ABC123-XYZ456-XYZ456-XYZ456", "johns-macbook-pro")`, and asserts `Ok(License)` fields, sent count 1, method `POST`, exact URL, `content-type`, and the exact JSON body `{"key":"ABC123-XYZ456-XYZ456-XYZ456","instance_name":"johns-macbook-pro"}`. | None | None |
| US3.4 | `tests/licenses.rs`: `deactivate_license_sends_key_and_instance_id` fakes `POST /licenses/deactivate` with the License JSON of US3.4, calls `licenses().deactivate("ABC123-XYZ456-XYZ456-XYZ456", "inst_123")`, and asserts `Ok(License)` with `activation == Some(0)`, sent count 1, method `POST`, exact URL, `content-type`, and the exact JSON body `{"key":"ABC123-XYZ456-XYZ456-XYZ456","instance_id":"inst_123"}`. | None | None |
| US3.5 | `tests/licenses.rs`: `expired_license_is_a_normal_result` fakes status `200` with the expired License JSON, calls `licenses().validate("EXPIRED-KEY", Some("inst_123"))`, and asserts `Ok(License)` with `status == LicenseStatus::Expired`. | None | None |
| US3.6 | `tests/licenses.rs`: `disabled_license_is_a_normal_result` fakes status `200` with the disabled License JSON, calls `licenses().validate("DISABLED-KEY", None)`, and asserts `Ok(License)` with `status == LicenseStatus::Disabled`. | None | None |
| US3.7 | `tests/licenses.rs`: `license_status_keeps_unknown_text` fakes status `200` with `status = "revoked"`, calls `licenses().validate("KEY", None)`, and asserts `Ok(License)` with `LicenseStatus::Unknown("revoked")` and `serde_json::to_value(&license.status) == json!("revoked")`. | None | None |
| US3.8 | `tests/licenses.rs`: `license_status_reads_every_known_value` deserializes `"inactive"`, `"active"`, `"expired"` and `"disabled"` into `LicenseStatus`, asserts the matching variants, and asserts serializing each variant back gives the same JSON string. | None | None |
| US3.9 | `tests/licenses.rs`: `validate_license_not_found_is_an_api_error` fakes `POST /licenses/validate` with status `404` and the JSON error body, calls `licenses().validate("UNKNOWN-KEY", None)`, and asserts the exact `CreemError::Api` fields and sent count 1. | None | None |
| US3.10 | `tests/licenses.rs`: `a_non_string_license_status_is_a_decode_error` fakes `status = 123` (and also a License without `status`), calls `licenses().validate("KEY", None)`, and asserts `Err(CreemError::Decode)` and sent count 1 for each. | None | None |

### Acceptance criteria mapping

| Acceptance criterion | User story | Test |
| --- | --- | --- |
| A test for each method shows the method, the path, the query and the body | US1.1 to US1.6, US2.1 to US2.5, US3.1 to US3.4 | `tests/transactions.rs`: `find_transaction_sends_get_with_transaction_id_query`, `list_transactions_uses_default_pagination`, `list_transactions_sends_extra_filters_and_ignores_reserved_keys`, `transactions_by_customer_sends_customer_id_filter`, `transactions_by_order_sends_order_id_filter`, `transactions_by_product_sends_product_id_filter`; `tests/discounts.rs`: `create_percentage_discount_sends_type_percentage_body`, `create_fixed_discount_sends_type_fixed_amount_and_currency`, `find_discount_sends_get_with_discount_id_query`, `find_discount_by_code_sends_get_with_discount_code_query`, `delete_discount_sends_delete_with_id_path`; `tests/licenses.rs`: `validate_license_with_instance_sends_key_and_instance_id`, `validate_license_without_instance_sends_only_key`, `activate_license_sends_key_and_instance_name`, `deactivate_license_sends_key_and_instance_id` |
| `delete` sends `DELETE /discounts/{id}/delete` | US2.5 | `tests/discounts.rs`: `delete_discount_sends_delete_with_id_path` |
| `find` and `find_by_code` send different query parameters | US2.3, US2.4 | `tests/discounts.rs`: `find_discount_sends_get_with_discount_id_query`, `find_discount_by_code_sends_get_with_discount_code_query` |
| A transaction without a `description` is read without an error | US1.7 | `tests/transactions.rs`: `transaction_without_description_is_read` |
| A transaction with `created_at` 1728734327109 gives a time in October 2024 | US1.8 (and US1.1) | `tests/transactions.rs`: `transaction_created_at_is_a_timestamp_in_october_2024`, `find_transaction_sends_get_with_transaction_id_query` |
| An expired or disabled license is a normal result, not an error | US3.5, US3.6 | `tests/licenses.rs`: `expired_license_is_a_normal_result`, `disabled_license_is_a_normal_result` |
| Separate percentage and fixed request types; a fixed discount always has amount and currency | US2.1, US2.2 | `tests/discounts.rs`: `create_percentage_discount_sends_type_percentage_body`, `create_fixed_discount_sends_type_fixed_amount_and_currency` |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo test -p laravel-creem` before the pull request. No frontend commands are needed because no frontend file changes.

## Out of scope

- Checkouts and subscriptions (#93); products and customers (#92).
- Webhook signature verification, webhook route registration, webhook events, `GrantAccess` and `RevokeAccess` (#95, #96, #21).
- The `creem:test-webhook` command (#97), package README, LICENSE and PHP comparison (#98), the `BillingProvider` trait, fake, `E_BILLING` and `billing_enabled` (#99), and local webhook CLI work (#100, #101).
- Discount update, list/search or pagination; a `DiscountStatus` or `DiscountType` enum; typed `write_result` or `applies_to_product_external_ids` fields; a typed `discounts().create` enum instead of two request types.
- Transaction status or type enums; transaction refund or update; typed list filters on `TransactionListRequest` beyond `extra`; expanded transaction `customer`, `order` or `subscription` objects; a `Timestamp` for license dates or other response types.
- License list endpoints, license client endpoints without an API key (`/client/licenses/*`), and license status filtering.
- Any change to the #91 HTTP client, retries, headers, base URL or existing error parsing; any new `CreemError` variant.
- Adding `CREEM_*` entries to `.env.example`, `.env.production.example` or `README.md` (#99).
- Any application route, handler, middleware, rate limit, message code, page, page text, language file, email, notification, database table, migration, browser test or frontend change.

## Decisions

1. Transaction `created_at`, `period_start` and `period_end` are integer milliseconds since the Unix epoch. The contract uses milliseconds. Follow-up before merge, not an open question: check one real response in Creem test mode; if Creem sends seconds, change `from_millisecond` to `from_second` and update US1.1, US1.8 and US1.10.
2. `discounts().delete` returns `Result<Discount, CreemError>`. The contract uses `Discount`.
3. `transactions().by_customer`, `by_order` and `by_product` take `(id, TransactionListRequest)`. The contract uses the request argument.
4. `License.status` is the typed `LicenseStatus` enum with `Inactive`, `Active`, `Expired`, `Disabled` and `Unknown(String)`.
5. Discount `percentage` is `u32` and fixed `amount` is `u64` (cents).
