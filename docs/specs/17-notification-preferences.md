# #17 Add notification preferences and obey them when the app sends

## Goal

A signed-in user can turn optional emails on or off from `/settings/notifications` or through JSON. Marketing, product updates and onboarding each have one preference; marketing is off by default, product updates and onboarding are on by default, and account and security emails are always sent. Every optional email passes one fail-closed check, and emails link to the notification settings page.

## User stories

In the cases below, the signed-in user is Ada Lovelace with a verified email address, unless the case says otherwise. "New user" means an account created through `POST /register` or `User::factory().create()` (the database trigger gives both the same defaults).

### US1: As a signed-in user, I can see and change my notification preferences on the settings page

- Good cases:
  - US1.1: Open `/settings/appearance`, then click "Notifications" in the navigation "Settings" (between "Password" and "Delete account"). Result: the URL is `/settings/notifications`, the browser title is `Notifications · <APP_NAME>`, the heading is "Notifications", the description is "Choose which optional emails you receive.", and the link "Notifications" has `aria-current="page"`. Three checkboxes show in this order with accessible names and descriptions: "Marketing" / "News, offers and announcements." (unchecked), "Product updates" / "New features and improvements." (checked), "Onboarding" / "Guides to help you get started." (checked). The text "Security and account emails are always sent." is visible. The button is "Save". The page prop `preferences` is `{"marketing":false,"product_updates":true,"onboarding":true}`.
  - US1.2: Tick "Marketing", untick "Product updates" and "Onboarding", then click "Save". Result: the URL stays `/settings/notifications`, the region "Notifications" shows "Your notification preferences have been saved.", the database row for the user is `marketing = true, product_updates = false, onboarding = false`, and the checkboxes still show that state after a reload and on a later visit.
  - US1.3: Change the same checkboxes back and click "Save" again. Result: the status message shows again and the database row is `marketing = false, product_updates = true, onboarding = true`.
  - US1.4: On 375 px and 1280 px, in light and dark, and with the keyboard only. Result: the page does not scroll sideways, `body` uses `Geist`, dark mode adds the `dark` class to `<html>` and changes the background, and `Tab` reaches "Marketing", "Product updates", "Onboarding", "Save" in that order; `Space` toggles a focused checkbox.
- Bad cases:
  - US1.5: Open `/settings/notifications` without sign-in. Result: the URL is `/login`. Open it with an unverified email address. Result: the URL is `/verify-email`.
  - US1.6: Submit `POST /settings/notifications` with `marketing=maybe` and valid values for the other two fields. Result: redirect back to `/settings/notifications` with the error "The marketing field must be true or false." under `marketing`, and no preference changes.

### US2: As a signed-in user, I can read and update the same preferences through JSON

- Good cases:
  - US2.1: Send `GET /api/auth/notification-preferences` as a verified user. Result: status 200 with `{"success":true,"message":"M_AUTH_NOTIFICATION_PREFERENCES","data":{"marketing":false,"product_updates":true,"onboarding":true}}` (or the current saved values). `data` has only these three keys.
  - US2.2: Send `PATCH /api/auth/notification-preferences` with `{"marketing":true,"onboarding":false}`. Result: status 200 with `{"success":true,"message":"M_AUTH_UPDATE_NOTIFICATION_PREFERENCES","data":{"marketing":true,"product_updates":true,"onboarding":false}}`. The omitted `product_updates` keeps its stored value, the database row has the new values, and `/settings/notifications` shows them.
- Bad cases:
  - US2.3: Send `GET` or `PATCH /api/auth/notification-preferences` without sign-in. Result: status 401 with `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`. Send either as a signed-in user with an unverified email address. Result: status 403 with `{"success":false,"message":"E_FORBIDDEN","status":403}` and no preference changes.
  - US2.4: Send `PATCH /api/auth/notification-preferences` with `{"marketing":"maybe"}`. Result: status 422 with `{"success":false,"message":"E_VALIDATION_ERROR","status":422,"errors":{"marketing":["The marketing field must be true or false."]}}` and no preference changes.

### US3: As a user, optional emails obey my preferences and nothing optional is sent when the preference cannot be read

- Good cases:
  - US3.1: Set `onboarding = false` for an unverified user, then verify their email through the verification link. Result: `VerifyYourEmail` is queued on registration/resend as usual, but `Welcome` is not queued.
  - US3.2: With a preference set to `true`, call the single check `queue_if_allowed` for `NotificationKind::Marketing`, `ProductUpdates` or `Onboarding` with a mailable. Result: the check returns `true`, and the mailable is queued.
  - US3.3: With a preference set to `false`, call the same check for that kind with a mailable. Result: the check returns `false`, and no mailable is queued; the handler that called it still succeeds and shows its normal response.
- Bad cases:
  - US3.4: No `notification_preferences` row exists for the user, or the database read returns an error, and an optional email is due. Result: the single check returns `false`, no mailable is queued, and a `tracing::warn!` event is emitted with structured `user_id` and `kind` fields (and `error` on a database error) and no email address or token.

### US4: As a user, account and security emails always arrive

`NotificationKind::Always` covers `VerifyYourEmail`, `ResetYourPassword`, `PasswordChanged`, `AccountDeleted`, `ConfirmEmailChange` and `EmailChangeRequested`.

- Good cases:
  - US4.1: Set all three preferences to `false`, then trigger registration/resend verification, forgot-password, verification, password change, email change request/resend, and account deletion. Result: every one of the six mailables above is queued with the same recipient, subject and links as before; the preference values have no effect.
  - US4.2: Remove the `notification_preferences` row for a user and trigger a password reset. Result: `ResetYourPassword` is still queued and the check `should_send(user, NotificationKind::Always)` returns `true`.
- Bad cases:
  - US4.3: All three preferences are `false`, then the user changes their password in the browser. Result: "Your password was changed" arrives in Mailpit for the user's address, even though all optional preferences are off.

### US5: As a recipient, an email links to the notification settings page

- Good cases:
  - US5.1: Render any email, including an optional one. Result: the HTML footer contains `&copy; <APP_NAME>. All rights reserved.` followed by the link "Manage email preferences" with `href` `<APP_URL>/settings/notifications`, and the plain-text part contains "Manage email preferences" and that URL.
  - US5.2: Follow the "Manage email preferences" link from an email after sign-in. Result: the browser opens `/settings/notifications` with the "Notifications" heading and the user's checkboxes.
- Bad cases:
  - US5.3: An email is triggered by a request carrying `Host: evil.example.test`. Result: the footer link still has the origin of `APP_URL` and never contains `evil.example.test`.

## Packages

### Requirements

1. Three per-user boolean preferences (marketing, product updates, onboarding) with documented defaults for every new user.
2. A classification where each notification type has one preference or is marked as always sent, with one fail-closed check for all optional emails.
3. A settings page and a JSON endpoint under the application's `Envelope` and message-code conventions.
4. A link to the settings page in optional emails, built from `APP_URL` and translated.
5. Translated page text, status messages, validation errors and mail footer text.

### Where we looked

- Installed framework docs (`laravel-rust` 0.7.0, located with `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`): `documentation.md`, `mail.md`, `models.md`, `migrations.md`, `schema.md`, `factories.md`, `validation.md`, `requests.md`, `inertia.md`, `notifications.md`, `localization.md`.
- This application: `Cargo.toml`, `package.json`, `packages/` (empty), `src/mail.rs`, `src/models/`, `src/http/envelope.rs`, `src/http/codes.rs`, `src/http/limits.rs`, `src/lang.rs`, `resources/views/mail/base.html`, `resources/js/components/ui/`, `resources/js/layouts/SettingsLayout.tsx`, `src/routes/`.
- crates.io: `cargo search "laravel-rust notification"`, `cargo search "laravel-rust preferences"`, `cargo search "unsubscribe preferences email"`, and `cargo info` on the candidates below.

### Candidates

| Candidate | Coverage | Notes |
| --- | --- | --- |
| `laravel-rust` 0.7.0 (installed) | 1 (storage), 2 (no gate), 3 (server), 4 (mail views), 5 | `#[model]` and migrations give storage, `Valid<T>` gives validation, `mail.base` and `app_url` give the footer link, `laravel::lang` gives translations. The framework has no preference check or preference settings page. |
| Application parts: `SettingsLayout`, `Checkbox`, `ui/field`, `Button`, `Envelope`, `codes`, `limits`, `PAGE_TEXTS`, `mail.base` | 3 (screen), 4, 5 | All screen and API parts already exist. `resources/js/components/ui/` already has `checkbox.tsx`, `field.tsx` and `button.tsx`, so no shadcn/ui `add` is needed. |
| `laravel-rust-notification-delivery` 0.2.0 (MIT, `laravel-rust@0.7.0`) | 1 (partly), 2 (partly) | Per-recipient channel preferences and a gate chain, but designed for `#[notification]` structs, its own inbox store and `delivered_notifications` table (#18). Its gate treats a missing row as "undecided" and falls back to a type default, not fail-closed; a database error returns `Err` rather than a `false` verdict. Adopting it would require rewriting all 7 existing `Mailable`s as `#[notification]` structs, adding its provider, config, migration tables and `Notifiable`/`NotificationType`/`TypedNotification` implementations, while most of its features (inbox, live toast, deferred delivery, quiet hours, suppression) are out of scope here. |
| `notifications-for-rust-laravel` 0.2.0 (MIT) | not met | Depends on `laravel-rust@0.4`, so it cannot be used with 0.7.0. |
| `options-for-rust-laravel` 0.2.0 (MIT) | not met | Depends on `laravel-rust@0.4`, so it cannot be used with 0.7.0. |

Share of work we must write even with the closest candidate: **>= 20%** — the three preference categories, the single fail-closed check, classification of every mailable send site, web and JSON handlers, the settings page and navigation entry, the footer link, tests and translations. With the framework alone we write all of that on top of standard model/validation/Inertia/mail APIs.

**Decision: Build on `laravel-rust` 0.7.0 and the existing application parts. Add no package.**

## Backend tasks

- [ ] Add migration `database/migrations/<timestamp>_create_notification_preferences_table.rs`:
  - Create `notification_preferences`: `user_id` (`foreign_id("user_id").primary().constrained().cascade_on_delete()`), `marketing` (`boolean` not null default `false`), `product_updates` (`boolean` not null default `true`), `onboarding` (`boolean` not null default `true`), `timestamps()`.
  - Backfill existing users with `INSERT INTO notification_preferences (user_id, marketing, product_updates, onboarding, created_at, updated_at) SELECT id, false, true, true, now(), now() FROM users ON CONFLICT (user_id) DO NOTHING`.
  - On PostgreSQL (the configured driver), create a trigger function and an `AFTER INSERT ON users FOR EACH ROW` trigger that inserts `(NEW.id, false, true, true, now(), now())` with `ON CONFLICT (user_id) DO NOTHING`, using `CREATE OR REPLACE FUNCTION` and `DROP TRIGGER IF EXISTS` / `CREATE TRIGGER` so every new user gets the documented defaults whatever path creates the `users` row (registration, `User::factory()`, direct SQL).
- [ ] Add `src/models/notification_preferences.rs` and re-export `NotificationPreferences` from `src/models/mod.rs`:
  - `#[model] pub struct NotificationPreferences` with `user_id: u64`, `marketing: bool`, `product_updates: bool`, `onboarding: bool`, `created_at: Timestamp`, `updated_at: Timestamp`. Mark `user_id`, `created_at` and `updated_at` with `#[serde(skip)]` so `Envelope<NotificationPreferences>` and the Inertia `preferences` prop have exactly the three boolean keys.
  - `impl Default` with `marketing: false`, `product_updates: true`, `onboarding: true`.
  - `pub async fn for_user(user_id: u64) -> laravel::Result<Option<Self>>` using typed query `Self::query().filter(Self::user_id.eq(user_id)).first().await`.
  - `pub async fn save_for(user_id: u64, marketing: bool, product_updates: bool, onboarding: bool) -> laravel::Result<Self>`: atomic upsert on `user_id` (insert or update the three booleans and `updated_at`), returning the saved row.
- [ ] Add `src/notifications.rs` (`pub mod notifications;` in `src/lib.rs`):
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum NotificationKind { Always, Marketing, ProductUpdates, Onboarding }`.
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum PreferenceKey { Marketing, ProductUpdates, Onboarding }` and `impl NotificationKind { pub fn preference(self) -> Option<PreferenceKey> }` (`Always` → `None`; the other three map to the matching `PreferenceKey`).
  - `pub async fn should_send(user: &User, kind: NotificationKind) -> bool`: `None` → `true`; otherwise read `NotificationPreferences::for_user(user.id).await` and return the value for the key on `Ok(Some(..))`. On `Ok(None)` log `tracing::warn!(user_id = user.id, kind = ?kind, "notification preference is missing")`, and on `Err(error)` log `tracing::warn!(user_id = user.id, kind = ?kind, error = %error, "could not read notification preference")`; both return `false`. Never log the email address, token or secret.
  - `pub async fn queue_if_allowed<F, Fut>(user: &User, kind: NotificationKind, queue: F) -> laravel::Result<()>` where `F: FnOnce() -> Fut` and `Fut: std::future::Future<Output = laravel::Result<()>>`: await `queue()` only when `should_send(user, kind).await` is `true`; a suppressed email returns `Ok(())` so the caller's HTTP response does not change. Document that every optional email must call this helper before `mail::to(...).queue(...)`.
  - Classify the existing mailables in one doc comment/table: `VerifyYourEmail`, `ResetYourPassword`, `PasswordChanged`, `AccountDeleted`, `ConfirmEmailChange`, `EmailChangeRequested` → `Always`; `Welcome` → `Onboarding` (recommended answer to open question 1).
- [ ] Route every existing mail send site through `queue_if_allowed` (or `should_send`), so no mailable is queued before the check:
  - `src/actions/auth.rs`: `queue_verification_link` (`VerifyYourEmail`, `Always`), `send_reset_link` closure (`ResetYourPassword`, `Always`).
  - `src/listeners/auth.rs`: `send_welcome_email` (`Welcome`, `Onboarding`), `queue_password_changed` (`PasswordChanged`, `Always`).
  - `src/http/handlers/email_changes.rs`: `store` (`ConfirmEmailChange` and `EmailChangeRequested`, `Always`, passing `&user`), `resend` (`ConfirmEmailChange`, `Always`, passing `&user`).
  - `src/actions/account_deletion.rs`: `AccountDeleted` (`Always`).
  - Wrap only the `mail::to(...).queue(...).await` call, leaving token generation, database writes and `limits::email_to` unchanged.
- [ ] `src/http/codes.rs`: add `M_AUTH_NOTIFICATION_PREFERENCES => "These are your notification preferences."` and `M_AUTH_UPDATE_NOTIFICATION_PREFERENCES => "Your notification preferences have been saved."` in the existing alphabetical order.
- [ ] `src/http/limits.rs`: add `pub fn notification_preferences() -> Throttle { per_minute(6, "notification-preferences") }` for the web `POST` and API `PATCH`.
- [ ] `src/http/handlers/notification_preferences.rs` (new; `pub mod notification_preferences;` in `src/http/handlers/mod.rs`):
  - `#[laravel::input] #[validate(authenticated)] pub struct UpdateNotificationPreferences` with `#[serde(default)] pub marketing: bool`, `#[serde(default)] pub product_updates: bool`, `#[serde(default)] pub onboarding: bool`. Missing fields mean `false` (unchecked checkboxes).
  - `pub async fn edit(Authenticated(user): Authenticated<User>) -> Page`: `head::merge(Head::new().title(lang::get!("Notifications")))`, read `NotificationPreferences::for_user(user.id).await?.unwrap_or_default()`, render `"settings/Notifications"` with `props! { preferences }`.
  - `pub async fn update(Authenticated(user): Authenticated<User>, Valid(form): Valid<UpdateNotificationPreferences>) -> laravel::Result<Redirect>`: `NotificationPreferences::save_for(user.id, form.marketing, form.product_updates, form.onboarding).await?`, redirect to `edit` with `status` `lang::get!("Your notification preferences have been saved.")`.
- [ ] `src/http/handlers/api/notification_preferences.rs` (new; `pub mod notification_preferences;` in `src/http/handlers/api/mod.rs`):
  - `#[laravel::input] #[validate(authenticated)] pub struct PatchNotificationPreferences` with `pub marketing: Sometimes<bool>`, `pub product_updates: Sometimes<bool>`, `pub onboarding: Sometimes<bool>` (omitted keeps the current value).
  - `pub async fn show(Authenticated(user): Authenticated<User>) -> laravel::Result<Envelope<NotificationPreferences>>`: read `for_user(user.id).await?.unwrap_or_default()`, return `Envelope::ok(codes::M_AUTH_NOTIFICATION_PREFERENCES, preferences)`.
  - `pub async fn update(Authenticated(user): Authenticated<User>, Valid(form): Valid<PatchNotificationPreferences>) -> laravel::Result<Envelope<NotificationPreferences>>`: read current values (default if row missing), replace only the fields present in `form`, `save_for`, return `Envelope::ok(codes::M_AUTH_UPDATE_NOTIFICATION_PREFERENCES, preferences)`.
- [ ] `src/routes/web.rs`: in the existing `Authenticate` + `limits::signed_in()` + `RequireVerifiedEmail` group, add `route.get("/settings/notifications", notification_preferences::edit);` and `route.post("/settings/notifications", notification_preferences::update).middleware(limits::notification_preferences());`.
- [ ] `src/routes/api.rs`: in the existing `/auth` `Authenticate` + `limits::signed_in()` group, add `route.get("/notification-preferences", notification_preferences::show).middleware(RequireVerifiedEmail);` and `route.patch("/notification-preferences", notification_preferences::update).middleware(RequireVerifiedEmail).middleware(limits::notification_preferences());`.
- [ ] `src/lang.rs` `PAGE_TEXTS`: add `"Choose which optional emails you receive."`, `"Guides to help you get started."`, `"Marketing"`, `"News, offers and announcements."`, `"New features and improvements."`, `"Onboarding"`, `"Product updates"`, `"Security and account emails are always sent."` in alphabetical order. `"Notifications"` and `"Save"` are already present.
- [ ] `resources/views/mail/base.html`: keep the existing copyright text and add ` <a href="{{ app_url }}/settings/notifications">{{ __("Manage email preferences") }}</a>` inside the `footer` block (join with a single `/` if `APP_URL` ends in `/`). Use `app_url`, never the request `Host` header. The framework generates the plain-text part from the same view.
- [ ] Functional tests: `tests/auth/notification_preferences.rs`, `tests/auth_api/notification_preferences.rs`, `tests/notifications.rs`, extensions to `tests/app_name.rs`, `tests/layout.rs`, `tests/mail.rs` and `tests/translations.rs` (add `"marketing"`, `"product updates"`, `"onboarding"` to `FIELDS`). See the test plan.

## Frontend tasks

- [ ] `resources/js/pages/settings/Notifications.tsx` (new):
  - Props: `interface Props { preferences: { marketing: boolean; product_updates: boolean; onboarding: boolean } }`.
  - Use `SettingsLayout` with `title={t('Notifications')}` and `description={t('Choose which optional emails you receive.')}`.
  - Use Inertia `<Form action="/settings/notifications" method="post" className="flex flex-col gap-4">` and render `({ errors, processing }) => ...`. Do not set `resetOnSuccess`.
  - Render three rows in this order, each with `Field`, `FieldDescription`, `FieldError` from `components/ui/field.tsx` and `Checkbox` from `components/Checkbox.tsx` (`name="marketing"` etc., `value="1"`, `defaultChecked={preferences.marketing}` etc., `aria-invalid` and `aria-describedby` when `errors.<name>` is present):
    1. label `t('Marketing')`, description `t('News, offers and announcements.')`, name `marketing`.
    2. label `t('Product updates')`, description `t('New features and improvements.')`, name `product_updates`.
    3. label `t('Onboarding')`, description `t('Guides to help you get started.')`, name `onboarding`.
  - Do not add hidden inputs: the framework's `#[serde(default)] bool` turns an omitted checkbox into `false`, and a checked checkbox submits `"1"`.
  - Below the form, show `<p className="text-sm text-muted-foreground">{t('Security and account emails are always sent.')}</p>`.
  - Submit `Button` `type="submit" disabled={processing}` with `t('Save')`. The toast shows the `status` shared prop automatically.
- [ ] `resources/js/layouts/SettingsLayout.tsx`: add `{ href: '/settings/notifications', label: t('Notifications') }` to `pages` between `Password` and `Delete account`. Keep the existing `aria-current="page"` rule.
- [ ] No new shadcn/ui part and no new shared component. `Checkbox`, `ui/field` and `Button` are already installed.
- [ ] Check the page at 375 px and 1280 px, in light and dark, and with the keyboard only. Run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/settings/notifications` | `notification_preferences::edit` (`src/http/handlers/notification_preferences.rs`) | `Authenticate`, `limits::signed_in()` (120/min/user), `RequireVerifiedEmail` | Inertia page `settings/Notifications`, head title `Notifications` (` · APP_NAME`), prop `preferences`. Guest → `/login`; unverified → `/verify-email`. |
| POST | `/settings/notifications` | `notification_preferences::update` | Same group + `limits::notification_preferences()` (6/min/user) | 302 to `/settings/notifications` with session `status` `"Your notification preferences have been saved."`; validation errors redirect back with field errors; over limit 429. |
| GET | `/api/auth/notification-preferences` | `notification_preferences::show` (`src/http/handlers/api/notification_preferences.rs`) | `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail` | 200 `{"success":true,"message":"M_AUTH_NOTIFICATION_PREFERENCES","data":{...}}`. Guest 401 `E_UNAUTHENTICATED`; unverified 403 `E_FORBIDDEN`. |
| PATCH | `/api/auth/notification-preferences` | `notification_preferences::update` | Same as API GET + `limits::notification_preferences()` (6/min/user, shared count with web POST) | 200 `{"success":true,"message":"M_AUTH_UPDATE_NOTIFICATION_PREFERENCES","data":{...}}`; 422 `E_VALIDATION_ERROR` with `errors`; over limit 429 `E_TOO_MANY_REQUESTS`. |

### Request fields and validation rules

Web `POST /settings/notifications` (`application/x-www-form-urlencoded`, `UpdateNotificationPreferences`):

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `marketing` | `bool`, `#[serde(default)]` | Omitted = `false`; accepts `"on"`, `"1"`, `"0"`, `true`, `false` | `"The marketing field must be true or false."` under `marketing` |
| `product_updates` | `bool`, `#[serde(default)]` | Omitted = `false` | `"The product updates field must be true or false."` under `product_updates` |
| `onboarding` | `bool`, `#[serde(default)]` | Omitted = `false` | `"The onboarding field must be true or false."` under `onboarding` |

API `PATCH /api/auth/notification-preferences` (JSON, `PatchNotificationPreferences`):

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `marketing` | `Sometimes<bool>` | Omitted keeps the stored value | `"The marketing field must be true or false."` under `marketing` |
| `product_updates` | `Sometimes<bool>` | Omitted keeps the stored value | `"The product updates field must be true or false."` under `product_updates` |
| `onboarding` | `Sometimes<bool>` | Omitted keeps the stored value | `"The onboarding field must be true or false."` under `onboarding` |

Only these three fields are written. Extra fields such as `user_id`, `created_at` or `updated_at` are ignored and change nothing.

### Database and shared Rust contract

- Table `notification_preferences`:
  - `user_id` — `bigint` primary key, foreign key to `users(id)` with `ON DELETE CASCADE`.
  - `marketing` — `boolean` not null, default `false`.
  - `product_updates` — `boolean` not null, default `true`.
  - `onboarding` — `boolean` not null, default `true`.
  - `created_at`, `updated_at` — timestamps, default now.
  - Defaults applied by both the backfill and the `AFTER INSERT ON users` trigger on PostgreSQL.
- `src/models/notification_preferences.rs`:
  - `NotificationPreferences` serializes only `marketing`, `product_updates`, `onboarding`.
  - `NotificationPreferences::for_user(user_id: u64) -> laravel::Result<Option<NotificationPreferences>>`
  - `NotificationPreferences::save_for(user_id: u64, marketing: bool, product_updates: bool, onboarding: bool) -> laravel::Result<NotificationPreferences>`
  - `Default`: `marketing = false`, `product_updates = true`, `onboarding = true`.
- `src/notifications.rs`:
  - `pub enum NotificationKind { Always, Marketing, ProductUpdates, Onboarding }`
  - `pub enum PreferenceKey { Marketing, ProductUpdates, Onboarding }`
  - `NotificationKind::preference(self) -> Option<PreferenceKey>` (`Always` → `None`, marked as always sent).
  - `pub async fn should_send(user: &User, kind: NotificationKind) -> bool` (fail-closed on missing row or read error).
  - `pub async fn queue_if_allowed<F, Fut>(user: &User, kind: NotificationKind, queue: F) -> laravel::Result<()>` (single gate for every optional email).

### Page props

| Prop | Type | Value |
| --- | --- | --- |
| `preferences` | `{ marketing: boolean; product_updates: boolean; onboarding: boolean }` | The user's row from `notification_preferences`, or the documented defaults if the row is missing. On a new user: `{"marketing":false,"product_updates":true,"onboarding":true}`. |

The page also gets the shared props (`auth`, `name`, `locale`, `translations`, `status`, `codeText`). No other page prop is added.

### Message codes

| Code | English text | Change |
| --- | --- | --- |
| `M_AUTH_NOTIFICATION_PREFERENCES` | These are your notification preferences. | new; success `message` of `GET /api/auth/notification-preferences` |
| `M_AUTH_UPDATE_NOTIFICATION_PREFERENCES` | Your notification preferences have been saved. | new; success `message` of `PATCH /api/auth/notification-preferences` |

Errors use the existing codes `E_VALIDATION_ERROR`, `E_UNAUTHENTICATED`, `E_FORBIDDEN`, `E_TOO_MANY_REQUESTS` and `E_SERVER_ERROR`.

### Text keys

Each key is the English text. Keep the two groups apart:

- A **page text** is used with `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`. `tests/translations.rs` `pages_get_exactly_the_texts_that_they_show` fails when the list and the `t()` calls differ.
- A **server text** is used with `lang::get!` or `__(...)` and is not in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Notifications` | Notifications | existing (settings link, title, heading) |
| `Choose which optional emails you receive.` | Choose which optional emails you receive. | new (page description) |
| `Marketing` | Marketing | new (checkbox label) |
| `News, offers and announcements.` | News, offers and announcements. | new (field description) |
| `Product updates` | Product updates | new (checkbox label) |
| `New features and improvements.` | New features and improvements. | new (field description) |
| `Onboarding` | Onboarding | new (checkbox label) |
| `Guides to help you get started.` | Guides to help you get started. | new (field description) |
| `Security and account emails are always sent.` | Security and account emails are always sent. | new (always-on note) |
| `Save` | Save | existing (submit button) |

#### Server texts (`lang::get!`, `__(...)` in views, and framework validation; not in `PAGE_TEXTS`)

| Key | English text | Source |
| --- | --- | --- |
| `Your notification preferences have been saved.` | Your notification preferences have been saved. | web `status` in `notification_preferences::update`; English text of `M_AUTH_UPDATE_NOTIFICATION_PREFERENCES` |
| `These are your notification preferences.` | These are your notification preferences. | English text of `M_AUTH_NOTIFICATION_PREFERENCES` |
| `Manage email preferences` | Manage email preferences | footer link in `resources/views/mail/base.html` via `__()` |
| `The marketing field must be true or false.` | The marketing field must be true or false. | framework boolean error for `marketing` |
| `The product updates field must be true or false.` | The product updates field must be true or false. | framework boolean error for `product_updates` |
| `The onboarding field must be true or false.` | The onboarding field must be true or false. | framework boolean error for `onboarding` |

`Notifications` is also used as the head title with `lang::get!("Notifications")` and is already in `PAGE_TEXTS`. `All rights reserved.` is the existing footer text. This issue adds no `lang/<code>.json` file: English needs no file, and `tests/translations.rs` builds its own German test language from `app_texts()`.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Settings navigation | `navigation` "Settings", links "Appearance", "Profile", "Email", "Password", "Notifications", "Delete account", in this order |
| Current settings link | link "Notifications" has `aria-current="page"` on `/settings/notifications` |
| Page heading | heading "Notifications" |
| Checkboxes | controls named "Marketing", "Product updates", "Onboarding" (accessible names from their labels), with roles `checkbox`; checked states follow `preferences` |
| Always-on note | text "Security and account emails are always sent." |
| Submit button | button "Save" |
| Field with an error | checkbox has `aria-invalid="true"` and the error text as its accessible description; the same text shows below the field |
| Success message | region "Notifications" with the text "Your notification preferences have been saved." |
| Email footer link | link "Manage email preferences" with `href` equal to `<APP_URL>/settings/notifications` |

## Test plan

The new functional tests go in `tests/auth/notification_preferences.rs`, `tests/auth_api/notification_preferences.rs` and `tests/notifications.rs` (add each module to `tests/auth/main.rs`, `tests/auth_api/main.rs` or create `tests/notifications.rs` as a top-level test binary). The new browser test file is `e2e/notifications.spec.ts`.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/auth/notification_preferences.rs`: `a_signed_in_user_sees_the_notification_preferences_page` (component `settings/Notifications`, head title `Notifications · Acme`, `preferences` equals `{"marketing":false,"product_updates":true,"onboarding":true}`); extend `tests/app_name.rs` `each_page_title_ends_with_the_application_name` with `/settings/notifications` → `Notifications · Acme`; extend `tests/layout.rs` `settings_opens_the_first_settings_page` with `/settings/notifications` → component `settings/Notifications` | `e2e/notifications.spec.ts` test "US1 and US2 a signed-in user manages notification preferences": step US1.1 opens through settings nav "Notifications", checks title, heading, description, checkbox names and checked states, descriptions, always-on note, "Save", `aria-current`, `expectFitsEachScreen(page)` and keyboard `Tab`/`Space` | none |
| US1.2 / US1.3 | `users_can_change_their_notification_preferences` (POST all three `"1"`, then POST none: assert redirect to `notification_preferences::edit`, `status` `"Your notification preferences have been saved."`, database row after each save, `preferences` prop on the next GET; also POST with one omitted checkbox = `false`) | steps US1.2 and US1.3: tick "Marketing", untick "Product updates" and "Onboarding", click "Save", check toast and states after reload; then reverse and save again | none |
| US1.4 | none: layout and browser-only | step US1.1: `expectFitsEachScreen(page)`, then `Tab` reaches "Marketing", "Product updates", "Onboarding", "Save" in order and `Space` toggles a checkbox | none |
| US1.5 | extend `tests/layout.rs` `the_settings_pages_are_behind_sign_in` path lists with `/settings/notifications` (guest → `/login`, unverified → `/verify-email`) | extend `e2e/navigation.spec.ts` US2.10 path list with `/settings/notifications`; `e2e/notifications.spec.ts` step US1.5 checks guest and unverified redirects | none |
| US1.6 | `tests/auth/notification_preferences.rs`: `invalid_preferences_are_rejected` (POST `marketing=maybe`, redirect back with `marketing` invalid and `"The marketing field must be true or false."`, database row unchanged) | none: a browser checkbox only sends valid values | none |
| US2.1 / US2.3 | `tests/auth_api/notification_preferences.rs`: `users_get_their_notification_preferences` (200, `message` `M_AUTH_NOTIFICATION_PREFERENCES`, `data` exactly the three booleans with documented defaults, no other keys); `guests_cannot_read_or_update_notification_preferences` (401 `E_UNAUTHENTICATED`); `unverified_users_cannot_read_or_update_notification_preferences` (403 `E_FORBIDDEN`, row unchanged) | none: the browser uses the web form; the API contract is fully covered by functional tests | none |
| US2.2 | `users_can_update_their_notification_preferences` (PATCH `{"marketing":true,"onboarding":false}`: 200, `message` `M_AUTH_UPDATE_NOTIFICATION_PREFERENCES`, `data` `{"marketing":true,"product_updates":true,"onboarding":false}`, database row, `/settings/notifications` shows the saved values; extra fields ignored) | none: covered by the functional test | none |
| US2.4 | `invalid_preference_values_are_rejected` (PATCH `{"marketing":"maybe"}`: 422 `E_VALIDATION_ERROR`, `errors.marketing` equals `["The marketing field must be true or false."]`, row unchanged) | none: covered by the functional test | none |
| US3.1 | `tests/notifications.rs`: `an_onboarding_preference_off_suppresses_the_welcome_email` (`mail::fake()`, set `onboarding = false` on an unverified user, request and open the verification link; assert `VerifyYourEmail` queued, `Welcome` count is 0) | none: settings require a verified email, so the browser cannot switch off onboarding before the first Welcome; the functional test covers the real listener path | none |
| US3.2 / US3.3 | `tests/notifications.rs`: `each_optional_preference_controls_its_notification_kind` (for each of `Marketing`, `ProductUpdates`, `Onboarding`: `queue_if_allowed` with a real mailable from `app::mail` queues it when the preference is `true` and queues nothing when `false`; `should_send` matches) | none: the gate has no UI of its own | none |
| US3.4 | `tests/notifications.rs`: `a_missing_or_unreadable_preference_suppresses_optional_email` (delete the row with `db::query!`; assert `should_send` is `false`, `queue_if_allowed` queues nothing, and the structured `tracing::warn!` event has `user_id` and `kind` and no email address) | none: the failure case is not reachable from the browser | none |
| US4.1 | `tests/notifications.rs`: `account_and_security_emails_are_always_sent` (all three preferences `false`; assert all six always-sent mailables are queued through registration/resend verification, forgot-password, verification, password change, email change request/resend and account deletion, with the same subjects and links as before; `should_send(user, NotificationKind::Always)` is `true`) | `e2e/notifications.spec.ts` step US4: set all three checkboxes off and save, change the password via `/settings/password`, then assert `emailTo(request, email, 'Your password was changed')` arrives in Mailpit | none |
| US4.2 | `tests/notifications.rs`: `an_unreadable_preference_does_not_suppress_security_email` (delete the row, trigger forgot-password, assert `ResetYourPassword` is queued) | none: covered by the functional test | none |
| US5.1 | extend `tests/mail.rs` `assert_layout_dark_mode_and_text` to assert the HTML footer contains `"Manage email preferences"` and `href` `<APP_URL>/settings/notifications`, and the text part contains `"Manage email preferences"` and `/settings/notifications`; `tests/notifications.rs`: `optional_email_footer_links_to_notification_settings` (render each mailable with `APP_URL` set and assert the footer link) | `e2e/notifications.spec.ts` step US5: inspect the "Your password was changed" email from Mailpit, assert link "Manage email preferences" has `href` `<APP_URL>/settings/notifications`, and follow it to `/settings/notifications` after sign-in | none |
| US5.3 | extend `tests/mail.rs` `email_links_ignore_request_host_header` to assert the footer link does not contain `evil.example.test` and starts with `APP_URL` | none: the forged-host case is covered by the functional test | none |
| Defaults (new users) | `tests/notifications.rs`: `new_users_get_the_documented_defaults` (both `POST /register` and `User::factory().create()` yield a `notification_preferences` row with `marketing = false`, `product_updates = true`, `onboarding = true`; `should_send` returns `false` for `Marketing` and `true` for `ProductUpdates` and `Onboarding`) | step US1.1 checks the default checkbox states for a new account | none |
| Translations | `tests/translations.rs`: `the_notification_preferences_page_and_messages_use_the_language` (German test app: page texts, status message, API codes, invalid-value errors); extend `each_field_error_of_each_form_uses_the_language` with web POST and API PATCH invalid boolean cases; add `"marketing"`, `"product updates"`, `"onboarding"` to `FIELDS` | none: the browser test reads English names; the second language is covered by the functional test | none |

Notes for the browser tests:

- Make one verified account with `createAccount` in `e2e/notifications.spec.ts` and use it for all steps, to stay under the signed-in rate limit (120/min/user) and the notification-preferences limit (6/min/user). The steps use at most 3 saves.
- `e2e/mailbox.ts` exposes `emailTo(request, address, subject)` and `emailCountTo`. Use `emailTo` for the always-on password email and its footer link.
- Do not change the existing tab order of `e2e/profile.spec.ts` or `e2e/navigation.spec.ts` beyond adding `/settings/notifications` to the US2.10 path list.

## Out of scope

- Sending marketing, product-update or onboarding-sequence emails (only the preferences, the single check and the link are added; the emails arrive in later issues such as #32).
- Adding the in-app notification inbox (#18), `List-Unsubscribe` headers, one-click unsubscribe tokens or email digest scheduling.
- Adding a new shadcn/ui part, a new shared frontend component or a new language file.
- Changing the `/settings` redirect (still `/settings/appearance`) or adding a new API version (`/api/v1`).
- Changing the subjects, bodies or links of the seven existing mailables other than the shared footer link in `mail.base`.
- Adding a new config section in `src/config/` or changing `limits::email_to`.

## Open questions

None.

### Resolved decisions

1. `Welcome` (sent by `send_welcome_email` on `EmailVerified`) is the `Onboarding` email; the other six existing mailables are `Always`. This gives a real optional email path for the acceptance tests and matches the name "onboarding". Because settings pages require a verified email, a new user cannot switch off onboarding before their first Welcome; the preference governs `Welcome` when set before verification and the future onboarding sequence (#32).
2. The settings link is in the shared footer `resources/views/mail/base.html`, so every email (including future optional ones) has the link and no per-mailable plumbing is needed.
3. `RequireVerifiedEmail` applies to all four routes, matching every other settings page and `PATCH /api/auth/profile`.
4. The JSON endpoint has both `GET` and `PATCH /api/auth/notification-preferences`, with `Envelope<NotificationPreferences>` and the two new `M_AUTH_*` codes, so a JSON client can read and change the same preferences as the page.
