# #30 Send app events to users as signed webhooks

## Goal

A team can add, change, delete and test webhook endpoints that receive chosen app events at its URL. Each delivery is a queued, retried POST through the safe HTTP client, signed with a timestamp and HMAC-SHA256, with a delivery log; repeated failures turn the endpoint off and email the team owners at most once a day.

Depends on #6, #16, #29 and #37 (all in `master`): `SafeHttp` and `app::safe_http`, `Encrypted<String>`, `LifecycleEmail::claim`, the mail layout and `email_url`, the team routes, `team::member`, `TeamPolicy` and the existing shadcn/ui parts.

## User stories

A "response" in the job cases is the response of `laravel::http::client::fake()` to the request that the job sends through `app::safe_http::post`. A "delivery" is one row of `webhook_deliveries`.

### US1: As a member of a team, I can add, change, delete and test the webhook endpoints of my team

- Good cases:
  - US1.1: Ada, `owner` of `Acme`, opens `GET /teams/{acme}/webhooks`. Result: HTTP 200, Inertia page `teams/Webhooks`, head title `Webhooks · APP_NAME`, heading `Webhooks`, an add form with a field labelled `URL`, a checkbox group labelled `Events` with a checked checkbox `member.removed`, a checkbox `Enabled` that is checked, and a button `Add webhook`. The page props are `endpoints: []` and `available_events: ["member.removed"]`.
  - US1.2: Ada sends `POST /teams/{acme}/webhooks` with `url=https://example.com/hook`, `events[]=member.removed` and `enabled=1`. Result: HTTP 302 to `/teams/{acme}/webhooks` with status `The webhook endpoint has been created.`; the page shows one endpoint `https://example.com/hook`, a checked checkbox `member.removed`, a checked checkbox `Enabled`, the label `Signing secret` and a secret that starts with `whsec_`. The `webhook_endpoints` row has `team_id = acme.id`, `url = "https://example.com/hook"`, `events = ["member.removed"]`, `enabled = true`, `failure_count = 0`, and its `secret` column is ciphertext that differs from the displayed secret; loading the model with `WebhookEndpoint::find` gives the displayed plaintext secret. The page prop `endpoints` has one item `{ "id": <id>, "url": "https://example.com/hook", "events": ["member.removed"], "enabled": true, "secret": "<the displayed secret>" }`.
  - US1.3: Grace, a `member` of `Acme`, opens `GET /teams/{acme}/webhooks` and sends `POST /teams/{acme}/webhooks` with the input of US1.2. Result: HTTP 200 and the same page; the POST gives the same 302 and status as US1.2 and creates the endpoint.
  - US1.4: Ada changes the endpoint of US1.2 with `POST /teams/{acme}/webhooks/{endpoint}` and `url=https://example.com/hook2`, `events[]=member.removed`, and without `enabled`. Result: HTTP 302 to `/teams/{acme}/webhooks` with status `The webhook endpoint has been saved.`; the page shows `https://example.com/hook2` and the text `Disabled`; the endpoint has `enabled = false`, the same `secret` value and the same `failure_count`; the edit page shows the `Enabled` checkbox unchecked.
  - US1.5: Ada returns to the endpoint edit page with `GET /teams/{acme}/webhooks/{endpoint}/edit`. Result: HTTP 200, Inertia page `teams/WebhookEdit`, head title `Edit webhook · APP_NAME`, heading `Edit webhook`, a field `URL` with the current URL, a checked checkbox `member.removed`, the `Enabled` checkbox with the current value, and a button `Save`. The page props are `endpoint: { "id": <id>, "url": <url>, "events": ["member.removed"], "enabled": <bool> }` and `available_events: ["member.removed"]`.
  - US1.6: Ada sends `POST /teams/{acme}/webhooks/{endpoint}/test`. Result: HTTP 302 to `/teams/{acme}/webhooks` with status `A test webhook has been queued.`; one new `webhook_deliveries` row exists for the endpoint with `event = "webhook.test"`, `status = "queued"`, `attempts = 0`, and payload `{ "id": <delivery id>, "event": "webhook.test", "created_at": <RFC 3339 UTC string>, "data": { "team_id": acme.id, "endpoint_id": endpoint.id } }`; one `DeliverWebhook` job with that `delivery_id` is on the queue when the queue is faked. A test is queued even when the endpoint is disabled.
  - US1.7: Ada sends `DELETE /teams/{acme}/webhooks/{endpoint}`. Result: HTTP 302 to `/teams/{acme}/webhooks` with status `The webhook endpoint has been deleted.`; the endpoint row and its `webhook_deliveries` rows are gone; the page has no endpoint.
- Bad cases:
  - US1.8: Ada submits `POST /teams/{acme}/webhooks` or `POST /teams/{acme}/webhooks/{endpoint}` with `url` empty, `url=not-a-url`, `url=ftp://example.com/hook`, or `url` of 2049 characters (with at least one event). Result: each time HTTP 302 back to the form page with `errors.url` equal to `The url field is required.`, `The url field must be a valid URL.` (for `not-a-url` and the `ftp` URL), or `The url field must not be greater than 2048 characters.`; the control has `aria-invalid="true"` and the error as its accessible description; no endpoint is added or changed.
  - US1.9: Ada submits the endpoint form with no event checkbox and then with `events[]=member.created`. Result: HTTP 302 back to the form page with `errors.events` equal to `Choose at least one event.` and `The selected events is invalid.` respectively; the group `Events` has `aria-invalid="true"` and the error as its accessible description; no endpoint is added or changed.
  - US1.10: A signed-in user who is not a member of `Acme` sends `GET /teams/{acme}/webhooks`, `POST /teams/{acme}/webhooks`, `GET /teams/{acme}/webhooks/{id}/edit`, `POST /teams/{acme}/webhooks/{id}`, `DELETE /teams/{acme}/webhooks/{id}` or `POST /teams/{acme}/webhooks/{id}/test`. Result: HTTP 404 with the Inertia error page `Error` and `error.status` 404; no endpoint or delivery changes. A member of `Acme` who sends the endpoint routes with an ID of an endpoint of another team, and anyone who sends an unknown or non-numeric endpoint ID, gets the same 404; the other team's endpoint and no rows change.
  - US1.11: A guest sends any webhook route of US1.10. Result: HTTP 302 to `/login`; no row changes. A signed-in user with an unverified email sends any of them. Result: HTTP 302 to `/verify-email`; no row changes.

### US2: As a receiver, I get a signed POST when the example event happens and can verify the signature with the written steps

The example event is `member.removed`, built from the existing `app::events::teams::MemberRemoved { team_id, user_id }` when a member is removed or leaves a team.

- Good cases:
  - US2.1: Ada has an enabled `Acme` endpoint `https://example.com/hook` subscribed to `member.removed`, and Grace is a member of `Acme`. Ada removes Grace with `DELETE /teams/{acme}/members/{grace}` while HTTP client responses are faked to `200`. Result: one `webhook_deliveries` row exists for the endpoint with `event = "member.removed"`, payload `{ "id": <delivery id>, "event": "member.removed", "created_at": <RFC 3339 UTC string>, "data": { "team_id": acme.id, "user_id": grace.id } }`, `status = "succeeded"`, `attempts = 1`, `response_status = 200`, `error = null`; `last_attempt_at` is set; the endpoint has `failure_count = 0`. The fake recorded one request: method POST, URL `https://example.com/hook`, header `Content-Type: application/json`, header `X-Webhook-Id` equal to the delivery ID, header `X-Webhook-Event` equal to `member.removed`, header `X-Webhook-Timestamp` equal to the Unix seconds of `laravel::now()`, header `X-Webhook-Signature` equal to `sha256=<lowercase hex HMAC-SHA256 of "<timestamp>.<raw body>">` keyed by the endpoint's plaintext secret, and the raw body equal to the compact JSON of the row's payload.
  - US2.2: `README.md` has a section titled `## Webhook signature verification` with the verification steps of the contract. There is no separate docs file. A receiver that follows the steps computes the same signature for the request of US2.1 and accepts it; the same check fails when the body or the timestamp changes. Result: the Node receiver in the browser test accepts the real request and rejects a tampered body with the documented steps.
  - US2.3: `Acme` has one enabled endpoint subscribed to `member.removed`, one disabled endpoint subscribed to `member.removed`, one enabled endpoint of another team subscribed to `member.removed`, and one enabled `Acme` endpoint subscribed to another event (`events = ["webhook.test"]`) that `member.removed` must not deliver to. A `MemberRemoved` event for `Acme` is dispatched. Result: only the enabled `Acme` endpoint gets a delivery row and job; the disabled endpoint, the other team's endpoint and the endpoint subscribed to another event get no row, no job and no request.
- Bad cases:
  - US2.4: An endpoint URL is one that the safe HTTP client refuses (`http://169.254.169.254/latest/meta-data/` with `SAFE_HTTP_ALLOW_PRIVATE=false`), or the fake answers `302` with a `Location` header. A delivery job runs. Result: the delivery row is `failed` with `attempts = 1`, `response_status = null`, `error = "The URL is not allowed."` for the blocked URL or `"The URL redirected, and redirects are not followed."` for the redirect, and `last_attempt_at` set; the fake recorded no request for the blocked URL; the endpoint `failure_count` is 1. The same request path applies all `safe_http::post` rules, including production HTTPS and size limits.
  - US2.5: A delivery job runs after its endpoint was deleted, and another runs after its endpoint was set to `enabled = false`. Result: the deleted endpoint case makes no request and stops with `Ok(())` and no delivery row (cascade delete). The disabled endpoint case makes no request, leaves `attempts` unchanged, sets `error = "The webhook endpoint is disabled."` and `last_attempt_at`, leaves `failure_count` unchanged, sends no owner email and stops with no release.

### US3: As an operator, a failed delivery retries with an increasing delay and every attempt is in the delivery log

- Good cases:
  - US3.1: A delivery succeeds on its first attempt. Result: one row with `status = "succeeded"`, `attempts = 1`, `response_status = 200`, `error = null`, `last_attempt_at` set, and endpoint `failure_count = 0`.
  - US3.2: The fake answers `500`. The delivery job runs as attempt 1. Result: `app.job(DeliverWebhook { delivery_id }).attempt(1)` releases after 10 seconds; the row has `status = "failed"`, `attempts = 1`, `response_status = 500`, `error = null`, `last_attempt_at` set; the endpoint has `failure_count = 1` and stays `enabled = true`; no email is queued.
  - US3.3: After US3.2, the next attempt fails with `500` too. Result: `attempt(2)` releases after 60 seconds; the row has `attempts = 2`, `status = "failed"`, `response_status = 500`, `failure_count = 2`; the endpoint stays enabled; no email is queued. If the fake instead answers `200` for attempt 2, the row is `status = "succeeded"`, `attempts = 2`, `response_status = 200`, `failure_count = 0`, and the job does not release.
  - US3.4: A delivery fails with a safe HTTP error such as a refused connection (`client::failed_connection()`) instead of a non-2xx status. Result: the row has `status = "failed"`, `attempts` incremented, `response_status = null`, `error = "The request could not be sent."`, and the same release and failure-count rules as US3.2 apply.
- Bad cases:
  - US3.5: The same delivery job runs again after it already has `status = "succeeded"`. Result: no request is sent, no row or endpoint field changes, and the job returns without a release.
  - US3.6: A delivery attempt is the third attempt and the endpoint has not reached the failure threshold yet only when its counter starts below 3; the attempt still fails. Result: no release and the failure threshold rule of US4.1 applies (the counter is incremented first).

### US4: As a team owner, repeated failures turn the endpoint off and email the team owners at most once a day

- Good cases:
  - US4.1: An enabled endpoint of `Acme` has Ada and Bea as owners and Grace as a member. Three consecutive delivery attempts fail with `500`. Result: after the third failed attempt the endpoint has `enabled = false` and `failure_count = 3`; the job does not release on that attempt; the delivery row is `failed` with `attempts = 3` and `response_status = 500`; one `WebhookDisabled` email is queued to Ada and one to Bea and none to Grace; each email uses the owner's locale and shows the subject `A webhook endpoint was turned off`, heading `Webhook endpoint turned off`, paragraph `A webhook endpoint for :team stopped working after repeated failures and was turned off.`, and a button `Open webhooks` whose link starts with `APP_URL` and points to `/teams/{acme}/webhooks`. Later queued deliveries for that endpoint send no request.
  - US4.2: Two endpoints of the same team are turned off by failures on the same UTC day. Result: both endpoints have `enabled = false`, one `lifecycle_emails` row exists for `scope_type = "team"`, `scope_id = team.id`, `kind = "webhook_disabled"`, `period = <that UTC YYYY-MM-DD>`, and the owners get only the first endpoint's email. After `app.travel(1.days())`, a third endpoint of the team is turned off by failures. Result: one new email is queued to each owner and a second `lifecycle_emails` row has the next UTC date as `period`.
  - US4.3: An endpoint has two consecutive failed attempts, then a delivery succeeds, then a delivery fails once. Result: after the success `failure_count = 0`; after the single later failure `failure_count = 1`, the endpoint stays `enabled = true`, no email is queued, and the job releases by the rules of US3.2.
- Bad cases:
  - US4.4: A user saves the endpoint with `enabled = false` and later saves it with `enabled = true`. Result: manual disabling sends no `WebhookDisabled` email and does not change `failure_count`; saving with `enabled = true` sets `failure_count = 0`, so the next failure counts from 1 and sends no email.
  - US4.5: An endpoint is already `enabled = false` when a delivery job runs. Result: the job follows US2.5; it makes no request, does not increment `failure_count`, turns nothing off and sends no email.

## Packages

### Requirements and search

1. Store per-team webhook endpoints with URL, an event list, a secret encrypted as `Encrypted<String>`, an enabled flag, and a failure counter; add, change, delete and send a test; a user of another team gets 404.
2. Queue a delivery for each matching endpoint when `MemberRemoved` is dispatched, with the example event `member.removed`.
3. Sign each delivery body with a Unix timestamp and HMAC-SHA256 and document how a receiver verifies it.
4. Send every delivery through `app::safe_http::post`, so the safe HTTP client's rules apply to all deliveries.
5. Retry a failed attempt with increasing delays (10 seconds, then 60 seconds), keep a delivery log row per delivery, turn the endpoint off after three consecutive failed attempts, and email team owners at most once per team per UTC day.
6. Add a Webhooks page and edit page from the existing shadcn/ui parts (`Input`, `Checkbox`, `FieldSet`/`FieldLegend`/`FieldError`, `Button`, `Separator`, `AppLayout`, `Link` with `buttonVariants`) and a `Webhooks` team-menu link.

Looked in the installed Laravel for Rust 0.7.0 docs (`encryption.md`, `queues.md`, `events.md`, `scheduling.md`, `http-client.md`, `mail.md`, `models.md`, `schema.md`, `validation.md`, `testing.md`, `localization.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/safe_http.rs`, `src/models/`, `src/http/handlers/`, `src/actions/`, `resources/js/components/`, `resources/js/components/ui/`, and crates.io with `cargo search webhook`, `cargo search laravel-rust webhook`, `cargo search svix`, `cargo search hmac signature`, and `cargo info` on each candidate. No new screen part is needed, so no shadcn/ui `add` or npm search was needed.

| Candidate | Requirement 1 | Requirement 2 | Requirement 3 | Requirement 4 | Requirement 5 | Requirement 6; eligibility and work left |
| --- | --- | --- | --- | --- | --- | --- |
| Installed `laravel-rust` 0.7.0 plus this application | Partly: `Encrypted<String>`, models, migrations, validation, `team::member`, `TeamPolicy`, Inertia, existing UI; webhook tables, handlers, secret and pages do not exist. | Partly: events, listeners, queued jobs; no webhook listener or delivery job. | Partly: `hmac` and `sha2` are already in `Cargo.toml`; no signer or written steps. | Partly: `safe_http` has `get` only; `post` is not written. | Partly: `attempt.release`, queue retries, mail and `LifecycleEmail::claim` exist; the log, failure counter, turn-off and owner email do not. | Partly: `AppLayout`, `TeamSwitcher`, `Input`, `Checkbox`, `Button`, `FieldError`, `Form`, `Separator` exist; the two pages do not. Build on these; about 85% of the issue's work remains. |
| [`laravel-rust-webhooks` 0.4.0](https://crates.io/crates/laravel-rust-webhooks) | Not met: only signing and verification; no database, team scoping, secret storage or pages. | Not met | Met for Standard Webhooks only (different headers and base64 signature format); the issue does not require that format. | Not met | Not met | MIT, supports `laravel-rust` 0.7, released 2026-12; adds a dependency for about 5% of the work. More than 20% remains. Build. |
| [`webhooks-for-rust-laravel` 0.2.0](https://crates.io/crates/webhooks-for-rust-laravel) | Partly: webhook endpoints and signing, not this app's team routes, `Encrypted<String>` or pages. | Partly: outbound delivery, not `MemberRemoved`. | Partly: Standard Webhooks/RFC 9421, not this issue's timestamp/HMAC format. | Not met: uses its own safe-fetch stack, not `app::safe_http`. | Partly: retries, not the delivery log, failure threshold, turn-off email or `LifecycleEmail`. | MIT, but its manifest requires `laravel-rust` 0.4, not 0.7. Ineligible; more than 20% remains. |
| [`crenspire-webhook` 0.2.0](https://crates.io/crates/crenspire-webhook) | Partly: endpoints and queued calls, not team routes or pages. | Partly | Partly: HMAC signing. | Not met: own sender. | Partly: retries/backoff, not this app's log or owner rules. | MIT, but its manifest requires `laravel-rust` 0.4, not 0.7. Ineligible. |
| [`rupirate-webhook` 0.3.0](https://crates.io/crates/rupirate-webhook) | Not met: no team schema, encrypted field or UI. | Not met | Met: HMAC-SHA256 send-side signing. | Not met: its own SSRF destination policy/sender, while the issue requires all deliveries through `app::safe_http`. | Partly: retries, not the delivery log, `LifecycleEmail` once-a-day rule or owner email. | MIT, supports `laravel-rust` 0.7, released 2026-12; even using it for signing leaves more than 20% and breaks requirement 4 unless replaced. Build. |
| [`cratefield-module-webhooks` 0.5.0](https://crates.io/crates/cratefield-module-webhooks) | Not met: entity-scoped outbound module, not this app's teams or pages. | Not met | Partly | Not met: own delivery stack. | Partly: retries/dead letters, not this app's rules. | MIT, not a `laravel-rust` package; brings its own store and sender. More than 20% remains. Build. |
| [`svix` 2.12.0](https://crates.io/crates/svix) | Not met | Not met | Partly: Svix verification; requires Svix's service format and secret. | Not met | Not met | MIT; a webhook service SDK, not Laravel for Rust. More than 20% remains. Build. |

**Decision: build on the installed framework, `app::safe_http`, the existing `hmac` and `sha2` dependencies and the existing shadcn/ui parts. Add no Cargo or npm package and no new shadcn/ui part.** The framework supplies encrypted columns, queued jobs with `attempt.release`, events/listeners, mail, `LifecycleEmail::claim`, team access and Inertia; the schema, models, signer, postal client, delivery job, owner email, pages and tests are ours (well over 20%). Framework version check: installed `laravel-rust` 0.7.0 is the version in use and is up to date.

## Backend tasks

- [ ] Add forward-only migration `database/migrations/2026_12_31_000000_create_webhook_tables.rs` with the two tables of the contract: `webhook_endpoints` and `webhook_deliveries`, including indexes, foreign keys with `cascade_on_delete()` and constraints. Do not edit shipped migrations.
- [ ] Add `src/models/webhook.rs` with `WebhookEndpoint`, `WebhookDelivery` and `WebhookDeliveryStatus` from the contract; re-export them from `src/models/mod.rs`. `WebhookEndpoint::secret` is `Encrypted<String>` with `#[serde(skip)]`; `events` is `Json<Vec<String>>`; `payload` is `serde_json::Value`; never serialize the model directly to a page.
- [ ] In `src/safe_http.rs`, add `pub async fn post(url: &str, body: &[u8], headers: &[(&str, &str)]) -> Result<SafeResponse, SafeHttpError>` with the same steps, timeout, address check, no-redirect policy, size limit and error mapping as `get`. Send with `laravel::http::client::post(url.as_str())`, set the JSON body and the given headers, and use the same per-request `configure_transport` with `Policy::none()`, `no_proxy()` and `resolve_to_addrs` for a domain. Do not change `get` behavior or existing `SafeHttp` settings. Add no new dependency or `reqwest`/`url` import from outside `laravel::http::client`.
- [ ] Add `src/actions/webhooks.rs` and `pub mod webhooks;` in `src/actions/mod.rs` with:
  - `pub const EVENTS: &[&str] = &["member.removed"];`
  - `pub const TEST_EVENT: &str = "webhook.test";`
  - `pub const MAX_ATTEMPTS: u32 = 3;`
  - `pub const MAX_CONSECUTIVE_FAILURES: i64 = 3;`
  - `pub fn new_secret() -> String`: `format!("whsec_{}", laravel::str::random(64))`.
  - `pub fn sign(secret: &str, timestamp: i64, body: &[u8]) -> String`: lowercase hex HMAC-SHA256 of `format!("{timestamp}.")` + `body` with the secret UTF-8 bytes as key, using `hmac`/`sha2` as `src/mail.rs` does for its signed payload. Keep the helper in this action (do not change mail signing).
  - `pub fn canonical_events(selected: &[String]) -> Vec<String>`: the `EVENTS` order filtered to the submitted values, without duplicates.
  - `pub async fn enqueue(endpoint: &WebhookEndpoint, event: &str, data: serde_json::Value) -> laravel::Result<u64>`: in one transaction create a `webhook_deliveries` row with `endpoint_id`, `event`, `payload` placeholder, `status = Queued`, `attempts = 0`; update its payload to `{ "id": id, "event": event, "created_at": laravel::now() serialized as RFC 3339, "data": data }`; then dispatch `DeliverWebhook { delivery_id: id }`. If dispatch fails, update the delivery to `Failed` with `error = lang::get!("The delivery could not be queued.")` and return the error. Return the delivery ID.
  - `pub async fn record_success(delivery_id: u64, status: u16) -> laravel::Result<()>` and `pub async fn record_failure(delivery_id: u64, endpoint_id: u64, outcome: &DeliveryFailure) -> laravel::Result<()>` (an internal enum carrying `response_status: Option<u16>` or `error: String`): update the delivery row and endpoint as the contract says. Increment `failure_count` atomically in the database and read the new value. When the new value is at least `MAX_CONSECUTIVE_FAILURES`, set `enabled = false` and call `notify_disabled(endpoint, team)`.
  - `pub async fn notify_disabled(endpoint: &WebhookEndpoint, team: &Team) -> laravel::Result<()>`: build `period` as the UTC date `YYYY-MM-DD` from `laravel::now()`; call `LifecycleEmail::claim(Scope::Team(team.id), "webhook_disabled", &period)`; if it returns `true`, load the team owners (`team_user` joined to `users` with `role = 'owner'`, ordered by `users.id`), build `webhooks_url = email_url(&route!(webhook_endpoints::index, team)?)`, and for each owner call `queue_if_allowed(&owner, NotificationKind::Always, ...)` around `mail::to(&owner).queue(WebhookDisabled { team_name: team.name.clone(), webhooks_url: webhooks_url.clone() })`. If the claim is `false`, send no email.
- [ ] Add `src/jobs/mod.rs`, `src/jobs/deliver_webhook.rs` and `pub mod jobs;` in `src/lib.rs`:
  - `#[derive(Queueable)] pub struct DeliverWebhook { pub delivery_id: u64 }`.
  - `#[job(tries = 3)] impl DeliverWebhook { async fn handle(self, attempt: &Attempt) -> laravel::Result<()> }` with the exact behavior of the contract: load delivery and endpoint; skip a succeeded delivery; stop a deleted delivery; stop a disabled endpoint with the exact failed row; sign with the current Unix seconds of `laravel::now()`; send through `app::safe_http::post(endpoint.url, body, headers)`; record success for 200..=299; record failure otherwise; release after 10 seconds on failed attempt 1 and 60 seconds on failed attempt 2 when the endpoint is still enabled and below the failure threshold; never return an error for a failed HTTP delivery (return `Ok(())` after recording, so a sync test and an event action do not fail). No retry release after the third failed attempt or when the endpoint is turned off.
- [ ] Add `src/listeners/webhooks.rs` and `pub mod webhooks;` in `src/listeners/mod.rs`: `#[listener] pub async fn deliver_member_removed(event: Event<MemberRemoved>) -> laravel::Result<()>`. Query `webhook_endpoints` for `team_id = event.team_id` and `enabled = true`, ordered by `id`; keep those whose `events` contains `"member.removed"`. For each, call `actions::webhooks::enqueue(&endpoint, "member.removed", json!({ "team_id": event.team_id, "user_id": event.user_id }))`. If one endpoint fails, log with `tracing::error!(endpoint_id = endpoint.id, error = %error, "Webhook delivery could not be queued")` and continue; the listener returns `Ok(())`. An event with no matching endpoint creates no row and no job.
- [ ] Add `WebhookDisabled` to `src/mail.rs` and `resources/views/mail/webhook-disabled.html` as the contract says, extending `mail.base`; subject and texts from the contract; no fixed English text outside the view translations.
- [ ] Add `src/http/handlers/webhook_endpoints.rs` with `pub mod webhook_endpoints;` in `handlers/mod.rs`:
  - `#[laravel::input] #[validate(authenticated)] pub struct WebhookEndpointInput { #[validate(required, url, max_length(2048))] pub url: String, #[serde(default)] pub events: Vec<String>, #[serde(default)] pub enabled: bool }`. Extra fields are ignored.
  - Shared handler helper: authorize `TeamPolicy::view` with the team; validate the event list with `invalid!(events => lang::get!("Choose at least one event."))` when empty and `invalid!(events => lang::get!("The selected events is invalid."))` when any value is not in `EVENTS`; then use `canonical_events` for storage. For endpoint routes, return 404 when `endpoint.team_id != team.id` before any write.
  - `index(Authenticated(user), team: Team) -> Page`: authorize `view`, head title `lang::get!("Webhooks")`, load the team's endpoints ordered by `id`, build JSON props `endpoints` and `available_events`, render `teams/Webhooks`.
  - `store(Authenticated(user), team: Team, Valid(form)) -> Redirect`: authorize `view`; validate events; generate the secret with `new_secret`; create the endpoint with `team_id = team.id`, `url`, canonical events, `secret` (plain value passed to `create!`), `enabled = form.enabled`, `failure_count = 0`; return `redirect!(webhook_endpoints::index, &team).with("status", lang::get!("The webhook endpoint has been created."))`.
  - `edit(Authenticated(user), team: Team, endpoint: WebhookEndpoint) -> Page`: authorize `view`; 404 on team mismatch; head title `lang::get!("Edit webhook")`; render `teams/WebhookEdit` with `endpoint: { id, url, events, enabled }` and `available_events`.
  - `update(Authenticated(user), team: Team, mut endpoint: WebhookEndpoint, Valid(form)) -> Redirect`: authorize `view`; 404 on team mismatch; validate events; update `url`, canonical `events`, `enabled`; when the submitted `enabled` is `true`, also set `failure_count = 0`; leave `secret` untouched; return `redirect!(webhook_endpoints::index, &team).with("status", lang::get!("The webhook endpoint has been saved."))`.
  - `destroy(Authenticated(user), team: Team, endpoint: WebhookEndpoint) -> Redirect`: authorize `view`; 404 on team mismatch; delete the endpoint (deliveries cascade); return `redirect!(webhook_endpoints::index, &team).with("status", lang::get!("The webhook endpoint has been deleted."))`. Read no body.
- [ ] Add `src/http/handlers/webhook_tests.rs` with `pub mod webhook_tests;` in `handlers/mod.rs`: `store(Authenticated(user), team: Team, endpoint: WebhookEndpoint) -> Redirect`: authorize `TeamPolicy::view`; 404 on team mismatch; call `actions::webhooks::enqueue(&endpoint, TEST_EVENT, json!({ "team_id": team.id, "endpoint_id": endpoint.id }))`; return `redirect!(webhook_endpoints::index, &team).with("status", lang::get!("A test webhook has been queued."))`. Send the test even if `endpoint.enabled` is false. Read no body.
- [ ] In `src/routes/web.rs`, inside the existing `route.middleware(team::member).group(..)` group, add:
  - `route.get("/teams/{team}/webhooks", webhook_endpoints::index);`
  - `route.post("/teams/{team}/webhooks", webhook_endpoints::store);`
  - `route.get("/teams/{team}/webhooks/{endpoint}/edit", webhook_endpoints::edit);`
  - `route.post("/teams/{team}/webhooks/{endpoint}", webhook_endpoints::update);`
  - `route.delete("/teams/{team}/webhooks/{endpoint}", webhook_endpoints::destroy);`
  - `route.post("/teams/{team}/webhooks/{endpoint}/test", webhook_tests::store);`
  Keep the existing outer `Authenticate`, `limits::signed_in()` and `RequireVerifiedEmail` and the nested `team::member`. Add no API route and no new limit.
- [ ] In `src/lang.rs` `PAGE_TEXTS`, add the new page texts of the contract in alphabetical order: `Add webhook`, `Delete`, `Disabled`, `Edit`, `Edit webhook`, `Enabled`, `Events`, `Signing secret`, `Send test`, `URL`, `Webhooks` (check each is not already present). Do not add server texts, validation texts or email texts to `PAGE_TEXTS`.
- [ ] In `README.md`, add a section titled `## Webhook signature verification` with the exact verification steps of the contract, the header table and a small Node.js example that reads the raw body, rejects a timestamp older or newer than 300 seconds, computes `HMAC-SHA256(secret, timestamp + "." + body)` and compares `sha256=<hex>` with a constant-time compare. Create no separate docs file.
- [ ] Update `tests/translations.rs`: add `"events"` and `"url"` to `FIELDS`; add `"The :attribute field must be a valid URL."` to `FORM_MESSAGES`; add a German functional test for the webhook page texts, the four status messages, the two custom validation messages, the URL validation message and the `WebhookDisabled` email subject/body/button. No language file is added (`lang/` stays without translation JSON).
- [ ] No new message code in `src/http/codes.rs`, no API route, no envelope, no readiness check, no new scheduled task, no change to `TeamPolicy` or `handle_inertia_requests.rs`, and no change to `src/config/services.rs`.

## Frontend tasks

- [ ] `resources/js/types/index.ts`: add `export interface WebhookEndpoint { id: number; url: string; events: string[]; enabled: boolean; secret: string }` and `export interface WebhookEndpointEdit { id: number; url: string; events: string[]; enabled: boolean }`. Do not change `SharedProps`.
- [ ] `resources/js/pages/teams/Webhooks.tsx`: new page for `teams/Webhooks` with `AppLayout` title `t('Webhooks')`. Props `{ endpoints: WebhookEndpoint[]; available_events: string[] }`.
  - Add section: heading `h2` with `t('Add webhook')`; Inertia `<Form action={`/teams/${current_team.id}/webhooks`} method="post" resetOnSuccess className="flex flex-col gap-4">` with `Input` label `t('URL')`, name `url`, type `url`, required, error={errors.url}; a `fieldset` with `<legend>{t('Events')}</legend>` and one `Checkbox` per `available_events` entry with `label={event}`, `name="events[]"`, `value={event}`, `defaultChecked`, and `FieldError` for `errors.events` with `aria-invalid`/`aria-describedby` wiring on the fieldset; `Checkbox` label `t('Enabled')`, name `enabled`, value `1`, `defaultChecked`; submit `Button` `t('Add webhook')` disabled while processing.
  - Endpoint list: for each endpoint in the given order, one `li` with the URL as text, status text `t('Enabled')` when true or `t('Disabled')` when false, the event names from `endpoint.events` as data text, the label `t('Signing secret')` and a `<code>` containing `endpoint.secret` (breakable with `break-all` so it does not scroll sideways), then a link `t('Edit')` to `/teams/${current_team.id}/webhooks/${endpoint.id}/edit` styled with `buttonVariants({ variant: 'outline' })`, an Inertia `<Form action={`/teams/${current_team.id}/webhooks/${endpoint.id}/test`} method="post">` with a `Button` `t('Send test')`, and an Inertia `<Form action={`/teams/${current_team.id}/webhooks/${endpoint.id}`} method="delete">` with a `Button` variant `ghost` `t('Delete')`. Use existing `Button`, `Input`, `Checkbox`, `FieldError`, `Separator`, `Link` and `useTranslation`; do not add a fixed literal or a new component.
- [ ] `resources/js/pages/teams/WebhookEdit.tsx`: new page for `teams/WebhookEdit` with `AppLayout` title `t('Edit webhook')`. Props `{ endpoint: WebhookEndpointEdit; available_events: string[] }`.
  - One `<Form action={`/teams/${current_team.id}/webhooks/${endpoint.id}`} method="post" className="flex flex-col gap-4">` with `Input` label `t('URL')`, name `url`, type `url`, `defaultValue={endpoint.url}`, required, autoFocus, error={errors.url}; `fieldset` legend `t('Events')` with a `Checkbox` per event (`label={event}`, `name="events[]"`, `value={event}`, `defaultChecked={endpoint.events.includes(event)}`), and `FieldError` for `errors.events`; `Checkbox` label `t('Enabled')`, name `enabled`, value `1`, `defaultChecked={endpoint.enabled}`; submit `Button` `t('Save')` disabled while processing.
  - Return `null` when `current_team` is absent, as `teams/Settings.tsx` does.
- [ ] `resources/js/components/TeamSwitcher.tsx`: add a menuitem link `t('Webhooks')` with `href={`/teams/${current_team.id}/webhooks`}` for every member, after the `Members` item and before the optional `Team settings` item; close the mobile sidebar on click (`setOpenMobile(false)`). Keep the other items and their order.
- [ ] New page texts in `PAGE_TEXTS` are used only through `t()`; the event names `member.removed` and `webhook.test` come from props/data and are not literals in a component. No new text keys beyond the contract.
- [ ] Check both pages and the team menu at 375 px and 1280 px, in light and dark, and with the keyboard only: focus reaches the URL field, event checkboxes, Enabled checkbox, Add webhook, Edit, Send test and Delete; long URLs and secrets do not scroll sideways; the `Edit` link and forms work with the keyboard. Run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

All routes below are inside the existing signed-in, verified group: `Authenticate`, `limits::signed_in()` (120/minute per user), `RequireVerifiedEmail`, then the nested `team::member` group. A non-member of `{team}`, an unknown or non-numeric `{team}`, and an unknown or non-numeric `{endpoint}` get HTTP 404; a guest gets 302 to `/login`; an unverified user gets 302 to `/verify-email`. An endpoint ID that belongs to another team also gives 404.

| Method and path | Handler | Result |
| --- | --- | --- |
| `GET /teams/{team}/webhooks` | `webhook_endpoints::index` | 200, Inertia `teams/Webhooks`, head title `Webhooks`. Props in the page-props contract. |
| `POST /teams/{team}/webhooks` | `webhook_endpoints::store` | Valid: 302 to `/teams/{team}/webhooks` with status `The webhook endpoint has been created.`; creates the endpoint with a generated secret. Invalid: 302 back with `errors.url` or `errors.events`; no row. |
| `GET /teams/{team}/webhooks/{endpoint}/edit` | `webhook_endpoints::edit` | 200, Inertia `teams/WebhookEdit`, head title `Edit webhook`. Props in the page-props contract. Endpoint of another team: 404. |
| `POST /teams/{team}/webhooks/{endpoint}` | `webhook_endpoints::update` | Valid: 302 to `/teams/{team}/webhooks` with status `The webhook endpoint has been saved.`; changes `url`, `events`, `enabled`, keeps `secret`, resets `failure_count` to 0 when `enabled` is true. Invalid: 302 back with `errors.url` or `errors.events`; no change. |
| `DELETE /teams/{team}/webhooks/{endpoint}` | `webhook_endpoints::destroy` | 302 to `/teams/{team}/webhooks` with status `The webhook endpoint has been deleted.`; deletes the endpoint and its deliveries. |
| `POST /teams/{team}/webhooks/{endpoint}/test` | `webhook_tests::store` | 302 to `/teams/{team}/webhooks` with status `A test webhook has been queued.`; creates one `webhook.test` delivery row and dispatches `DeliverWebhook`. Works also for a disabled endpoint. |

No API route is added. `GET /teams/{team}/webhooks` and the other routes use the existing `limits::signed_in()`; no new limit is added.

### Request fields and validation rules

Both `POST /teams/{team}/webhooks` and `POST /teams/{team}/webhooks/{endpoint}` use `WebhookEndpointInput` (`#[validate(authenticated)]`). Extra fields are ignored.

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `url` | string | `required`, `url` (http or https URL), `max_length(2048)` | `The url field is required.`, `The url field must be a valid URL.`, or `The url field must not be greater than 2048 characters.` under `url` |
| `events` | array of strings (`events[]` in the form) | at least one value; every value in `EVENTS` | `Choose at least one event.` or `The selected events is invalid.` under `events` |
| `enabled` | boolean (`enabled=1` or absent) | none; absent means `false` | none |

`events` is stored in the canonical `EVENTS` order (`["member.removed"]`) without duplicates. `POST /teams/{team}/webhooks/{endpoint}/test` and `DELETE` read no body. `secret`, `id`, `team_id`, `failure_count` and other submitted fields can never be set by a request. `POST` generates `secret` as `whsec_` followed by 64 random characters; it is stored encrypted (`Encrypted<String>`, column ciphertext) and never changed by `update`.

### Database and models

`webhook_endpoints`:

| Column | Type | Rule |
| --- | --- | --- |
| `id` | bigserial primary key | |
| `team_id` | bigint not null | references `teams(id)` on delete cascade; index |
| `url` | varchar(2048) not null | |
| `events` | jsonb not null default `'[]'` | array of event names |
| `secret` | text not null | ciphertext of `Encrypted<String>` |
| `enabled` | boolean not null default `true` | |
| `failure_count` | integer not null default `0` | consecutive failed delivery attempts |
| `created_at`, `updated_at` | timestamps | |

`webhook_deliveries`:

| Column | Type | Rule |
| --- | --- | --- |
| `id` | bigserial primary key | |
| `endpoint_id` | bigint not null | references `webhook_endpoints(id)` on delete cascade; index `(endpoint_id, created_at)` |
| `event` | varchar not null | `member.removed` or `webhook.test` |
| `payload` | jsonb not null | exact JSON object of the contract |
| `status` | enumeration `queued`, `succeeded`, `failed` | starts `queued` |
| `attempts` | integer not null default `0` | count of send attempts |
| `response_status` | integer nullable | HTTP status when a response arrived |
| `error` | text nullable | safe HTTP error text or disabled/queue text |
| `last_attempt_at` | timestamp with time zone nullable | set on every send or disabled stop |
| `created_at`, `updated_at` | timestamps | |

Models in `src/models/webhook.rs`, re-exported from `src/models/mod.rs`:

- `WebhookDeliveryStatus`: enum `Queued`, `Succeeded`, `Failed` with snake_case serialization, column mapping as `TeamRole` does.
- `WebhookEndpoint`: `id: u64`, `team_id: u64`, `url: String`, `events: Json<Vec<String>>`, `#[serde(skip)] secret: Encrypted<String>`, `enabled: bool`, `failure_count: i64`, `created_at: Timestamp`, `updated_at: Timestamp`.
- `WebhookDelivery`: `id: u64`, `endpoint_id: u64`, `event: String`, `payload: serde_json::Value`, `status: WebhookDeliveryStatus`, `attempts: i64`, `response_status: Option<i64>`, `error: Option<String>`, `last_attempt_at: Option<Timestamp>`, `created_at: Timestamp`, `updated_at: Timestamp`.

Never pass a model directly to Inertia; handlers build the page JSON, so the secret and timestamps appear only where the page-props contract says.

### Page props

`teams/Webhooks`:

| Prop | Shape | Value |
| --- | --- | --- |
| `endpoints` | `[{ "id": number, "url": string, "events": string[], "enabled": boolean, "secret": string }]` | The team's endpoints ordered by `id`; `secret` is the decrypted plaintext. |
| `available_events` | `string[]` | `["member.removed"]` (the `EVENTS` order). |

`teams/WebhookEdit`:

| Prop | Shape | Value |
| --- | --- | --- |
| `endpoint` | `{ "id": number, "url": string, "events": string[], "enabled": boolean }` | The endpoint in the URL. |
| `available_events` | `string[]` | `["member.removed"]`. |

No other page props. Shared props from #37 and #18 are unchanged.

### Payload and signature

Every delivery body is compact JSON (`serde_json::to_string` of the delivery row's `payload`):

```json
{"id":123,"event":"member.removed","created_at":"2026-12-31T12:00:00Z","data":{"team_id":1,"user_id":2}}
```

`id` is the `webhook_deliveries.id`; `event` is `member.removed` or `webhook.test`; `created_at` is the dispatch time in RFC 3339 UTC; `data` is `{ "team_id", "user_id" }` for `member.removed` and `{ "team_id", "endpoint_id" }` for `webhook.test`.

Each attempt sends HTTP POST to the endpoint URL through `app::safe_http::post` with these headers:

| Header | Value |
| --- | --- |
| `Content-Type` | `application/json` |
| `X-Webhook-Id` | decimal delivery ID |
| `X-Webhook-Event` | event name (`member.removed` or `webhook.test`) |
| `X-Webhook-Timestamp` | Unix seconds of `laravel::now()` for that attempt, decimal |
| `X-Webhook-Signature` | `sha256=` followed by lowercase hex HMAC-SHA256 of the byte string `<timestamp>.<raw body>` with the endpoint's plaintext secret UTF-8 bytes as the key |

A response status in `200..=299` is success. Any other response, any `SafeHttpError` (including `RedirectRefused`, `BlockedAddress`, `Timeout`, `Connection`, `TooLarge`, `HttpsRequired`, `SchemeNotAllowed`, `InvalidUrl`, `Unresolved`), and a disabled endpoint are failures. `safe_http::post` has signature `pub async fn post(url: &str, body: &[u8], headers: &[(&str, &str)]) -> Result<SafeResponse, SafeHttpError>`; it sets `Content-Type: application/json` and applies all `get` rules (scheme, production HTTPS, one-time lookup, blocked ranges, no redirects, whole-call timeout, response size limit).

### Delivery job, retries, log and turn-off

| Item | Contract |
| --- | --- |
| Job | `app::jobs::DeliverWebhook { delivery_id: u64 }`, `#[job(tries = 3)]`, registered by module discovery. |
| Attempt count | `attempt.number()` is the framework 1-based attempt number. Each send attempt adds 1 to `webhook_deliveries.attempts`. |
| Success | Status `succeeded`, `response_status = Some(status)`, `error = None`, `last_attempt_at = now`; endpoint `failure_count = 0`; no release. |
| Non-2xx response | Status `failed`, `response_status = Some(status)`, `error = None`, `last_attempt_at = now`; endpoint `failure_count += 1`. |
| Safe HTTP error | Status `failed`, `response_status = None`, `error = Some(error.to_string())` (the `SafeHttpError` display text), `last_attempt_at = now`; endpoint `failure_count += 1`. |
| Retry release | Failed attempt 1: `attempt.release(10.seconds())`. Failed attempt 2: `attempt.release(60.seconds())`. No release on attempt 3, or when the endpoint reaches the failure threshold. The job always returns `Ok(())` after recording a failure (so a sync dispatch and an event action do not fail). |
| Disabled endpoint | Before sending, if `enabled = false`: no request; delivery status `failed`, `error = Some(lang::get!("The webhook endpoint is disabled."))`, `last_attempt_at = now`, `attempts` unchanged; endpoint `failure_count` unchanged; no release; no email. |
| Missing endpoint | If the endpoint or delivery row is missing (deleted or cascaded), no request and no write; return `Ok(())`. |
| Duplicate run | If the delivery is already `succeeded`, no request and no write; return `Ok(())`. |
| Failure threshold | `MAX_CONSECUTIVE_FAILURES = 3` consecutive failed attempts. Increment `failure_count` atomically per failed send attempt; when the new value is at least 3, set `enabled = false` and run the once-a-day owner email. |
| Once-a-day email | Claim `LifecycleEmail::claim(Scope::Team(team.id), "webhook_disabled", period)` where `period` is the UTC date `YYYY-MM-DD` of `laravel::now()`. If `true`, queue `WebhookDisabled` to every `owner` of the team (not members), each through `queue_if_allowed(..., NotificationKind::Always, ...)` and `mail::to(&owner)` (owner locale); if `false`, no email. Multiple endpoints of the same team disabled on one UTC day share the claim. |
| Manual update | Saving `enabled = true` sets `failure_count = 0`; saving `enabled = false` sends no email and leaves `failure_count`. |
| Safe log privacy | `error` never contains the endpoint URL, host, IP address, secret or header values. |

### Message codes and text keys

No new API message code in `src/http/codes.rs` and no API queue/route. The new texts are:

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Use |
| --- | --- | --- |
| `Webhooks` | Webhooks | new; page title/head title of `teams/Webhooks`, team menu link |
| `Add webhook` | Add webhook | new; add section heading and submit button |
| `URL` | URL | new; label of the URL field on both pages |
| `Events` | Events | new; legend of the event checkbox group |
| `Enabled` | Enabled | new; checkbox label and endpoint status |
| `Disabled` | Disabled | new; endpoint status on the list |
| `Signing secret` | Signing secret | new; label before the secret value |
| `Edit` | Edit | new; link to the edit page |
| `Edit webhook` | Edit webhook | new; page title/head title of `teams/WebhookEdit` |
| `Send test` | Send test | new; test button |
| `Delete` | Delete | new; delete button |
| `Save` | Save | existing; edit page submit button |

Event names (`member.removed`, `webhook.test`) are data from props or constants and are not translation keys.

#### Server texts (`lang::get!`, validation and mail; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `The webhook endpoint has been created.` | The webhook endpoint has been created. | new; create `status` |
| `The webhook endpoint has been saved.` | The webhook endpoint has been saved. | new; update `status` |
| `The webhook endpoint has been deleted.` | The webhook endpoint has been deleted. | new; delete `status` |
| `A test webhook has been queued.` | A test webhook has been queued. | new; test `status` |
| `Choose at least one event.` | Choose at least one event. | new; empty `events` error |
| `The selected events is invalid.` | The selected events is invalid. | new; unknown `events` error |
| `The url field is required.` | The url field is required. | framework `required` message for `url` |
| `The url field must be a valid URL.` | The url field must be a valid URL. | framework `url` message for `url` |
| `The url field must not be greater than 2048 characters.` | The url field must not be greater than 2048 characters. | framework `max_length` message for `url` |
| `The webhook endpoint is disabled.` | The webhook endpoint is disabled. | new; delivery `error` when the endpoint is disabled |
| `The delivery could not be queued.` | The delivery could not be queued. | new; delivery `error` when job dispatch fails |
| `A webhook endpoint was turned off` | A webhook endpoint was turned off | new; `WebhookDisabled` mail subject |
| `Webhook endpoint turned off` | Webhook endpoint turned off | new; email heading |
| `A webhook endpoint for :team stopped working after repeated failures and was turned off.` | A webhook endpoint for :team stopped working after repeated failures and was turned off. | new; email paragraph, passed `team` |
| `Open webhooks` | Open webhooks | new; email button |

`SafeHttpError` display texts are existing English constants in `src/safe_http.rs`; they are stored as `error` values and are not new translation calls.

### Written verification steps (`README.md`, `## Webhook signature verification`)

The README section must state, in this order:

1. Keep the endpoint's signing secret from the `Signing secret` display on the team's Webhooks page. Use the whole displayed string, including the `whsec_` prefix, as UTF-8 key bytes.
2. Read the raw request body bytes. Do not parse and re-serialize the JSON before verifying.
3. Read `X-Webhook-Timestamp` as decimal Unix seconds. Reject the request when it differs from the receiver's current Unix time by more than 300 seconds.
4. Build the signed bytes `timestamp + "." + body` (the ASCII timestamp header text, one dot, then the exact body bytes).
5. Compute HMAC-SHA256 over those bytes with the secret and encode it as 64 lowercase hex characters. The expected header is `sha256=` followed by that hex string.
6. Compare the expected header with `X-Webhook-Signature` using a constant-time comparison. Accept only an exact match; reject otherwise.
7. Use `X-Webhook-Id` as the idempotency key to process each delivery once. `X-Webhook-Event` names the event.

Include a Node.js example that implements these steps with `node:crypto` (`createHmac` and `timingSafeEqual`) and reads the raw body.

## Test plan

Add `tests/webhooks.rs` (top-level, auto-discovered) for the functional tests and `e2e/webhooks.spec.ts` for the browser tests; extend `tests/translations.rs`. Use factory users and teams, real HTTP requests and database writes, `client::fake()` for every delivery, `queue::fake()` when a test inspects the queued job, `mail::fake()` for the owner email, and `app.travel` for the once-a-day rule. For job attempts use `app.job(DeliverWebhook { delivery_id }).attempt(n).await` and assert `assert_released_after`, `assert_succeeded` or `assert_failed` as applicable. Never assume ID 1.

Existing browser tests that assert the team-menu order and keyboard order must add the new `Webhooks` item: update `e2e/team-settings.spec.ts` to `['Members', 'Webhooks', 'Team settings', 'Create team']` for an owner and `['Members', 'Webhooks', 'Create team']` for a member, and add `Webhooks` between `Members` and `Team settings` in the keyboard step; keep the other checks. Update any menu assertion in `e2e/team-members.spec.ts` only if it fails because of the new item.

The browser test file uses its own isolated database and app server as `e2e/team-settings.spec.ts` does (`createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `dropDatabase`, `migrate --force`, `startAppServer` with `QUEUE_CONNECTION=sync` and `SAFE_HTTP_ALLOW_PRIVATE=true`, one `createAccount`, SQL fixtures for a second member and another team, and `dropDatabase` in `finally`). It starts a local Node HTTP receiver on `127.0.0.1` with a mutable response status and recorded requests; the receiver verifies the signature with the documented steps using Node `crypto`. Use the Mailpit mailbox helper for the `WebhookDisabled` owner email.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/webhooks.rs`: `a_team_member_opens_the_webhooks_page` — 200, Inertia `teams/Webhooks`, head title, `endpoints: []`, `available_events: ["member.removed"]`; no own props beyond these. | `e2e/webhooks.spec.ts` US1: open `Webhooks` from the team menu, assert title, heading, `URL` field, `Events` checkbox `member.removed` checked, `Enabled` checked, `Add webhook`; check `expectFitsEachScreen`. | None |
| US1.2 | `tests/webhooks.rs`: `an_endpoint_is_created_with_an_encrypted_secret` — POST, 302, status, page props, row fields, ciphertext differs and model decrypts to plaintext; extra `secret`/`id`/`team_id`/`failure_count` fields ignored. | In US1, fill the receiver URL, check `member.removed` and `Enabled`, click `Add webhook`; assert toast, URL, checked boxes, `Signing secret` starts `whsec_`; query DB for `team_id`, `events`, `enabled`, encrypted `secret <> 'whsec_...'`. | None |
| US1.3 | `tests/webhooks.rs`: `a_member_and_an_owner_can_add_and_change_endpoints` — Grace (`member`) GET 200 and POST creates; Ada (`owner`) update works. | In US1, sign in as SQL member Grace and assert she sees the page and endpoint; functional covers create as member. | None |
| US1.4 | `tests/webhooks.rs`: `an_endpoint_is_changed_without_changing_its_secret` — update URL and disabled, 302 status, row changed, secret and failure_count unchanged; edit page props. | In US1, click `Edit`, assert `/teams/{id}/webhooks/{endpoint}/edit`, title `Edit webhook`, field prefilled; change URL, uncheck `Enabled`, click `Save`; assert toast and list shows new URL and `Disabled`; edit page shows `Enabled` unchecked. | None |
| US1.5 | Covered by US1.4 edit page assertions and US1.1 page props. | In US1, assert the edit page element roles and keyboard order. | None |
| US1.6 | `tests/webhooks.rs`: `a_test_delivery_is_queued_even_for_a_disabled_endpoint` — `queue::fake`; POST test; 302 status; delivery row event `webhook.test`, `status = queued`, `attempts = 0`, exact payload fields; one `DeliverWebhook` pushed with the row ID. | In US1, click `Send test`; assert toast; receiver gets POST; assert `X-Webhook-Event: webhook.test`, payload `event`, `id`, `team_id`, `endpoint_id`, and DB delivery `queued` or `succeeded` after sync. | None |
| US1.7 | `tests/webhooks.rs`: `an_endpoint_is_deleted_with_its_deliveries` — seed a delivery; DELETE; 302 status; endpoint and deliveries gone; 404 for another user's endpoint. | In US1, add a second endpoint and click `Delete`; assert toast, row gone, list has one endpoint. | None |
| US1.8 | `tests/webhooks.rs`: `invalid_url_gives_the_exact_field_errors` — create and update with empty, `not-a-url`, `ftp://example.com/hook` and 2049-character URL; exact messages under `url`; no row added or changed. | In US1, submit `not-a-url` in the add form; assert `aria-invalid`, accessible description, visible `The url field must be a valid URL.`, and no endpoint added. | None |
| US1.9 | `tests/webhooks.rs`: `invalid_events_give_the_exact_field_errors` — create and update with no events and `member.created`; exact messages under `events`; no row added or changed. | In US1, uncheck `member.removed` and submit (after making the fieldset validation reachable by form), assert `Choose at least one event.` and no endpoint added. | None |
| US1.10 | `tests/webhooks.rs`: `a_user_of_another_team_gets_404_on_every_webhook_route` — outsider GET/POST/edit/update/delete/test → 404 `Error`/`error.status` 404; member of `Acme` using an endpoint of another team → 404; unknown and non-numeric IDs → 404; rows unchanged. | In US1, create another account/team via SQL, open `/teams/{otherTeam}/webhooks` as Ada and assert `404`/`Not Found`; an endpoint ID of the other team via edit URL also shows 404. | None |
| US1.11 | `tests/webhooks.rs`: `guests_and_unverified_users_are_redirected_from_webhook_routes` — each route redirects to `/login` or `/verify-email`; no row changes. | None: covered by the existing auth and verification browser tests of the signed-in group; functional covers this route group. | None |
| US2.1 | `tests/webhooks.rs`: `member_removed_delivers_a_signed_post_to_a_subscribed_endpoint` — create endpoint, `client::fake()` 200, remove Grace; assert delivery row and exact POST headers/body/signature and endpoint failure_count 0. Compute the expected signature in the test from the captured `request.body()` and `X-Webhook-Timestamp` with `hmac`/`sha2`. | `e2e/webhooks.spec.ts` US2: insert and verify member Grace via SQL fixture, open `/teams/{id}/members`, click Grace's `Remove`; receiver gets `member.removed`; verify the signature with Node `crypto` using the documented steps and assert payload `team_id`/`user_id`. | None |
| US2.2 | Covered by the signature assertion of US2.1; also assert `README.md` contains the section `## Webhook signature verification` with the header names, the `timestamp + "." + body` rule, the 7 ordered steps and the Node.js example, and assert no separate docs file is created. | In US2, the Node receiver accepts the valid request and rejects the same request after changing one body byte (constant-time compare). Assert the receiver's computed signature equals `X-Webhook-Signature`. | None |
| US2.3 | `tests/webhooks.rs`: `only_enabled_subscribed_endpoints_of_the_event_team_get_deliveries` — enabled Acme subscriber gets one row/job; disabled Acme, other-team enabled and non-subscribed endpoints get none. | In US1/US2, after unchecking `Enabled` and saving, remove another member or send test and assert the disabled endpoint gets no receiver request. | None |
| US2.4 | `tests/webhooks.rs`: `a_delivery_uses_safe_http_and_fails_for_a_blocked_url_or_redirect` — blocked `http://169.254.169.254/latest/meta-data/` with `SAFE_HTTP_ALLOW_PRIVATE=false` gives failed row, attempts 1, `response_status: null`, `error: "The URL is not allowed."`, fake nothing sent; fake 302 gives `error: "The URL redirected, and redirects are not followed."`; `SAFE_HTTP_TIMEOUT`/size limit behavior follows `safe_http`. | In US1, use the receiver URL (local) with `SAFE_HTTP_ALLOW_PRIVATE=true`; the POST proves the safe client path is used. Functional covers blocked and redirect. | None |
| US2.5 | `tests/webhooks.rs`: `a_deleted_or_disabled_endpoint_stops_a_delivery` — delete endpoint then run job → no row/request; set enabled false then run job → row failed with exact disabled error, attempts unchanged, last_attempt_at set, failure_count unchanged, no request, no email, no release. | In US1/US4, after disabling an endpoint, click `Send test`; assert no receiver request and delivery row failed with `The webhook endpoint is disabled.`. | None |
| US3.1 | Covered by US2.1 success assertions (`attempts = 1`, `succeeded`, `200`, `failure_count = 0`). | In US1, after `Send test` with receiver 200, query DB delivery `succeeded`, attempts 1, response_status 200, failure_count 0. | None |
| US3.2 | `tests/webhooks.rs`: `a_failed_first_attempt_is_released_after_ten_seconds` — fake 500; `app.job(...).attempt(1)`; assert released after 10 seconds, row `failed` attempts 1 response 500 error null last_attempt_at set, failure_count 1, enabled true, no mail queued. | In US3 browser step, set receiver 500, click `Send test`; assert toast, DB row failed response 500, endpoint enabled, failure_count 1. | None |
| US3.3 | `tests/webhooks.rs`: `the_second_failure_waits_sixty_seconds_and_a_success_resets` — fake sequence 500 then 500: attempt 1 release 10s, attempt 2 release 60s, failure_count 2; then fake 200 attempt 2 path succeeds with attempts 2, failure_count 0; also attempt 3 success after two failures resets. | In US3, set receiver 500 for a second test (failure_count 2), then 200 and send a test; assert `failure_count = 0`. | None |
| US3.4 | `tests/webhooks.rs`: `a_safe_http_error_is_logged_without_a_response_status` — `client::failed_connection()`; failed row attempts +1, `response_status: null`, `error: "The request could not be sent."`, release 10s on attempt 1. | None: the error path is covered functionally with the fake. | None |
| US3.5 | `tests/webhooks.rs`: `a_succeeded_delivery_is_not_sent_again` — run job again after success; `client::fake()` recorded no new request and row fields unchanged. | None: covered by the functional job test. | None |
| US3.6 | Covered by US4.1 third-attempt assertion (no release, threshold applies). | In US4, the third failed `Send test` leaves the endpoint disabled. | None |
| US4.1 | `tests/webhooks.rs`: `three_failed_attempts_turn_the_endpoint_off_and_email_the_owners` — Ada and Bea owners, Grace member; fake 500; attempts 1 and 2 release 10s/60s, attempt 3 no release; endpoint `enabled = false`, `failure_count = 3`; delivery failed attempts 3; `mail::fake()` asserts queued `WebhookDisabled` to Ada and Bea with exact fields/locale and none to Grace; render/assert email subject, heading, paragraph and button URL start `APP_URL` + `/teams/{team}/webhooks`. | `e2e/webhooks.spec.ts` US4: set receiver 500, click `Send test` three times; assert endpoint shows `Disabled`, DB `enabled = false`, `failure_count = 3`, one owner email in Mailpit with subject `A webhook endpoint was turned off` and link `APP_URL/teams/{team}/webhooks`. | None |
| US4.2 | `tests/webhooks.rs`: `the_turn_off_email_is_at_most_once_a_team_day` — two endpoints of the same team reach 3 failures on one UTC day (only one `lifecycle_emails` row and one email per owner); `app.travel(1.days())` and a third endpoint reaches 3 failures → second email and second claim row with next date. | None: the once-a-day claim is a background rule; functional covers it with time travel. | None |
| US4.3 | `tests/webhooks.rs`: `a_success_resets_the_failure_count_before_the_threshold` — two failures then success resets to 0; one later failure gives 1, stays enabled, no email, releases 10s. | In US3, the success after failures shows `failure_count = 0`; covered through UI test sends. | None |
| US4.4 | `tests/webhooks.rs`: `manual_disable_sends_no_email_and_reenable_resets_failures` — set failure_count 2, POST update enabled false (no mail, count stays 2), POST update enabled true (count 0), next failed attempt gives 1 and no mail. | In US1/US3, turn off and back on in the edit page; assert no `WebhookDisabled` email in Mailpit and DB `failure_count = 0`. | None |
| US4.5 | Covered by US2.5 disabled endpoint job assertions. | Covered by US1/US4 disabled `Send test` assertion (no receiver request). | None |
| Translation | `tests/translations.rs`: `the_webhook_pages_messages_and_email_use_the_second_language` — German user opens both pages and sees `[de]` page texts; invalid URL and invalid events give translated validation messages; create/update/delete/test give translated `status`; `WebhookDisabled` email subject, heading, paragraph and button are translated. | None: browser runs in English and reads the English names. | None |

No unit tests are needed: every case is reachable by a functional test or a browser test. The existing `tests/unit/safe_http.rs` continues to cover `get`; `post` is exercised by the webhook functional tests above and by the same shared `safe_http` steps.

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build` and `npm run test:e2e` with PostgreSQL and Mailpit. The new browser test file must not use the shared Playwright database.

## Out of scope

- Slack and Discord destinations, destination types, host matching and chat message escaping (#31).
- More than the example event `member.removed`; an event picker with other app events.
- Showing the delivery log or a replay/resend-failed-delivery action in the UI; the log is the `webhook_deliveries` table. No delivery-history page, pagination or API.
- Secret rotation or regeneration, a user-entered secret, multiple signing secrets, and signature versioning.
- Receiving inbound webhooks (for example Creem in #21), API keys (#26), `/api/v1` (#27) or OpenAPI (#28).
- Any API route, API message code or envelope for webhooks.
- Following redirects, using a proxy, retrying a manually disabled endpoint, or retrying a delivery after the endpoint is turned off.
- New environment settings, new rate-limit buckets, new scheduled tasks, or a readiness check entry.
- Removing or changing the existing `get` behavior of `app::safe_http`, or its unit tests.
