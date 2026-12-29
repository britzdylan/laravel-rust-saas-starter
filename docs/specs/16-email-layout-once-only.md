# #16 Add one layout for all emails and a once-only send record

## Goal

Every email the application sends uses one consistent HTML and plain-text layout that works in light and dark mode, uses configured link-expiry text and `APP_URL`-based links (never the request `Host` header), is queued with retries and permanent-failure logging, and translates subjects and bodies into the recipient's language. A `lifecycle_emails` table with an atomic `claim` function guarantees that a scheduled or usage email is never claimed or sent twice for the same scope, kind, and period.

## User stories

### US1: Consistent light and dark email layout with plain-text part

As a recipient, I receive every application email with the same branded header, body styling, footer, and plain-text alternative, readable in both light and dark mail clients.

- Good cases:
  - US1.1: Render each mailable (`VerifyYourEmail`, `ResetYourPassword`, `Welcome`, `PasswordChanged`, `AccountDeleted`, `ConfirmEmailChange`, `EmailChangeRequested`). Result: each produces an HTML body that extends `mail.base` (and therefore the overridden `laravel::mail.layout`), includes `color-scheme` and `supported-color-schemes` set to `light dark`, includes `@media (prefers-color-scheme: dark)` rules, contains the application name footer, and includes a non-empty plain-text body containing the same heading, action URL (when applicable), and footer.
  - US1.2: Render `VerifyYourEmail`, `ResetYourPassword`, `Welcome`, `PasswordChanged`, `AccountDeleted`, `ConfirmEmailChange`, and `EmailChangeRequested` for a user with a non-default locale (for example, `de`). Result: the subject, body, button label, subcopy, and footer render in the recipient's locale, not the request's locale.
- Bad cases:
  - US1.3: An email is rendered in a client that strips HTML. Result: the plain-text part contains the full message text and any raw action URL (never blank or HTML tags).

### US2: Configured link-expiry text

As an operator, I can configure how long verification, password-reset, and email-change links work so every email states the accurate expiry duration without hardcoded numbers.

- Good cases:
  - US2.1: Default configuration values are used (no extra env vars set). Result: `VerifyYourEmail` and `ResetYourPassword` state `60` minutes; `ConfirmEmailChange` states `120` minutes.
  - US2.2: `MAIL_VERIFICATION_LINK_MINUTES`, `MAIL_RESET_LINK_MINUTES`, or `MAIL_EMAIL_CHANGE_LINK_MINUTES` is set in configuration. Result: the corresponding mailable displays that configured number of minutes in both its HTML and plain-text bodies.
- Bad cases:
  - US2.3: An invalid (non-numeric) value is set for one of the link-expiry env vars. Result: application configuration loading fails at startup with a clear error (standard `#[derive(Section)]` behavior).

### US3: Email links never come from the request `Host` header

As a security-conscious user or operator, I know that links inside emails always point to the configured `APP_URL`, even if a request arrives with a forged `Host` header.

- Good cases:
  - US3.1: A user registers, requests verification resend, requests a password reset, verifies their email (triggering `Welcome`), or requests/resends an email change while the HTTP request carries `Host: evil.example.test`. Result: every URL in the queued email (`VerifyYourEmail.url`, `ResetYourPassword.url`, `Welcome.dashboard_url`, `ConfirmEmailChange.url`) has the scheme, host, and port of `APP_URL`, never `evil.example.test`.
  - US3.2: Preserving path, query string, and signature. Result: rewriting the origin to `APP_URL` leaves the route path, query parameters (`email`, `expires`, `signature`, etc.), and token intact.
- Bad cases:
  - US3.3: A forged `Host` header is sent in `local` or `testing` mode (where the framework does not reject untrusted hosts). Result: the generated email link still uses `APP_URL`'s origin, not the request `Host`.

### US4: Queueing, retries, and permanent failure logging

As an operator, I know all emails are sent through the queue, retried on transient errors, and logged when they fail permanently after the last retry.

- Good cases:
  - US4.1: Trigger registration, verification resend, password reset request, email verification (`Welcome`), password reset/change (`PasswordChanged`), email change request/resend (`ConfirmEmailChange`, `EmailChangeRequested`), and account deletion (`AccountDeleted`). Result: every email is queued (never sent synchronously inside the HTTP handler).
  - US4.2: A queued email job fails permanently after exhausting `MAIL_TRIES` (default `3`, `MAIL_BACKOFF` default `10,60`). Result: the `JobFailed` listener logs an `error!` tracing event with structured fields (`job_id`, `job_name`, `queue`, `attempt`, `error`) and without any recipient address, token, or secret.
- Bad cases:
  - US4.3: A non-final attempt fails. Result: `JobFailed` has not fired yet, so no permanent-failure error log is emitted for that retry.

### US5: Once-only `lifecycle_emails` claim record

As a background job or scheduled command, I can call `LifecycleEmail::claim` before sending a scheduled or usage email so it is never sent twice for the same scope, kind, and period.

- Good cases:
  - US5.1: Call `LifecycleEmail::claim(Scope::User(user.id), "trial_ending", "2026-12")` once. Result: inserts a row into `lifecycle_emails` and returns `Ok(true)`.
  - US5.2: Call `LifecycleEmail::claim(Scope::Team(team_id), "usage_80", "2026-12")` for a team scope. Result: inserts a row with `scope_type = "team"` and returns `Ok(true)`.
  - US5.3: Same `scope` and `kind`, different `period` (for example, `"2026-11"` vs `"2026-12"`). Result: both claims return `Ok(true)` and two rows exist.
  - US5.4: Same `scope` and `period`, different `kind` (for example, `"usage_80"` vs `"usage_100"`). Result: both claims return `Ok(true)` and two rows exist.
- Bad cases:
  - US5.5: Call `LifecycleEmail::claim` a second time with the same `(scope, kind, period)`. Result: returns `Ok(false)` and does not insert a second row or modify `claimed_at`.
  - US5.6: Two concurrent tasks call `LifecycleEmail::claim` at the exact same time with the same `(scope, kind, period)`. Result: exactly one returns `Ok(true)`, the other returns `Ok(false)`, and exactly one row exists in `lifecycle_emails`.
  - US5.7: Direct SQL insert attempts a `scope_type` other than `'user'` or `'team'`, or a duplicate `(scope_type, scope_id, kind, period)`. Result: Postgres rejects the insert with a constraint violation.

## Packages

Requirements:
1. Single HTML email layout with plain-text part and footer, supporting light and dark mode.
2. Configured link-expiry duration text for emails (not hardcoded constants).
3. Email links always built from `APP_URL` rather than the request `Host` header.
4. All emails queued with retries and structured logging on permanent failure.
5. Database table `lifecycle_emails` unique on `(scope_type, scope_id, kind, period)` with an atomic `claim` function.
6. All subjects and bodies translated in the recipient's locale.

Where we looked:
- `laravel-rust` 0.7.0 docs (`mail.md`, `queues.md`, `urls.md`, `configuration.md`, `localization.md`, `passwords.md`, `middleware.md`) and bundled views (`resources/views/mail/layout.html`, `message.html`, `components.html`).
- This repository (`Cargo.toml`, `packages/`, `src/mail.rs`, `src/config/`, `resources/views/mail/`).
- crates.io (`cargo search "laravel-rust mail"`, `cargo search "email-once"`).

Candidates and coverage:

| Candidate | Coverage | Notes |
| --- | --- | --- |
| `laravel-rust` 0.7.0 (installed) | **partly** (req 4, 6 met; req 1, 3 partly; req 2, 5 not met) | Provides `laravel::mail.message`, `laravel::mail.components`, automatic `mail_text` plain-text rendering, `MAIL_TRIES`/`MAIL_BACKOFF`, `JobFailed` event, and `laravel::lang`. Its `laravel::mail.layout` is light-only (`color-scheme: light`). Its `route!`/signed URL helpers use the request `Host` header during HTTP requests in `local`/`testing`. It does not expose verification/reset expiry config or a DB-backed `lifecycle_emails` claim table. |
| `laravel-smtp` / `rupirate-smtp` | **not met** | SMTP transports only; this app already has `src/smtp.rs`. |
| `laravel-mailing-list` / `rupirate-newsletter` | **not met** | Marketing newsletters/campaigns, not transactional layout or lifecycle claim records. |

Share of work we must still write: **>= 20%** (dark-mode layout override, `APP_URL` origin rewriter, link-expiry config section, `JobFailed` listener, `lifecycle_emails` migration/model/claim, and tests).

Decision: **Build** on top of the existing `laravel-rust` 0.7.0 mail, queue, and localization APIs. Do not add a new dependency.

## Backend tasks

- [ ] Add `resources/views/vendor/laravel/mail/layout.html` overriding `laravel::mail.layout` to support both light and dark mode:
  - Set `<meta name="color-scheme" content="light dark">` and `<meta name="supported-color-schemes" content="light dark">`.
  - Add `@media (prefers-color-scheme: dark)` CSS rules (with `!important` where needed to override inline component styles in `laravel::mail.components`) for `body`, `.wrapper`, `.inner-cell`, `.content` headings/paragraphs/links/strong/code/tables, `.header a`, `.panel-content`, `.button-primary`, `.button-secondary`, `.fine-print`, `.fine-print a`, `.subcopy`, and `.footer`.
  - Keep `resources/views/mail/base.html` extending `laravel::mail.message` with the translated footer block (`&copy; {{ app_name }}. {{ __("All rights reserved.") }}`). Verify all 7 mail views (`verify`, `reset`, `welcome`, `password-changed`, `account-deleted`, `confirm-email-change`, `email-change-requested`) extend `mail.base`.
- [ ] Add a `MailLinks` configuration section in `src/config/mail.rs` (exported via `pub mod mail;` in `src/config/mod.rs`) with `#[derive(Debug, Clone, Section)]`:
  - `#[env("MAIL_VERIFICATION_LINK_MINUTES", default = 60)] pub verification_minutes: u64`
  - `#[env("MAIL_RESET_LINK_MINUTES", default = 60)] pub reset_minutes: u64`
  - `#[env("MAIL_EMAIL_CHANGE_LINK_MINUTES", default = 120)] pub email_change_minutes: u64`
  - Remove hardcoded `LINK_MINUTES` and `EMAIL_CHANGE_LINK_MINUTES` constants from `src/mail.rs`; read `minutes` from `MailLinks` in constructors (`VerifyYourEmail::new`, `ResetYourPassword::new`, `ConfirmEmailChange::new`).
- [ ] Add an `app_url` helper function (e.g., `pub fn email_url(generated: &str) -> laravel::Result<String>` in `src/mail.rs`) that replaces the scheme/host/port of a generated URL with the origin of `laravel::config().app.url`, preserving path, query string, and fragment.
  - For signed routes (`EmailVerification::url` and `url::temporary_signed_route`), verify whether `laravel-rust` 0.7.0 includes the scheme/host in the HMAC signature. If it does, sign using `APP_URL` as the origin (not rewrite after signing) so links generated during a request with a different `Host` header remain valid when opened on `APP_URL`. If it only signs path + query, rewriting the origin after generation is sufficient.
  - Use this for all links placed into emails:
    - `VerifyYourEmail` in `src/actions/auth.rs`
    - `ResetYourPassword` in `src/actions/auth.rs`
    - `Welcome` (`dashboard_url`) in `src/listeners/auth.rs`
    - `ConfirmEmailChange` in `src/http/handlers/email_changes.rs` (`store` and `resend`)
- [ ] Add a `JobFailed` listener in `src/listeners/mail.rs` (registered in `src/listeners/mod.rs` / discovered via `#[listener]`) that logs permanently failed email jobs (matching the mail job name) using `tracing::error!` with structured fields (`job_id`, `job_name`, `queue`, `attempt`, `error`). Do not include recipient addresses, tokens, or secrets; leave general failed-job reporting to the framework's error handler.
- [ ] Add migration `database/migrations/<timestamp>_create_lifecycle_emails_table.rs` creating `lifecycle_emails`:
  - `id` bigserial/primary key
  - `scope_type` varchar(16) not null (`CHECK (scope_type IN ('user', 'team'))`)
  - `scope_id` bigint not null
  - `kind` varchar(100) not null
  - `period` varchar(64) not null
  - `claimed_at` timestamp with time zone not null default now
  - unique constraint on `(scope_type, scope_id, kind, period)`
- [ ] Add `LifecycleEmail` model and `Scope` enum (`Scope::User(u64)`, `Scope::Team(u64)`) in `src/models/lifecycle_email.rs` (re-exported in `src/models/mod.rs`) with:
  - `pub async fn claim(scope: Scope, kind: &str, period: &str) -> laravel::Result<bool>` executing `INSERT INTO lifecycle_emails (scope_type, scope_id, kind, period, claimed_at) VALUES (...) ON CONFLICT (scope_type, scope_id, kind, period) DO NOTHING` and returning `Ok(rows_affected == 1)`.
- [ ] Document `MAIL_VERIFICATION_LINK_MINUTES`, `MAIL_RESET_LINK_MINUTES`, `MAIL_EMAIL_CHANGE_LINK_MINUTES`, `MAIL_TRIES`, and `MAIL_BACKOFF` in `.env.example` (if appropriate).
- [ ] Verify all email subjects and bodies pass `tests/translations.rs` with zero missing or untranslated keys.
- [ ] Add functional tests covering layout, dark mode meta/CSS, plain-text part, configured expiry text, `APP_URL`-only links with spoofed `Host`, subject and links for all 7 mailables, recipient locale, `JobFailed` logging, and concurrent `LifecycleEmail::claim`.

## Frontend tasks

None. All changes are server-side email templates, configuration, database migration, model, URL helper, queue listener, and backend tests.

## Contract

- Routes: No route changes.
- Request fields / validation rules: No request field changes.
- Page props: No page prop changes.
- Message codes: No API message code changes.

- Configuration (`src/config/mail.rs`, `#[derive(Debug, Clone, Section)] pub struct MailLinks`):
  - `MAIL_VERIFICATION_LINK_MINUTES` (`u64`, default `60`)
  - `MAIL_RESET_LINK_MINUTES` (`u64`, default `60`)
  - `MAIL_EMAIL_CHANGE_LINK_MINUTES` (`u64`, default `120`)
  - Framework env vars (already built in, used as-is):
    - `APP_URL` (origin for all email links)
    - `MAIL_TRIES` (default `3`)
    - `MAIL_BACKOFF` (default `10,60`)

- URL helper (`src/mail.rs`):
  - `pub fn email_url(generated: &str) -> laravel::Result<String>`

- Database table (`lifecycle_emails`):
  - `id` — primary key
  - `scope_type` — `varchar(16)` not null, `CHECK (scope_type IN ('user', 'team'))`
  - `scope_id` — `bigint` not null
  - `kind` — `varchar(100)` not null
  - `period` — `varchar(64)` not null
  - `claimed_at` — `timestamptz` not null, default `now()`
  - Unique index/constraint: `(scope_type, scope_id, kind, period)`

- Model & function signature (`src/models/lifecycle_email.rs`):
  - `pub enum Scope { User(u64), Team(u64) }`
  - `impl Scope { pub fn scope_type(&self) -> &'static str; pub fn id(&self) -> u64; }`
  - `impl LifecycleEmail { pub async fn claim(scope: Scope, kind: &str, period: &str) -> laravel::Result<bool>; }`

- Translation keys (existing English keys used across all 7 mailables and `mail.base`; no new keys required unless copy changes):
  - Footer: `"All rights reserved."`
  - `VerifyYourEmail`: `"Verify your email address"`, `"Use the button below to verify the email address for your :app account."`, `"Verify email address"`, `"This link expires in :minutes minutes. If you didn't create an account, you can ignore this email."`, `"If the button doesn't work, paste this URL into your browser:"`
  - `ResetYourPassword`: `"Reset your password"`, `"We received a request to reset the password for your :app account. Use the button below to choose a new password."`, `"Reset password"`, `"This link expires in :minutes minutes. If you didn't ask to reset your password, you can ignore this email."`, `"If the button doesn't work, paste this URL into your browser:"`
  - `Welcome`: `"Welcome aboard"`, `"Welcome, :name"`, `"Your email address is verified and your account is ready to use."`, `"Go to your dashboard"`
  - `PasswordChanged`: `"Your password was changed"`, `"Hi :name, the password for your :app account was just reset, and every device was signed out."`, `"If you didn't make this change, reset your password again right away and contact support."`
  - `AccountDeleted`: `"Your account has been deleted"`, `"Hi :name, your :app account has been deleted."`, `"All of your data and active sessions have been removed."`
  - `ConfirmEmailChange`: `"Confirm your new email address"`, `"Use the button below to confirm the new email address for your :app account."`, `"Confirm email address"`, `"This link expires in :minutes minutes. If you didn't request this change, you can ignore this email."`, `"If the button doesn't work, paste this URL into your browser:"`
  - `EmailChangeRequested`: `"Email change requested"`, `"Hi :name, a request was made to change the email address on your :app account to :email."`, `"Your current email address stays active until you confirm the new one. If you didn't make this request, change your password right away and contact support."`

## Test plan

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1: Each of the 7 mailables renders with `mail.base`, dark mode meta/CSS, footer, and non-empty text part | `tests/mail.rs`: `each_email_renders_with_layout_dark_mode_and_text_part` (renders all 7 mailables via `mail::render`, asserts subject, HTML contains `color-scheme` = `light dark`, `@media (prefers-color-scheme: dark)`, footer, and text part is non-empty and matches key content/URLs) | N/A — emails have no web UI page (covered by Mailpit/functional tests) | None |
| US1.2: All emails translate subject and body into recipient locale | `tests/translations.rs` (existing + verify all 7 mailables with German test locale) | N/A — backend email rendering | None |
| US1.3: Plain-text part contains full text and raw URL without HTML tags | `tests/mail.rs`: `each_email_renders_with_layout_dark_mode_and_text_part` (asserts text part contains raw URL and no `<table`/`<a ` markup) | N/A | None |
| US2.1: Default expiry minutes (`60`, `60`, `120`) | `tests/mail.rs`: `expiry_text_uses_configuration_values` | N/A | None |
| US2.2: Custom `MailLinks` env values change rendered expiry text | `tests/mail.rs`: `expiry_text_uses_configuration_values` (with overridden `MailLinks` instance) | N/A | None |
| US2.3: Invalid expiry env value fails config load | Framework `#[derive(Section)]` behavior — not re-tested | N/A | None |
| US3.1 / US3.3: Spoofed `Host: evil.example.test` never appears in queued email links | `tests/mail.rs`: `email_links_ignore_request_host_header` (posts register, verify resend, forgot-password, email verification, email change with `Host: evil.example.test` header; asserts every link starts with `APP_URL` and does not contain `evil.example.test`) | N/A | None |
| US3.2: Rewritten URL preserves path, query string, and token | `tests/mail.rs`: `email_links_ignore_request_host_header` (also verifies link works when requested on `APP_URL`) | N/A | None |
| US4.1: All emails are queued, never sent synchronously | `tests/mail.rs` + existing `tests/auth/*.rs` (`mail::fake()` + `assert_queued_to`) | Existing `e2e/` auth flow tests | None |
| US4.2 / US4.3: Permanent failure logs structured error after last retry, not on intermediate retry | `tests/mail.rs`: `permanent_mail_failure_logs_error` (dispatches `JobFailed` for a mail job and asserts structured error log; confirms non-final retry does not emit permanent failure log) | N/A | None |
| US5.1–US5.5: `LifecycleEmail::claim` for user/team, duplicate returns `false`, different period/kind succeeds | `tests/lifecycle_emails.rs`: `claim_is_unique_per_scope_kind_and_period` | N/A | None |
| US5.6: Two concurrent `claim` calls yield exactly one winner | `tests/lifecycle_emails.rs`: `concurrent_claims_have_exactly_one_winner` (runs `tokio::join!` of two `LifecycleEmail::claim` calls on real Postgres, asserts `(true, false)` or `(false, true)` and row count == 1) | N/A | None |
| US5.7: DB rejects invalid `scope_type` or duplicate row | `tests/lifecycle_emails.rs`: `database_enforces_scope_type_and_uniqueness` | N/A | None |

## Out of scope

- Building the team model or team-scoped scheduled emails (only the `lifecycle_emails` table with `scope_type IN ('user', 'team')` and `claim` helper are in scope).
- Sending any new lifecycle, digest, or usage emails.
- Changing the framework's internal token expiry TTL (only displaying the configured duration in email text).
- Changing the visual design of existing web pages or frontend components.

## Open questions

None.

### Resolved decisions

1. Cover all 7 mailables (`VerifyYourEmail`, `ResetYourPassword`, `Welcome`, `PasswordChanged`, `AccountDeleted`, `ConfirmEmailChange`, `EmailChangeRequested`) in the layout, subject, link tests, and `MailLinks` config.
2. For signed routes (`EmailVerification::url` and `url::temporary_signed_route`), verify whether `laravel-rust` 0.7.0 includes the scheme/host in the HMAC signature. If it does, sign using `APP_URL` as the origin (not rewrite after signing) so links generated during a request with a different `Host` header remain valid when opened on `APP_URL`. If it only signs path + query, rewriting the origin after generation is sufficient.
3. The `JobFailed` listener logs email jobs (matching the mail job name) at `tracing::error!` with structured fields (`job_id`, `job_name`, `queue`, `attempt`, `error`) and no recipient address, token, or secret, leaving general failed-job reporting to the framework's error handler.
