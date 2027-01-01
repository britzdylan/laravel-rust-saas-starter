# #96 Creem package: receive webhooks and send events

## Goal

The `laravel-creem` package registers `POST` on `CreemConfig.webhook_path` for the `default` profile, and its public handler `webhook` accepts a signed Creem webhook. A known event type sends one typed event, and `GrantAccess` or `RevokeAccess` for the four listed types. An application can listen to the events with `#[listener]`, including a queued listener. An unknown event type gives 200 and an info log with the type and the id, and the log does not contain the payload. This issue adds no page, application route, database table or translation text.

Depends on #92 (package types and test setup) and #95 (`verify_creem_webhook`, `sign_creem_webhook`, `CreemError::MissingWebhookSecret`). #90, #91, #93 and #94 are on master. Part of #89. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`), so there is no upgrade task.

## User stories

There is no screen in this issue. The result of each case is an HTTP status, a response body, a dispatched event that `event::fake()` reads, or a captured log line that a package integration test reads. A package test application is built with `common::configure()` in `packages/laravel-creem/tests/common/mod.rs` and `.with_envs(..)`, `.with_config(..)`, `.with_routing(..)` or `.with_events(..)`. A signed request uses `app.post(path).header("content-type", "application/json").header("creem-signature", sign_creem_webhook(secret, body)).body(raw_body).await`. The default `webhook_path` is `/creem/webhook`. A log line is a captured JSON line from a `tracing_subscriber` JSON layer (see Test plan).

### US1: As an application developer, the package accepts a signed webhook on the configured path without a session or CSRF token

- Good cases:
  - US1.1: The app has `CREEM_WEBHOOK_SECRET=secret_default` and the default `webhook_path`. A signed `POST /creem/webhook` with a `checkout.completed` payload and no cookie, session or CSRF header runs. Result: HTTP 200; header `content-type` is `application/json`; the response text is exactly `{"message":"Webhook processed"}`; the event is dispatched.
  - US1.2: The app has `CREEM_WEBHOOK_PATH=/hooks/creem` and `CREEM_WEBHOOK_SECRET=secret_default`. A signed `POST /hooks/creem` runs. Result: HTTP 200 with `{"message":"Webhook processed"}`; a signed `POST /creem/webhook` gives 404 because no route is registered at the default path. With `CREEM_WEBHOOK_PATH=hooks/creem/`, the route is at `/hooks/creem` (the router adds the leading `/` and removes the trailing `/`).
  - US1.3: The app sets `CreemConfig.webhook_path` to `"/hooks/creem"` in `with_config` and has `CREEM_WEBHOOK_SECRET=secret_default`. A signed `POST /hooks/creem` runs. Result: HTTP 200 with `{"message":"Webhook processed"}`.
  - US1.4: The app has `default` with webhook secret `secret_default` and `product_a` with webhook secret `secret_product_a`, and adds the route `route.post("/hooks/product-a", laravel_creem::webhook).middleware(verify_creem_webhook("product_a"))`. A signed `POST /hooks/product-a` with the `product_a` secret runs. Result: HTTP 200; the typed event is dispatched; the `default` route `POST /creem/webhook` accepts only `secret_default`.
- Bad cases:
  - US1.5: The app sets `CreemConfig.webhook_path` to `""`, then to `"   "` (spaces only) in `with_config`. Requests to `POST /creem/webhook` and `POST /` run. Result: HTTP 404 each time; no route is registered and no event is dispatched. Note: `CREEM_WEBHOOK_PATH=""` in the environment gives the default `/creem/webhook` from #90, not an empty path.
  - US1.6: The `default` route receives no `creem-signature` header, then a wrong signature, with the app as in US1.1. Result: HTTP 401, then HTTP 403; no event is dispatched; the handler writes no log line (no `INFO` unknown-event line, no `WARN` or `ERROR` line, no line with target `laravel_creem::*`); the framework's `DEBUG` `laravel::request` line is expected (the #95 middleware rejects the request before the handler).
  - US1.7: The `default` profile has no webhook secret and a signed `POST /creem/webhook` runs. Result: HTTP 500 from the #95 middleware; no event is dispatched; the error log message is `Creem webhook secret is required but not configured for profile 'default'.`.
  - US1.8: A signed `POST /hooks/product-a` with the `default` secret, and a signed `POST /creem/webhook` with the `product_a` secret, run. Result: HTTP 403 each time; no event is dispatched. A route that uses the `default` secret for `product_a` fails US1.4.

### US2: As a Creem webhook sender, a signed known event gives 200 and sends the typed event one time

- Good cases:
  - US2.1: For each of the 16 known `eventType` rows of the event table in the Contract, the app has `CREEM_WEBHOOK_SECRET=secret_default` and an `event::fake()`. A signed `POST /creem/webhook` sends `{"id":"<id>","eventType":"<type>","created_at":1700000000000,"object":<object>}`. Result: HTTP 200 and `{"message":"Webhook processed"}`; the row's typed event is dispatched exactly 1 time; every other typed event is dispatched 0 times; `GrantAccess` and `RevokeAccess` are dispatched as the row's access event column says (1 time or 0 times).
  - US2.2: For `checkout.completed` with id `evt_1`, `created_at` 1700000000000 and object `{"id":"chk_1","customer":{...},"metadata":{"plan":"pro"}}`, the dispatched event has `event_id == "evt_1"`, `event_type == "checkout.completed"`, `created_at == 1700000000000`, `object` equal to the object JSON, and `payload` equal to the full decoded payload JSON (including `id`, `eventType`, `created_at` and `object`).
  - US2.3: A payload with `eventType` `"subscription.update"`, then one with `"subscription.updated"`, run in separate requests. Result: each sends `SubscriptionUpdate` exactly 1 time; `event_type` is the exact string sent (`"subscription.update"`, then `"subscription.updated"`). No access event is sent.
  - US2.4: A payload with no `id`, and a payload with a non-string `id` and `object.id == "chk_from_object"`, run. Result: each gives HTTP 200; the first event has `event_id == "evt_unknown"`; the second has `event_id == "chk_from_object"`. A payload without `created_at` gives an event with `created_at` greater than 0. A payload without `object` gives `object == {}`.
  - US2.5: The same payload (id `evt_same`, `checkout.completed`) is sent twice in two requests. Result: HTTP 200 each time; the typed event and `GrantAccess` are dispatched 1 time per request (2 times in total). The package keeps no record of processed ids.
  - US2.6: A `checkout.completed` payload, then a `subscription.paid` payload for the same customer, run. Result: `GrantAccess` is dispatched once after each request (2 times in total); each has its own `event_id` and `event_type`.
- Bad cases:
  - US2.7: A JSON payload without `eventType`, with `eventType: ""`, with `eventType: "   "`, with `eventType: 123`, a JSON array `[]`, and a JSON string `"text"` run, each signed with the default secret. Result: HTTP 400 each time; `content-type` is `application/json`; the response text is exactly `{"message":"Event type missing"}`; no event is dispatched. The handler writes no log line: no `INFO`, `WARN` or `ERROR` line, no line with target `laravel_creem::*` and no `Unhandled Creem webhook event` line. The framework writes one `DEBUG` line with target `laravel::request` for the request when the subscriber captures DEBUG; that line is expected and is not from the handler.
  - US2.8: A body that is not JSON (`b"not json"`), signed with the default secret, runs. Result: HTTP 400 from the #95 middleware's `load_input` before the signature check and handler; no event is dispatched. The handler writes no log line: no `INFO`, `WARN` or `ERROR` line, no line with target `laravel_creem::*` and no `Unhandled Creem webhook event` line. The framework's `DEBUG` line with target `laravel::request` is expected. Without a signature header the same body gives 401 (#95 contract).
  - US2.9: A listener for `CheckoutCompleted` returns `Err(laravel::abort(500))`, and a signed `checkout.completed` request runs. Result: HTTP 500; the error is logged at target `laravel::errors`, level `ERROR`; `GrantAccess` is not dispatched because the typed event dispatch failed first.
  - US2.10: A listener for `GrantAccess` returns `Err(laravel::abort(500))`, and a signed `checkout.completed` request runs. Result: HTTP 500; the typed event dispatched; the error is logged at `laravel::errors`. A listener error other than a 500 status gives the error's status, not always 500.

### US3: As an application developer, `GrantAccess` and `RevokeAccess` are sent only for the right events and read every customer shape

- Good cases:
  - US3.1: Signed `checkout.completed` and `subscription.paid` payloads with `object.customer = {"id":"cust_1","email":"user@example.com"}` and `object.metadata = {"referenceId":"user_42","plan":"pro"}` run. Result: each request dispatches its typed event once and `GrantAccess` once; no `RevokeAccess`. `GrantAccess` has `event_id`, `event_type`, `created_at` from the same envelope, `customer == Some({"id":"cust_1","email":"user@example.com"})`, `metadata["referenceId"] == "user_42"`, `metadata["plan"] == "pro"`, and `payload` equal to the full payload JSON.
  - US3.2: Signed `subscription.canceled` and `subscription.expired` payloads run. Result: each dispatches its typed event once and `RevokeAccess` once; no `GrantAccess`; the `RevokeAccess` fields follow the same rules as `GrantAccess`.
  - US3.3: Signed payloads for the other event types (not `checkout.completed`, `subscription.paid`, `subscription.canceled`, `subscription.expired`) run. Result: no `GrantAccess` and no `RevokeAccess` is dispatched. An unknown event type also sends neither.
  - US3.4: A `checkout.completed` payload has `object.customer = "cust_123"` (a string id); a `subscription.canceled` payload has an `object` with no `customer` key; another has `object.customer = null`; another has no `object`. Result: HTTP 200 each time; the access event for the string id has `customer == Some("cust_123")`; the access events without a customer have `customer == None` and an empty `metadata` map; no error.
  - US3.5: A payload has `object.metadata = "not-an-object"` and an `object` with no `metadata`. Result: HTTP 200; the access event's `metadata` is an empty map; no error.
- Bad cases:
  - US3.6: A handler that dispatches `GrantAccess` for every event type, or `RevokeAccess` for `subscription.paid`, fails US3.3. A handler that errors when `object.customer` is a string or absent fails US3.4.

### US4: As an application developer, an unknown event type gives 200 and an info log with only the type and the id

- Good cases:
  - US4.1: A signed payload has `id: "evt_unknown_1"`, `eventType: "credit.granted"`, and an `object` that contains `payload_sentinel_xyz`. Log capture is active and an `event::fake()` is active. Result: HTTP 200 and `{"message":"Webhook processed"}`; no typed event, no `GrantAccess` and no `RevokeAccess` is dispatched; captured logs have an `INFO` line with message `Unhandled Creem webhook event`, field `event_type` equal to `"credit.granted"` and field `event_id` equal to `"evt_unknown_1"`; no captured log line contains `payload_sentinel_xyz`.
- Bad cases:
  - US4.2: A handler that returns 400 or 500 for an unknown type, that sends a typed event, or that logs the full payload fails US4.1. A log line with the payload or a field other than the type and id fails US4.1.

### US5: As an application developer, every event type derives `Event` and `Queueable` so a queued listener works

- Good cases:
  - US5.1: A test calls a generic function `fn assert_queueable<T: laravel::queue::Queueable>()` with each of the 15 typed event types, `GrantAccess` and `RevokeAccess`. Result: the test compiles and passes; each type implements `laravel::queue::Queueable`. Each type also derives `laravel::event::Event`, shown by the dispatch in US2 and US3.
- Bad cases:
  - US5.2: A type without `#[derive(Queueable)]` fails to compile with the `assert_queueable` bound; a type without `#[derive(Event)]` cannot call `.dispatch()`. This is a compile-time contract, not a runtime error.

## Packages

### Requirements

1. The package registers `POST` on `CreemConfig.webhook_path` with the `verify_creem_webhook("default")` middleware and the public handler `webhook`; an empty or whitespace-only path registers no route; the route has no session and no CSRF check.
2. The handler gives 200 `{"message":"Webhook processed"}` for a known or unknown event, 400 `{"message":"Event type missing"}` for a missing or invalid `eventType`, 400 for a body that is not JSON, and propagates a listener error so the framework gives 500.
3. The package exports `CreemEvent` with `event_id`, `event_type`, `created_at`, `object` and `payload`; 15 typed event types with `#[derive(Event, Queueable)]`; and their mapping from the Creem `eventType` strings, including both `subscription.update` and `subscription.updated` to `SubscriptionUpdate`.
4. `GrantAccess` is sent after `checkout.completed` and `subscription.paid`; `RevokeAccess` is sent after `subscription.canceled` and `subscription.expired`. Both have `event_id`, `event_type`, `created_at`, `customer`, `metadata` and `payload`, and accept a customer that is an id, an object, or absent without an error.
5. An unknown event type gives 200 and one `INFO` log line with the type and the id, and no payload, object, customer or metadata in any field.
6. No log line or error text contains a webhook secret, the request body, a signature or a customer email. The derived `Debug` on the event types is unchanged and may show the payload.
7. The handler is public at the crate root so an application can attach it to a route with another profile's middleware.
8. Package integration tests under `packages/laravel-creem/tests/` use `event::fake()` and a captured JSON log subscriber; no test calls Creem and no test needs a database.

### Search and candidates

Looked in the installed framework's `events.md`, `packages.md`, `routing.md`, `handlers.md`, `requests.md`, `responses.md`, `queues.md`, `testing.md` and source (`laravel-rust` 0.7.0: `foundation/mod.rs` `Application::scope`, `container/registrar.rs` `Registrar::routing` and `config`, `routing/files.rs` `Routing::routes`, `routing/router.rs` `Router::post` and `join`, `laravel-rust-events` 0.7.0 `event::fake`, `laravel-rust-queue` 0.7.0 `Queueable`, `laravel-rust-queue-macros` 0.7.0 `#[derive(Event)]` and `#[derive(Queueable)]`), root `Cargo.toml` (`tracing = "0.1"`), `packages/laravel-creem/` source and tests (`src/lib.rs`, `src/webhooks.rs`, `tests/common/mod.rs`, `tests/webhook_signature.rs`), the PHP package `WebhookController.php` and `src/Events/*.php` at commit `960c32f`, and issue #89 (which maps `WebhookController` to `webhook`). Searched crates.io with `cargo search creem`, `cargo search "laravel webhook"`, `cargo search "webhook events"` and `cargo info laravel-creem`; the only `laravel-creem` result is the local path package. This issue has no frontend, so no shadcn/ui or npm search was needed.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Partly: gives `#[derive(Event)]`, `#[derive(Queueable)]`, `event::fake()`, `Dispatcher`/`with_events`, `Registrar::routing()` and `Routing::routes`, `Router::post`/`middleware`, `Json`, `Request::json`, framework 5xx error logging and `tracing`; not met: the handler, route registration, `CreemEvent`, event types, access events and mapping. | Already installed. Every HTTP, event and queue primitive exists; the issue-specific layer is ours. |
| Existing `packages/laravel-creem` | Partly: `CreemConfig.webhook_path` exists, `verify_creem_webhook` and `sign_creem_webhook` exist from #95, `CreemServiceProvider::register` is the place for the route, and package tests have `common::configure()`. Not met: `webhook`, `CreemEvent`, the typed events, `GrantAccess`, `RevokeAccess`, and `tracing` is not yet a package dependency. | Build in the existing package. About 100% of the issue-specific code remains; more than 20%. |
| [`laravel-webhook-client` 0.6.0](https://crates.io/crates/laravel-webhook-client) (and `spatie-laravel-webhook-client` 0.1.10) | Not met: a port of spatie/laravel-webhook-client with its own stored webhook calls, tables, routes and processors; no Creem event types, `GrantAccess`, `RevokeAccess`, `CreemEvent` or `CreemConfig` profile route. | MIT, Laravel for Rust 0.6.0; brings storage and migrations that this issue does not ask for (the package has no tables). More than 20% remains. Build. |
| [`spatie-laravel-stripe-webhooks` 0.1.7](https://crates.io/crates/spatie-laravel-stripe-webhooks) | Not met: Stripe signature and event types; no Creem `eventType` mapping, no `CreemEvent` shape, no access events. | Not a Creem package. Build. |
| [`laravel-rust-webhooks` 0.4.0](https://crates.io/crates/laravel-rust-webhooks), [`jeffersongoncalves-laravel-rust-webhook-signatures` 0.2.0](https://crates.io/crates/jeffersongoncalves-laravel-rust-webhook-signatures), [`webhooks-for-rust-laravel` 0.2.0](https://crates.io/crates/webhooks-for-rust-laravel) | Not met: Standard Webhooks / RFC 9421 signing and verification helpers; no Creem handler, event types, access events or mapping. #95 already decided to build the signature check in the package. | No candidate is eligible; more than 20% remains. Build. |
| [`webhooksmith` 0.2.1](https://crates.io/crates/webhooksmith), crates.io search `webhook events` | Not met: outbound webhook delivery and outbox patterns; no Laravel events, routing, Creem payloads or `GrantAccess`. | Not a Laravel package. Build. |
| npm packages | Not applicable: this issue has no frontend, screen or page. | None. |

Share of work that we must write: about 100% of the issue-specific code (handler, route registration, event types, access events, mapping, docs comments and tests). **Decision: build in `packages/laravel-creem` on the installed framework's routing, event and queue APIs. Add `tracing = "0.1"` (already a root workspace dependency, same version as the root `Cargo.toml`) to the package dependencies for the unknown-event info log; keep `tracing-subscriber` as a dev-dependency. Add no external package, no frontend package and no shadcn/ui part.** Framework version check: `laravel-rust` 0.7.0 is up to date (`RESULT: up-to-date`).

## Backend tasks

- [ ] In `packages/laravel-creem/Cargo.toml`, move `tracing = "0.1"` from `[dev-dependencies]` to `[dependencies]` (same version as the root `Cargo.toml`). Keep `hmac = "0.13"`, `sha2 = "0.11"`, `laravel-rust = { version = "0.7", default-features = false }`, `serde`, `serde_json` and `thiserror` unchanged. Keep `tracing-subscriber = { version = "0.3", features = ["json"] }` in `[dev-dependencies]`. Do not enable a framework feature (event, queue and routing are available with default features off) and do not add `build.rs`, README, LICENSE or any new crate dependency.
- [ ] Add `packages/laravel-creem/src/events.rs` and declare `mod events;` in `packages/laravel-creem/src/lib.rs`. Export at the crate root exactly these new names: `CreemEvent`, `CheckoutCompleted`, `DisputeCreated`, `RefundCreated`, `SubscriptionCreated`, `SubscriptionActive`, `SubscriptionPaid`, `SubscriptionCanceled`, `SubscriptionExpired`, `SubscriptionPastDue`, `SubscriptionUnpaid`, `SubscriptionPaused`, `SubscriptionTrialing`, `SubscriptionScheduledCancel`, `SubscriptionUpdate`, `PaymentFailed`, `GrantAccess`, `RevokeAccess`. Keep every existing export and behavior from #90 to #95 unchanged.
- [ ] Define `CreemEvent` and the 15 typed event types exactly as the Contract says:
  - `CreemEvent` has public fields `event_id: String`, `event_type: String`, `created_at: i64`, `object: serde_json::Value`, `payload: serde_json::Value`, and derives `Clone, Debug, PartialEq, Serialize, Deserialize`.
  - Each typed event is `pub struct <Name>(pub CreemEvent);` with `#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable)]` (`Event` is `laravel::event::Event`, `Queueable` is `laravel::queue::Queueable`) and implements `std::ops::Deref<Target = CreemEvent>`. Use the 15 names of the event table in the Contract. Do not put `Event` or `Queueable` on `CreemEvent` itself.
  - Define `GrantAccess` and `RevokeAccess` as named structs with public fields `event_id: String`, `event_type: String`, `created_at: i64`, `customer: Option<serde_json::Value>`, `metadata: BTreeMap<String, serde_json::Value>`, `payload: serde_json::Value`, each deriving `Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable`. Do not add fields beyond the Contract.
  - `GrantAccess` and `RevokeAccess` are not typed event types and are not in the event table mapping. A new Creem event field must not cause a deserialize error (the full payload stays in `Value`).
- [ ] Add `pub async fn webhook(request: Request) -> laravel::Result<Response>` in `packages/laravel-creem/src/webhooks.rs` and export `webhook` at the crate root (keep `sign_creem_webhook` and `verify_creem_webhook` unchanged). Implement it exactly as the Contract says:
  - Read the body with `request.json::<Value>()?` (the #95 middleware already called `load_input`; the loaded body stays readable, and a non-JSON body is the framework 400). Do not read or log `request.content()` or the signature header.
  - If the payload is not a JSON object, or `eventType` is not a JSON string with a non-empty trimmed value, return status 400 with `Json(json!({ "message": "Event type missing" }))` and write no log line from the handler or package (no `INFO`, `WARN` or `ERROR` line and no `Unhandled Creem webhook event` line). The framework's `DEBUG` `laravel::request` line for the request is expected and not written by the handler. Do not log the body.
  - Build the normalized envelope (event id, type, `created_at`, `object`) and the full payload with the exact fallback rules of the Contract.
  - Match the `eventType` string with the event table. For a known type, dispatch the typed event with `.dispatch().await?`, then dispatch the one access event the table names with `.dispatch().await?` (typed event first). Propagate any dispatch error with `?`; do not catch it and do not dispatch the access event after a failed typed dispatch. Each event is dispatched once per request; keep no processed-id record.
  - For an unknown type, dispatch no event and write exactly one `tracing::info!` line with message `Unhandled Creem webhook event` and the fields `event_type` and `event_id` as values. Do not pass the payload, object, customer or metadata to the log call. Write no other log line for the request. The log target is the module path `laravel_creem::webhooks`.
  - Return `Ok(Json(json!({ "message": "Webhook processed" })).into_response())` for the 200 case and the 400 case with `.into_response()`. Do not add a session, a redirect, a rate limit or a `lang::get!` call.
  - Extract `customer` and `metadata` for `GrantAccess`/`RevokeAccess` from `payload["object"]` exactly as the Contract says: a string or object customer is kept as `Some(value)`, an absent or null customer (or a non-object `object`) is `None`; a JSON object metadata is converted to the map, anything else is an empty map. Never put a customer email, the secret, the payload or the signature into a log or error.
- [ ] In `CreemServiceProvider::register` in `packages/laravel-creem/src/lib.rs`, after (or before) the existing `Creem` singleton registration, register the webhook route exactly as the Contract says: read `app.config().section::<CreemConfig>().webhook_path`, trim it; when the trimmed path is empty, register no route; otherwise call `app.routing().routes(move |route| { route.post(&path, webhook).middleware(verify_creem_webhook("default")); });`. Keep all existing provider behavior, `config` hook and singleton unchanged. Do not register the route with `web`, `api`, `app.routing().web`, a session, CSRF middleware or a rate limit.
- [ ] Add Rust doc comments on `webhook` and the event types with the notes of the issue: Creem can send the same event more than one time and a manual resend has a new `id`; the first payment of a subscription can send `GrantAccess` twice (after `checkout.completed` and after `subscription.paid`), so a listener must give the same result each time; Creem waits a maximum of 15 seconds, so use a queued listener for slow work. Do not add a README or LICENSE in this issue (#98).
- [ ] Do not edit any existing test file under `packages/laravel-creem/tests/`; the tester adds `packages/laravel-creem/tests/webhooks.rs` from the Test plan. Do not change `src/actions/webhooks.rs`, `src/app.rs`, `src/config/`, `src/routes/`, `src/http/`, `src/lang.rs`, language files, `.env.example`, `.env.production.example`, `README.md`, `tests/translations.rs` or any file under `resources/`. Do not add an application handler, an application route, a rate limit, a message code, a text key, a command (#97), a database table or migration, a `BillingProvider` (#99) or a new `CreemError` variant. Do not edit `Cargo.lock` by hand.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Routes

| Kind | Method | Path | Handler | Middleware | Group, session, CSRF | Rate limit |
| --- | --- | --- | --- | --- | --- | --- |
| Package default route (registered in `CreemServiceProvider::register`) | `POST` | Trimmed `CreemConfig.webhook_path`; default `/creem/webhook` | `laravel_creem::webhook` | `verify_creem_webhook("default")` | Registered with `app.routing().routes(..)`: no `web`/`api` group, no session, no CSRF check | None |
| Application route for another profile (added by the application) | `POST` | The application's path (example `/hooks/product-a`) | `laravel_creem::webhook` | `verify_creem_webhook("product_a")` | The application chooses; use `routing.routes(..)` for no session/CSRF | None |

Route rules:

- Empty or whitespace-only trimmed `webhook_path` registers no route. `CREEM_WEBHOOK_PATH=""` in the environment gives the default `/creem/webhook` (#90), not an empty path; an application sets an empty path with `config.section_mut::<CreemConfig>().webhook_path`.
- The path goes to `Router::post`, which normalizes it: `hooks/creem` and `/hooks/creem/` become `/hooks/creem`; `/` stays `/`.
- The route has only the `verify_creem_webhook("default")` middleware. A request without a cookie, session or CSRF header succeeds when the signature and payload are valid.
- An application adds a route for a different profile with `route.post(path, laravel_creem::webhook).middleware(verify_creem_webhook("product_a"))`. `webhook` is public at the crate root.
- The package route does not appear in `src/routes/` and needs no change to `src/app.rs`; registering `CreemServiceProvider` adds it to the application.

### Handler API

| Item | Contract |
| --- | --- |
| Export | `laravel_creem::webhook`. Public at the crate root. |
| Signature | `pub async fn webhook(request: Request) -> laravel::Result<Response>`. Takes the request as its only argument. |
| Input | The decoded JSON body (`serde_json::Value`) from `request.json::<Value>()?`. Do not re-serialize the body. |
| Success response | Status 200, header `content-type: application/json`, body exactly `{"message":"Webhook processed"}`. For a known type after its events are dispatched; for an unknown type with the info log. |
| Missing event type response | Status 400, header `content-type: application/json`, body exactly `{"message":"Event type missing"}`. Written when the payload is not a JSON object or `eventType` is not a JSON string with a non-empty trimmed value (`""`, `"   "`, a number, absent). No event. The handler writes no log line (no `INFO`, `WARN` or `ERROR` line, no `laravel_creem::*` line, no `Unhandled Creem webhook event` line); the framework's `DEBUG` `laravel::request` line is expected. |
| Non-JSON body | Status 400 from `request.json()` / the middleware's `load_input`; the framework error body. No event. The handler writes no log line (no `INFO`, `WARN` or `ERROR` line, no `laravel_creem::*` line, no `Unhandled Creem webhook event` line); the framework's `DEBUG` `laravel::request` line is expected. |
| Listener error | Propagate with `?`; the framework renders the error response (500 for `laravel::abort(500)` or a plain error) and logs an `ERROR` line at target `laravel::errors`. Later events of the request are not dispatched. |
| Logging | The handler writes no log line for 200 known events, 400 or 4xx: no `INFO`, `WARN` or `ERROR` line, no line with target `laravel_creem::*` and no `Unhandled Creem webhook event` line. One `INFO` line for an unknown type: message `Unhandled Creem webhook event`, fields `event_type` and `event_id`. The framework writes one `DEBUG` line with target `laravel::request` for each request when the subscriber captures DEBUG (for example message `POST /creem/webhook 400 0.6ms`); that line is expected and is not from the handler. Never log the payload, object, customer, metadata, secret or signature. |
| Unknown event target | Log target `laravel_creem::webhooks` (the module of the handler). Test assertions match level `INFO` and the fields `message`, `event_type`, `event_id`. |

### Request payload fields and normalization

| Field | Required | Rule | Fallback / result |
| --- | --- | --- | --- |
| `eventType` | Yes | JSON string whose trimmed value is not empty. Matched as the exact string (no lower-casing or trimming of the value) against the event table. | Missing, `""`, whitespace-only or non-string: 400 `{"message":"Event type missing"}`. A JSON array, scalar or null top-level payload also gives this 400. |
| `id` | No | JSON string used as `event_id` when non-empty. | Otherwise `payload["object"]["id"]` when that is a non-empty JSON string; otherwise `"evt_unknown"`. |
| `created_at` | No | JSON integer used as `created_at` (Unix milliseconds, `i64`). | Otherwise the current Unix milliseconds from the framework clock (`laravel::now()`, see `laravel::time::Timestamp`). |
| `object` | No | Any JSON value; kept as-is in `object`. | Absent or JSON null: `object` is the empty JSON object `{}`. |
| `payload` | — | The full decoded JSON body, unchanged, in `payload` for every event and access event. | — |
| `object.customer` | No | Used by `GrantAccess` and `RevokeAccess`. When `object` is a JSON object and `customer` is present and not null, `customer` is `Some(value)` for any JSON value; a string id stays a string and an object stays an object. | Absent, null, or `object` not an object: `customer` is `None`. |
| `object.metadata` | No | Used by `GrantAccess` and `RevokeAccess`. When `object.metadata` is a JSON object, its entries become the `BTreeMap<String, Value>` `metadata`. | Absent, null or any non-object JSON: an empty map. |

No other field is validated. A missing or unknown field in the payload, object, customer or metadata causes no error.

### `CreemEvent` and typed events

| Type | Fields / shape | Derives |
| --- | --- | --- |
| `CreemEvent` | `pub event_id: String`, `pub event_type: String`, `pub created_at: i64`, `pub object: serde_json::Value`, `pub payload: serde_json::Value` | `Clone, Debug, PartialEq, Serialize, Deserialize` |
| Each typed event, for example `CheckoutCompleted` | `pub struct CheckoutCompleted(pub CreemEvent);` and `impl Deref for CheckoutCompleted { type Target = CreemEvent; }` (all 15 types) | `Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable`, plus `Deref<Target = CreemEvent>` |

A listener reads `event.event_id`, `event.event_type`, `event.created_at`, `event.object` and `event.payload` through `Event<T>` deref and the typed event's `Deref`; `event.0` is the `CreemEvent`. `event_type` is the exact `eventType` string sent, including `"subscription.update"` and `"subscription.updated"`.

Typed event mapping and access events:

| Creem `eventType` | Typed event | Also dispatched after the typed event |
| --- | --- | --- |
| `checkout.completed` | `CheckoutCompleted` | `GrantAccess` |
| `dispute.created` | `DisputeCreated` | None |
| `refund.created` | `RefundCreated` | None |
| `subscription.created` | `SubscriptionCreated` | None |
| `subscription.active` | `SubscriptionActive` | None |
| `subscription.paid` | `SubscriptionPaid` | `GrantAccess` |
| `subscription.canceled` | `SubscriptionCanceled` | `RevokeAccess` |
| `subscription.expired` | `SubscriptionExpired` | `RevokeAccess` |
| `subscription.past_due` | `SubscriptionPastDue` | None |
| `subscription.unpaid` | `SubscriptionUnpaid` | None |
| `subscription.paused` | `SubscriptionPaused` | None |
| `subscription.trialing` | `SubscriptionTrialing` | None |
| `subscription.scheduled_cancel` | `SubscriptionScheduledCancel` | None |
| `subscription.update` | `SubscriptionUpdate` | None |
| `subscription.updated` | `SubscriptionUpdate` | None |
| `payment.failed` | `PaymentFailed` | None |
| Any other string | None (unknown event) | None |

For each known type the typed event is dispatched exactly once, then the access event of the row is dispatched exactly once when the column names one. The package keeps no processed-id record: a repeated request dispatches the events again. An unknown type dispatches nothing, writes the `INFO` log line, and gives 200 `{"message":"Webhook processed"}`.

### `GrantAccess` and `RevokeAccess`

| Field | Type | Value |
| --- | --- | --- |
| `event_id` | `String` | The normalized `event_id` of the originating payload (same rules as `CreemEvent.event_id`). |
| `event_type` | `String` | The exact `eventType` string of the originating payload. |
| `created_at` | `i64` | The normalized `created_at` of the originating payload. |
| `customer` | `Option<serde_json::Value>` | `payload["object"]["customer"]` when present and not null (string id or object kept as-is); otherwise `None`. |
| `metadata` | `BTreeMap<String, serde_json::Value>` | The entries of `payload["object"]["metadata"]` when it is a JSON object; otherwise an empty map. |
| `payload` | `serde_json::Value` | The full decoded JSON body of the originating request. |

`GrantAccess` and `RevokeAccess` each derive `Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable`. `GrantAccess` is dispatched only after `checkout.completed` and `subscription.paid`; `RevokeAccess` is dispatched only after `subscription.canceled` and `subscription.expired`.

### Statuses and order

| Condition | Response | Events | Log |
| --- | --- | --- | --- |
| Default profile has no usable webhook secret | 500 (#95) | None | One `ERROR` at `laravel::errors`, message `Creem webhook secret is required but not configured for profile 'default'.` |
| `creem-signature` absent or empty | 401 (#95) | None | None from the handler or package; framework `DEBUG` line at `laravel::request` expected |
| Body not JSON (with a signature header) | 400 (framework, from `load_input`) | None | None from the handler or package (no `INFO`, `WARN` or `ERROR`, no `laravel_creem::*` line, no `Unhandled Creem webhook event` line); framework `DEBUG` line at `laravel::request` expected |
| Signature wrong or non-hex | 403 (#95) | None | None from the handler or package; framework `DEBUG` line at `laravel::request` expected |
| `eventType` missing, empty, whitespace-only or not a string | 400 `{"message":"Event type missing"}` | None | None from the handler or package (no `INFO`, `WARN` or `ERROR`, no `laravel_creem::*` line, no `Unhandled Creem webhook event` line); framework `DEBUG` line at `laravel::request` expected |
| Known event type, valid signature | 200 `{"message":"Webhook processed"}` | Typed event once, then the row's access event once if any | None from the handler or package; framework `DEBUG` line at `laravel::request` expected |
| Unknown event type, valid signature | 200 `{"message":"Webhook processed"}` | None | One `INFO` line, message `Unhandled Creem webhook event`, fields `event_type`, `event_id`, no payload |
| Listener returns an error | The error's status (500 for `laravel::abort(500)` or a plain error) | Dispatch stops; later events not sent | Framework `ERROR` at `laravel::errors` |

The #95 middleware order stays unchanged: profile secret (500) → signature header (401) → load body → signature verify (403) → handler (400/200). A request with a valid signature and a non-JSON body gets 400 from `load_input` before the signature comparison; a request with no signature header and a non-JSON body gets 401.

### Message codes, page props and text keys

- Page props: none. This issue renders no Inertia page, view or API envelope.
- Message codes: none in `src/http/codes.rs`. The webhook body texts `Webhook processed` and `Event type missing` are fixed package webhook response texts, not application message codes.
- Text keys: none. No new `PAGE_TEXTS` key, `lang::get!` text, language file entry, email or notification. The log message `Unhandled Creem webhook event` is a package log field message, not a translation key.
- Fixed package strings: success body `Webhook processed`; 400 body `Event type missing`; unknown-event log message `Unhandled Creem webhook event`; log fields `event_type` and `event_id`.

## Test plan

Add `packages/laravel-creem/tests/webhooks.rs` (`mod common;`; Cargo auto-discovers package integration tests). Reuse `common::configure()` from `tests/common/mod.rs` (its `BLANK_CREEM_ENV` sets all six `CREEM_*` variables blank; add the values a test needs with `.with_envs([..])`) and `.with_config(|config, _| config.section_mut::<CreemConfig>()...)`, `.with_routing(|routing, _| routing.routes(|route: &mut Router| { .. }))` and `.with_events(|events, _| { .. })` where a case says so. Do not edit `tests/common/mod.rs`, `tests/webhook_signature.rs` or any existing package test. Define a small `LogLines` capture helper in `tests/webhooks.rs` with the same `tracing_subscriber` JSON `fmt` layer, `Arc<Mutex<Vec<u8>>>` writer and `NoSubscriber` dispatcher as `tests/webhook_signature.rs`; parse each captured line as JSON and match `level`, `fields.message`, `fields.event_type` and `fields.event_id`.

Signed requests use the helper style of `tests/webhook_signature.rs`: build the raw JSON bytes with `serde_json::to_vec(&json!(..))`, compute `sign_creem_webhook(secret, &body)`, and send `app.post(path).header("content-type", "application/json").header("creem-signature", signature).body(body).await` (no cookie, session or CSRF header unless a case says so). Assert status with `response.assert_status(..)`; assert the body with `assert_eq!(response.text(), "{\"message\":\"Webhook processed\"}")` or `"{\"message\":\"Event type missing\"}"`; assert `response.header("content-type") == Some("application/json")` for the handler's JSON responses.

For cases that observe dispatch with `event::fake()`, `event::fake()` panics outside an application context. Use `#[laravel::test(app = create)]` with a zero-argument `create() -> Application` that returns a `common::configure().with_envs([("CREEM_WEBHOOK_SECRET", "secret_default")]).create()` app, or build the app in the test and run `event::fake()` and a cloned `Application`'s request inside `app.scope(async move || { ... }).await`. Bind the fake to a name (`let events = event::fake();`) and keep it alive until the assertions finish. Use `events.dispatched::<T>()`, `events.assert_dispatched_times::<T>(n)` and `events.assert_not_dispatched::<T>()`; read a dispatched typed event's fields through its `Deref` (`event.event_id`, `event.event_type`, `event.created_at`, `event.object`, `event.payload`) and a `GrantAccess`/`RevokeAccess` event's flat fields (`event.customer`, `event.metadata`, `event.payload`). For the "no other typed event" assertion, loop over all 15 typed event names for the request's row and assert each non-expected type has `dispatched::<T>().is_empty()`.

Pass criteria for log assertions: the framework writes one `DEBUG` line with target `laravel::request` for each request when the capture level includes DEBUG (for example message `POST /creem/webhook 400 0.6ms`); that line is expected and is not from the handler. The 400 and 4xx cases assert that no `INFO`, `WARN` or `ERROR` line, no line with target `laravel_creem::*` and no `Unhandled Creem webhook event` line appear; they allow the framework `DEBUG` line. Only the unknown-event case has one package `INFO` line with message `Unhandled Creem webhook event`.

There are no browser tests: this issue has no page, screen or application route in `resources/`. There are no unit tests: every case, including the compile-time `Queueable` bound, is reached by the package integration tests. Run `cargo test`, `cargo test -p laravel-creem`, `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings` before the pull request.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/webhooks.rs`: `a_signed_webhook_on_the_default_path_returns_the_processed_message_without_a_session` builds the default app with `CREEM_WEBHOOK_SECRET=secret_default`, sends a signed `checkout.completed` response to `POST /creem/webhook` with no cookie or CSRF header, asserts 200, `content-type: application/json`, exact text `{"message":"Webhook processed"}`; asserts the route has no `web` group by the success without a token or session. | None: no page or screen in this issue. | None |
| US1.2 | `tests/webhooks.rs`: `the_webhook_route_uses_the_configured_path` uses `CREEM_WEBHOOK_PATH=/hooks/creem` and secret `secret_default`: signed `POST /hooks/creem` gives 200 and the processed body; signed `POST /creem/webhook` gives 404 and no event. A second app uses `CREEM_WEBHOOK_PATH=hooks/creem/`: signed `POST /hooks/creem` gives 200. | None | None |
| US1.3 | `tests/webhooks.rs`: `the_webhook_route_reads_the_webhook_path_from_the_config_section` sets `config.section_mut::<CreemConfig>().webhook_path = "/hooks/creem"` in `with_config` with secret `secret_default`, posts signed to `/hooks/creem`, asserts 200 and the processed body. | None | None |
| US1.4 | `tests/webhooks.rs`: `an_application_route_can_use_the_public_handler_with_another_profile` sets `default` secret `secret_default` and `product_a` secret `secret_product_a`, adds `route.post("/hooks/product-a", laravel_creem::webhook).middleware(verify_creem_webhook("product_a"))`, and asserts: signed with the `product_a` secret on `/hooks/product-a` gives 200 and the typed event; signed with the `default` secret on `/hooks/product-a` gives 403 and no event; signed with the `product_a` secret on `/creem/webhook` gives 403 and no event. | None | None |
| US1.5 | `tests/webhooks.rs`: `an_empty_webhook_path_registers_no_route` builds one app with `webhook_path = ""` and one with `webhook_path = "   "` in `with_config` (secret set), sends `POST /creem/webhook` and `POST /`, and asserts 404 each time and no event dispatched with `event::fake()`; also builds an app with `CREEM_WEBHOOK_PATH=""` and asserts signed `POST /creem/webhook` gives 200 (the default path from #90). | None | None |
| US1.6 | `tests/webhooks.rs`: `the_default_route_rejects_a_missing_or_wrong_signature_before_the_handler` sends a signed-body request to `/creem/webhook` with no header, then with a wrong 64-hex signature; captures logs and asserts 401, then 403, no event dispatched (`event::fake()`), no `INFO` unknown line, no `WARN` or `ERROR` line and no line with target `laravel_creem::*`; the framework `DEBUG` `laravel::request` line is allowed. | None | None |
| US1.7 | `tests/webhooks.rs`: `the_default_route_returns_500_without_a_default_secret` uses blank `CREEM_WEBHOOK_SECRET`, sends a signed body to `/creem/webhook`, captures logs, asserts 500, no event dispatched, and one `ERROR` line at `laravel::errors` with message `Creem webhook secret is required but not configured for profile 'default'.`. | None | None |
| US2.1 | `tests/webhooks.rs`: `each_event_type_dispatches_its_event_once` loops over the 16 known `eventType` rows of the event table (every row before `Any other string`) with a fresh app per row and `event::fake()`; for each row sends the signed payload with `id`, `created_at: 1700000000000` and an object, asserts 200 and the processed body, the row's typed event dispatched 1 time, every other typed event 0 times, and `GrantAccess`/`RevokeAccess` 1 time or 0 times exactly as the table's access column says. | None | None |
| US2.2 | `tests/webhooks.rs`: `a_typed_event_carries_the_envelope_object_and_payload` is the `checkout.completed` request of US2.2 with `event::fake()`; asserts the dispatched `CheckoutCompleted` has `event_id == "evt_1"`, `event_type == "checkout.completed"`, `created_at == 1700000000000`, `object == json!({"id":"chk_1",...})` and `payload == json!({"id":"evt_1","eventType":"checkout.completed","created_at":1700000000000,"object":...})`. | None | None |
| US2.3 | `tests/webhooks.rs`: `subscription_update_and_updated_both_dispatch_subscription_update` sends one signed payload with `eventType: "subscription.update"` and one with `"subscription.updated"` in separate requests with `event::fake()`; asserts `SubscriptionUpdate` dispatched 1 time each with `event_type` equal to the exact string sent, and no access event. | None | None |
| US2.4 | `tests/webhooks.rs`: `a_missing_envelope_field_uses_the_fallback` sends a signed payload without `id` and asserts `event_id == "evt_unknown"`; a payload with non-string `id` and `object.id == "chk_from_object"` asserts `event_id == "chk_from_object"`; a payload without `created_at` asserts `created_at > 0`; a payload without `object` asserts `object == json!({})`. | None | None |
| US2.5 / US2.6 | `tests/webhooks.rs`: `a_repeated_delivery_dispatches_the_events_again` sends the same signed `checkout.completed` payload (id `evt_same`) twice with `event::fake()` and asserts `CheckoutCompleted` and `GrantAccess` each dispatched 2 times, with the same fields; sends `checkout.completed` then `subscription.paid` with separate ids and asserts `GrantAccess` dispatched 2 times with the two `event_type` values and ids. | None | None |
| US2.7 | `tests/webhooks.rs`: `a_body_without_a_valid_event_type_returns_400` sends signed bodies without `eventType`, with `eventType: ""`, `"   "`, `123`, `[]` and `"text"`; captures logs and asserts 400 each time, `content-type: application/json`, exact body `{"message":"Event type missing"}`, no event dispatched (`event::fake()`), and no handler or package log line: no `INFO`, `WARN` or `ERROR` line, no line with target `laravel_creem::*` and no `Unhandled Creem webhook event` line. The captured framework `DEBUG` line with target `laravel::request` is expected and allowed. | None | None |
| US2.8 | `tests/webhooks.rs`: `a_body_that_is_not_json_returns_400` sends `b"not json"` with a valid signature header for those bytes; captures logs and asserts 400, no event dispatched (`event::fake()`), and no handler or package log line: no `INFO`, `WARN` or `ERROR` line, no line with target `laravel_creem::*` and no `Unhandled Creem webhook event` line. The captured framework `DEBUG` line with target `laravel::request` is expected and allowed. | None | None |
| US2.9 | `tests/webhooks.rs`: `a_failing_typed_listener_returns_500` builds the app with `.with_events` registering a listener for `CheckoutCompleted` that returns `Err(laravel::abort(500))` and a listener for `GrantAccess` that increments an `Arc<AtomicUsize>`; with secret `secret_default` it sends a signed `checkout.completed`, captures logs and asserts 500, one `ERROR` line at `laravel::errors`, and the `GrantAccess` counter is 0. Do not use `event::fake()` in this test because the fake suppresses the failing listener. | None | None |
| US2.10 | `tests/webhooks.rs`: `a_failing_access_listener_returns_500` registers a failing listener for `GrantAccess` with `with_events` and sends signed `checkout.completed`; captures logs and asserts 500 and an `ERROR` line at `laravel::errors`. | None | None |
| US3.1 | `tests/webhooks.rs`: `grant_access_is_dispatched_for_checkout_completed_and_subscription_paid` sends signed `checkout.completed` and `subscription.paid` payloads with a customer object and metadata with `event::fake()`; asserts the typed event and `GrantAccess` each dispatched 1 time, no `RevokeAccess`, `event_id`, `event_type`, `created_at`, `customer == Some(json!({"id":"cust_1","email":"user@example.com"}))`, `metadata["referenceId"] == "user_42"`, `metadata["plan"] == "pro"` and `payload` equal to the full payload. | None | None |
| US3.2 | `tests/webhooks.rs`: `revoke_access_is_dispatched_for_canceled_and_expired` sends signed `subscription.canceled` and `subscription.expired` payloads with `event::fake()`; asserts the typed event and `RevokeAccess` each dispatched 1 time, no `GrantAccess`, and the `RevokeAccess` fields. | None | None |
| US3.3 | `tests/webhooks.rs`: `access_events_are_not_dispatched_for_other_event_types` loops over the event table rows whose access column is `None` plus an unknown type, with a fresh app per row and `event::fake()`; asserts no `GrantAccess` and no `RevokeAccess`. | None | None |
| US3.4 / US3.5 | `tests/webhooks.rs`: `a_customer_that_is_an_id_and_a_payload_without_a_customer_do_not_error` sends signed `checkout.completed` with `object.customer = "cust_123"` and asserts `GrantAccess.customer == Some(json!("cust_123"))`; sends signed `subscription.canceled` with no `customer` key, with `customer: null`, and with no `object`, and asserts 200 and `RevokeAccess.customer == None` each time; sends signed `checkout.completed` with `object.metadata = "not-an-object"` and no `metadata` and asserts `GrantAccess.metadata` is empty and HTTP 200. | None | None |
| US4.1 / US4.2 | `tests/webhooks.rs`: `an_unknown_event_returns_200_and_logs_only_the_type_and_id` sends a signed payload with `id: "evt_unknown_1"`, `eventType: "credit.granted"` and an object containing `payload_sentinel_xyz`, with log capture and `event::fake()`; asserts 200 and the processed body, no typed event, no `GrantAccess`, no `RevokeAccess`, an `INFO` line with message `Unhandled Creem webhook event`, `fields.event_type == "credit.granted"`, `fields.event_id == "evt_unknown_1"`, and no captured line contains `payload_sentinel_xyz`. | None | None |
| US5.1 / US5.2 | `tests/webhooks.rs`: `every_event_type_is_queueable` calls `fn assert_queueable<T: laravel::queue::Queueable>()` for all 15 typed event types, `GrantAccess` and `RevokeAccess`; the test passes only when every type implements the trait. The `Event` derive is exercised by the dispatch tests US2.1 and US3.1. | None | None: the trait bound is a compile-time check in the integration test; a unit test cannot add coverage. |

### Acceptance criteria mapping

| Acceptance criterion | User story | Test |
| --- | --- | --- |
| A test for each event type shows that the correct event is sent one time | US2.1 | `tests/webhooks.rs`: `each_event_type_dispatches_its_event_once` |
| `GrantAccess` and `RevokeAccess` are sent only for the types above | US3.1, US3.2, US3.3 | `grant_access_is_dispatched_for_checkout_completed_and_subscription_paid`, `revoke_access_is_dispatched_for_canceled_and_expired`, `access_events_are_not_dispatched_for_other_event_types` |
| A successful event gives 200 `{ "message": "Webhook processed" }` | US1.1, US2.1 | `a_signed_webhook_on_the_default_path_returns_the_processed_message_without_a_session`, `each_event_type_dispatches_its_event_once` |
| An unknown event gives 200 and an info log with the type and the id, with no payload | US4.1 | `an_unknown_event_returns_200_and_logs_only_the_type_and_id` |
| A body without `eventType`, and a body that is not JSON, give 400 | US2.7, US2.8 | `a_body_without_a_valid_event_type_returns_400`, `a_body_that_is_not_json_returns_400` |
| A listener that fails gives 500 | US2.9, US2.10 | `a_failing_typed_listener_returns_500`, `a_failing_access_listener_returns_500` |
| A request without a CSRF token and without a session succeeds | US1.1 | `a_signed_webhook_on_the_default_path_returns_the_processed_message_without_a_session` |
| A customer that is an id and a payload without a customer cause no error | US3.4 | `a_customer_that_is_an_id_and_a_payload_without_a_customer_do_not_error` |
| The route is on `webhook_path` and an empty path registers no route | US1.2, US1.3, US1.5 | `the_webhook_route_uses_the_configured_path`, `the_webhook_route_reads_the_webhook_path_from_the_config_section`, `an_empty_webhook_path_registers_no_route` |
| The handler is public for another profile | US1.4 | `an_application_route_can_use_the_public_handler_with_another_profile` |
| Every event type derives `Event` and `Queueable` | US5.1 | `every_event_type_is_queueable` (and the dispatch tests for `Event`) |

## Out of scope

- The `creem:test-webhook` command (#97); package README, LICENSE, full documents and PHP comparison (#98); `BillingProvider`, the fake, `E_BILLING` and `billing_enabled` (#99); local webhook CLI work (#100, #101).
- Application webhook listeners, the team/plan access logic, a table or model for processed webhook ids, migrations, jobs, notifications and any database work (#21). The package keeps no idempotency record; the application's listeners do that work.
- Changing `verify_creem_webhook`, `sign_creem_webhook`, the 401/403/500 statuses, the #95 error text or the signature format.
- Application files: no route in `src/routes/`, no handler in `src/http/handlers/`, no change in `src/app.rs` beyond the existing provider registration, no rate limit in `src/http/limits.rs`, no message code in `src/http/codes.rs`, no `PAGE_TEXTS`, language file, page, email, notification or file under `resources/`.
- Typing the webhook `object` as `Checkout`, `Subscription`, `Transaction` or another resource type; validating the object's fields; rejecting unknown fields in the payload, object or metadata.
- Creem credits events, a log line for known events, a log line that contains the payload or object, or redaction in framework logs.
- Retrying or re-queuing a listener failure; the handler only propagates the error for the framework 500 response.

## Open questions

1. **What is the shape of a typed event?** Resolved: each typed event is a tuple struct `pub struct CheckoutCompleted(pub CreemEvent);` with `Deref<Target = CreemEvent>`, so a listener reads `event.event_id` and `event.0` is the `CreemEvent`. The contract is unchanged.
2. **What is the 400 body for a missing event type?** Resolved: `{"message":"Event type missing"}` with content type `application/json`, mirroring the PHP `WebhookController`. The contract is unchanged.
3. **Where do the required documents notes go?** Resolved: add Rust doc comments on `webhook` and the event types in this issue, and write the README section in #98. The contract is unchanged.
4. **How are missing envelope fields normalized?** Resolved: follow the PHP `WebhookController` normalization: `event_id` from `id`, then `object.id`, then `"evt_unknown"`; `created_at` from the payload integer, then the framework clock in milliseconds; `object` from the payload object, then `{}`. The contract is unchanged.
