# #36 Add teams, with a personal team for each user

## Goal

A customer who signs up gets a personal team and is its owner. Customers who already have an account get a personal team when the database is migrated. This issue adds the data for teams; it does not add team pages.

## User stories

The team is not shown on a page in this issue. Database assertions show the new team data; the browser continues to show the existing account flow.

### US1: As a visitor, I can sign up with a personal team

- Good cases:
  - US1.1: Ada Lovelace signs up on `/register` with a new address and a valid password. Result: she is signed in and sees `Check your inbox` at `/verify-email`. Exactly one new personal team belongs to her through one `owner` membership, and her `current_team_id` is that team's ID. Its name is `Ada Lovelace`. With the normal database queue, the existing verification email is queued.
  - US1.2: Ada signs up with the same fields through `POST /api/auth/register`. Result: HTTP 201 and `M_AUTH_REGISTER`; she is signed in, the existing verification email is queued on the normal database queue, and the same team, owner membership, and current-team rules as US1.1 hold.
  - US1.9: After verification, Ada changes her profile name to `Ada Byron`. Result: the profile shows `Ada Byron` and `Your profile has been saved.`; her personal team is still named `Ada Lovelace`.
- Bad cases:
  - US1.3: A visitor submits a taken email address, or a password that does not meet the existing rules. Result: the web form remains at `/register` with the existing field errors; the API returns 422 `E_VALIDATION_ERROR`. The visitor is not signed in, no user, team, or membership is added, and no verification email is queued or sent. The existing user's records do not change.
  - US1.4: The current-team update fails after the user, team and membership are inserted and the verification email is queued within the transaction. Result: the web request gets HTTP 500 and the existing `Server Error` page; the API gets HTTP 500 `E_SERVER_ERROR`. The transaction rolls back the user, team, membership, and current-team update; no verification email is queued or sent.

### US2: As an existing customer, I keep my account and get a personal team when the database is upgraded

- Good cases:
  - US2.1: Before the new migration, the database has two existing users, Ada Lovelace and Grace Hopper. Run `migrate`. Result: each user keeps the same ID, email, password, verification state, locale and other existing data; each has exactly one distinct personal team with one owner membership and `current_team_id` set to it. The names are `Ada Lovelace` and `Grace Hopper`. Both can still sign in; verified Ada sees the existing dashboard greeting `Hello, Ada`. A second `migrate` makes no extra teams or memberships.
  - US2.2: Run the default seeder in a fresh migrated database. Result: the existing `test@example.com` seed user has one personal team, one owner membership, and its current team set. A normal `User::factory().create()` has the same graph, including when the seeder uses `without_events`.
- Bad cases:
  - US2.3: The migration cannot update the current team of one of the existing users after creating that user's team and membership. Result: `migrate` fails; the migration is not recorded as complete and none of its schema or backfill writes remain. The original users and their account data remain unchanged. Once the cause is removed, `migrate` succeeds with the result in US2.1. Use an isolated PostgreSQL database for this case.

## Packages

### Requirements and search

1. Store teams with name and personal flag, and unique team/user memberships with `owner` or `member` roles.
2. Set each user's current team and make a personal team and owner membership in the same sign-up transaction.
3. Backfill existing users, and provide factories and seed data.

Looked in the installed Laravel for Rust 0.7.0 docs (`database.md`, `migrations.md`, `schema.md`, `models.md`, `model-relationships.md`, `factories.md`, `seeding.md`), application `Cargo.toml`, `package.json`, `packages/`, models, migrations and seeder. Searched crates.io with `cargo search 'laravel-rust team'`, `cargo search 'multi tenancy'`, and `cargo search 'laravel-rust'`; read the candidate READMEs and manifests with `cargo info`. There is no new screen part, so no shadcn/ui or npm package is needed.

| Candidate | Requirement 1 | Requirement 2 | Requirement 3 | Eligibility and work left |
| --- | --- | --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Partly: models, join rows and unique indexes, not this team model | Partly: transactions, not this sign-up flow | Partly: migration, factory and seeder APIs, not this backfill | Already installed. Build the app-specific feature and tests on these APIs; approximately 100% of issue-specific work remains. |
| Application code | Not met | Not met | Not met | Registration, `User` factory and a seed user exist, but no teams exist; `packages/` is empty. |
| [`teams-for-rust-laravel` 0.2.0](https://crates.io/crates/teams-for-rust-laravel) | Partly: teams, membership and roles | Partly: owner creation and switching; no app-specific atomic registration or current-team column | Not met: app backfill and seed integration remain | MIT, released 2026-12-18; its manifest requires Laravel for Rust 0.4, not 0.7. Ineligible. It also needs several additional providers. More than 20% of this issue still needs app work. |
| [`laravel-rust-organization` 0.7.1](https://crates.io/crates/laravel-rust-organization) | Partly: organizations, teams and memberships, with a different organization-first model | Not met: this app's registration and current-team column | Not met: this app's backfill and seed integration | MIT, released 2026-12-23; its manifest requires Laravel for Rust 0.5, not 0.7. Ineligible. More than 20% of this issue still needs app work. |

**Decision:** Build the issue-specific data model and workflow with the installed framework. Add no Cargo or npm package. Framework version check: installed 0.7.0 is up to date.

## Backend tasks

- [ ] Add one forward-only PostgreSQL-compatible transactional migration, without editing shipped migrations. Create `teams`, `team_user`, and `users.current_team_id` as in the contract. Backfill every existing user, including unverified users, with one personal team, an `owner` membership, and that team as current. Keep schema and backfill in the same transaction so US2.3 rolls back. Do not match users by name or email; use each user's ID. The migration runner, not the backfill, prevents a second run.
- [ ] Add `Team` and the typed membership/join-row model and relationships next to the appropriate models in `src/models/`, and re-export them. Represent the two roles explicitly. Add factories that can create personal and non-personal teams and owner/member memberships. Ensure a normal `User` factory creates a personal team, owner membership, and current-team value in its factory transaction; tests must reload the user before asserting the saved current-team ID. Retain existing user factory states and notification-preference behavior. Do not depend on model events: the default seeder uses `without_events`.
- [ ] Update the default `database/seeders/mod.rs` seed so the existing test user gets the same graph, exactly once. Do not add unrelated example teams or users.
- [ ] Update the shared `src/actions/auth.rs::register` path used by both registration handlers. Keep the email limit before account creation. In one `db::transaction`, create the user, personal team and owner membership, call the existing `queue_verification_link`, and update `users.current_team_id`. Queue the mail before the current-team update so a failure of that update tests that rollback discards the queued mail. Dispatch the existing `Registered` event inside the transaction. After the transaction succeeds, sign in the user and return the existing response. Preserve account locale, verification email, session and queue drivers, and route limits.
- [ ] Preserve account deletion's existing ability to delete a user; full team closure and owner rules are issue #41, not this issue.

## Frontend tasks

None. Existing React pages and form fields stay unchanged. Browser tests are test work, not a new screen part.

## Contract

### Data and model contract

- `teams`: generated `id`, `name` (non-null string with capacity for at least 511 characters, so two existing 255-character user names and a space fit), `personal` (non-null boolean), `created_at`, `updated_at`. A new or backfilled personal team has `personal = true`; its name is `first_name + " " + last_name` at creation or backfill. Profile-name changes do not automatically rename the team. No team name is taken from a request in this issue.
- `team_user`: `team_id` references `teams.id`; `user_id` references `users.id`; `role` is exactly `owner` or `member`. Both foreign keys are non-null and the pair `(team_id, user_id)` is unique. Deleting a user or team removes its join rows. A new/backfilled personal team has exactly one join row, for that user, with `role = owner`. These rows, not a `user_id` on `teams`, express ownership.
- `users.current_team_id`: nullable foreign key to `teams.id`, null on referenced-team deletion. It may be null while the user and team are being created, but after a successful registration, migration or normal user factory create it equals the new personal team's ID. The column stores the default for future redirects; it does not change `/dashboard` in this issue. Do not add request mass assignment for it.
- Keep `current_team_id` out of serialized `User` for now (`#[serde(skip)]`): current API user data and shared `auth.user` retain their existing fields. Issue #37 will define the team props. No `Team` or membership is sent as a page prop in this issue.
- The issue does not define general team deletion or account-deletion closure rules; do not add them here. Join-row foreign keys must not stop the existing account-deletion flow.

### Routes and request fields

No new route. Existing middleware, limits, form and JSON validation are unchanged.

| Method and path | Handler; middleware and limit | Result |
| --- | --- | --- |
| `GET /register` | `registrations::create`; `RedirectIfAuthenticated` | Inertia `auth/Register`, existing shared props only. |
| `POST /register` | `registrations::store`; `RedirectIfAuthenticated`, `limits::registrations()` (6/min/client, shared with API) | Success: redirect to `/verify-email`, signed in. Validation failure: redirect back with field errors. Database failure: 500, no persisted sign-up graph. |
| `POST /api/auth/register` | `api::registrations::store`; `limits::registrations()` (same shared bucket); existing API session/CSRF middleware | Success: 201 `{"success":true,"message":"M_AUTH_REGISTER","data":<existing serialized User>}`, signed in. Invalid: 422 `E_VALIDATION_ERROR`. Database failure: 500 `E_SERVER_ERROR`. |
| `GET /verify-email` | `email_verifications::create`; `Authenticate`, `limits::signed_in()` (120/min/user) | Unverified signed-in user sees `auth/VerifyEmail`, with `email` and existing shared props. |
| `GET /api/auth/me` | `api::current_user::show`; `Authenticate`, `limits::signed_in()` | 200 `M_AUTH_USER` with the existing serialized user, no team prop or current-team ID. |
| `POST /settings/profile` | `profiles::update`; `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail` | Existing verified-user profile update; redirects to `/settings/profile` with `Your profile has been saved.` and does not rename the team. |

The existing `Registration` input for both POSTs is: `first_name` required, max 30; `last_name` required, max 30; `email` required, email, max 254, transformed to lowercase and unique against `users.email`; `password` required, min 8 and max 255, with letters, mixed case and numbers, and confirmed by `password_confirmation`. For the existing `POST /settings/profile`, `first_name` and `last_name` are required and max 30; `language` is optional, nullable, and if present must be one of the application's supported languages. There are no new input fields or validation rules.

### Page props, codes and text keys

- No new page props or codes. `auth.user`, where present, keeps its existing shape. `/verify-email` keeps `email`.
- Existing code/text pairs used by these cases: `M_AUTH_REGISTER` → `Your account is created. Check your email.`; `M_AUTH_USER` → `These are your account details.`; `E_VALIDATION_ERROR` → `Please check the fields and try again.`; `E_SERVER_ERROR` → `Something went wrong. Please try again later.`
- Existing English text keys used in browser assertions: `Check your inbox` → `Check your inbox`; `Server Error` → `Server Error`; `Hello, :name` → `Hello, :name`; `Your profile has been saved.` → `Your profile has been saved.`; `The :attribute has already been taken.` → `The :attribute has already been taken.`; `The :attribute field confirmation does not match.` → `The :attribute field confirmation does not match.` No new translated text is needed.

## Test plan

Use real database writes and HTTP requests. A functional test is an HTTP test or a migration/seeder command test. Browser tests may inspect the database only as a test fixture or assertion, not through a new production endpoint. Use unique emails and IDs returned from the database; never assume ID 1.

| Case | Functional test | Browser test | Unit test |
| --- | --- | --- | --- |
| US1.1 | Extend `tests/auth/registrations.rs`: register Ada; assert redirect, authenticated session, the existing verification email hand-off, one personal team, owner join, current ID and name `Ada Lovelace`; assert no extra team or membership for her. Assert the existing verification email is queued. | In one US1 Playwright test, submit the form, see `Check your inbox`, and assert the graph with an isolated test DB fixture. | None |
| US1.2 | Extend `tests/auth_api/registrations.rs`: same graph and side effects, 201 envelope and unchanged serialized fields; assert `current_team_id`, password and token are absent from `data`. | In US1, sign out after US1.1, then use the browser context's request client and a separate new email. Obtain the existing XSRF cookie and send the `X-XSRF-TOKEN` header; assert 201 and the graph, then sign out. | None |
| US1.3 | Test both web and API with invalid password and a taken email. Assert existing field errors/422, guest, no new rows in all three tables, no queued or sent mail, and no changes to the existing user's graph. | In US1, submit a taken email and mismatched confirmation; assert `The email has already been taken.`, `The password field confirmation does not match.`, `/register`, and no new graph. | None |
| US1.4 | For both POSTs, use test-only PostgreSQL triggers to fail each of the four writes in separate attempts: user insert, team insert, membership insert, and current-team update. Scope each fault to the attempt's unique user or team. The current-team failure happens after the call to queue verification. For each attempt assert 500, no user, team or membership from the attempt, and no queued or sent verification mail. Remove each trigger after the test. | In US1, use the same scoped trigger in an isolated app with `APP_DEBUG=false`. Submit the form, assert 500 and `Server Error`, and check that no graph or verification email exists. Remove the trigger even if the test fails. | None |
| US1.9 | Create and verify Ada with team name `Ada Lovelace`; `POST /settings/profile` with `first_name=Ada`, `last_name=Byron`. Assert the profile is saved and the team's name, ID, membership and `current_team_id` are unchanged. | In US1, after verifying Ada, edit her profile, see `Your profile has been saved.` and the new name; inspect the team name in the fixture. | None |
| US2.1 | Against an isolated PostgreSQL database with the pre-#36 migrations applied, insert two users with different verification states and retain their fields; run the real `migrate` command twice. Assert exit success, one distinct personal team per user, exact owner joins, current IDs, unchanged account fields and no extra rows on the second run. Authenticate the verified user through `/login`. | In one US2 Playwright test against an isolated app/database prepared before the new migration, run `migrate`, sign in as the pre-existing verified Ada, and assert `/dashboard` and `Hello, Ada`; inspect her personal-team graph in the fixture. | None |
| US2.2 | On a fresh migrated DB run the default seeder and assert the exact graph of `test@example.com`; create a factory user, reload it, and assert its current-team ID and graph. Verify membership uniqueness rejects a duplicate pair, without changing the original row. | In US2, sign in with the seeded user's existing factory password after the seeder runs; assert the existing dashboard and inspect the graph. Use a separate fresh fixture from US2.1. | None |
| US2.3 | On an isolated PostgreSQL DB at the pre-#36 migration state, add a test-only `BEFORE UPDATE` trigger to the existing `users` table which rejects updates for Ada's ID. Run the real migration command and assert a nonzero exit, no recorded new migration or partial schema/backfill, and unchanged users. Remove the fault and rerun; assert US2.1. | In US2, after the failed command and successful retry in the isolated fixture, sign in as the existing verified Ada and see `Hello, Ada`. The failed command itself is an operator action, not a page. | None |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build`, and `npm run test:e2e` with PostgreSQL and Mailpit. The browser migration fixture must not run destructive migration commands against the shared Playwright database.

## Out of scope

Team switcher, team creation or settings UI, team routes and authorization (#37–#38), invitations and member management (#39–#40), team/account closure rules (#41), billing and other team-owned customer records, and changing dashboard redirects. No new team API, page, translation, notification, or package.

The session store is saved after the handler returns, outside the registration transaction. This issue does not cover session-save or queue hand-off failures after commit, transaction boundaries around `StartSession`, durable mail outboxes or relays, unknown-commit recovery, or a session and queue driver test matrix.

## Open questions

None.
