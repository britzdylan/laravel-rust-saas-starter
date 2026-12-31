# #92 Creem package: add products and customers

## Goal

An application can create, find and list products, and can find, look up by email, list, create a portal link for and update customers through the `laravel-creem` package. Product and customer requests and responses are typed, unknown fields stay in an `extra` map, an unknown `mode` is a value, and a product reference reads both an id and an object. This issue adds no HTTP client change, route, database table, page or translation text.

Depends on #91 (`CreemClient` and `CreemError`). Part of #89. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. Each case is a Rust value, an error or a captured fake HTTP request that a package test reads. Package tests build an application with `common::configure().with_envs([..]).create()` (see `packages/laravel-creem/tests/common/mod.rs`), resolve `Creem` with `app.resolve::<Creem>().await`, get the client with `creem.client().expect("a configured client")`, and run `client::fake()` and the calls inside `app.scope(async move || { ... }).await`. `client::fake()` needs an application context and panics outside one. Fakes use `prevent_stray_requests()`. The default test base URL is `https://test-api.creem.io/v1`; tests set `CREEM_API_KEY=creem_key_123` unless a case says otherwise.

### US1: As an application developer, I can create, find and list products

- Good cases:
  - US1.1: The app uses the default test URL and key `creem_key_123`. A fake answers `POST https://test-api.creem.io/v1/products` with `{"id":"prod_new","mode":"test","object":"product","name":"Desk lamp","price":1999,"currency":"USD","billing_type":"onetime","future_response":"kept"}`. `client.products().create(CreateProductRequest { name: "Desk lamp", description: "A lamp", price: 1999, currency: "USD", billing_type: "onetime", extra: BTreeMap::from([("future_create".to_owned(), json!("sent"))]), ..Default::default() })` runs. Result: `Ok(Product)` with `id == "prod_new"`, `mode == Mode::Test`, `name == Some("Desk lamp")`, `price == Some(1999)`, and `extra["future_response"] == json!("kept")`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/products` (no query), header `content-type: application/json`, and JSON body exactly `{"name":"Desk lamp","description":"A lamp","price":1999,"currency":"USD","billing_type":"onetime","future_create":"sent"}`. No optional field that the caller did not set is in the body.
  - US1.2: A fake answers `GET` with `{"id":"prod_123","mode":"test","object":"product","name":"Desk lamp"}`. `client.products().find("prod_123")` runs. Result: `Ok(Product)` with `id == "prod_123"`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/products?product_id=prod_123`, and no body (`request.data() == Value::Null`).
  - US1.3: A fake answers `GET` on `products/search` with `{"items":[{"id":"prod_1","mode":"test","object":"product"}],"pagination":{"total_records":1,"total_pages":1,"current_page":1,"next_page":null,"prev_page":null}}`. `client.products().list(ProductListRequest::default())` runs. Result: `Ok(Page<Product>)` with 1 item and `total() == 1`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/products/search?page_number=1&page_size=20`, and no body.
  - US1.4: A fake answers `GET` on `products/search*` with an empty page. `client.products().list(ProductListRequest { page: 2, page_size: 15, status: Some("active".to_owned()), external_id: Some("pro-monthly".to_owned()), extra: BTreeMap::from([("billing_type".to_owned(), json!("recurring"))]), ..Default::default() })` runs. Result: `Ok(Page<Product>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/products/search?status=active&external_id=pro-monthly&billing_type=recurring&page_number=2&page_size=15`, and no body.
- Bad cases:
  - US1.5: A fake answers `GET` on `products/search*` with an empty page. `client.products().list(ProductListRequest { status: Some("".to_owned()), external_id: Some("   ".to_owned()), extra: BTreeMap::from([("billing_type".to_owned(), json!("")), ("tag".to_owned(), Value::Null), ("blank".to_owned(), json!("  "))]), ..Default::default() })` runs. Result: `Ok(Page<Product>)` with `items` empty; the fake recorded exactly 1 request with URL `https://test-api.creem.io/v1/products/search?page_number=1&page_size=20`; `status`, `external_id`, `billing_type`, `tag` and `blank` are not in the query.
  - US1.6: A fake answers `GET` on `products/search*` with an empty page. `client.products().list(ProductListRequest { page: 2, page_size: 15, extra: BTreeMap::from([("page_number".to_owned(), json!(9)), ("page_size".to_owned(), json!(99))]), ..Default::default() })` runs. Result: `Ok(Page<Product>)` with `items` empty; the fake recorded exactly 1 request with URL `https://test-api.creem.io/v1/products/search?page_number=2&page_size=15`. The extra `page_number` and `page_size` filters do not replace the request's values and do not add a second pair.
  - US1.7: A fake answers `POST https://test-api.creem.io/v1/products` with status `400` and body `{"error":"Bad Request","message":["Name is required"],"trace_id":"trace_400"}`. `client.products().create(..)` runs. Result: `Err(CreemError::Api { status: 400, error: "Bad Request".to_owned(), messages: vec!["Name is required".to_owned()], trace_id: Some("trace_400".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `POST` does not retry.

### US2: As an application developer, I can find, look up by email, list, create a portal link for and update customers

- Good cases:
  - US2.1: A fake answers `GET` with `{"id":"cust_123","mode":"test","object":"customer","email":"user@example.com","name":"John Doe"}`. `client.customers().find("cust_123")` runs. Result: `Ok(Customer)` with `id == "cust_123"` and `email == "user@example.com"`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/customers?customer_id=cust_123`, and no body.
  - US2.2: A fake answers `GET` with `{"id":"cust_123","mode":"test","object":"customer","email":"user@example.com"}`. `client.customers().find_by_email("user@example.com")` runs. Result: `Ok(Customer)` with `id == "cust_123"`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/customers?email=user%40example.com`, and no body.
  - US2.3: A fake answers `GET` on `customers/list` with `{"items":[{"id":"cust_1","mode":"test","object":"customer","email":"user@example.com"}],"pagination":{"total_records":1,"total_pages":1,"current_page":1,"next_page":null,"prev_page":null}}`. `client.customers().list(CustomerListRequest::default())` runs. Result: `Ok(Page<Customer>)` with 1 item and `total() == 1`; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/customers/list?page_number=1&page_size=20`, and no body.
  - US2.4: A fake answers `GET` on `customers/list*` with an empty page. `client.customers().list(CustomerListRequest { page: 3, page_size: 25, email: Some("user@example.com".to_owned()), extra: BTreeMap::from([("tag".to_owned(), json!("vip"))]), ..Default::default() })` runs. Result: `Ok(Page<Customer>)` with `items` empty; the fake recorded exactly 1 request with method `GET`, URL `https://test-api.creem.io/v1/customers/list?email=user%40example.com&tag=vip&page_number=3&page_size=25`, and no body.
  - US2.5: A fake answers `POST https://test-api.creem.io/v1/customers/billing` with `{"customer_portal_link":"https://portal.creem.io/abc123","expires_at":"2026-01-01T00:00:00Z","future_response":"kept"}`. `client.customers().create_portal_link("cust_123")` runs. Result: `Ok("https://portal.creem.io/abc123".to_owned())`; the fake recorded exactly 1 request with method `POST`, URL `https://test-api.creem.io/v1/customers/billing`, header `content-type: application/json`, and JSON body exactly `{"customer_id":"cust_123"}`.
  - US2.6: A fake answers `PATCH https://test-api.creem.io/v1/customers` with a Customer JSON. `client.customers().update("cust_123", UpdateCustomerRequest { name: Some("Jane Doe".to_owned()), email: Some("jane@example.com".to_owned()), ..Default::default() })` runs. Result: `Ok(Customer)`; the fake recorded exactly 1 request with method `PATCH`, URL `https://test-api.creem.io/v1/customers` (no query), header `content-type: application/json`, and JSON body exactly `{"customer_id":"cust_123","name":"Jane Doe","email":"jane@example.com"}`. No unset field (`metadata`, `external_id`, `country`, `suppress_test_mode_emails` or an extra key) is in the body.
  - US2.7: A fake answers `PATCH https://test-api.creem.io/v1/customers` with a Customer JSON. `client.customers().update("cust_123", UpdateCustomerRequest::default())` runs. Result: `Ok(Customer)`; the fake recorded exactly 1 request with method `PATCH`, URL `https://test-api.creem.io/v1/customers`, and JSON body exactly `{"customer_id":"cust_123"}`.
  - US2.8: A fake answers `PATCH https://test-api.creem.io/v1/customers` with a Customer JSON. `client.customers().update("cust_123", UpdateCustomerRequest { metadata: Some(None), external_id: Some(None), ..Default::default() })` runs. Result: `Ok(Customer)`; the fake recorded exactly 1 request with JSON body exactly `{"customer_id":"cust_123","metadata":null,"external_id":null}`.
- Bad cases:
  - US2.9: A fake answers `GET` on `customers/list*` with an empty page. `client.customers().list(CustomerListRequest { page: 2, page_size: 15, email: Some("".to_owned()), extra: BTreeMap::from([("page_number".to_owned(), json!(9)), ("page_size".to_owned(), json!(99)), ("tag".to_owned(), json!(""))]), ..Default::default() })` runs. Result: `Ok(Page<Customer>)` with `items` empty; the fake recorded exactly 1 request with URL `https://test-api.creem.io/v1/customers/list?page_number=2&page_size=15`; the empty `email` and `tag` filters are absent and the extra `page_number` and `page_size` do not replace the values.
  - US2.10: A fake answers `PATCH https://test-api.creem.io/v1/customers` with status `409` and body `{"error":"Conflict","message":["Email already in use"],"trace_id":"trace_409"}`. `client.customers().update("cust_123", UpdateCustomerRequest { email: Some("taken@example.com".to_owned()), ..Default::default() })` runs. Result: `Err(CreemError::Api { status: 409, error: "Conflict".to_owned(), messages: vec!["Email already in use".to_owned()], trace_id: Some("trace_409".to_owned()), body: Some(the body) })`; the fake recorded exactly 1 request, because `PATCH` does not retry.
  - US2.11: A fake answers `POST https://test-api.creem.io/v1/customers/billing` with status `200` and body `{"expires_at":"2026-01-01T00:00:00Z"}` (no `customer_portal_link`). `client.customers().create_portal_link("cust_123")` runs. Result: `Err(CreemError::Decode)`; the fake recorded exactly 1 request.

### US3: As an application developer, a response with an unknown field, an unknown mode or an expanded product gives a value and no error

- Good cases:
  - US3.1: A fake answers `GET` on `customers?customer_id=cust_123` with `{"id":"cust_123","mode":"preview","object":"customer","email":"user@example.com","future_field":"future_value"}`. `client.customers().find("cust_123")` runs. Result: `Ok(Customer)` with `mode == Mode::Unknown("preview".to_owned())` and `extra["future_field"] == json!("future_value")`; no error.
  - US3.2: A fake answers `GET` on `products?product_id=prod_123` with `{"id":"prod_123","mode":"preview","object":"product","future_field":"future_value"}`. `client.products().find("prod_123")` runs. Result: `Ok(Product)` with `mode == Mode::Unknown("preview".to_owned())` and `extra["future_field"] == json!("future_value")`; no error.
  - US3.3: A fake answers `GET` on `products/search*` with `{"items":[],"pagination":{"total_records":42,"total_pages":3,"current_page":1,"next_page":2,"prev_page":null,"future_pagination":"g"},"future_page":"p"}`. `client.products().list(ProductListRequest::default())` runs. Result: `Ok(Page<Product>)` with `total() == 42`, `pagination.total_records == 42`, `pagination.next_page == Some(2)`, `pagination.prev_page == None`, `page.extra["future_page"] == json!("p")` and `page.pagination.extra["future_pagination"] == json!("g")`.
  - US3.4: `serde_json::from_value::<Expandable<Product>>(json!("prod_1"))` runs. Result: `Ok(value)` where `value.id() == "prod_1"` and `value.object().is_none()`.
  - US3.5: `serde_json::from_value::<Expandable<Product>>(json!({"id":"prod_1","mode":"test","object":"product","name":"Desk lamp"}))` runs. Result: `Ok(value)` where `value.id() == "prod_1"` and `value.object()` is `Some(product)` with `product.id == "prod_1"` and `product.name == Some("Desk lamp")`.
- Bad cases:
  - US3.6: `serde_json::from_value::<Expandable<Product>>(json!(123))` runs. Result: `Err(..)` (a serde decode error); a number is neither an id nor an object. An object with a missing required `id` is also `Err(..)`.
  - US3.7: A fake answers `GET` on `products?product_id=prod_123` with `{"id":"prod_123","mode":123,"object":"product"}`. `client.products().find("prod_123")` runs. Result: `Err(CreemError::Decode)`; the fake recorded exactly 1 request.

## Packages

### Requirements

1. Typed product and customer request and response types, each with an `extra` map for fields that the package does not know.
2. `products()` with `create`, `find` and `list`; `customers()` with `find`, `find_by_email`, `list`, `create_portal_link` and `update`.
3. Shared types `Page<T>`, `Pagination`, `Mode` and `Expandable<T>`, with `Page::total()`, `Expandable::id()` and `Expandable::object()`.
4. List query construction that sends `page_number` and `page_size`, omits empty filters and keeps a filter from replacing the pagination keys.
5. Package integration tests under `packages/laravel-creem/tests/` with `client::fake()` and `prevent_stray_requests()`; no test calls Creem.

### Search and candidates

Looked in the installed framework's `docs/http-client.md`, `docs/packages.md` and source (`laravel-rust` 0.7.0, `laravel-rust-client` 0.7.0 `client/pending.rs`, `client/request.rs`, `client/body.rs`; `url::form_urlencoded` query encoding), root `Cargo.toml`, `packages/laravel-creem/` source and tests, and the PHP package sources `ProductService.php`, `CustomerService.php`, `NormalizesPaginatedResponses.php`, `CreemClient.php` and `tests/Unit/ProductServiceTest.php`, `CustomerServiceTest.php`. Searched crates.io with `cargo search creem`, `cargo search 'creem rust'` and `cargo info laravel-creem`; the only `laravel-creem` result is the local path package, and no Creem Rust crate exists. Searched npm with `npm search creem`; only the official TypeScript SDK and related frontend packages exist, and this issue has no frontend.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 `laravel::http::client` | Met for requests and tests: `get/post/patch`, `query`, `json`, `client::fake()`, `sequence()`, `response()`, and request assertions. Not met: product and customer types, methods, query construction and response decoding. | Already installed. Gives every HTTP primitive; the product and customer layer is ours. |
| Existing package dependencies `serde` 1 (with `derive`) and `serde_json` 1 | Met for `Serialize`, `Deserialize`, `serde_json::Value` and `BTreeMap` extra maps. | Already in `packages/laravel-creem/Cargo.toml` since #91. No new dependency. |
| crates.io candidates | Not met: no Creem Rust crate and no crate for these Creem request and response types. | No candidate is eligible; more than 20% remains. |

Share of work that we must write: about 100% of the issue-specific code (the shared types, request and response types, product and customer services, query construction, decoding and tests). **Decision: build on the installed framework client and the existing `serde` and `serde_json` dependencies. Add no external package, no frontend package and no shadcn/ui part.** Framework version check: `RESULT: up-to-date` for `laravel-rust` 0.7.0, so there is no upgrade task.

## Backend tasks

- [ ] Keep `packages/laravel-creem/Cargo.toml` dependencies unchanged: `laravel-rust = { version = "0.7", default-features = false }`, `thiserror = "2"`, `serde = { version = "1", features = ["derive"] }`, `serde_json = "1"`. Do not add a framework feature, database table, migration, `build.rs`, README or LICENSE.
- [ ] Export these new public items from `packages/laravel-creem/src/lib.rs` (you may split the code into modules such as `types.rs`, `products.rs` and `customers.rs`): `ProductService`, `CustomerService`, `Product`, `Customer`, `CreateProductRequest`, `UpdateCustomerRequest`, `ProductListRequest`, `CustomerListRequest`, `Page`, `Pagination`, `Mode`, `Expandable`. Keep the existing exports `Creem`, `CreemConfig`, `CreemProfile`, `CreemError`, `CreemServiceProvider` and `CreemClient` and their behavior from #90 and #91 unchanged. Use `BTreeMap<String, serde_json::Value>` as the `extra` map type everywhere.
- [ ] Define the shared types exactly as in the contract:
  - `Mode` with variants `Test`, `Prod`, `Sandbox` and `Unknown(String)`, deriving `Clone, Debug, PartialEq, Eq`. Deserialize a JSON string `"test"`, `"prod"` or `"sandbox"` to the matching variant; any other JSON string becomes `Unknown(that string)`. Serialize the known variants to their lowercase string and `Unknown(s)` to `s`. A non-string JSON value is a decode error.
  - `Pagination` with `total_records: u64`, `total_pages: u64`, `current_page: u64`, `next_page: Option<u64>`, `prev_page: Option<u64>` and `#[serde(flatten)] extra: BTreeMap<String, Value>`. Derive `Clone, Debug, PartialEq, Serialize, Deserialize`.
  - `Page<T>` with `items: Vec<T>`, `pagination: Pagination` and `#[serde(flatten)] extra: BTreeMap<String, Value>`. Derive `Clone, Debug, PartialEq, Serialize, Deserialize`. Add `pub fn total(&self) -> u64` that returns `self.pagination.total_records`.
  - `Expandable<T>` as `#[serde(untagged)] pub enum Expandable<T> { Id(String), Object(T) }`, deriving `Clone, Debug, PartialEq, Serialize, Deserialize`. Add `pub fn object(&self) -> Option<&T>` for every `T` (returns `None` for `Id`, `Some(object)` for `Object`). Add `pub fn id(&self) -> &str` for `Expandable<Product>` and `Expandable<Customer>` (returns the string for `Id` and the object's `id` field for `Object`).
- [ ] Define the response types `Product` and `Customer` with public fields and the exact field names and types of the contract. Both derive `Clone, Debug, PartialEq, Serialize, Deserialize`, have `mode: Mode`, and have `#[serde(flatten)] pub extra: BTreeMap<String, Value>`. Every optional field is `Option<..>` and becomes `None` when absent or JSON `null`. An unknown JSON field goes into `extra` and does not cause an error. A missing required field (`Product.id`, `Product.mode`, `Product.object`, `Customer.id`, `Customer.mode`, `Customer.object`, `Customer.email`) is a decode error.
- [ ] Define the request types `CreateProductRequest`, `UpdateCustomerRequest`, `ProductListRequest` and `CustomerListRequest` with public fields and the exact field names and types of the contract. `CreateProductRequest` and `UpdateCustomerRequest` derive `Serialize` and `Clone, Debug, Default, PartialEq`; each optional field has `#[serde(skip_serializing_if = "Option::is_none")]`, and `extra` has `#[serde(flatten)]`. Do not derive `Deserialize` on `UpdateCustomerRequest`; its nested `Option<Option<T>>` fields are only for serialization (`None` omits the field, `Some(None)` sends JSON `null`, `Some(Some(value))` sends the value). `ProductListRequest` and `CustomerListRequest` derive `Clone, Debug, PartialEq` and implement `Default` with `page = 1`, `page_size = 20`, no filters and an empty `extra`. Do not add `Deserialize` requirement for list request types.
- [ ] Add `CreemClient::products(&self) -> ProductService<'_>` and `CreemClient::customers(&self) -> CustomerService<'_>`. `ProductService<'a>` and `CustomerService<'a>` hold `client: &'a CreemClient`, derive `Clone, Copy`, and expose the exact method signatures of the contract. Each method calls the existing `CreemClient::get`, `post` or `patch` with the paths, queries and bodies of the contract, so #91 headers, base URL, retries, errors and `client::fake()` work unchanged. Do not add a public constructor for the services, do not put the service methods on `Creem` itself, and do not add an `all()` alias.
- [ ] Build list queries with the exact order and rules of the contract: typed filters first in their table order, then `extra` keys in ascending key order, then `page_number`, then `page_size`. Skip a filter when it is `None`, JSON `null`, or a string whose trimmed value is empty. Skip an `extra` key equal to `page_number`, `page_size` or a typed filter name of that request. Convert an `extra` value to a query value only for `Value::String` (its text), `Value::Number` (`to_string`) and `Value::Bool` (`"true"`/`"false"`); skip arrays and objects. Pass the pairs to `.query(..)` in that order. Do not let a filter replace `page_number` or `page_size`.
- [ ] Implement `products().create` with `POST "products"` and the serialized `CreateProductRequest`; `products().find` with `GET "products"` and query `[("product_id", id)]`; `products().list` with `GET "products/search"` and the built list query. Implement `customers().find` with `GET "customers"` and query `[("customer_id", id)]`; `customers().find_by_email` with `GET "customers"` and query `[("email", email)]`; `customers().list` with `GET "customers/list"` and the built list query. All use no path placeholders and no leading `/` on the path.
- [ ] Implement `customers().create_portal_link` with `POST "customers/billing"` and JSON body `{"customer_id": id}`. Decode the response into a private response type with `customer_portal_link: String`, `expires_at: Option<String>` and an `extra` map, and return only the `customer_portal_link` string as `Ok(String)`. A missing or non-string `customer_portal_link` gives `Err(CreemError::Decode)` through the client decode path. Unknown response fields do not cause an error.
- [ ] Implement `customers().update(customer_id, request)` with `PATCH "customers"` and a JSON body that has `customer_id` set to the method argument plus only the fields of `request` that the caller set. Serialize `Some(None)` as JSON `null` for `metadata` and `external_id`. Do not send unset fields. An `extra` key equal to `customer_id` or a typed update field does not replace the typed value or add a second key. Return the decoded `Customer`.
- [ ] For request types with `extra` flattening, a key in `extra` that has the same name as a declared typed field does not override or duplicate the typed field in the serialized JSON.
- [ ] Keep the existing tests in `packages/laravel-creem/tests/config.rs`, `tests/service.rs`, `tests/client.rs` and `tests/errors.rs` passing. Do not edit any test file under `packages/laravel-creem/tests/`; the `tester` agent owns them and writes the tests from the Test plan.
- [ ] Do not change `src/app.rs`, `src/config/`, routes, middleware, rate limits, message codes, language files, `.env.example`, `.env.production.example`, `README.md`, database migrations, mail views, commands, webhook handling or any file under `resources/`. Do not add an application-level `Creem` config section, a route, a page, a `BillingProvider` or a new `CreemError` variant.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Routes, request fields, page props, message codes and text keys

None. This issue adds no route, request field, validation rule, page prop, Inertia shared prop, message code, text key, language file, email, notification or frontend change.

### Public API

| Item | Contract |
| --- | --- |
| Package exports | Add `ProductService`, `CustomerService`, `Product`, `Customer`, `CreateProductRequest`, `UpdateCustomerRequest`, `ProductListRequest`, `CustomerListRequest`, `Page`, `Pagination`, `Mode`, `Expandable` to the crate root. Keep all existing exports from #90 and #91. |
| `CreemClient::products(&self)` | Returns `ProductService<'_>` that borrows the client. No result and no allocation of a client. |
| `CreemClient::customers(&self)` | Returns `CustomerService<'_>` that borrows the client. No result and no allocation of a client. |
| `ProductService` methods | `pub async fn create(&self, request: CreateProductRequest) -> Result<Product, CreemError>`; `pub async fn find(&self, product_id: &str) -> Result<Product, CreemError>`; `pub async fn list(&self, request: ProductListRequest) -> Result<Page<Product>, CreemError>`. |
| `CustomerService` methods | `pub async fn find(&self, customer_id: &str) -> Result<Customer, CreemError>`; `pub async fn find_by_email(&self, email: &str) -> Result<Customer, CreemError>`; `pub async fn list(&self, request: CustomerListRequest) -> Result<Page<Customer>, CreemError>`; `pub async fn create_portal_link(&self, customer_id: &str) -> Result<String, CreemError>`; `pub async fn update(&self, customer_id: &str, request: UpdateCustomerRequest) -> Result<Customer, CreemError>`. |

### Request paths, queries and bodies

All paths are relative to the base URL from #91 (default test `https://test-api.creem.io/v1`). Query pairs are passed to the framework `.query(..)` in the listed order. JSON bodies are passed to `.json(..)`.

| Method | HTTP | Path | Query | Body | Success result |
| --- | --- | --- | --- | --- | --- |
| `products().create` | `POST` | `products` | none | JSON of `CreateProductRequest` (declared set fields plus `extra`) | `Product` |
| `products().find` | `GET` | `products` | `[("product_id", product_id)]` | none | `Product` |
| `products().list` | `GET` | `products/search` | typed filters, extra filters, then `("page_number", page)`, `("page_size", page_size)` | none | `Page<Product>` |
| `customers().find` | `GET` | `customers` | `[("customer_id", customer_id)]` | none | `Customer` |
| `customers().find_by_email` | `GET` | `customers` | `[("email", email)]` | none | `Customer` |
| `customers().list` | `GET` | `customers/list` | typed filters, extra filters, then `("page_number", page)`, `("page_size", page_size)` | none | `Page<Customer>` |
| `customers().create_portal_link` | `POST` | `customers/billing` | none | `{"customer_id": customer_id}` | `String` from `customer_portal_link` |
| `customers().update` | `PATCH` | `customers` | none | `{"customer_id": customer_id}` plus set fields of `UpdateCustomerRequest` plus `extra` | `Customer` |

List query rules:

- `ProductListRequest.page` and `CustomerListRequest.page` default to `1`; `page_size` defaults to `20`. They are always sent as `page_number` and `page_size`, including when no filters are set. Non-empty extra filter keys are sorted ascending. `page_number` and `page_size` are always the last two pairs.
- Product typed filters in order: `status`, then `external_id`. Customer typed filter: `email`. Each is sent only when `Some` and its trimmed value is not empty.
- `extra` filters: send keys in ascending order. Skip keys `page_number`, `page_size`, or the typed filter names of the request (`status`, `external_id` for products; `email` for customers). Skip values that are JSON `null`, a string whose trimmed value is empty, an array or an object. Send a string as its text, a number as its JSON text and a bool as `true` or `false`.
- No empty filter is in the query. No filter replaces `page_number` or `page_size`.

### Shared response types and `extra`

`extra` is always `BTreeMap<String, serde_json::Value>`.

| Type | Fields | Contract |
| --- | --- | --- |
| `Mode` | `Test`, `Prod`, `Sandbox`, `Unknown(String)` | JSON strings `test`, `prod`, `sandbox` map to the named variants. Any other string maps to `Unknown(original)`. Serializes back to the same string. A non-string value is a decode error. |
| `Pagination` | `total_records: u64`, `total_pages: u64`, `current_page: u64`, `next_page: Option<u64>`, `prev_page: Option<u64>`, `extra` | Unknown JSON fields go into `extra`. Missing `next_page` or `prev_page` is `None`. Derives `Clone, Debug, PartialEq, Serialize, Deserialize`. |
| `Page<T>` | `items: Vec<T>`, `pagination: Pagination`, `extra` | `pub fn total(&self) -> u64` returns `self.pagination.total_records`. Unknown top-level fields go into `extra`. Derives `Clone, Debug, PartialEq, Serialize, Deserialize`. |
| `Expandable<T>` | `#[serde(untagged)] Id(String)` or `Object(T)` | JSON string becomes `Id`; JSON object becomes `Object(T)`. `object(&self) -> Option<&T>` returns `None` for `Id` and `Some(&T)` for `Object`. `id(&self) -> &str` is available for `Expandable<Product>` and `Expandable<Customer>`: `Id` returns the string and `Object` returns the object's `id` field. Any other JSON shape is a decode error. Derives `Clone, Debug, PartialEq, Serialize, Deserialize`. |

### Response types

All fields are public. All types derive `Clone, Debug, PartialEq, Serialize, Deserialize`, and unknown JSON fields go into `extra` without error.

`Product`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` | `mode` | `Mode` |
| `object` | `String` | `name` | `Option<String>` |
| `description` | `Option<String>` | `image_url` | `Option<String>` |
| `image_urls` | `Option<Vec<String>>` | `price` | `Option<u64>` |
| `currency` | `Option<String>` | `billing_type` | `Option<String>` |
| `billing_period` | `Option<String>` | `recurring_interval` | `Option<String>` |
| `recurring_interval_count` | `Option<u32>` | `trial_period_days` | `Option<u32>` |
| `trial_price` | `Option<u64>` | `pay_what_you_want` | `Option<bool>` |
| `suggested_price` | `Option<u64>` | `status` | `Option<String>` |
| `tax_mode` | `Option<String>` | `tax_category` | `Option<String>` |
| `business_net_pricing` | `Option<bool>` | `product_url` | `Option<String>` |
| `default_success_url` | `Option<String>` | `custom_fields` | `Option<Vec<Value>>` |
| `abandoned_cart_recovery_enabled` | `Option<bool>` | `cancel_reason_email_enabled` | `Option<bool>` |
| `external_id` | `Option<String>` | `metadata` | `Option<BTreeMap<String, Value>>` |
| `features` | `Option<Vec<Value>>` | `usage_prices` | `Option<Vec<Value>>` |
| `created_at` | `Option<String>` | `updated_at` | `Option<String>` |
| `extra` | `BTreeMap<String, Value>` | | |

`Customer`:

| Field | Type | Field | Type |
| --- | --- | --- | --- |
| `id` | `String` | `mode` | `Mode` |
| `object` | `String` | `email` | `String` |
| `name` | `Option<String>` | `metadata` | `Option<BTreeMap<String, Value>>` |
| `country` | `Option<String>` | `external_id` | `Option<String>` |
| `created_at` | `Option<String>` | `updated_at` | `Option<String>` |
| `extra` | `BTreeMap<String, Value>` | | |

Missing required fields are a `CreemError::Decode` through the client (`Product.id`, `Product.mode`, `Product.object`, `Customer.id`, `Customer.mode`, `Customer.object`, `Customer.email`). Every other listed field is optional and becomes `None` when absent or `null`.

### Request types

All fields are public. `CreateProductRequest` and `UpdateCustomerRequest` derive `Serialize, Clone, Debug, Default, PartialEq`; an `Option` field is omitted from the JSON when `None`. `extra` is flattened into the JSON body. An `extra` key with the same name as a declared field does not override or duplicate the declared field.

`CreateProductRequest`:

| Field | Type | Required in body | Field | Type | Required in body |
| --- | --- | --- | --- | --- | --- |
| `name` | `String` | yes | `description` | `String` | yes |
| `price` | `u64` | yes | `currency` | `String` | yes |
| `billing_type` | `String` | yes | `billing_period` | `Option<String>` | no |
| `recurring_interval` | `Option<String>` | no | `recurring_interval_count` | `Option<u32>` | no |
| `trial_period_days` | `Option<u32>` | no | `trial_price` | `Option<u64>` | no |
| `image_url` | `Option<String>` | no | `image_urls` | `Option<Vec<String>>` | no |
| `pay_what_you_want` | `Option<bool>` | no | `suggested_price` | `Option<u64>` | no |
| `tax_mode` | `Option<String>` | no | `tax_category` | `Option<String>` | no |
| `business_net_pricing` | `Option<bool>` | no | `default_success_url` | `Option<String>` | no |
| `external_id` | `Option<String>` | no | `metadata` | `Option<BTreeMap<String, Value>>` | no |
| `custom_fields` | `Option<Vec<Value>>` | no | `abandoned_cart_recovery_enabled` | `Option<bool>` | no |
| `cancel_reason_email_enabled` | `Option<bool>` | no | `features` | `Option<Vec<Value>>` | no |
| `usage_prices` | `Option<Vec<Value>>` | no | `status` | `Option<String>` | no |
| `extra` | `BTreeMap<String, Value>` | flattened | | | |

`UpdateCustomerRequest`:

| Field | Type | JSON when set | JSON when unset |
| --- | --- | --- | --- |
| `name` | `Option<String>` | string | omitted |
| `email` | `Option<String>` | string | omitted |
| `metadata` | `Option<Option<BTreeMap<String, Value>>>` | object for `Some(Some(..))`, `null` for `Some(None)` | omitted for `None` |
| `external_id` | `Option<Option<String>>` | string for `Some(Some(..))`, `null` for `Some(None)` | omitted for `None` |
| `country` | `Option<String>` | string | omitted |
| `suppress_test_mode_emails` | `Option<bool>` | bool | omitted |
| `extra` | `BTreeMap<String, Value>` | flattened | no key when empty |

The `update` body also always has `customer_id` from the method argument. An `extra` key equal to `customer_id` or a declared field name is ignored, and the typed value wins.

List request types derive `Clone, Debug, PartialEq` and implement `Default` with `page: 1`, `page_size: 20`, all typed filters `None`, `extra` empty:

| Type | Fields |
| --- | --- |
| `ProductListRequest` | `page: u32`, `page_size: u32`, `status: Option<String>`, `external_id: Option<String>`, `extra: BTreeMap<String, Value>` |
| `CustomerListRequest` | `page: u32`, `page_size: u32`, `email: Option<String>`, `extra: BTreeMap<String, Value>` |

`create_portal_link` decodes a private response type with `customer_portal_link: String`, `expires_at: Option<String>` and an `extra` map, then returns the `customer_portal_link` string. Unknown response fields do not cause an error; a missing or non-string `customer_portal_link` is `CreemError::Decode`.

## Test plan

Add package integration tests under `packages/laravel-creem/tests/`: `tests/products.rs` for product methods and product list queries, `tests/customers.rs` for customer methods, portal link, update and customer list queries, and `tests/types.rs` for `Page`, `Pagination`, `Mode`, `Expandable` and `extra` decoding. Reuse `tests/common/mod.rs` (`configure()` sets all six `CREEM_*` variables blank; each test adds the values it needs with `.with_envs([..])`). Each test creates its own application with `#[laravel::test]`, resolves `Creem` with `app.resolve::<Creem>().await`, gets the client with `creem.client().expect(..)`, and runs `client::fake()` and the calls inside `app.scope(async move || { ... }).await`. Every fake uses `.prevent_stray_requests()` and stays alive until its assertions. Use `http.assert_sent_count(n)` and `http.assert_sent(|request| ...)` to assert the method, exact `url()` (path and query), `request.data()` (body; `Value::Null` for no body), and `x-api-key`, `accept` and `content-type` where a body is sent. Package tests need no database, network or extra fakes. There are no browser tests because this issue has no page, route or HTTP response. There are no unit tests because the package integration tests with `client::fake()` and direct serde parsing reach every case.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/products.rs`: `create_product_sends_post_body_and_extra` builds the app with `CREEM_API_KEY=creem_key_123`, fakes the `POST /products` response, calls `client.products().create(CreateProductRequest { .. })` with `extra` entry `future_create`, and asserts the returned `Product` fields and `extra`, sent count 1, method `POST`, exact URL `https://test-api.creem.io/v1/products`, `content-type: application/json`, `x-api-key: creem_key_123`, body exactly the required fields plus `future_create`, and no unset optional key. | None: no screen or route in this issue. | None |
| US1.2 | `tests/products.rs`: `find_product_sends_get_with_product_id_query` fakes `GET` with a Product, calls `client.products().find("prod_123")`, and asserts `Ok(Product)` with id, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/products?product_id=prod_123`, and `request.data() == Value::Null`. | None | None |
| US1.3 | `tests/products.rs`: `list_products_uses_default_pagination` fakes `GET products/search` with one Product and pagination `total_records = 1`, calls `client.products().list(ProductListRequest::default())`, and asserts `items` len 1 and `total() == 1`, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/products/search?page_number=1&page_size=20`, and no body. | None | None |
| US1.4 | `tests/products.rs`: `list_products_sends_filters_and_extra_filters` fakes `GET products/search*` with an empty page, calls `products().list` with page 2, page_size 15, `status = Some("active")`, `external_id = Some("pro-monthly")` and extra `billing_type = "recurring"`, and asserts sent count 1, method `GET` and exact URL `https://test-api.creem.io/v1/products/search?status=active&external_id=pro-monthly&billing_type=recurring&page_number=2&page_size=15`. | None | None |
| US1.5 | `tests/products.rs`: `list_products_omits_empty_filters` fakes an empty page, calls `products().list` with `status = Some("")`, `external_id = Some("   ")` and extra `billing_type = ""`, `tag = null`, `blank = "  "`, and asserts sent count 1 and exact URL `https://test-api.creem.io/v1/products/search?page_number=1&page_size=20`. | None | None |
| US1.6 | `tests/products.rs`: `list_products_ignores_reserved_filter_keys` fakes an empty page, calls `products().list` with page 2, page_size 15 and extra `page_number = 9`, `page_size = 99`, and asserts sent count 1 and exact URL `https://test-api.creem.io/v1/products/search?page_number=2&page_size=15`. | None | None |
| US1.7 | `tests/products.rs`: `create_product_propagates_api_error` fakes `POST /products` with status 400 and the JSON error body, calls `products().create(..)`, and asserts the exact `CreemError::Api` fields and sent count 1. | None | None |
| US2.1 | `tests/customers.rs`: `find_customer_sends_get_with_customer_id_query` fakes `GET` with a Customer, calls `customers().find("cust_123")`, and asserts `Ok(Customer)` fields, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/customers?customer_id=cust_123`, and no body. | None | None |
| US2.2 | `tests/customers.rs`: `find_customer_by_email_sends_get_with_email_query` fakes `GET` with a Customer, calls `customers().find_by_email("user@example.com")`, and asserts sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/customers?email=user%40example.com`, and no body. | None | None |
| US2.3 | `tests/customers.rs`: `list_customers_uses_default_pagination` fakes `GET customers/list` with one Customer and pagination `total_records = 1`, calls `customers().list(CustomerListRequest::default())`, and asserts `total() == 1`, sent count 1, method `GET`, exact URL `https://test-api.creem.io/v1/customers/list?page_number=1&page_size=20`, and no body. | None | None |
| US2.4 | `tests/customers.rs`: `list_customers_sends_email_and_extra_filter` fakes an empty page, calls `customers().list` with page 3, page_size 25, `email = Some("user@example.com")` and extra `tag = "vip"`, and asserts sent count 1, method `GET` and exact URL `https://test-api.creem.io/v1/customers/list?email=user%40example.com&tag=vip&page_number=3&page_size=25`. | None | None |
| US2.5 | `tests/customers.rs`: `create_portal_link_returns_customer_portal_link` fakes `POST /customers/billing` with `customer_portal_link`, `expires_at` and an unknown `future_response` field, calls `customers().create_portal_link("cust_123")`, and asserts `Ok("https://portal.creem.io/abc123".to_owned())`, sent count 1, method `POST`, exact URL, `content-type: application/json`, and body exactly `{"customer_id":"cust_123"}`. | None | None |
| US2.6 | `tests/customers.rs`: `update_customer_sends_only_set_fields` fakes `PATCH /customers` with a Customer, calls `customers().update("cust_123", UpdateCustomerRequest { name: Some("Jane Doe"), email: Some("jane@example.com"), ..Default::default() })`, and asserts `Ok(Customer)`, sent count 1, method `PATCH`, exact URL `https://test-api.creem.io/v1/customers`, and body exactly `{"customer_id":"cust_123","name":"Jane Doe","email":"jane@example.com"}`. | None | None |
| US2.7 | `tests/customers.rs`: `update_customer_with_no_fields_sends_only_customer_id` calls `customers().update("cust_123", UpdateCustomerRequest::default())` against a faked Customer and asserts method `PATCH`, exact URL and body exactly `{"customer_id":"cust_123"}`. | None | None |
| US2.8 | `tests/customers.rs`: `update_customer_sends_null_to_clear_metadata_and_external_id` calls `customers().update("cust_123", UpdateCustomerRequest { metadata: Some(None), external_id: Some(None), ..Default::default() })` and asserts method `PATCH`, exact URL and body exactly `{"customer_id":"cust_123","metadata":null,"external_id":null}`. | None | None |
| US2.9 | `tests/customers.rs`: `list_customers_omits_empty_filters_and_ignores_reserved_keys` fakes an empty page, calls `customers().list` with page 2, page_size 15, `email = Some("")` and extra `page_number = 9`, `page_size = 99`, `tag = ""`, and asserts sent count 1 and exact URL `https://test-api.creem.io/v1/customers/list?page_number=2&page_size=15`. | None | None |
| US2.10 | `tests/customers.rs`: `update_customer_conflict_is_an_api_error` fakes `PATCH /customers` with status 409 and the JSON error body, calls `customers().update("cust_123", UpdateCustomerRequest { email: Some("taken@example.com"), ..Default::default() })`, and asserts the exact `CreemError::Api` fields and sent count 1. | None | None |
| US2.11 | `tests/customers.rs`: `create_portal_link_without_link_is_a_decode_error` fakes `POST /customers/billing` with status 200 and body `{"expires_at":"2026-01-01T00:00:00Z"}`, calls `create_portal_link("cust_123")`, and asserts `Err(CreemError::Decode)` and sent count 1. | None | None |
| US3.1 | `tests/types.rs`: `customer_response_keeps_unknown_field_and_unknown_mode` fakes `GET customers?customer_id=cust_123` with mode `preview` and `future_field`, calls `customers().find("cust_123")`, and asserts `Ok(Customer)` with `mode == Mode::Unknown("preview".to_owned())` and `extra["future_field"] == json!("future_value")`. | None | None |
| US3.2 | `tests/types.rs`: `product_response_keeps_unknown_field_and_unknown_mode` fakes `GET products?product_id=prod_123` with mode `preview` and `future_field`, calls `products().find("prod_123")`, and asserts `Ok(Product)` with `mode == Mode::Unknown("preview".to_owned())` and `extra["future_field"] == json!("future_value")`. | None | None |
| US3.3 | `tests/types.rs`: `page_total_and_extras_are_read` fakes `GET products/search*` with `future_page` and pagination `total_records = 42`, `next_page = 2`, `prev_page = null`, `future_pagination`; calls `products().list(ProductListRequest::default())` and asserts `total() == 42`, `pagination` fields and both `extra` maps. | None | None |
| US3.4 | `tests/types.rs`: `expandable_product_reads_id_and_object` parses `json!("prod_1")` into `Expandable<Product>` and asserts `id() == "prod_1"` and `object().is_none()`; parses the full product object and asserts `id() == "prod_1"` and `object()` equals `Some(product)` with the product fields. | None | None |
| US3.5 | `tests/types.rs`: `expandable_product_reads_id_and_object` covers the object shape from US3.5 in the same test as US3.4. | None | None |
| US3.6 | `tests/types.rs`: `expandable_product_rejects_other_json_shapes` parses `json!(123)` and a product object without `id` into `Expandable<Product>` and asserts both are `Err(..)`. | None | None |
| US3.7 | `tests/types.rs`: `a_non_string_mode_is_a_decode_error` fakes `GET products?product_id=prod_123` with `mode = 123`, calls `products().find("prod_123")`, and asserts `Err(CreemError::Decode)` and sent count 1. | None | None |

### Acceptance criteria mapping

| Acceptance criterion | User story | Test |
| --- | --- | --- |
| A test for each method shows the method, the path, the query and the body | US1.1 to US1.4, US2.1 to US2.8 | `tests/products.rs`: `create_product_sends_post_body_and_extra`, `find_product_sends_get_with_product_id_query`, `list_products_uses_default_pagination`, `list_products_sends_filters_and_extra_filters`; `tests/customers.rs`: `find_customer_sends_get_with_customer_id_query`, `find_customer_by_email_sends_get_with_email_query`, `list_customers_uses_default_pagination`, `list_customers_sends_email_and_extra_filter`, `create_portal_link_returns_customer_portal_link`, `update_customer_sends_only_set_fields` |
| An empty filter is not in the query. A filter cannot replace `page_number` or `page_size` | US1.5, US1.6, US2.9 | `tests/products.rs`: `list_products_omits_empty_filters`, `list_products_ignores_reserved_filter_keys`; `tests/customers.rs`: `list_customers_omits_empty_filters_and_ignores_reserved_keys` |
| `create_portal_link` returns the URL from `customer_portal_link` | US2.5 | `tests/customers.rs`: `create_portal_link_returns_customer_portal_link` (and `create_portal_link_without_link_is_a_decode_error` for the bad case) |
| `update` sends only the fields that the caller sets | US2.6, US2.7, US2.8 | `tests/customers.rs`: `update_customer_sends_only_set_fields`, `update_customer_with_no_fields_sends_only_customer_id`, `update_customer_sends_null_to_clear_metadata_and_external_id` |
| A response with an unknown field, and one with an unknown `mode`, give a value and no error | US3.1, US3.2, US3.3 | `tests/types.rs`: `product_response_keeps_unknown_field_and_unknown_mode`, `customer_response_keeps_unknown_field_and_unknown_mode`, `page_total_and_extras_are_read` |
| A `product` that is an id and a `product` that is an object are both read correctly | US3.4, US3.5 | `tests/types.rs`: `expandable_product_reads_id_and_object` (and `expandable_product_rejects_other_json_shapes` for the bad shape) |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo test -p laravel-creem` before the pull request. No frontend commands are needed because no frontend file changes.

## Out of scope

- Checkouts and subscriptions (#93); transactions, discounts and licenses (#94).
- Webhook signature verification, webhook route registration, webhook events, `GrantAccess` and `RevokeAccess` (#95, #96, #21).
- The `creem:test-webhook` command (#97), package README, LICENSE and PHP comparison (#98), the `BillingProvider` trait, fake, `E_BILLING` and `billing_enabled` (#99), and local webhook CLI work (#100, #101).
- Product update, archive or delete methods; customer create, delete or subscription lookup; an `all()` alias for `list()`; a product or customer pagination helper beyond `Page::total()`.
- A new `CreemError` variant (such as `InvalidRequest` for #93), changes to the #91 HTTP client, retries, headers, base URL or error parsing.
- Adding `CREEM_*` entries to `.env.example`, `.env.production.example` or `README.md` (#99).
- Any application route, handler, middleware, rate limit, message code, page, page text, language file, email, notification, database table, migration, browser test or frontend change.

## Open questions

1. **Where do `products()` and `customers()` live?** Resolved: on `CreemClient`, as `client.products()` and `client.customers()` returning borrowed `ProductService` and `CustomerService` handles. The contract is unchanged.
2. **What is the `products().find` path?** Resolved: follow #89 and the PHP source, `GET /products?product_id=<id>`. The current Creem API page shows `GET /v1/products/{id}`, but the contract uses the #89/PHP query form. The contract is unchanged.
3. **How are list filters typed?** Resolved: typed filter fields per resource (`status` and `external_id` for products, `email` for customers) plus `extra` for any other filter. The PHP `billing_type` example is not in the current list page and goes through `extra`. The contract is unchanged.
4. **How does `customers().update` clear a nullable field?** Resolved: `Option<Option<T>>` for `metadata` and `external_id`, so `None` omits the field and `Some(None)` sends JSON `null` as the Creem page allows. The contract is unchanged.
5. **What does `customers().create_portal_link` return?** Resolved: `Result<String, CreemError>` with only the URL from `customer_portal_link`. The response's `expires_at` is decoded but not returned; it stays in a private response type. The contract is unchanged.
