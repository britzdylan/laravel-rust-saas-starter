# #14 Let a user change the email address in two steps

## Goal

A signed-in user with a verified email address can request an email address change from `/settings/email` using the new address and their current password. The old address stays active for sign-in and account mail until the user opens a one-time confirmation link sent to the new address.

## User stories

In the cases below, the signed-in, verified user is Ada Lovelace with email `ada@example.com` and password `Secret123`. Another verified user, Grace Hopper, has email `grace@example.com`.

### US1: As a signed-in user, I can open the email settings page

- Good cases:
  - US1.1: On a wide screen, open `/settings/appearance`, then click the link "Email" in the navigation "Settings". Result: the URL is `/settings/email`. The browser title is "Email · <APP_NAME>". The heading is "Email" and the description is "Change your email address. Your current address stays active until you confirm the new one.". The page shows the current email `ada@example.com`, the fields "New email" and "Current password", and the button "Request email change". When no change is pending, no pending email notice, "Resend confirmation" button, or "Cancel request" button shows. The link "Email" has `aria-current="page"`. The focus starts on "New email".
  - US1.2: Open `/settings/email` on a narrow screen (375 px) and a wide screen (1280 px), with a light and a dark device. Result: the page does not scroll sideways (`scrollWidth <= clientWidth` of the document element), the `font-family` of `body` contains `Geist`, and with a dark device `<html>` has the class `dark` and `body` has another background colour than with a light device. With the keyboard, `Tab` goes from "New email" to "Current password" and then to the button "Request email change", in this order.
- Bad cases:
  - US1.3: Open `/settings/email` without sign-in. Result: the URL is `/login`. For an account whose email is not verified, the URL is `/verify-email`.

### US2: As a signed-in user, I can request an email change

- Good cases:
  - US2.1: Fill "New email" with `Ada.New@Example.com` and "Current password" with `Secret123`, then click "Request email change". Result: the URL stays `/settings/email`. The region "Notifications" shows "We sent a confirmation link to your new email address.". The address is stored lowercased in `users.pending_email` as `ada.new@example.com`. `users.email` is still `ada@example.com`. The page shows the pending address `ada.new@example.com` with the buttons "Resend confirmation" and "Cancel request". Sign-in still works with `ada@example.com`, and `ada.new@example.com` fails on `/login` with "These credentials do not match our records.".
  - US2.2: The request in US2.1 queues two emails: one `ConfirmEmailChange` email to `ada.new@example.com` (subject "Confirm your new email address", link valid for 120 minutes) and one `EmailChangeRequested` notice email to `ada@example.com` (subject "Email change requested", showing `ada.new@example.com`). A refused request queues no email.
  - US2.3: With the German language (browser `Accept-Language: de` or `users.locale = "de"`), open `/settings/email`, submit a wrong password, submit a valid request, and confirm it. Result: the page texts, status messages, validation errors, and both email subjects and bodies use German.
- Bad cases:
  - US2.4: Fill "New email" with `ada@example.com` (or `ADA@example.com`) and "Current password" with `Secret123`. Result: the URL stays `/settings/email`. "New email" has `aria-invalid="true"` and the error "The new email address must be different from your current email address.". `pending_email` does not change, and no email is queued.
  - US2.5: Fill "New email" with `grace@example.com` (belongs to another account) and "Current password" with `Secret123`. Result: the URL stays `/settings/email`. "New email" has `aria-invalid="true"` and the error "The email has already been taken.". `pending_email` does not change, and no email is queued.
  - US2.6: Fill "New email" with `ada.new@example.com` and "Current password" with `Wrong12345`. Result: the URL stays `/settings/email`. "Current password" has `aria-invalid="true"` and the error "The password is incorrect.". The password field is empty. `pending_email` does not change, and no email is queued.
  - US2.7: Fill "New email" with `not-an-email` and "Current password" with `Secret123`. Result: the URL stays `/settings/email`. "New email" has `aria-invalid="true"` and the error "The email field must be a valid email address.". `pending_email` does not change, and no email is queued.
  - US2.8: Submit `POST /settings/email` seven times in one minute for the same user. Result: the seventh request answers with status 429 and a `Retry-After` header, and changes nothing.

### US3: As a signed-in user, I can confirm, resend, or cancel a pending email change

- Good cases:
  - US3.1: As the signed-in user Ada, open the confirmation link from the `ConfirmEmailChange` email within 2 hours while `ada.new@example.com` is free. Result: the user is redirected to `/settings/email`. The region "Notifications" shows "Your email address has been changed.". `users.email` is now `ada.new@example.com`, `users.email_verified_at` is set to the current time, `users.pending_email` is `null`, and `users.pending_email_token` is `null`. The pending notice is gone. An `EmailChanged` event is dispatched with `user_id`, `old_email: "ada@example.com"`, and `new_email: "ada.new@example.com"`. After sign-out, `ada.new@example.com` signs in with `Secret123`, and `ada@example.com` fails with "These credentials do not match our records.".
  - US3.2: While `ada.new@example.com` is pending, click "Resend confirmation". Result: the URL stays `/settings/email`. The region "Notifications" shows "We sent a new confirmation link to your new email address.". A new `ConfirmEmailChange` email is queued to `ada.new@example.com` with a new token. The previous confirmation link no longer works.
  - US3.3: While `ada.new@example.com` is pending, click "Cancel request". Result: the URL stays `/settings/email`. The region "Notifications" shows "Your email change request has been cancelled.". `users.pending_email` and `users.pending_email_token` are cleared to `null`. The pending notice is gone. Opening the previously sent confirmation link fails with status message "That email change link has expired or is invalid. Please request a new one." and leaves `users.email` as `ada@example.com`.
- Bad cases:
  - US3.4: Open the same confirmation link a second time after US3.1. Result: redirect to `/settings/email` with status "That email change link has expired or is invalid. Please request a new one.". `users.email` does not change and no second `EmailChanged` event is dispatched.
  - US3.5: Travel forward 2 hours and 1 second, then open the confirmation link. Result: redirect to `/settings/email` with status "That email change link has expired or is invalid. Please request a new one.". `users.email` stays `ada@example.com`, `pending_email` stays `ada.new@example.com`, and no `EmailChanged` event is dispatched.
  - US3.6: Request a change to `ada.new@example.com` (gets link 1), then submit a newer change request to `ada.other@example.com` (or again to `ada.new@example.com`, gets link 2), then open link 1. Result: redirect to `/settings/email` with status "That email change link has expired or is invalid. Please request a new one.". `users.email` stays `ada@example.com`, and link 2 still works.
  - US3.7: Request a change to `taken@example.com` while it is free. Before confirming, another account registers with `taken@example.com`. Then Ada opens the confirmation link. Result: redirect to `/settings/email` with status "That email address is already taken. Please request a different one.". `users.email` stays `ada@example.com`, `pending_email` and `pending_email_token` are cleared, and no `EmailChanged` event is dispatched.
  - US3.8: Open an email change confirmation link as a different signed-in user (Grace). Result: redirect to `/settings/email` with status "That email change link has expired or is invalid. Please request a new one.". Neither user's email changes.
  - US3.9: Open an email change confirmation link path rewritten to `/verify-email/{id}/{token}` (sign-up verification handler). Result: the sign-up verification handler rejects it (does not verify or change any email). Open a sign-up verification link path rewritten to `/settings/email/confirm/{id}/{hash}` (email change handler). Result: redirect to `/settings/email` with status "That email change link has expired or is invalid. Please request a new one." and no email changes.
  - US3.10: Open the confirmation link without sign-in. Result: redirect to `/login`.
  - US3.11: Click "Resend confirmation" or "Cancel request" when no email change is pending (`POST /settings/email/resend` or `DELETE /settings/email`). Result: redirect to `/settings/email`, no email is queued, and no user field changes.

## Packages

### Requirements

1. Store a pending email address and a one-time token on `users`.
2. Validate the new email (`required`, `email`, `max_length(254)`, unique on `users.email`, different from current `user.email`) and verify `current_password`.
3. Generate temporary signed confirmation links valid for 2 hours, separate from sign-up email verification links.
4. Queue a confirmation email to the new address and a notice email to the old address.
5. Re-check email uniqueness on confirmation, move `pending_email` to `email`, mark `email_verified_at`, clear pending fields, and dispatch `EmailChanged`.
6. Apply per-user and per-address rate limits.
7. Provide a settings UI showing the current email, the change form, and pending state with resend and cancel actions.

### Candidates

| Candidate | Meets | Notes |
| --- | --- | --- |
| Framework `laravel-rust` 0.7.0 (`urls.md` "Signed URLs", `validation.md`, `events.md`, `mail.md`, `rate-limiting.md`) | 2, 3, 4 (transport), 5 (events), 6 (middleware) | `url::temporary_signed_route(..., 2.hours(), ...)` and `request.has_valid_signature()` handle signed expiring links. `current_password`, `email`, `max_length(254)`, and `unique` are built in. `#[derive(Event)]`, `Mailable`, and `Throttle` are built in. `verification.md` "Changing a user's email" only shows immediate update + `email_verified_at: None`, which issue #14 explicitly forbids. |
| Application (`src/http/limits.rs`, `src/mail.rs`, `resources/views/mail/base.html`, `resources/js/components/Input.tsx`, `resources/js/components/ui/button.tsx`, `resources/js/layouts/SettingsLayout.tsx`) | 6, 7 | Reuses existing limits, mail layout, form controls, and settings layout. No new shadcn/ui part or npm package is needed. |
| `cargo search laravel-rust email --limit 5` | none | Found `laravel-rust-email-validator`, `campaigns-for-rust-laravel`, `laravel-template-engine`, `laravel-imap-client`, `laravel-rust-email-validation-core`. None provide a two-step email change flow. |

Share of work that we must write: about 20% or more of the flow logic (migration, handler module, event struct, two mailables and views, and one settings page), using the framework primitives for signing, validation, mail, events, and throttling.

**Decision: build the feature with the framework and existing application parts. Add no package.**

## Backend tasks

- [ ] `database/migrations/<timestamp>_add_pending_email_to_users_table.rs`: forward-only migration adding nullable string columns `pending_email` and `pending_email_token` to `users`.
- [ ] `src/models/user.rs`: add `pub pending_email: Option<String>` and `#[serde(skip)] pub pending_email_token: Option<String>` to `User`.
- [ ] `src/events/mod.rs` and `src/events/auth.rs`: add `pub mod events;` in `src/lib.rs`, and define `#[derive(Event, Clone, Debug)] pub struct EmailChanged { pub user_id: u64, pub old_email: String, pub new_email: String }`.
- [ ] `src/mail.rs` and `resources/views/mail/`:
  - Add `ConfirmEmailChange` (`#[mail(subject = "Confirm your new email address", view = "mail.confirm-email-change")]`) with `url: String` and `minutes: u64` (120).
  - Add `EmailChangeRequested` (`#[mail(subject = "Email change requested", view = "mail.email-change-requested")]`) with `first_name: String` and `new_email: String`.
  - Add `resources/views/mail/confirm-email-change.html` and `resources/views/mail/email-change-requested.html`, both extending `mail.base` and using `__()` for all text.
- [ ] `src/http/limits.rs`: add:
  - `pub fn email_changes() -> Throttle { per_minute(6, "email-change") }`
  - `pub fn email_change_resends() -> Throttle { per_minute(6, "email-change-resend") }`
  - `pub fn email_change_confirms() -> Throttle { per_minute(6, "email-change-confirm") }`
- [ ] `src/http/handlers/email_changes.rs`: new module and `pub mod email_changes;` in `src/http/handlers/mod.rs`.
  - `#[laravel::input] #[validate(authenticated)] pub struct RequestEmailChange`:
    - `#[transform(lowercase)] #[validate(required, email, max_length(254), unique(User::email, ignore = user))] pub email: String` (`ignore = user` lets the handler return the dedicated same-email error message below.)
    - `#[validate(required, current_password)] pub current_password: Password`
  - `edit(Authenticated(user): Authenticated<User>) -> Page`: set head title `lang::get!("Email")` and render `"settings/Email"` with `props! { pending_email => user.pending_email }`.
  - `store(Authenticated(mut user): Authenticated<User>, Valid(form): Valid<RequestEmailChange>) -> laravel::Result<Redirect>`:
    - If `form.email == user.email.to_lowercase()`, return validation error on `email` with `lang::get!("The new email address must be different from your current email address.")`.
    - Call `limits::email_to(&form.email).await?`. This intentionally runs after validation and the same-email check so bad requests on this authenticated route do not consume email quota. Do **not** apply `limits::email_to(&user.email)` to the notice email; the route is already protected by `Authenticate` and `limits::email_changes()` (6/min/user), and limiting `user.email` would block legitimate retries after a typo.
    - Generate a 64-byte random token via the framework helper. Because `laravel::crypt::hmac` is `pub(crate)` in `laravel-rust` 0.7.0, store `pending_email = Some(form.email.clone())` and `pending_email_token = Some(token_hash)` on `user`, where `token_hash` is computed with `laravel::hash::make` (bcrypt) rather than plaintext.
    - Build `url = url::temporary_signed_route(confirm, 2.hours(), (user.id, &token))?`.
    - Queue `ConfirmEmailChange` to `Address::new(&form.email).with_name(user.full_name()).with_locale(locale)`.
    - Queue `EmailChangeRequested` to `Address::new(&user.email).with_name(user.full_name()).with_locale(lang::locale())` (old address, using `lang::locale()` so `Accept-Language: de` works when `users.locale` is `None`).
    - Redirect to `edit` with `status`: `lang::get!("We sent a confirmation link to your new email address.")`.
  - `resend(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect>`:
    - If `user.pending_email` is `None`, redirect to `edit`.
    - Call `limits::email_to(&pending_email).await?`.
    - Generate a new 64-byte random token and hash it with `laravel::hash::make`. Update `users.pending_email_token` conditionally where `id == user.id` and `pending_email` still equals the read value (so a concurrent cancel or new request does not race). Queue `ConfirmEmailChange` with a new 2-hour temporary signed URL only when one row changed.
    - Redirect to `edit` with `status`: `lang::get!("We sent a new confirmation link to your new email address.")` (when one row changed; otherwise redirect to `edit` without sending mail).
  - `destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect>`:
    - If `user.pending_email` is `Some(_)`, clear `pending_email` and `pending_email_token` to `None`.
    - Redirect to `edit` with `status`: `lang::get!("Your email change request has been cancelled.")` (when cleared; no status if nothing was pending).
  - `confirm(request: Request, Authenticated(mut user): Authenticated<User>, Path((id, token)): Path<(u64, String)>) -> laravel::Result<Redirect>`:
    - Check `request.has_valid_signature()`, `id == user.id`, `user.pending_email.is_some()`, and verify `token` against `user.pending_email_token` with `laravel::hash::check` (bcrypt constant-time check). If any check fails, redirect to `edit` with `status`: `lang::get!("That email change link has expired or is invalid. Please request a new one.")`.
    - Check if another user row already has `email == pending_email` (with `id != user.id`). If taken, clear `pending_email` and `pending_email_token`, and redirect to `edit` with `status`: `lang::get!("That email address is already taken. Please request a different one.")`.
    - Store `old_email = user.email.clone()` and `new_email = pending_email.clone()`.
    - Atomically update `users` conditionally on `id == user.id`, `pending_email == Some(new_email)`, and `pending_email_token == Some(stored_hash)` (or inside a transaction with a row lock): set `email = new_email`, `email_verified_at = Some(laravel::now())`, `pending_email = None`, `pending_email_token = None`.
    - If the update hits a unique violation (`23505`), clear `pending_email` and `pending_email_token`, and redirect to `edit` with `status`: `lang::get!("That email address is already taken. Please request a different one.")`.
    - If zero rows changed (e.g. concurrent confirm, cancel, or newer request), redirect to `edit` with `status`: `lang::get!("That email change link has expired or is invalid. Please request a new one.")` and do not dispatch `EmailChanged`.
    - When one row changed, dispatch `EmailChanged { user_id: user.id, old_email, new_email }.dispatch().await?`.
    - Redirect to `edit` with `status`: `lang::get!("Your email address has been changed.")`.
- [ ] `src/routes/web.rs`: inside the signed-in, verified group that holds `/settings/profile` and `/settings/password`, add:
  - `route.get("/settings/email", email_changes::edit);`
  - `route.post("/settings/email", email_changes::store).middleware(limits::email_changes());`
  - `route.post("/settings/email/resend", email_changes::resend).middleware(limits::email_change_resends());`
  - `route.delete("/settings/email", email_changes::destroy);`
  - `route.get("/settings/email/confirm/{id}/{token}", email_changes::confirm).middleware(limits::email_change_confirms());`
- [ ] `src/lang.rs` `PAGE_TEXTS`: add the new page texts listed in the Contract section (keep alphabetical order).

Note: `confirm` should also be reachable by a signed-in user whose `email_verified_at` is set (it already is in the verified group because only verified users can request an email change).

## Frontend tasks

- [ ] `resources/js/types/index.ts`: add `pending_email: string | null;` to `User`.
- [ ] `resources/js/pages/settings/Email.tsx`: new page component for `settings/Email`.
  - Props: `{ pending_email: string | null }`.
  - Use `SettingsLayout` with `title={t('Email')}` and `description={t('Change your email address. Your current address stays active until you confirm the new one.')}`.
  - Show current email using `t('Current email: :email', { email: user.email })`.
  - When `pending_email` is present, show a notice with `t('Pending email: :email', { email: pending_email })` and two inline actions:
    - `<Form action="/settings/email/resend" method="post">` with `Button` (`variant="outline"`, `type="submit"`, `disabled={processing}`) labelled `t('Resend confirmation')`.
    - `<Form action="/settings/email" method="delete">` with `Button` (`variant="ghost"`, `type="submit"`, `disabled={processing}`) labelled `t('Cancel request')`.
  - Request form: `<Form action="/settings/email" method="post" resetOnSuccess resetOnError={['current_password']} className="flex flex-col gap-4">` with:
    1. `Input` `label={t('New email')}`, `name="email"`, `type="email"`, `autoComplete="email"`, `required`, `autoFocus`, `error={errors.email}`.
    2. `Input` `label={t('Current password')}`, `name="current_password"`, `type="password"`, `autoComplete="current-password"`, `required`, `error={errors.current_password}`.
    3. `Button` `type="submit"` `disabled={processing}` with `{t('Request email change')}`.
- [ ] `resources/js/layouts/SettingsLayout.tsx`: add `{ href: '/settings/email', label: t('Email') }` to `pages` between `Profile` and `Password`.
- [ ] Check the page at 375 px and 1280 px, in light and dark, and with the keyboard only. Run `npm run check:fix`, `npm run types:check`, and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/settings/email` | `email_changes::edit` | `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail` | Inertia page `settings/Email`, head title `Email` (` · APP_NAME`), prop `pending_email`. Guest -> `/login`; unverified -> `/verify-email`. |
| POST | `/settings/email` | `email_changes::store` | Same group + `limits::email_changes()` (6/min/user) + `limits::email_to(&form.email)` | 302 to `/settings/email` with `status` "We sent a confirmation link to your new email address.". Validation error redirects back with errors. Over limit -> 429. |
| POST | `/settings/email/resend` | `email_changes::resend` | Same group + `limits::email_change_resends()` (6/min/user) + `limits::email_to(&pending_email)` | 302 to `/settings/email` with `status` "We sent a new confirmation link to your new email address.". No pending email -> 302 with no mail. |
| DELETE | `/settings/email` | `email_changes::destroy` | Same group | Clears `pending_email` and `pending_email_token`. 302 to `/settings/email` with `status` "Your email change request has been cancelled.". |
| GET | `/settings/email/confirm/{id}/{token}` | `email_changes::confirm` | Same group + `limits::email_change_confirms()` (6/min/user) | Valid, free -> updates email, verifies, clears pending fields, dispatches `EmailChanged`, 302 to `/settings/email` with `status` "Your email address has been changed.". Invalid/expired/cancelled/superseded -> 302 with error status. Taken -> clears pending, 302 with taken status. |

### Request fields and validation rules

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `email` | string | `transform(lowercase)`, `required`, `email`, `max_length(254)`, `unique(User::email, ignore = user)`, different from `user.email` | "The email field must be a valid email address.", "The email has already been taken.", or "The new email address must be different from your current email address." |
| `current_password` | string (`laravel::hash::Password`) | `required`, `current_password` | "The password is incorrect." |

### Page props

| Prop | Type | Value |
| --- | --- | --- |
| `pending_email` | `string \| null` | The user's `pending_email` column value, or `null` when no change is pending. |

`pending_email_token` is never sent to the client (`#[serde(skip)]`).

### Message codes

None. This issue adds no API endpoint.

### Text keys

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Email` | Email | existing (now also settings link, title, heading) |
| `Current password` | Current password | existing |
| `Change your email address. Your current address stays active until you confirm the new one.` | Change your email address. Your current address stays active until you confirm the new one. | new |
| `Current email: :email` | Current email: :email | new |
| `Pending email: :email` | Pending email: :email | new |
| `New email` | New email | new |
| `Request email change` | Request email change | new |
| `Resend confirmation` | Resend confirmation | new |
| `Cancel request` | Cancel request | new |

#### Server texts (`lang::get!`, mail views, and validation; not in `PAGE_TEXTS`)

| Key | English text | Source |
| --- | --- | --- |
| `We sent a confirmation link to your new email address.` | We sent a confirmation link to your new email address. | `email_changes::store` |
| `We sent a new confirmation link to your new email address.` | We sent a new confirmation link to your new email address. | `email_changes::resend` |
| `Your email change request has been cancelled.` | Your email change request has been cancelled. | `email_changes::destroy` |
| `Your email address has been changed.` | Your email address has been changed. | `email_changes::confirm` |
| `That email change link has expired or is invalid. Please request a new one.` | That email change link has expired or is invalid. Please request a new one. | `email_changes::confirm` |
| `That email address is already taken. Please request a different one.` | That email address is already taken. Please request a different one. | `email_changes::confirm` |
| `The new email address must be different from your current email address.` | The new email address must be different from your current email address. | `email_changes::store` |
| `Confirm your new email address` | Confirm your new email address | `ConfirmEmailChange` subject & view |
| `Use the button below to confirm the new email address for your :app account.` | Use the button below to confirm the new email address for your :app account. | `confirm-email-change.html` |
| `Confirm email address` | Confirm email address | `confirm-email-change.html` |
| `This link expires in :minutes minutes. If you didn't request this change, you can ignore this email.` | This link expires in :minutes minutes. If you didn't request this change, you can ignore this email. | `confirm-email-change.html` |
| `Email change requested` | Email change requested | `EmailChangeRequested` subject & view |
| `Hi :name, a request was made to change the email address on your :app account to :email.` | Hi :name, a request was made to change the email address on your :app account to :email. | `email-change-requested.html` |
| `Your current email address stays active until you confirm the new one. If you didn't make this request, change your password right away and contact support.` | Your current email address stays active until you confirm the new one. If you didn't make this request, change your password right away and contact support. | `email-change-requested.html` |

## Test plan

New functional tests go in `tests/auth/email_changes.rs` (add `mod email_changes;` to `tests/auth/main.rs`). New browser test goes in `e2e/email-change.spec.ts`.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `a_signed_in_user_sees_the_email_settings_page`; extend `tests/app_name.rs` and `tests/layout.rs` | `e2e/email-change.spec.ts`: open from settings nav, check title, heading, description, fields, button, `aria-current`, focus | none |
| US1.2 | none (layout/browser-only) | `e2e/email-change.spec.ts`: `expectFitsEachScreen(page)`, keyboard `Tab` order | none |
| US1.3 | extend `tests/layout.rs` `the_settings_pages_are_behind_sign_in` | extend `e2e/navigation.spec.ts` | none |
| US2.1 | `users_can_request_an_email_change` (lowercased `pending_email`, old `email` active, old signs in, new fails) | `e2e/email-change.spec.ts`: request change, see toast and pending notice with buttons | none |
| US2.2 | `users_can_request_an_email_change` (`ConfirmEmailChange` to new, `EmailChangeRequested` to old); bad cases assert no mail | `e2e/email-change.spec.ts`: verify both emails arrive in Mailpit | none |
| US2.3 | `tests/translations.rs`: `the_email_change_page_and_emails_use_the_language` | none (covered by functional test) | none |
| US2.4 | `requesting_the_current_email_is_refused` (same case and uppercase) | `e2e/email-change.spec.ts`: submit current email, check error & `aria-invalid` | none |
| US2.5 | `requesting_another_users_email_is_refused` | none (covered by functional test) | none |
| US2.6 | `a_wrong_current_password_is_refused` | `e2e/email-change.spec.ts`: submit wrong password, check error & empty password | none |
| US2.7 | `an_invalid_email_is_refused` | none (covered by functional test) | none |
| US2.8 | `tests/rate_limits.rs`: `email_changes_are_limited_for_each_user` | none (covered by functional test) | none |
| US3.1 | `confirming_moves_the_email_verifies_it_and_dispatches_event` (also checks sign-in with new and old email) | `e2e/email-change.spec.ts`: click link from Mailpit, see toast, sign out, sign in with new email | none |
| US3.2 | `resending_issues_a_new_link_and_invalidates_the_old_one` | `e2e/email-change.spec.ts`: click "Resend confirmation", verify toast and new email | none |
| US3.3 | `cancelling_clears_pending_email_and_invalidates_the_link` | `e2e/email-change.spec.ts`: click "Cancel request", verify notice removed | none |
| US3.4 | `a_confirmation_link_works_only_once` | none (covered by functional test) | none |
| US3.5 | `an_expired_confirmation_link_fails` (`app.travel(2.hours() + 1.second())`) | none (covered by functional test) | none |
| US3.6 | `a_newer_request_invalidates_the_previous_link` (both different address and same address) | none (covered by functional test) | none |
| US3.7 | `confirming_an_email_taken_after_request_fails` | none (covered by functional test) | none |
| US3.8 | `another_user_cannot_confirm_the_link` | none (covered by functional test) | none |
| US3.9 | `email_change_and_signup_verification_links_are_not_interchangeable` | none (covered by functional test) | none |
| US3.10 | `guests_are_redirected_to_login_from_confirmation_link` | none (covered by functional test) | none |
| US3.11 | `resend_and_cancel_without_pending_email_do_nothing` | none (covered by functional test) | none |

## Out of scope

- An API endpoint (JSON routes under `/api/auth/email`). Issue #14 does not ask for one.
- Billing listeners for `EmailChanged`. Issue #14 only dispatches the event so billing can use it later.
- Signing out other sessions on email change.
- Changing the sign-up email verification flow.
- Adding a new language file in `lang/`.

## Decisions

The orchestrator answered the open questions of this spec.

1. **Page location.** Use a dedicated `/settings/email` page with an "Email" link in `SettingsLayout`.
2. **Sign-in on confirmation link.** Require `Authenticate` on `GET /settings/email/confirm/{id}/{token}`.
3. **Token invalidation on resend.** Generate a new token on resend so the previous link stops working.
4. **Rate limits.** Use 6 requests per minute per user for `email-change`, `email-change-resend`, and `email-change-confirm`, plus `limits::email_to` on the new address.
5. **Confirm action error handling.** Redirect to `/settings/email` with a clear `status` message.
