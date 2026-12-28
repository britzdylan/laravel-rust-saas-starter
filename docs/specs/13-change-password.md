# #13 Let a signed-in user change the password

## Goal

A signed-in user with a verified email address can change their password from `/settings/password`. They give the current password, the new password and its confirmation. The current device stays signed in, the other sessions are signed out, and the existing "Your password was changed" email is queued one time.

## User stories

### US1: As a signed-in user, I can open the password page from settings

- Good cases:
  - US1.1: On a wide screen, open `/settings/appearance`, then click the link "Password" in the navigation "Settings". Result: the URL is `/settings/password`. The browser title is "Password · <APP_NAME>". The heading is "Password" and the description is "Your other sessions will be signed out.". The form has the fields "Current password", "New password" and "Confirm password", and the button "Change password". The link "Password" has `aria-current="page"`, and the link "Appearance" does not. The focus starts on "Current password".
  - US1.2: Open `/settings/password` on a narrow screen (375 px) and a wide screen (1280 px), with a light and a dark device. Result: the page does not scroll sideways (`scrollWidth <= clientWidth` of the document element), the `font-family` of `body` contains `Geist`, and with a dark device `<html>` has the class `dark` and `body` has another background colour than with a light device. With the keyboard, `Tab` goes from "Current password" to "New password", "Confirm password" and the button "Change password", in this order.
- Bad cases:
  - US1.3: Open `/settings/password` without sign-in. Result: the URL is `/login`. For an account whose email is not verified, the URL is `/verify-email`.

### US2: As a signed-in user, I can change my password

In the cases below, the account starts with the password `Secret123` and the user is named Ada. A "second session" is a second sign-in of the same user with its own cookies.

- Good cases:
  - US2.1: Fill "Current password" with `Secret123`, "New password" with `Changed456` and "Confirm password" with `Changed456`, then click "Change password". Result: the URL stays `/settings/password`. The region "Notifications" shows "Your password has been changed.". The three password fields are empty, and the user is still signed in (`/dashboard` shows "Hello, Ada"). After sign-out, `Changed456` signs in and reaches `/dashboard`. `Secret123` stays on `/login` with the error "These credentials do not match our records.".
  - US2.2: A second session of the same user is signed in before the change in US2.1. Result: the first session stays signed in, and the next visit of the second session to `/dashboard` goes to `/login`.
  - US2.3: The change in US2.1 queues exactly one email of type `PasswordChanged` to the user's address. Result: the address gets one email with subject "Your password was changed" and the existing mail content. A refused request queues no email.
  - US2.4: With the German language (browser `Accept-Language: de` or `users.locale = "de"`), open the page, submit a wrong current password and then submit a correct change. Result: the heading, description, labels, button and message "Your password has been changed." are German. The error "The password is incorrect." is German. For a user whose language is German, the email subject and body are German.
- Bad cases:
  - US2.5: Fill "Current password" with `Wrong12345`, "New password" with `Changed456` and "Confirm password" with `Changed456`. Result: the URL stays `/settings/password`. "Current password" has `aria-invalid="true"` and the accessible description "The password is incorrect.", and the same text shows under the field. All three password fields are empty. No message "Your password has been changed." shows. The password does not change: `Secret123` still signs in, the second session stays signed in, and no email is queued.
  - US2.6: Fill "Current password" with `Secret123`, "New password" with `Changed456` and "Confirm password" with `Changed457`. Result: the URL stays `/settings/password`. "New password" has `aria-invalid="true"` and the accessible description "The password field confirmation does not match.", and the same text shows under the field. All three password fields are empty. The password does not change and no email is queued.
  - US2.7: Fill "Current password" with `Secret123`, "New password" with `Secretabc` and "Confirm password" with `Secretabc`. Result: the URL stays `/settings/password`. "New password" has `aria-invalid="true"` and the accessible description "The password field must contain at least one number.", and the same text shows under the field. All three password fields are empty. The password does not change and no email is queued.
  - US2.8: Submit `POST /settings/password` seven times in one minute for the same user. Result: the seventh request answers with status 429 and a `Retry-After` header, and changes nothing. Another signed-in user is not refused. After one minute, the user can submit again.

## Packages

### Requirements

1. A settings form with current password, new password and confirmation.
2. `current_password` validation against the signed-in user.
3. The application's `PasswordRule` and the `confirmed` rule on the new password.
4. Hash and store the new password, keep the current device signed in, and sign out the other sessions.
5. Queue the existing `PasswordChanged` email.
6. A rate limit on the request.
7. Fields with labels and errors, a settings navigation entry, and a message after success.

### Candidates

| Candidate | Meets | Notes |
| --- | --- | --- |
| Framework `laravel-rust` 0.7.0 (`authentication.md` "Changing a password", `validation.md` "Current password", `events.md`, `rate-limiting.md`) | 1 (server side), 2, 3, 4, 5, 6 | `Auth::update_password` hashes and stores the password, keeps the current session, destroys the user's other sessions and remember cookies, and dispatches `PasswordUpdated<User>`. `current_password` and `confirmed` are built-in rules. Listeners are discovered with `#[listener]`. `Throttle` and `limits.rs` give the limit. |
| Application: `resources/js/components/Input.tsx`, `resources/js/components/ui/button.tsx`, `resources/js/layouts/SettingsLayout.tsx`, Inertia `<Form>` | 1 (screen), 7 | No new screen part is needed. The form uses the existing `Input` (shadcn/ui `field` and `input`), `Button`, `SettingsLayout` and toast through `status`. |
| Application: existing `PasswordChanged` mailable and `send_password_changed_email` listener | 5 | The mailable and its view exist. We add one listener function for `PasswordUpdated<User>` that reuses it. |
| Rust or npm package | none needed | The framework has every server requirement and the application has every screen part. No external candidate was needed. |

Share of work that we must write: about 10% or less (one handler module with two functions, one route, one listener function, one `limits.rs` function, one page and one settings entry). The framework supplies the password hashing, session invalidation, validation and event.

**Decision: build the feature with the framework and the existing application parts. Add no package.**

## Backend tasks

- [ ] `src/http/limits.rs`: add `pub fn password_changes() -> Throttle { per_minute(6, "password-change") }`. It counts per signed-in user because the route runs after `Authenticate`. It shares no bucket with another limit.
- [ ] `src/http/handlers/passwords.rs`: new module and `pub mod passwords;` in `src/http/handlers/mod.rs`.
  - `#[laravel::input] #[validate(authenticated)] pub struct UpdatePassword` with:
    - `#[validate(required, current_password)] pub current_password: Password`
    - `#[validate(required, password, confirmed)] pub password: Password`
  - `pub async fn edit() -> Page`: set the head title with `head::merge(Head::new().title(lang::get!("Password")))`, and render `"settings/Password"` with no page props (`props! {}`).
  - `pub async fn update(auth: Auth<User>, Valid(form): Valid<UpdatePassword>) -> laravel::Result<Redirect>`: call `auth.update_password(&form.password).await?` and return `Ok(redirect!(passwords::edit).with("status", lang::get!("Your password has been changed.")))`. Do not add a separate session sign-out step: `update_password` does it and keeps the current device signed in.
- [ ] `src/listeners/auth.rs`: add a `#[listener]` function for `Event<PasswordUpdated<User>>` that queues the existing `PasswordChanged` mail to the user, exactly as the existing listener for `Event<PasswordReset<User>>` does. Keep the `PasswordReset<User>` listener for the reset flow. Share one private helper so the mail data and recipient stay the same. Do not listen to `OtherDevicesLoggedOut<User>`.
- [ ] `src/routes/web.rs`: inside the signed-in, email-verified group that holds `/settings/appearance`, add:
  - `route.get("/settings/password", passwords::edit);`
  - `route.post("/settings/password", passwords::update).middleware(limits::password_changes());`
  Import `passwords` from `crate::http::handlers`. The group's `Authenticate`, `limits::signed_in()` and `RequireVerifiedEmail` stay as they are.
- [ ] `src/lang.rs`: add these page texts to `PAGE_TEXTS` (keep the list in its current order): `"Current password"`, `"Change password"`, `"Your other sessions will be signed out."`. The texts `"Password"`, `"New password"` and `"Confirm password"` are already in the list. The success text `"Your password has been changed."` is a server text only: the handler sets it with `lang::get!` for the shared `status` prop, and no page calls `t()` with it. Do not add it to `PAGE_TEXTS`; `tests/translations.rs` `pages_get_exactly_the_texts_that_they_show` fails when a text in `PAGE_TEXTS` has no `t()` call in `resources/js/`.
- [ ] No database migration, model change, mail view change, mail mailable change or API message code change.

## Frontend tasks

- [ ] `resources/js/pages/settings/Password.tsx`: new page component for `settings/Password`.
  - Use `SettingsLayout` with `title={t('Password')}` and `description={t('Your other sessions will be signed out.')}`.
  - Use Inertia `<Form action="/settings/password" method="post" resetOnSuccess resetOnError={['current_password', 'password', 'password_confirmation']} className="flex flex-col gap-4">`.
  - Render three `Input` fields in this order:
    1. `label={t('Current password')}`, `name="current_password"`, `type="password"`, `autoComplete="current-password"`, `required`, `autoFocus`, `error={errors.current_password}`.
    2. `label={t('New password')}`, `name="password"`, `type="password"`, `autoComplete="new-password"`, `required`, `error={errors.password}`.
    3. `label={t('Confirm password')}`, `name="password_confirmation"`, `type="password"`, `autoComplete="new-password"`, `required`, `error={errors.password_confirmation}`.
  - Render `Button` with `type="submit" disabled={processing}` and the text `t('Change password')`.
- [ ] `resources/js/layouts/SettingsLayout.tsx`: add `{ href: '/settings/password', label: t('Password') }` to `pages`, after the Appearance entry. The existing `aria-current="page"` rule stays.
- [ ] No new shadcn/ui part and no new shared component. Use `Input`, `components/ui/button` and `SettingsLayout` as they are.
- [ ] Check the page at 375 px and 1280 px, in light and dark, and with the keyboard only. Run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/settings/password` | `passwords::edit` (`src/http/handlers/passwords.rs`) | Signed-in, email-verified group: `Authenticate`, `limits::signed_in()` (120 per minute per user), `RequireVerifiedEmail` | Inertia page `settings/Password`, head title `Password` (the framework adds ` · APP_NAME`), no page props. A guest goes to `/login`; an unverified user goes to `/verify-email`. |
| POST | `/settings/password` | `passwords::update` (`src/http/handlers/passwords.rs`) | Same group, plus `limits::password_changes()` (6 per minute per signed-in user, bucket `password-change`) | On success, 302 to `/settings/password` with session `status` equal to the English text "Your password has been changed." (in the request language). On a validation error, redirect back with field errors. Over the limit, 429 with `Retry-After`. |

### Request fields and validation rules

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `current_password` | string (`laravel::hash::Password`) | `required`, `current_password` | "The password is incorrect." under `current_password` |
| `password` | string (`laravel::hash::Password`) | `required`, `password` (the application `PasswordRule`: minimum 8, maximum 255, letters, mixed case, numbers), `confirmed` | Policy messages such as "The password field must contain at least one number." under `password`; a mismatch with `password_confirmation` gives "The password field confirmation does not match." under `password` |
| `password_confirmation` | string | Must match `password` (checked by `confirmed`) | The mismatch error attaches to `password`, as on `/register` and `/reset-password` |

Form encoding is `application/x-www-form-urlencoded` from the browser form. Password fields are never flashed to old input.

### Page props

None. The page gets only the shared props, `status` after a redirect, and validation `errors`.

### Message codes

None. This issue adds no API route and no `src/http/codes.rs` code.

### Text keys

Each key is the English text. Keep the two groups apart:

- A **page text** is used with `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`. `PAGE_TEXTS` holds exactly the texts that a page calls `t()` with; `tests/translations.rs` `pages_get_exactly_the_texts_that_they_show` fails when the list and the `t()` calls differ.
- A **server text** is used with `lang::get!` in Rust, `__` in a mail view, or a framework validation message. It is not in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Password` | Password | existing; now also the settings link, page title and heading |
| `Current password` | Current password | new |
| `New password` | New password | existing |
| `Confirm password` | Confirm password | existing |
| `Change password` | Change password | new |
| `Your other sessions will be signed out.` | Your other sessions will be signed out. | new |

#### Server texts (`lang::get!`, mail views and framework validation; not in `PAGE_TEXTS`)

| Key | English text | Change / source |
| --- | --- | --- |
| `Your password has been changed.` | Your password has been changed. | new; success `status` set by `passwords::update` with `lang::get!`, shown by the layout toast. No page calls `t()` with it, so it is not in `PAGE_TEXTS`. |
| `The password is incorrect.` | The password is incorrect. | framework `current_password` rule message |
| `The password field confirmation does not match.` | The password field confirmation does not match. | framework `confirmed` rule message |
| `The password field must contain at least one number.` | The password field must contain at least one number. | framework password-strength message (and the other existing policy messages) |
| `The password field is required.` | The password field is required. | framework `required` message |
| `These credentials do not match our records.` | These credentials do not match our records. | existing sign-in error |

The framework validation and existing texts are used by these cases, so the translator must have them in each language file.

This issue adds no new language and no `lang/` file. The repository has no language files in `lang/` (only `.gitkeep`) because English needs no file. The German file that US2.4 tests is the test-language file built by `tests/translations.rs`, not a file of this issue.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Settings navigation | `navigation` "Settings", links "Appearance" and "Password" |
| Current settings link | link "Password" has `aria-current="page"` on `/settings/password` |
| Password page heading | heading "Password" |
| Password form fields | controls named "Current password", "New password" and "Confirm password" (accessible name from their labels) |
| Submit button | button "Change password" |
| Field with an error | the control has `aria-invalid="true"` and the error text as its accessible description; the same text shows under the field |
| Success message | region "Notifications" with the text "Your password has been changed." |

## Test plan

The new functional tests go in `tests/auth/password_changes.rs` (add `mod password_changes;` to `tests/auth/main.rs`) unless the table names another file. The new browser test file is `e2e/password.spec.ts`.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/auth/password_changes.rs`: `a_signed_in_user_sees_the_password_page` (component `settings/Password`); extend `tests/app_name.rs` `each_page_title_ends_with_the_application_name` with `/settings/password` → `Password · Acme`; extend `tests/layout.rs` `settings_opens_the_first_settings_page` with the page and the settings nav | `e2e/password.spec.ts` test "US1 and US2": step US1 opens through the settings navigation, checks heading, description, labels, button, `aria-current`, focus | none |
| US1.2 | none: layout and browser-only | the US1 step of that test: `expectFitsEachScreen(page)`, then `Tab` through the fields and button in order | none |
| US1.3 | extend `tests/layout.rs` `the_settings_pages_are_behind_sign_in` path list with `/settings/password` | extend `e2e/navigation.spec.ts` US2.10 path list with `/settings/password` | none |
| US2.1 | `tests/auth/password_changes.rs`: `users_can_change_their_password` (redirect to route `passwords::edit`, status message, authenticated, old password fails, new password works) | the US2 step of the same test: the good flow and the sign-in check for both passwords | none |
| US2.2 | `tests/auth/password_changes.rs`: `changing_the_password_signs_out_other_sessions` (two sign-in responses; use the update response cookies for the first session) | the US2 step of the same test with a second browser context signed in before the change | none |
| US2.3 | `users_can_change_their_password`: `mail.assert_queued_times::<PasswordChanged>(1)` and `mail.assert_queued_to::<PasswordChanged>(&user)`; the wrong-current-password and other bad cases assert no mail | the US2 step of the same test checks the user's mailbox has one "Your password was changed" email | none |
| US2.4 | `tests/translations.rs`: new `the_password_page_and_its_errors_use_the_language` (page texts, success status and wrong-current-password error in `[de]`); add `The password is incorrect.` to `FORM_MESSAGES` and `current password` to `FIELDS`; extend `each_email_shows_only_the_readers_language` to change the password of a German user | none: the browser test reads the English names; the second language is covered by the functional test | none |
| US2.5 | `a_wrong_current_password_changes_nothing` (invalid on `current_password` with "The password is incorrect.", password unchanged, no mail, still signed in) | the US2 step of the same test: error text, `aria-invalid`, accessible description, fields empty, URL stays, no success message | none |
| US2.6 | `a_mismatched_confirmation_changes_nothing` (invalid on `password` with "The password field confirmation does not match.", password unchanged, no mail) | the US2 step of the same test: the error and ARIA on "New password", fields empty | none |
| US2.7 | `a_weak_new_password_changes_nothing` (invalid on `password` with "The password field must contain at least one number.", password unchanged, no mail) | the US2 step of the same test: the error and ARIA on "New password", fields empty | none |
| US2.8 | `tests/rate_limits.rs`: `password_changes_are_limited_for_each_user` (six requests pass, the seventh is 429 with `Retry-After` and changes nothing, another user passes, `app.travel(1.minute())` allows again) | none: the limit is fully covered by the functional test and the 429 error page already exists | none |

Notes for the browser tests:

- All browser tests come from one address. The limits per minute are 6 `POST /register`, 6 verify links, 6 openings of a reset link, 20 sign-ins and 6 password changes per user. The other e2e tests already use most of the registrations, so make one verified account and use it for the whole `e2e/password.spec.ts` test (US1 and US2 steps), including the second browser context. Do not make a new account for each step.
- To check a second session, use two browser contexts (two cookie jars) with the same account. Sign both in before the password change.
- The email is sent by the queue worker. Wait for it in Mailpit with `emailTo` or the Mailpit API using the address and the subject "Your password was changed".
- On success the page stays `/settings/password`; read the message in the region "Notifications". The page fields are empty because the form resets on success.
- The US2 step makes three refused attempts (US2.5 to US2.7) and one successful change (US2.1): four POSTs to `/settings/password`, under the limit of six.

## Out of scope

- An API endpoint. Issue #11 asks for a JSON endpoint under `/api`; this issue asks only for the form. No `/api/auth/password` route and no new message code.
- Changing the `PasswordRule` in `src/app.rs`.
- Changing the text of `resources/views/mail/password-changed.html` or the `PasswordChanged` mailable. The issue asks to send the existing email; its text still says "reset" and "every device was signed out".
- Changing the page of `/settings/profile` or other settings pages, and the order of the existing settings entries other than adding "Password".
- A new shadcn/ui part or a new shared component.
- Signing out the current device or revoking personal access tokens. `update_password` keeps the current device signed in and leaves personal access tokens valid.
- The email change, profile, avatar and account deletion issues.

## Decisions

The owner answered the open questions of this spec.

1. **Rate limit.** Keep 6 requests per minute per signed-in user, with bucket `password-change`, for `POST /settings/password` only.
2. **Path and label.** Use `/settings/password`, with the settings navigation link "Password" after "Appearance".
3. **Success text and description.** The success text is "Your password has been changed." and the description is "Your other sessions will be signed out.".
