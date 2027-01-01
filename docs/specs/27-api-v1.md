# #27 Add /api/v1 with API key sign-in, scopes and limits

## Goal

A program can call a versioned API with an API key from a team, without a cookie or a CSRF token. The key must have the route's scope, each key gets 60 requests a minute, and its last use is recorded at most once a minute. The first route, `GET /api/v1/team`, answers with the team of the key.

Depends on #7 (envelope, codes, limits rules) and #26 (`api_keys` table, `ApiKey`, `ApiKeyScope`, `actions::api_keys::hash_key`, `actions::api_keys::new_key`, `MAX_KEYS_PER_TEAM`), both in `master`.

## User stories

In the cases below, `Ada` is a user who owns `Acme` (`Team::factory().named("Acme").owner(&ada).create()`). A key is a row of `api_keys` with a plain key made by `actions::api_keys::new_key()`; its `key_hash` is `actions::api_keys::hash_key(&plain)` and the plain key is `sk_` followed by 64 letters and digits. A request sends `Authorization: Bearer <plain>`. The route is `GET /api/v1/team`.

### US1: As a program with an API key, I can read the team of my key

- Good cases:
  - US1.1: Ada's key for `Acme` has scope `read`. The program sends `GET /api/v1/team` with `Authorization: Bearer <plain>`, no cookie and no CSRF token. Result: HTTP 200, `Content-Type` is JSON, no `Set-Cookie` header, header `X-RateLimit-Limit: 60`, and the body is exactly `{"success":true,"message":"M_TEAM","data":{"id":<acme id>,"name":"Acme","personal":false}}`. The `api_keys` row has `last_used_at` set to the request time.
  - US1.2: Ada owns `Acme` and `Beta` and has `current_team_id = {beta}`. `Acme` has key `Acme key` made by Ada; `Beta` has key `Beta key` made by Ada. Result: `GET /api/v1/team` with `Acme key` returns `Acme` in `data` and the body does not contain `Beta` or its id; `GET /api/v1/team` with `Beta key` returns `Beta`; `GET /api/v1/team?team={beta}&team_id={beta}` with `Acme key` still returns `Acme`. The team comes from the key, not from the creator's current team or from the query string.
  - US1.3: Ada creates a key with `POST /teams/{acme}/api-keys` (`name=CI`, `scopes[]=read`) in the web UI and reads the plain key from the `api_key` flash. Result: `GET /api/v1/team` with that plain key as the bearer returns 200 with `Acme`; the key row has `last_used_at` not null.
- Bad cases:
  - US1.4: The request has no `Authorization` header, or `Authorization: Basic abc`, or `Authorization: Bearer`, or `Authorization: Bearer not-a-key`, or a key that was revoked (its `api_keys` row deleted by `DELETE /teams/{acme}/api-keys/{key}` or by SQL). Result: each is HTTP 401 with header `WWW-Authenticate: Bearer`, no `Set-Cookie` header, and body `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`; the `data` is absent; no `api_keys.last_used_at` changes. A revoked key is refused on the very next request.
  - US1.5: A signed-in user sends `GET /api/v1/team` with the session cookie from `POST /login` and no `Authorization` header. Result: HTTP 401, `WWW-Authenticate: Bearer`, body `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`; no redirect to `/login`. A guest without a cookie gets the same 401. A signed-in user sends `POST` to a route in the v1 group with the session cookie and no bearer, and a JSON body and no CSRF token. Result: HTTP 401 (not 419 and not a redirect), `WWW-Authenticate: Bearer`.

### US2: As a program, my key can only do what its scopes allow

- Good cases:
  - US2.1: A key of `Acme` with `scopes = ["read"]` or `scopes = ["read", "write"]` sends `GET /api/v1/team` with its bearer. Result: HTTP 200 with `Acme` as in US1.1.
  - US2.2: A route in the v1 group requires `write` (the test route `POST /api/v1/test/echo` below). A key with `scopes = ["write"]` or `scopes = ["read", "write"]` sends that POST with its bearer. Result: HTTP 200 with body `{"ok":true}`.
- Bad cases:
  - US2.3: A key of `Acme` with `scopes = ["write"]` (no `read`) sends `GET /api/v1/team` with its bearer. Result: HTTP 403 with body `{"success":false,"message":"E_API_KEY_SCOPE_MISSING","status":403}`; `data` is absent; no team name, id or `personal` is in the body; `last_used_at` still updates when it was stale.
  - US2.4: A key with `scopes = ["read"]` sends `POST /api/v1/test/echo` (which requires `write`) with its bearer. Result: HTTP 403 with body `{"success":false,"message":"E_API_KEY_SCOPE_MISSING","status":403}`; the handler does not run.

### US3: As a program, I can post without cookies, I have 60 requests a minute, and last use is recorded at most once a minute

- Good cases:
  - US3.1: A key of `Acme` with `scopes = ["write"]` sends `POST /api/v1/test/echo` with `Authorization: Bearer <plain>`, `Content-Type: application/json`, body `{"name":"x"}`, no cookie and no CSRF token. Result: HTTP 200, body `{"ok":true}`, no `Set-Cookie` header.
  - US3.2: Key `A` (of `Acme`) sends 60 `GET /api/v1/team` requests in a row, then a 61st request. Result: the first 60 are HTTP 200; the 61st is HTTP 429 with body `{"success":false,"message":"E_TOO_MANY_REQUESTS","status":429}` and a `Retry-After` header. Key `B` (also of `Acme`, made by Ada, sent from the same client address in the same minute) sends `GET /api/v1/team`. Result: HTTP 200. After `app.travel(1.minutes())`, key `A` sends `GET /api/v1/team`. Result: HTTP 200.
  - US3.3: With the clock frozen to a second, key `A` has `last_used_at = NULL`. Result after a valid `GET /api/v1/team`: `last_used_at = {the frozen time}`. `app.travel(30.seconds())`, then a valid request: `last_used_at` is unchanged. `app.travel(31.seconds())` (61 seconds after the first request), then a valid request: `last_used_at = {the new now}`. Key `B` stays `NULL`.
- Bad cases:
  - US3.4: 61 seconds after key `A`'s last use, a request with `Authorization: Bearer not-a-key` is sent, and then a valid request by key `A` is sent. Result: the bad request is HTTP 401 and leaves `last_used_at` unchanged; the valid request updates `last_used_at` to the new now.

## Packages

### Requirements

1. Bearer authentication for the application's own team-owned `api_keys` table: read `Authorization: Bearer`, hash the value, find the key and its team, attach them to the request, and answer a missing, malformed, unknown or revoked key with 401 and `WWW-Authenticate: Bearer`.
2. A middleware that refuses a key without a required route scope with 403 and the application's envelope code `E_API_KEY_SCOPE_MISSING`.
3. A rate limit of 60 requests a minute per key, counted by key id, with the application's envelope code `E_TOO_MANY_REQUESTS` on 429.
4. Recording `api_keys.last_used_at` at most once a minute.
5. A stateless `/api/v1` route group (no session, no encrypted cookies, no CSRF check), with `GET /api/v1/team` returning the key's team in the application's `Envelope`.

### Search and candidates

Looked in the installed `laravel-rust` 0.7.0 docs (`authentication.md` "Stateless authentication", `api-authentication.md`, `middleware.md`, `rate-limiting.md`, `routing.md`, `requests.md`, `errors.md`, `testing.md`), `Cargo.toml`, `package.json`, `packages/` (only `laravel-creem`), `src/models/`, `src/http/`, and crates.io (`cargo search "laravel request guard"`, `cargo search "laravel api key"`; the #26 search also found `api_key`).

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 (`RequestGuard`, `Authenticate::via`, request extensions, `Throttle::by` in a `#[middleware]`, `routing.routes` stateless route files, error headers) | 1 met (guard, challenge header, extensions), 2 partly (`RequireScopes` works only for framework personal-access-token scopes, not the app's team-owned keys, so the app middleware that returns the envelope code is small), 3 met (`Throttle` per key), 4 not met (the framework's update belongs to `PersonalAccessToken`; the app's guard writes `api_keys.last_used_at` with a 5-line conditional update), 5 met (`routing.routes` plus the app's `Envelope`) | Already installed. The framework's own token store is user-owned and does not use `api_keys`. |
| [`laravel-sanctum`](https://crates.io/crates/laravel-sanctum) 0.7.0 | Not met: ports Laravel Sanctum personal access tokens and SPA cookie auth; the tokens are user-owned in its own table, not team-owned `api_keys` with `created_by`; its scope middleware does not answer `E_API_KEY_SCOPE_MISSING` in the envelope; it ignores the keys that #26 creates. | MIT, supports `laravel-rust` 0.7, released 2026. Using it means a second token store and rewriting #26's table and handlers, leaving well over 20% of the issue. Ineligible. |
| [`crenspire-apitoken`](https://crates.io/crates/crenspire-apitoken) 0.2.0 | Not met: personal access tokens in its own hashed table; not team-owned, no envelope code. | Same gap as above. More than 20% remains. Ineligible. |
| [`api_key`](https://crates.io/crates/api_key) 0.1.0 | Not met: random key strings only; no table, lookup, team, scopes or middleware. | Already rejected in #26. Ineligible. |
| Application code and existing shadcn/ui | The app already has `ApiKey`, `ApiKeyScope`, `hash_key`, `new_key`, `Envelope`, `codes`, `codes::ALL`, `limits.rs` conventions, `#[middleware]` patterns and the testing helpers. | The guard, two small middlewares, the limit helper, the handler, the route group and the tests are application code. No new npm package or shadcn/ui part: there is no screen part in this issue. |

Share of work that we must write: about 85% of the issue is application-specific code (the guard against `api_keys`, scope enforcement with the app's code, per-key limit, `last_used_at` rule, the v1 route group and handler, tests); no candidate supplies it. **Decision: build the feature with the installed framework and the existing application parts. Add no package.** Framework version: installed `laravel-rust` 0.7.0 (the version of #26 and #41).

## Backend tasks

- [ ] In `src/http/codes.rs`, add `M_TEAM => "This is the team of the API key."` to the `M_*` list and `E_API_KEY_SCOPE_MISSING => "This API key does not have permission to do this."` to the `E_*` list. Do not change any other code or text.
- [ ] Add `src/http/guards.rs` and `pub mod guards;` in `src/http/mod.rs`:
  - `#[singleton] pub struct ApiKeyGuard;` (import `laravel::container::singleton`), implementing `laravel::auth::RequestGuard` with `type User = User`.
  - `async fn user(&self, request: &mut Request) -> laravel::Result<Option<User>>`:
    1. `let Some(plain) = request.bearer_token() else { return Err(challenge()); };`
    2. `let hash = crate::actions::api_keys::hash_key(plain);`
    3. Find the key: `ApiKey::query().filter(ApiKey::key_hash.eq(&hash)).first().await?` (or `ApiKey::first_where(ApiKey::key_hash.eq(&hash))`). `None` → `Err(challenge())`.
    4. Find the team `Team::find(key.team_id).await?` and the creator `User::find(key.created_by).await?`. Either `None` → `Err(challenge())`. These rows exist for a valid key because both foreign keys cascade on delete; the checks are defensive.
    5. Update last use with one conditional statement: `let clock = laravel::now(); let now = clock.timestamp(); let cutoff = clock.minus(1.minutes()).timestamp();` then `update!(ApiKey::query().filter(ApiKey::id.eq(key.id)).filter(col("last_used_at").is_null() | col("last_used_at").le(cutoff)) { last_used_at: Some(now) }).await?;`. If rows changed is 1, set `key.last_used_at = Some(now);`. Never write when the stored `last_used_at` is newer than `now - 1 minute`. Read the time only with `laravel::now()`, never with `ZonedDateTime::now()` or `SystemTime::now()`.
    6. `request.extensions_mut().insert(key);` and `request.extensions_mut().insert(team);`; return `Ok(Some(user))`.
  - `fn challenge() -> laravel::Error { laravel::abort(401).with_header("WWW-Authenticate", "Bearer") }`. Use it for every rejected or missing key so the 401 always carries the header; never return `Ok(None)`.
  - `ApiKeyGuard` is resolved from the container by `Authenticate::via` through `#[singleton]`; do not register it again in `src/app.rs`.
- [ ] In `src/http/limits.rs`, add `pub fn api_key(key_id: u64) -> Throttle { Throttle::per_minute(60).bucket("api-v1").by(format!("api-key:{key_id}")) }`. All v1 routes share this one counter per key id, so a key's count is shared between routes and separate from every other key, user and client address. Do not write a `Throttle` or `Limit` in another file.
- [ ] Add `src/http/middleware/api_key.rs` and `pub mod api_key;` in `src/http/middleware/mod.rs`, with two `#[middleware]` functions:
  - `pub async fn throttle(request: Request, next: Next) -> laravel::Result<Response>`: read the key from the request with `request.extension::<ApiKey>().or_abort(500)?`, then `limits::api_key(key.id).handle(request, next).await` with `use laravel::http::Middleware;`.
  - `pub async fn requires(request: Request, next: Next, scope: ApiKeyScope) -> laravel::Result<Response>`: read the key the same way; if `!key.scopes.iter().any(|held| *held == scope)` return `Err(envelope::fail(403, codes::E_API_KEY_SCOPE_MISSING))`; otherwise `next.run(request).await`. `ApiKeyScope` is `Clone + Copy`, so it is a valid middleware parameter.
  - Both middlewares run after `Authenticate::via::<ApiKeyGuard>()`, so the extensions are present; a missing extension is a 500, not a 401.
- [ ] Add `src/http/handlers/api_v1/mod.rs` (`pub mod team;`), `src/http/handlers/api_v1/team.rs`, and `pub mod api_v1;` in `src/http/handlers/mod.rs`:
  - `pub async fn show(request: Request) -> laravel::Result<Envelope<Value>>`: `let team = request.extension::<Team>().or_abort(500)?;` and return `Ok(Envelope::ok(codes::M_TEAM, json!({ "id": team.id, "name": &team.name, "personal": team.personal })))`. Do not use the creator's current team, membership, role or a query or body value to choose the team. Expose no `key_hash`, `created_by`, timestamps or relation.
- [ ] Add `src/routes/api_v1.rs` and `pub mod api_v1;` in `src/routes/mod.rs`:
  - `pub fn group(route: &mut Router, routes: impl FnOnce(&mut Router))`: `route.prefix("/api/v1").middleware(Authenticate::via::<ApiKeyGuard>()).middleware(add_log_context).middleware(localize).middleware(api_key::throttle).group(routes);`. This is the one definition of the v1 middleware stack; tests use it to add a POST route with the same stack.
  - `pub fn routes(route: &mut Router)`: `group(route, |route| { route.get("/team", api_v1::team::show).middleware(api_key::requires(ApiKeyScope::Read)); });`.
  - The group has no `EncryptCookies`, no `StartSession`, no `PreventRequestForgery`, no `limits::signed_in()`, no `RequireVerifiedEmail` and no `team::member`.
- [ ] In `src/app.rs`, add `.routes(routes::api_v1::routes)` in `with_routing`, beside `.routes(routes::health::routes)`. Do not change `web`, `api` or the `api` middleware group.
- [ ] Do not change `src/lang.rs` (`PAGE_TEXTS`), `lang/`, `tests/api_keys.rs`, `tests/team_settings.rs` or any migration.

## Frontend tasks

None. This issue adds an API for programs and changes no page, component, prop, text key or stylesheet. The `Last used :date` row of the team settings page from #26 already shows the value that this issue starts to update. Do not change anything under `resources/`.

## Contract

### Routes

The v1 group is registered with `routing.routes` (no middleware group), prefix `/api/v1`, and the middleware stack of `routes::api_v1::group` in this order: `Authenticate::via::<ApiKeyGuard>()`, `add_log_context`, `localize`, `api_key::throttle`, then the route's own `api_key::requires(scope)`. No session, no cookie encryption and no CSRF check run.

| Method and path | Handler | Scope | Result |
| --- | --- | --- | --- |
| `GET /api/v1/team` | `api_v1::team::show` | `ApiKeyScope::Read` | Valid key with `read` and under the limit: 200, `Content-Type: application/json`, body `{"success":true,"message":"M_TEAM","data":{"id":<u64>,"name":"<team name>","personal":<bool>}}`, header `X-RateLimit-Limit: 60` and `X-RateLimit-Remaining: <n>`, no `Set-Cookie`. Missing, malformed, unknown or revoked key: 401 with `WWW-Authenticate: Bearer` and body `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`. Valid key without `read`: 403 with `{"success":false,"message":"E_API_KEY_SCOPE_MISSING","status":403}`. Valid key over 60 a minute: 429 with `{"success":false,"message":"E_TOO_MANY_REQUESTS","status":429}` and `Retry-After`. |

There is no `/api/v1` route that takes a team id. The test route `POST /api/v1/test/echo` is added only by the tests through `routes::api_v1::group`, with `api_key::requires(ApiKeyScope::Write)`; it returns `{"ok":true}` with 200.

### Request fields, validation, page props and text keys

| Item | Contract |
| --- | --- |
| Request fields of `GET /api/v1/team` | None. It reads no body and no query or path parameter (query parameters such as `team` or `team_id` are ignored), and has no validation rules. |
| Request fields of the test route `POST /api/v1/test/echo` | `{"name":"x"}` JSON body, read by the test handler only; the route does not validate it and succeeds with any JSON object. |
| Page props | None; the issue adds no Inertia page. |
| Page text keys (`PAGE_TEXTS` and `t()`) | None. |
| Server text keys (`lang::get!`) | None. |
| Code texts | Only the two entries in the "Message codes" table, in `src/http/codes.rs`. |

### Authentication of a v1 request

| Item | Contract |
| --- | --- |
| Header | `Authorization: Bearer <plain key>`. Parsed with `request.bearer_token()`. A missing header, another scheme, or an empty value is a 401 challenge. A session cookie is ignored. |
| Lookup | `actions::api_keys::hash_key(plain)` gives the lowercase hex SHA-256; find the `api_keys` row whose `key_hash` equals it. No row → 401 challenge. Revocation deletes the row (#26), so a revoked key is a 401 on the next request, with no cache in between. |
| Team | `api_keys.team_id` of the found row. The guard loads that `Team` and inserts it into the request extensions together with the `ApiKey` row. The handler returns the team from the extension. The creator's `current_team_id`, roles, membership and the request's query or body never choose the team. |
| Authenticated user | The guard's `RequestGuard::User` is `User`, the row's `created_by`. `Authenticated<User>` resolves to the creator. A v1 handler must not use the creator's team role to authorize; authorization uses the key's scopes and team. |
| Request extensions | `ApiKey` (the row, with `last_used_at` updated if it changed) and `Team` (the key's team). Later middleware and the handler read them with `request.extension::<T>()`. |
| Challenge | Every 401 from the v1 group has `WWW-Authenticate: Bearer` and the envelope `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`. No `Set-Cookie` header is added. |
| Session | `StartSession`, `EncryptCookies` and `PreventRequestForgery` are absent. A session cookie alone gives 401, also for a POST with a JSON body and no CSRF token (not 419 and not a redirect). |

### Scopes

| Item | Contract |
| --- | --- |
| Definition | `ApiKeyScope::ALL` in `src/models/api_key.rs`: `read`, `write` (from #26). No second list. |
| Route scope | `GET /api/v1/team` requires `ApiKeyScope::Read`. `write` does not imply `read`. A key with `["read"]` or `["read", "write"]` passes; a key with `["write"]` gets 403. A route that requires `write` accepts `["write"]` and `["read", "write"]` and refuses `["read"]`. |
| Failure | `envelope::fail(403, codes::E_API_KEY_SCOPE_MISSING)` → HTTP 403, `{"success":false,"message":"E_API_KEY_SCOPE_MISSING","status":403}`, no `data`, no `WWW-Authenticate` header. The handler does not run. |
| Order | Authentication → last-use update → per-key limit → scope check → handler. A 403 from the scope check has counted against the key's limit and has updated `last_used_at` when it was stale. |

### Rate limit

| Item | Contract |
| --- | --- |
| Limit | 60 requests per minute per key id (`limits::api_key(key_id)`, `Throttle::per_minute(60).bucket("api-v1").by(format!("api-key:{key_id}"))`). |
| Counting | One counter per `api_keys.id`, shared by all v1 routes. A different key has its own counter, even with the same creator, team or client address. The creator's user id and the client IP do not choose the counter. |
| Refill | Framework token bucket: a request that is allowed gains roughly 1 token per second; after 60 immediate requests the 61st is 429; after 1 minute a full allowance is back. |
| Responses | Allowed responses carry `X-RateLimit-Limit: 60` and `X-RateLimit-Remaining`. A refused request returns HTTP 429, `{"success":false,"message":"E_TOO_MANY_REQUESTS","status":429}`, and `Retry-After`. A 401 from authentication never counts and has no rate limit headers. |

### Last use

| Item | Contract |
| --- | --- |
| Rule | `api_keys.last_used_at` is set to the request time when it is `NULL` or at most `now - 1 minute`; otherwise it is not written. It is written with one conditional `UPDATE ... WHERE id = ? AND (last_used_at IS NULL OR last_used_at <= ?)`. |
| Who | Only a request that the guard authenticates (found key, existing team and creator). A 401 never changes any row, and never touches another key's `last_used_at`. |

### Message codes

| Code | Text | Use |
| --- | --- | --- |
| `M_TEAM` | This is the team of the API key. | New; `message` of `GET /api/v1/team` 200. |
| `E_API_KEY_SCOPE_MISSING` | This API key does not have permission to do this. | New; `message` of the scope middleware 403. |
| `E_UNAUTHENTICATED` | (existing) | 401 of the v1 group. |
| `E_TOO_MANY_REQUESTS` | (existing) | 429 of the v1 group. |

`codes::ALL` in `src/http/codes.rs` is the one list. The `codes` shared prop on pages gets both new entries through `code_texts()` with no frontend change.

### Files and names that the backend and the tester share

| Item | Exact place |
| --- | --- |
| Route group | `app::routes::api_v1::{group, routes}` |
| Handler | `app::http::handlers::api_v1::team::show` |
| Guard | `app::http::guards::ApiKeyGuard` (singleton, `RequestGuard<User = User>`) |
| Middleware | `app::http::middleware::api_key::{throttle, requires}` |
| Limit helper | `app::http::limits::api_key(key_id: u64) -> Throttle` |
| Test route helper | `api_v1::group(route, |route| { route.post("/test/echo", echo).middleware(api_key::requires(ApiKeyScope::Write)); })` inside `routing.routes(...)` of a test app |
| Request extension types | `app::models::{ApiKey, Team}` |
| 401 header | `WWW-Authenticate: Bearer` |

### Text keys

No page text key and no server `lang::get!` text is new. `PAGE_TEXTS` in `src/lang.rs` does not change and no `lang/<code>.json` file is added. The only new English texts are the two code texts in `src/http/codes.rs`.

## Test plan

Add `tests/api_v1.rs`. Use factory users and teams (`User::factory().create()`, `Team::factory().named(..).owner(..).member(..)`), real database rows and HTTP requests, and never assume ID 1. Make a key with a helper that calls `actions::api_keys::new_key().await?`, inserts `create!(ApiKey { team_id, created_by, name: "CI", key_hash: &new.key_hash, scopes: &scopes_vec, last_used_at: None::<Timestamp> })` and returns `new.plain_text`; send it as `.header("authorization", format!("Bearer {plain}"))`. Read `api_keys` rows with `db::query!` and compare with `actions::api_keys::hash_key`. Never use `acting_as` on a v1 route: `Authenticate::via` skips the guard for `acting_as` and the route would answer 500 instead of testing the key. For the session-only case, log in through `POST /login` and send the session with `.with_cookies_from(&session)`.

Add a test app `with_v1_post()` in the same file: `app::testing::configure().with_routing(|routing, _| routing.routes(|route| api_v1::group(route, |route| { route.post("/test/echo", echo).middleware(api_key::requires(ApiKeyScope::Write)); }))).create()`, with `async fn echo() -> Json<Value> { Json(json!({ "ok": true })) }`. Its routes are `/api/v1/test/echo` with the same middleware stack as production. All other tests use the normal test app, whose `GET /api/v1/team` comes from `src/app.rs`.

In `tests/translations.rs`, add `the_api_key_codes_use_the_language` on the existing `with_german` app: open `/login` with `Accept-Language: de` and assert `codes["M_TEAM"] == "[de] This is the team of the API key."` and `codes["E_API_KEY_SCOPE_MISSING"] == "[de] This API key does not have permission to do this."`; with a German user's key of a team, `GET /api/v1/team` still answers `"message":"M_TEAM"` and a write-only key still answers `"message":"E_API_KEY_SCOPE_MISSING"` (codes are not translated in an API response). No language file is added.

No browser tests: this issue adds an API for programs and no page, form or screen; `e2e/` tests pages, and every user story is reached by the HTTP functional tests. No unit tests: every case is reached by a functional test.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/api_v1.rs::the_team_route_returns_the_team_of_the_key`: Ada owner of `Acme`, key with `["read"]`; `GET /api/v1/team` with the bearer → 200, `assert_exact_json` `{"success":true,"message":"M_TEAM","data":{"id":acme.id,"name":"Acme","personal":false}}`, `assert_header("x-ratelimit-limit", "60")`, `assert_header_missing("set-cookie")`; SQL row `last_used_at` is `Some`. | None (no page). | None |
| US1.2 | `tests/api_v1.rs::the_team_comes_from_the_key_not_from_the_creators_current_team`: Ada owner of `Acme` and `Beta`, `Ada.current_team_id = Some(beta.id)` (via `update!`), key `Acme key` with `["read"]` for `Acme` and key `Beta key` with `["read"]` for `Beta`; `Acme key` → `data.id == acme.id`, body does not contain `"Beta"`, `assert_json` exactly `Acme`; `Beta key` → `data.id == beta.id`; `GET /api/v1/team?team={beta.id}&team_id={beta.id}` with `Acme key` → `data.id == acme.id`. | None (no page). | None |
| US1.3 | `tests/api_v1.rs::a_key_created_in_team_settings_authenticates`: Ada `POST /teams/{acme}/api-keys` with `name=CI` and `scopes[]=read` via the web route; read the plain key from `assert_inertia().page().flash["api_key"]`; `GET /api/v1/team` with `Authorization: Bearer {plain}` → 200 with `Acme`; SQL row `last_used_at` is not null and the row's `key_hash == hash_key(&plain)`. | None (the page is #26 and its browser test exists). | None |
| US1.4 | `tests/api_v1.rs::a_missing_or_unknown_key_gets_a_bearer_challenge`: for each of no header, `authorization: Basic abc`, `authorization: Bearer`, `authorization: Bearer not-a-key`: `GET /api/v1/team` → `assert_unauthorized()`, `assert_header("www-authenticate", "Bearer")`, `assert_header_missing("set-cookie")`, `assert_exact_json({"success":false,"message":"E_UNAUTHENTICATED","status":401})`, `assert_json_missing_path("data")`; no `last_used_at` changes. `tests/api_v1.rs::a_revoked_key_is_rejected_at_once`: create key, `GET /api/v1/team` → 200; revoke it with `DELETE /teams/{acme}/api-keys/{key}` as Ada (`acting_as` is fine for this web route) → 302; `GET /api/v1/team` with the same bearer → 401 with `WWW-Authenticate: Bearer` and `E_UNAUTHENTICATED`; the old plain key is not in any column. | None (no page). | None |
| US1.5 | `tests/api_v1.rs::a_session_cookie_alone_gives_no_access` (normal test app): user with password `Secret123`; `let session = app.post("/login").form([("email", email), ("password", "Secret123")]).await;` `session.assert_redirect()`; `GET /api/v1/team` with `.with_cookies_from(&session)` and no bearer → 401, `WWW-Authenticate: Bearer`, `E_UNAUTHENTICATED`, `assert_header_missing("set-cookie")`; a guest `GET /api/v1/team` → the same 401 (not `assert_redirect`). `tests/api_v1.rs::a_session_cookie_alone_gives_no_access_to_a_post` (with `with_v1_post`): `POST /api/v1/test/echo` with `.with_cookies_from(&session)`, JSON body `{"name":"x"}`, no bearer → 401 (not 419), `WWW-Authenticate: Bearer`. | None (no page). | None |
| US2.1 | `tests/api_v1.rs::a_key_with_the_read_scope_reads_the_team`: keys of `Acme` with `["read"]` and with `["read","write"]`; each `GET /api/v1/team` → 200 with `Acme`. | None (no page). | None |
| US2.2 | `tests/api_v1.rs::a_key_with_the_write_scope_posts` (with `with_v1_post`): keys with `["write"]` and `["read","write"]`; each `POST /api/v1/test/echo` with `Content-Type: application/json`, body `{"name":"x"}` → 200, exact JSON `{"ok":true}`. | None (no page). | None |
| US2.3 | `tests/api_v1.rs::a_key_without_the_read_scope_cannot_read_the_team`: key of `Acme` with `["write"]`; `GET /api/v1/team` → `assert_forbidden()`, `assert_exact_json({"success":false,"message":"E_API_KEY_SCOPE_MISSING","status":403})`, `assert_json_missing_path("data")`, body does not contain `"Acme"`, no `WWW-Authenticate` header; the row's `last_used_at` is set (the guard ran). | None (no page). | None |
| US2.4 | `tests/api_v1.rs::a_key_without_the_write_scope_cannot_post` (with `with_v1_post`): key of `Acme` with `["read"]`; `POST /api/v1/test/echo` with a valid JSON body → `assert_forbidden()`, `assert_exact_json({"success":false,"message":"E_API_KEY_SCOPE_MISSING","status":403})`, body is not `{"ok":true}`. | None (no page). | None |
| US3.1 | `tests/api_v1.rs::a_post_route_in_the_v1_group_accepts_a_key_without_a_cookie_or_csrf_token` (with `with_v1_post`): key of `Acme` with `["write"]`; `POST /api/v1/test/echo` with `Authorization: Bearer {plain}`, `Content-Type: application/json`, body `{"name":"x"}`, no cookie, no CSRF token → 200, exact JSON `{"ok":true}`, `assert_header_missing("set-cookie")`, `assert_header("x-ratelimit-limit", "60")`; SQL row `last_used_at` is set. | None (no page). | None |
| US3.2 | `tests/api_v1.rs::a_key_is_limited_to_sixty_requests_a_minute`: keys `A` and `B` of `Acme`, both made by Ada, both with `["read"]`; 60 `GET /api/v1/team` with `A` → each 200; the 61st with `A` → `assert_status(429)`, exact JSON `{"success":false,"message":"E_TOO_MANY_REQUESTS","status":429}`, `assert_header_present("retry-after")`; `GET /api/v1/team` with `B` → 200; `app.travel(1.minutes())`; `GET /api/v1/team` with `A` → 200. | None (no page). | None |
| US3.3 | `tests/api_v1.rs::last_used_at_updates_at_most_once_a_minute`: `app.freeze_second()`; keys `A` and `B` of `Acme` with `["read"]`, `last_used_at = NULL`; `let first = laravel::now().timestamp();` `GET /api/v1/team` with `A` → 200; SQL `A.last_used_at == Some(first)`, `B.last_used_at == None`; `app.travel(30.seconds())`; `GET` with `A` → 200; `A.last_used_at == Some(first)`; `app.travel(31.seconds())`; `GET` with `A` → 200; `A.last_used_at == Some(laravel::now().timestamp())` and it is not `first`; `B.last_used_at == None`. | None (no page). | None |
| US3.4 | In `last_used_at_updates_at_most_once_a_minute` (same test), starting after US3.3's last update: `app.travel(61.seconds())` so the next update is due; `GET /api/v1/team` with `authorization: Bearer not-a-key` → 401; SQL `A.last_used_at` is still the previous value; then `GET /api/v1/team` with `A` → 200 and `A.last_used_at == Some(laravel::now().timestamp())`. | None (no page). | None |
| Codes text | `tests/translations.rs::the_api_key_codes_use_the_language`: `/login` with `Accept-Language: de` → `codes["M_TEAM"]` and `codes["E_API_KEY_SCOPE_MISSING"]` are `[de] ...`; a German user's key of a team `GET /api/v1/team` → body `"message":"M_TEAM"`; a write-only key → 403 body `"message":"E_API_KEY_SCOPE_MISSING"`. | None (the browser runs in English). | None |

## Out of scope

- OpenAPI documentation (#28), outbound HTTP (#29), webhooks (#30, #31).
- Any v1 route other than `GET /api/v1/team`; the POST route exists only in `tests/api_v1.rs`.
- Framework personal access tokens (`auth.tokens()`), the `personal_access_tokens` table, `RequireScopes`, `stateful_api`, and `EncryptCookies`/`StartSession`/`PreventRequestForgery` on v1 routes.
- Creating, listing or revoking keys (#26), the `api_keys` schema, the 10-key limit, `API_KEY_PREFIX`, and the team settings page.
- Per-team or per-plan API limits (#19, #23), usage counts (#23), exceeding-limit warnings (#24).
- A `WWW-Authenticate` header or `error="insufficient_scope"` details on the 403, and `Bearer error="invalid_token"` on the 401.
- Extending `add_log_context` or `localize` to stateless routes, or a new log context key for the key or team.
- A new shadcn/ui part, npm package, page, page text, `PAGE_TEXTS` entry, `lang/` file or frontend change.

## Decisions

1. **The authenticated user is the key's creator.** `RequestGuard::User = User`, the `users` row in `api_keys.created_by`; the guard attaches the `ApiKey` row and its `Team` to the request extensions. The team comes from the key (`api_keys.team_id`). A v1 handler does not authorize by the creator's role or `current_team_id`; it uses the key's scopes and team. This keeps `Authenticated<User>`, `add_log_context` and `localize` working unchanged.
2. **Every 401 in the v1 group has `WWW-Authenticate: Bearer`.** The guard returns `Err(laravel::abort(401).with_header("WWW-Authenticate", "Bearer"))` for a missing, malformed, unknown or revoked key, never `Ok(None)`. The 403 scope error has no `WWW-Authenticate` header.
3. **`GET /api/v1/team` requires the `read` scope.** `write` does not imply `read`. The response data is `{ "id", "name", "personal" }` of the key's team.
4. **The v1 group is a separate stateless route file.** `src/routes/api_v1.rs` is registered with `routing.routes`, with `Authenticate::via::<ApiKeyGuard>()`, `add_log_context`, `localize` and `api_key::throttle` in that order; each route adds `api_key::requires(scope)`. The `api` group in `src/app.rs` is unchanged.
5. **The rate limit is 60 a minute per key id, defined in `src/http/limits.rs`.** One counter per key across all v1 routes; the guard runs first, then the limit, then the scope check. A 401 never counts.
6. **`last_used_at` is written at most once a minute by one conditional update in the guard.** A valid key that then fails the scope check or the limit has already updated `last_used_at` when it was stale.
7. **The success and error bodies are the existing `Envelope`.** `M_TEAM` and `E_API_KEY_SCOPE_MISSING` are added to `src/http/codes.rs`; the 401 uses `E_UNAUTHENTICATED` and the 429 uses `E_TOO_MANY_REQUESTS`.
8. **The data of `GET /api/v1/team` is `{"id", "name", "personal"}`.** It is the team of the key, with the same team fields as the `current_team` shared prop and without `role` (a key has no user role), and without `created_at` or `updated_at`.
9. **The v1 routes carry `add_log_context` and `localize`, as the `api` group does, after `Authenticate::via::<ApiKeyGuard>()`.** An authenticated v1 request logs `request_id` and `user_id` (the key's creator), and a future v1 validation text localizes. A 401 has no log context, because both middlewares read the authenticated user.
