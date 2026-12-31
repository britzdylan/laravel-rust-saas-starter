# #58 Add the bad cases to the browser test of the auth flow

## Goal

The browser test of the auth flow covers each bad case in issue #58, in addition to the existing good cases, so a regression in sign-up, sign-in, email verification or password reset fails `npm run test:e2e`.

## User stories

The existing test in `e2e/auth.spec.ts` is one Playwright `test` (`US1 a visitor can sign up, verify, sign in and reset the password`) with one `test.step` for each case. Keep that structure and add one `test.step` for each bad case below. The IDs continue the existing cases of spec 57: `US1.7` (expired reset link without a token) and `US1.8` (404 page) stay in `e2e/public-pages.spec.ts`.

### US1: As a visitor, I can sign up, verify my email address, sign in and reset my password, and each bad case is refused with a visible message

- Good cases (already covered; no change except the reset link capture noted in US1.14):
  - US1.1: Sign up with a new address, open the verification link, sign out, sign in, request a reset link, open it, set a new password (`Changed456`) and sign in with it. Result: the existing steps in `e2e/auth.spec.ts`. After verification and after sign-in, the URL is `/teams/<id>/dashboard` with the heading "Hello, Ada".
  - US1.2: Sign in with the keyboard, with "Remember me" off and on. Result: the existing `US1.2` steps in `e2e/auth.spec.ts`.
  - US1.3: The verification notice and the reset form fit each screen. Result: the existing `US1.3` steps in `e2e/auth.spec.ts`.
- Bad cases (the eight cases of issue #58):
  - US1.5: Sign in with a wrong password. Result: the existing `US1.5` step. On `/login`, fill the verified account's email and password `Wrong12345`, then click "Log in". The URL stays `/login`. "Email" has `aria-invalid="true"`, the accessible description "These credentials do not match our records.", and the same text shows under the field. "Password" is empty. Opening `/dashboard` ends on `/login`. The visitor is not signed in.
  - US1.6: Sign up with an email address that already has an account. Result: on `/register`, fill "First name" with `Ada`, "Last name" with `Lovelace`, "Email" with the verified account's email, "Password" and "Confirm password" with `Secret123`, then click "Create account". The URL stays `/register`. "Email" has `aria-invalid="true"`, the accessible description "The email has already been taken.", and the same text shows under the field. "Password" and "Confirm password" have no error (`aria-invalid` is absent) and are empty. Opening `/verify-email` ends on `/login` (no visitor is signed in). After 1 second, Mailpit has still exactly 1 email with subject "Verify your email address" to that address (the one from US1.1). No new account and no new verification email.
  - US1.9: Sign up with two different passwords. Result: on `/register`, fill `Ada`, `Lovelace` and a new address from `newAddress()`, "Password" with `Secret123`, "Confirm password" with `Different123`, then click "Create account". The URL stays `/register`. "Password" has `aria-invalid="true"`, the accessible description "The password field confirmation does not match.", and the same text shows under the field. "Email" has no error. Both password fields are empty. Opening `/verify-email` ends on `/login` (no visitor is signed in). After 1 second, Mailpit has 0 emails with subject "Verify your email address" to that address. No account is created.
  - US1.10: Sign in too many times with a wrong password. Result: use a new address from `newAddress()` that has no account, so the verified account of US1.1 keeps its count. On `/login`, do five attempts with that email and password `Wrong12345`. Each of the first five ends on `/login` with "These credentials do not match our records." as the error of "Email" (`aria-invalid="true"`, accessible description, and the text under the field) and an empty "Password". On the sixth attempt with the same email and `Wrong12345`, the URL stays `/login`. "Email" has `aria-invalid="true"`, and its accessible description and the visible error match `^Too many login attempts\. Please try again in \d+ seconds?\.$` (the number is 1 to 60; English plural `Too many login attempts. Please try again in :seconds seconds.`, singular `Too many login attempts. Please try again in :seconds second.`). "Password" is empty. Opening `/dashboard` ends on `/login`. The visitor is not signed in.
  - US1.11: Open the dashboard before the email address is verified. Result: sign up with a new address from `newAddress()` via `signUp`, which ends on `/verify-email` signed in and unverified. Open `/dashboard`. The URL is `/verify-email`, the heading is "Check your inbox", and the description "We sent a verification link to <address>. Open it to finish setting up your account." shows with the address. The heading "Hello, Ada" is not shown and no message (`role="status"`) shows. The account stays unverified.
  - US1.12: Open a changed verification link. Result: use the same unverified account as US1.11 (do not open its original verification link). Read the Mailpit email to that address with subject "Verify your email address" and take the `href` of its link "Verify email address". Change one character of the link so its signature no longer matches (for example, change the last character of the `hash` path segment or of the `signature` query parameter). Open the changed URL while signed in as that account. The URL is `/verify-email`, the heading is "Check your inbox", and the element with `role="status"` shows "That verification link has expired or is invalid. Please request a new one." one time. The description still names the address. The heading "Hello, Ada" is not shown. Opening `/dashboard` ends on `/verify-email` (the account stays unverified). No 403 page shows.
  - US1.13: Ask for a reset link for an address that has no account. Result: as a guest, open `/forgot-password`, fill "Email" with a new address from `newAddress()`, then click "Send reset link". The URL stays `/forgot-password`. The element with `role="status"` shows "If that email has an account, we've sent it a password reset link." one time, the same text as for an existing address in US1.1. After 1 second, `emailCountTo(request, address, 'Reset your password')` is 0. "Email" has no error.
  - US1.14: Use a reset link a second time. Result: in US1.1, keep the `href` of the link "Reset password" from the "Reset your password" email (`/reset-password/<token>?email=<address>`) before opening it with `follow`. After US1.1 sets the new password and lands on `/login` with "Your password has been reset.", open that same reset link URL again. The page is at the reset link URL with the heading "This link has expired", the description "Reset links work once and expire after an hour. Request a new one to continue.", and the link "Request a new link" with `href` ending `/forgot-password`. The heading "Choose a new password" does not show and there are 0 `input[type="password"]` elements. The final US1.1 sign-in with `Changed456` still reaches the dashboard.

## Packages

### Requirements

1. Drive the auth pages in a browser: fill fields, click buttons, follow links, read roles, labels, URLs and field errors.
2. Read Mailpit emails and check that no email goes out.

This issue adds no feature, route, page, shared screen part or screen text.

### Candidates

| Candidate | Meets | Notes |
| --- | --- | --- |
| `@playwright/test` 1.66.1 (in `devDependencies`; `playwright.config.ts`) | 1 | The existing browser test runner. The auth flow already runs with it. |
| `e2e/mailbox.ts` (`emailTo`, `emailCountTo`) | 2 | The existing Mailpit API helpers. `emailTo` waits for an email; `emailCountTo` counts emails for a negative check. |
| `e2e/support.ts` (`signUp`, `signOut`, `newAddress`, `expectDashboard`) | 1 | Existing helpers. A local helper to read a link `href` from an email HTML can live in `e2e/auth.spec.ts` or `e2e/support.ts`. |
| Rust or npm package | none needed | No new capability is needed and no package search is required. Checked `package.json`, `e2e/` and the framework docs; the existing tools cover the test. |

Share of work that we must write: 0% for new tooling. **Decision: add no package. Use the existing Playwright setup and `e2e/mailbox.ts`.**

## Backend tasks

None. No Rust, database, migration, mail view or configuration change.

## Frontend tasks

None. No React, TypeScript or CSS change in `resources/`.

All changes are test code in `e2e/auth.spec.ts`, owned by the tester.

## Contract

### Routes

No application route changes. The bad cases use these existing routes:

| Method | Path | Middleware and limit | Result for the bad case |
| --- | --- | --- | --- |
| POST | `/register` | Guest group (`RedirectIfAuthenticated`), `limits::registrations()` = 6 per minute per client IP | Validation error redirects back to `/register` with session errors and old input. Password fields are not flashed. A taken email gives "The email has already been taken." on `email`; a password mismatch gives "The password field confirmation does not match." on `password`. No account or email. |
| POST | `/login` | Guest group, `limits::sign_ins()` = 20 per minute per client IP; `auth.attempt().throttle(limits::SIGN_IN_ATTEMPTS)` = 5 failed attempts per minute per lowercase email and client network, cleared on success | Wrong credentials redirect back to `/login` with "These credentials do not match our records." on `email`. The sixth attempt within the limit redirects back to `/login` with "Too many login attempts. Please try again in :seconds seconds." (singular "second." for 1) on `email`. No sign-in. |
| GET | `/dashboard` | Signed-in group: `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail` | An unverified user is redirected to `/verify-email`. |
| GET | `/verify-email/{id}/{hash}` | Signed-in group, `limits::verifications()` = 6 per minute per user; signed temporary URL | A changed link fails signature or link validation and redirects to `/verify-email` with session `status` "That verification link has expired or is invalid. Please request a new one.". The user stays unverified. |
| POST | `/forgot-password` | Guest group, `limits::password_reset_links()` = 6 per minute per client IP; `limits::email_to(address)` = 3 per 45 minutes per address | Redirects back to `/forgot-password` with session `status` "If that email has an account, we've sent it a password reset link." for a known or unknown address. A known address queues one "Reset your password" email; an unknown address queues none. |
| GET | `/reset-password/{token}` | Guest group, `limits::password_reset_checks()` = 6 per minute per client IP | Renders the reset page with `valid` true for an unused token. After the token is used, the same URL renders `valid` false: heading "This link has expired", link "Request a new link", no password field. |
| POST | `/reset-password` | Guest group, `limits::password_resets()` = 6 per minute per client IP | An unused token resets the password and redirects to `/login` with "Your password has been reset.". A used or bad token returns "This password reset token is invalid." on `email`. |

### Request fields and validation rules

No change. Fields the browser test fills:

| Form | Field | Rules | Error shown |
| --- | --- | --- | --- |
| `/register` | `first_name`, `last_name` | `required`, max 30 | existing |
| `/register` | `email` | lowercase, `required`, `email`, max 254, `unique(User::email)` | "The email has already been taken." |
| `/register` | `password` | `required`, application `PasswordRule`, `confirmed` | "The password field confirmation does not match." |
| `/login` | `email` | lowercase, `required`, `email` | "These credentials do not match our records." or the throttle message |
| `/login` | `password` | `required` | existing |
| `/forgot-password` | `email` | lowercase, `required`, `email`, max 254 | existing |
| `/reset-password` | `token`, `email`, `password`, `password_confirmation` | existing reset rules | "This password reset token is invalid." on `email` for a used token |

### Page props

No page prop change. Relevant existing props:

- Shared `status` prop (flash): `AuthLayout` shows it in a `role="status"` alert. It carries the three server texts above.
- Shared `errors`: show field errors with `aria-invalid="true"` and `aria-describedby`; the same text is visible under the field.
- `auth/VerifyEmail` gets `email` and renders the description with `:email`.
- `auth/ResetPassword` gets `token`, `email` and `valid`; `valid=false` renders the expired-link view.

### Message codes

None. This issue uses no JSON API route and adds no `src/http/codes.rs` code.

### Text keys

All texts exist. No new key and no language file. English is the source language and its text is the key; the browser asks for English (`APP_LOCALE=en` and Playwright `locale: en-US`), so the test asserts these English keys exactly.

#### Page texts (`PAGE_TEXTS` in `src/lang.rs` and `t()` in pages; no change)

| Key / English text | Used by |
| --- | --- |
| `Create an account` | `/register` heading |
| `Create account` | `/register` button |
| `First name`, `Last name`, `Email`, `Password`, `Confirm password` | form labels |
| `Log in` | `/login` heading and button |
| `Forgot password?` | link on `/login` |
| `Check your inbox` | `/verify-email` heading |
| `We sent a verification link to :email. Open it to finish setting up your account.` | `/verify-email` description |
| `Resend verification email`, `Log out` | `/verify-email` controls |
| `Forgot your password?` | `/forgot-password` heading |
| `Send reset link`, `Back to log in` | `/forgot-password` controls |
| `This link has expired` | expired reset page heading |
| `Reset links work once and expire after an hour. Request a new one to continue.` | expired reset page description |
| `Request a new link` | expired reset page link |
| `Choose a new password` | reset form heading; asserted absent after reuse |
| `Hello, :name` | dashboard heading with `Ada` |

#### Server, framework and mail texts (not in `PAGE_TEXTS`; no change)

| Key / English text | Source |
| --- | --- |
| `The email has already been taken.` | framework `unique` validation message; in `tests/translations.rs` `FORM_MESSAGES` |
| `The password field confirmation does not match.` | framework `confirmed` validation message; in `FORM_MESSAGES` |
| `These credentials do not match our records.` | framework failed sign-in message; in `FORM_MESSAGES` |
| `Too many login attempts. Please try again in :seconds seconds.` and singular `Too many login attempts. Please try again in :seconds second.` | framework login throttle choice; `tests/translations.rs` `THROTTLED` |
| `That verification link has expired or is invalid. Please request a new one.` | `src/http/handlers/email_verifications.rs` `lang::get!`; covered in `tests/translations.rs` |
| `If that email has an account, we've sent it a password reset link.` | `src/http/handlers/password_reset_links.rs` `lang::get!`; covered in `tests/translations.rs` |
| `Your password has been reset.` | `src/http/handlers/password_resets.rs` `lang::get!`; covered in `tests/translations.rs` |
| `This password reset token is invalid.` | framework reset token message; in `FORM_MESSAGES` |
| `Verify your email address` | `VerifyYourEmail` mail subject |
| `Verify email address` | link text in `resources/views/mail/verify.html` |
| `Reset your password` | `ResetYourPassword` mail subject |
| `Reset password` | link text in `resources/views/mail/reset.html` |

### Roles and names that the tester shares

| Element | Role and name |
| --- | --- |
| Register fields | controls named "First name", "Last name", "Email", "Password" (exact), "Confirm password" |
| Register submit | button "Create account" |
| Login fields | controls named "Email", "Password" (exact) |
| Login submit | button "Log in" |
| Forgot password fields | control named "Email", button "Send reset link" |
| Verification notice | heading "Check your inbox"; description names the address; `role="status"` for the status alert |
| Expired reset page | heading "This link has expired"; link "Request a new link"; no password inputs |
| Field error | the control has `aria-invalid="true"` and the error text as its accessible description; the same text is visible under the field (use the `expectFieldError` pattern in `e2e/auth.spec.ts`) |
| Email buttons | links named "Verify email address" and "Reset password" in the Mailpit HTML |

## Test plan

The browser tests are in `e2e/auth.spec.ts`. Each bad case gets its own `test.step` with the case identifier in its title.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 (existing good flow) | existing: `tests/auth/registrations.rs::guests_can_register`, `tests/auth/email_verifications.rs::users_can_verify_their_email`, `tests/auth/sessions.rs::users_can_log_in`, `tests/auth/password_resets.rs::users_can_reset_their_password` | existing `US1.1` steps in `e2e/auth.spec.ts`; only change: store the reset link `href` before `follow` for US1.14 | none |
| US1.6 duplicate email | existing: `tests/auth/registrations.rs::emails_must_be_unique`, `tests/auth_api/registrations.rs::an_invalid_or_taken_registration_adds_nothing` | new step `US1.6` in `e2e/auth.spec.ts` | none |
| US1.9 different passwords | existing coverage only: `tests/translations.rs::each_field_error_of_each_form_uses_the_language`; no new functional test | new step `US1.9` in `e2e/auth.spec.ts` | none |
| US1.5 wrong password | existing: `tests/auth/sessions.rs::a_wrong_password_is_rejected`, `tests/auth_api/sessions.rs::a_wrong_password_is_invalid_credentials` | existing step `US1.5` in `e2e/auth.spec.ts` | none |
| US1.10 too many wrong sign-ins | existing: `tests/auth/sessions.rs::logins_are_throttled_after_five_failures`, `tests/rate_limits.rs::web_and_api_sign_ins_share_the_attempts_of_an_address` | new step `US1.10` in `e2e/auth.spec.ts` | none |
| US1.11 dashboard before verified | existing: `tests/auth/email_verifications.rs::unverified_users_are_sent_to_the_verification_notice` | new step `US1.11` in `e2e/auth.spec.ts` | none |
| US1.12 changed verification link | existing: `tests/auth/email_verifications.rs::a_tampered_link_returns_to_the_notice`, `tests/translations.rs::status_messages_and_the_error_page_use_the_language` | new step `US1.12` in `e2e/auth.spec.ts` | none |
| US1.13 reset link for unknown address | existing: `tests/auth/password_resets.rs::unknown_emails_get_the_same_answer`, `tests/rate_limits.rs::known_and_unknown_addresses_get_the_same_answers` | new step `US1.13` in `e2e/auth.spec.ts` | none |
| US1.14 reset link a second time | none: no existing functional test; browser-only case, no new functional test | new step `US1.14` in `e2e/auth.spec.ts` | none |

### Browser test notes

- Keep one Playwright `test` for US1 with `test.slow()`, the existing good steps, and one `test.step` per bad case. Keep the existing US1.5 step and split the existing combined US1.6 step into US1.6 (taken email) and US1.9 (different passwords).
- A working step order that keeps the visitor a guest for the reset flow and ends with the unverified account:
  1. Existing US1.1 sign up, verify, sign out, sign in/out, US1.2 keyboard, US1.5 wrong password. At this point the visitor is a guest on `/login`.
  2. US1.10 too many sign-ins with a new address (still a guest on `/login`).
  3. US1.6 duplicate email and US1.9 different passwords (both check `/verify-email` then `/login`).
  4. US1.13 reset link for a new address (guest on `/forgot-password`).
  5. Existing US1.1 reset flow: ask for the link for the verified account, store the reset link URL, run the existing US1.3 fit check, set the new password (lands on `/login`).
  6. US1.14 open the stored reset link again (still a guest; page stays on the reset URL).
  7. Existing US1.1 final sign-in with the new password (signed in on the dashboard).
  8. `signOut(page)`, then US1.11: `signUp(page, newAddress())` and open `/dashboard`; then US1.12 with the verification email of that account. The test ends signed in as the unverified account; the test context is discarded after the test.
- Registration budget: the file makes 4 `POST /register` requests (US1.1 successful sign-up, US1.6 failed duplicate, US1.9 failed mismatch, US1.11 unverified sign-up). The limit is 6 per minute per client IP (`limits::registrations`). Do not create any other account in this file. Each new address uses `newAddress()`.
- Sign-in budget: the file makes about 11 `POST /login` requests (existing good/wrong attempts plus 6 for US1.10). The limit is 20 per minute per client IP (`limits::sign_ins`). Use the verified account's email for US1.6, and a new address for US1.10, so US1.10 does not spend the verified account's per-email failure count and the final US1.1 sign-in succeeds. Do not add extra sign-in requests.
- The first five wrong sign-ins for one email are allowed; the sixth gives the throttle error. The number of seconds in the message varies with the token bucket and can be 1 to 60; match the regex in US1.10, not a fixed number.
- Reset and verification limits in this file: 2 `POST /forgot-password` (US1.1 and US1.13), 2 openings of a reset link (US1.1 and US1.14), 1 changed verification link (US1.12), 1 successful verification (US1.1). Each is under its 6-per-minute bucket. Do not add extra requests.
- For US1.6, US1.9 and US1.13 the negative mail check is `emailCountTo(request, address, subject) === 0` after `page.waitForTimeout(1_000)`, so a queued email would have reached Mailpit. For US1.6 the count for the verified account's "Verify your email address" email stays 1.
- To read a link without opening it, parse the email HTML the same way `follow` does (`page.setContent(email)` then `getByRole('link', { name }).getAttribute('href')`). For US1.12 change one character of that URL before `page.goto`; do not open the unchanged verification link. For US1.14 store the reset link `href` before `follow` in US1.1.
- Use the exact English keys in the Contract section. The texts come from the application's language source (English keys in `PAGE_TEXTS`, `lang::get!`, framework messages and mail views); `tests/translations.rs` covers them in the German test language. Do not add a language file for the browser test.
- Acceptance: run `npm run test:e2e` three times in sequence and each run must pass. Also run `npm run types:check` and `npm run check` after the TypeScript changes.

## Out of scope

- Application code changes in `src/`, `resources/`, `database/` or `routes/`.
- New routes, limits, validation rules, mail views, message codes, page props or shared components.
- New language files in `lang/` or a second browser language.
- New tests for the good cases; the existing steps stay.
- New Rust functional tests; existing functional tests stay as coverage only.
- Cases US1.7 (expired reset link without a token, `e2e/public-pages.spec.ts`), US1.8 (404 page) and the other e2e specs.
- Splitting the existing US1 Playwright `test` into separate `test()` blocks.
- Unit tests.

## Decisions

1. **Texts from the language files.** The browser asserts the English language keys exactly, as listed in the Contract. `tests/translations.rs` covers them in the German test language. Add no new language file.
2. **Test shape for each bad case.** Keep one Playwright `test` in `e2e/auth.spec.ts` with one named `test.step` per bad case, matching the existing `e2e/auth.spec.ts` and `e2e/password.spec.ts` pattern.
3. **Use a reset link a second time.** Reopen the used reset link in the browser and assert the "This link has expired" page. Use no new functional test.
