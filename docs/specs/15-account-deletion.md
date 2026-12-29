# #15 Let a user delete the account

## Goal

A signed-in user with a verified email address can permanently close their account from `/settings/delete-account` by confirming their current password. Ordered closure steps delete related data and stop the delete when one fails; after success the user is signed out and receives one confirmation email that does not need the user row.

## User stories

In the cases below the signed-in user is Ada Lovelace with the password `Secret123`, unless the case says otherwise. A "second session" is a second sign-in of the same user with its own cookies.

### US1: As a signed-in user, I can open the account deletion page from settings

- Good cases:
  - US1.1: On a wide screen, open `/settings/appearance`, then click the link "Delete account" in the navigation "Settings". Result: the URL is `/settings/delete-account`. The browser title is "Delete account · <APP_NAME>". The heading is "Delete account" and the description is "Permanently delete your account and all of its data.". The form has the field "Current password" and the destructive button "Delete account". The link "Delete account" has `aria-current="page"`, and the links "Appearance", "Profile" and "Password" do not. The focus starts on "Current password".
  - US1.2: Open `/settings/delete-account` on a narrow screen (375 px) and a wide screen (1280 px), with a light and a dark device. Result: the page does not scroll sideways (`scrollWidth <= clientWidth` of the document element), the `font-family` of `body` contains `Geist`, and with a dark device `<html>` has the class `dark` and `body` has another background colour than with a light device. With the keyboard, `Tab` goes from "Current password" to the button "Delete account". `Enter` on the button opens a dialog with the role `alertdialog` and the name "Delete account", its description is "This action cannot be undone. Your account and all of its data will be permanently deleted.", the focus starts on "Cancel", and `Escape` closes the dialog and returns the focus to the button "Delete account".
- Bad cases:
  - US1.3: Open `/settings/delete-account` without sign-in. Result: the URL is `/login`. For an account whose email is not verified, the URL is `/verify-email`.

### US2: As a signed-in user, I can delete my account

Before each case, the user has one session, a row in `sessions`, a row in `personal_access_tokens` and a file `users/<id>/avatar.png` on the default disk, unless the case says otherwise.

- Good cases:
  - US2.1: Fill "Current password" with `Secret123`, click the button "Delete account" and click "Delete account" in the dialog. Result: the URL is `/login`. The region with role `status` shows "Your account has been deleted.". The user row, all `sessions` rows for the user, all `personal_access_tokens` rows for the user and the directory `users/<id>` are gone. A second session of the same user then goes to `/login`. Signing in with `Secret123` stays on `/login` with the error "These credentials do not match our records.". The data of another user is unchanged.
  - US2.2: The delete in US2.1 queues exactly one email of type `AccountDeleted` to `ada@example.com` with the name "Ada Lovelace" and the subject "Your account has been deleted". Result: the email body contains "Hi Ada," and the confirmation text, and the queue delivers it after the user row is gone: the mailable holds no `User` model and the recipient is an owned `Address` with the user's email, name and locale. For a user whose language is German, the subject and body are German. A refused request queues no email.
  - US2.3: The closure steps run in the order "delete tokens", "delete sessions", "delete stored files" and stop at the first failure. Result: when a step fails, the URL stays `/settings/delete-account`, the region "Notifications" shows "We couldn't delete your account. Please try again.", and the user row, sessions, tokens, stored files and password all stay. The user stays signed in, no email is queued, and any earlier step's database writes are rolled back. Later steps do not run.
  - US2.4: With the German language (browser `Accept-Language: de` or `users.locale = "de"`), open the page, submit a wrong current password, make a closure step fail, and then delete the account. Result: the heading, description, field label, button, dialog text, error "The password is incorrect.", failure message and success message "Your account has been deleted." are German. The confirmation email subject and body are German for a German user.
- Bad cases:
  - US2.5: Fill "Current password" with `Wrong12345`, click "Delete account" and confirm in the dialog. Result: the URL stays `/settings/delete-account`. "Current password" has `aria-invalid="true"` and the accessible description "The password is incorrect.", and the same text shows under the field. The field is empty. No success message shows. The user row, sessions, tokens and stored files all stay, the second session stays signed in, no email is queued, and `Secret123` still signs in.
  - US2.6: Submit `POST /settings/delete-account` with `current_password` empty or missing. Result: the URL stays `/settings/delete-account`. "Current password" has `aria-invalid="true"` and the accessible description "The current password field is required.", and the same text shows under the field. Nothing is deleted and no email is queued.
  - US2.7: Submit `POST /settings/delete-account` seven times in one minute for the same user. Result: the seventh request answers with status 429 and a `Retry-After` header, and changes nothing. Another signed-in user is not refused. After one minute, the user can submit again.

## Packages

### Requirements

1. A settings page with a password confirmation form and a destructive confirmation dialog.
2. `current_password` validation against the signed-in user, with the password never flashed to old input.
3. An ordered, extensible list of closure steps that run before the delete; a failed step stops the delete, rolls back earlier writes, keeps the account and shows an error.
4. Deletion of the user row, all their sessions, all their tokens and their stored files.
5. One queued confirmation email that does not need the user row when the worker sends it, in the language of the user.
6. Sign out of the current device, clear encrypted Inertia history and show a confirmation message.
7. A rate limit, a settings navigation entry, translated texts and message support for a failed step.

### Candidates

| Candidate | Meets | Notes |
| --- | --- | --- |
| Framework `laravel-rust` 0.7.0 (`authentication.md` "Logging out" and "Password confirmation", `validation.md` "Current password" and "Validation errors and old input", `database.md` "Transactions", `models.md` "Deleting models", `queries.md`, `filesystem.md` "Deleting files" and "Testing", `api-authentication.md` "The tokens table", `mail.md` "Recipients" and "Queueing mail", `localization.md` "User preferred locales", `container.md`, `inertia.md`, `rate-limiting.md`) | 2, 3 (transaction and ordered step list), 4, 5, 6, 7 (server side) | `current_password` is a built-in rule and `Password` fields are never flashed. `db::transaction` rolls back all database writes when a step fails. `auth.logout_current_device()` clears the session, regenerates the session ID and CSRF token and removes the remember cookie; `inertia.clear_history()` blocks the back button. `storage::delete_directory` removes a directory and succeeds when it is missing. `laravel::auth::tokens_table!()` creates the standard `personal_access_tokens` table. `mail::to(Address)` with `.with_locale(..)` renders the email when queued and encrypts it for the worker, so no user lookup happens at send time. `with_services`, `Inject` and `app.swap` make the step list extensible and let a functional test swap in a failing step. |
| Application: `resources/js/components/Input.tsx`, `resources/js/components/ConfirmDialog.tsx`, `resources/js/components/ui/button.tsx`, `resources/js/layouts/SettingsLayout.tsx`, `resources/js/layouts/AuthLayout.tsx`, Inertia `<Form>` | 1, 7 (screen) | Every screen part exists: `ConfirmDialog` wraps shadcn/ui `alert-dialog` (Base UI, preset `base-nova`), `Input` wraps `field` and `input`, `AuthLayout` shows the `status` prop in a `role="status"` alert, and `AppLayout` shows `status` in the toast region "Notifications". No new screen part is needed. |
| Application: `src/http/limits.rs`, `src/http/codes.rs`, `src/lang.rs`, `src/mail.rs`, `resources/views/mail/base.html`, `src/http/middleware/handle_inertia_requests.rs` | 5, 7 | The limit helper, `PAGE_TEXTS` registration, shared `status` prop and `mail.base` layout already exist. |
| Rust crate search (`cargo search laravel-rust account deletion`, `cargo search laravel-rust closure`) | none met | No crate offers account closure steps, related-data deletion or a confirmation flow for `laravel-rust` 0.7.0. `laravel-sanctum` issues API tokens; it does not delete accounts. |
| npm / shadcn/ui (`npm search shadcn delete account confirmation`) | none needed | `alert-dialog` is already installed and `ConfirmDialog` is already composed. |

Share of work that we must write: about 10% or less (one handler module with two functions, one route, one rate-limit function, one action module registering the closure steps in `src/app.rs`, one small migration, one mailable and view, one page and one settings entry). The framework supplies password checking, transactions, session invalidation, storage deletion, token table, mail queueing and the Inertia form and dialog parts.

**Decision: build the feature with the framework and the existing application parts. Add no package.**

## Backend tasks

- [ ] `database/migrations/2026_12_29_000000_create_personal_access_tokens_table.rs`: new forward-only migration containing `laravel::auth::tokens_table!();`. Do not enable `auth.tokens()` in `src/app.rs`; this migration only gives the token closure step a table to clean.
- [ ] `src/actions/account_deletion.rs`: new module and `pub mod account_deletion;` in `src/actions/mod.rs`.
  - Define `#[derive(Clone)] pub struct ClosureContext { pub user_id: u64, pub email: String, pub first_name: String, pub locale: Option<String> }`, built from `&User`.
  - Define `pub type ClosureStep = Arc<dyn Fn(ClosureContext) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>> + Send + Sync>;` and `pub struct ClosureSteps(pub Vec<(&'static str, ClosureStep)>);`.
  - Implement `Default` for `ClosureSteps` with three steps in this exact order. Each SQL step binds `let user_id = context.user_id;` and uses `{user_id}` in the SQL literal:
    1. `("delete tokens", ...)`: `db::query!("DELETE FROM personal_access_tokens WHERE user_id = {user_id}").delete().await?;`
    2. `("delete sessions", ...)`: `db::query!("DELETE FROM sessions WHERE user_id = {user_id}").delete().await?;`
    3. `("delete stored files", ...)`: `laravel::storage::delete_directory(&format!("users/{}", context.user_id)).await?;` (last, because file deletion cannot roll back with the transaction).
  - Define `#[derive(Debug, thiserror::Error)] #[error("closure step failed")] pub struct ClosureFailed(pub &'static str, #[source] pub laravel::Error);` so the handler recognizes a failed step and other errors still produce 500.
  - `pub async fn delete(user: User, steps: Inject<ClosureSteps>) -> laravel::Result<()>`:
    - Build `let context = ClosureContext::from(&user);`.
    - Inside `db::transaction(async |_| { .. }).await`, loop over `&steps.0`, await each step with `context.clone()`, and map an error to `ClosureFailed(name, error)`. Stop on the first error with `?`.
    - Build `let address = Address::from(&user);` (existing `From<&User> for Address` in `src/models/user.rs` copies email, name and locale) and `let deleted = AccountDeleted { first_name: user.first_name.clone() };`. Call `mail::to(address).queue(deleted).await?` **before** `user.delete().await?`. Queueing renders the email immediately and defers dispatch until commit, so the worker never needs the user row.
- [ ] `src/app.rs`: in `.with_services`, register `app.instance(ClosureSteps::default());` alongside the existing `PasswordRule` registration.
- [ ] `src/mail.rs`: add `#[derive(Mailable)] #[mail(subject = "Your account has been deleted")] pub struct AccountDeleted { pub first_name: String }`. Hold no `User` and no other model.
- [ ] `resources/views/mail/account-deleted.html`: new view extending `mail.base`, with `{% block content %}` containing `<h1>{{ __("Your account has been deleted") }}</h1>`, `<p>{{ __("Hi :name, your :app account has been deleted.", name=first_name, app=app_name) }}</p>`, and `<p>{{ __("All of your data and active sessions have been removed.") }}</p>`. Every visible text goes through `__`.
- [ ] `src/http/limits.rs`: add `pub fn account_deletions() -> Throttle { per_minute(6, "account-deletion") }`. It counts per signed-in user because the route runs after `Authenticate`, and shares no bucket with another limit.
- [ ] `src/http/handlers/account_deletions.rs`: new module and `pub mod account_deletions;` in `src/http/handlers/mod.rs`.
  - `#[laravel::input] #[validate(authenticated)] pub struct DeleteAccount { #[validate(required, current_password)] pub current_password: Password }`.
  - `pub async fn edit() -> Page`: set the head title with `head::merge(Head::new().title(lang::get!("Delete account")))`, and render `"settings/DeleteAccount"` with `props! {}`.
  - `pub async fn destroy(auth: Auth<User>, Authenticated(user): Authenticated<User>, Valid(form): Valid<DeleteAccount>, steps: Inject<ClosureSteps>, inertia: Inertia) -> laravel::Result<Redirect>`:
    - `form.current_password` is checked by `current_password` before this handler runs; do not write any password check of your own.
    - Call `actions::account_deletion::delete(user, steps).await`. On `Err(error)` where `error.is::<ClosureFailed>()`, return `Ok(redirect!(account_deletions::edit).with("status", lang::get!("We couldn't delete your account. Please try again.")))`. Propagate any other error.
    - After success, call `auth.logout_current_device().await?` and `inertia.clear_history();`, then return `Ok(Redirect::to("/login").with("status", lang::get!("Your account has been deleted.")))`. `/login` uses `AuthLayout`, which displays `status` in a `role="status"` alert (the welcome page at `/` does not display `status`).
- [ ] `src/routes/web.rs`: inside the signed-in, email-verified group that holds `/settings/appearance`, add:
  - `route.get("/settings/delete-account", account_deletions::edit);`
  - `route.post("/settings/delete-account", account_deletions::destroy).middleware(limits::account_deletions());`
  Import `account_deletions` from `crate::http::handlers`. The group's `Authenticate`, `limits::signed_in()` and `RequireVerifiedEmail` stay as they are.
- [ ] `src/lang.rs` `PAGE_TEXTS`: add `"Delete account"`, `"Permanently delete your account and all of its data."` and `"This action cannot be undone. Your account and all of its data will be permanently deleted."` in the list's alphabetical order. The texts `"Current password"` and `"Cancel"` are already in the list. The server texts `"Your account has been deleted."`, `"We couldn't delete your account. Please try again."`, `"Your account has been deleted"`, `"Hi :name, your :app account has been deleted."` and `"All of your data and active sessions have been removed."` are not in `PAGE_TEXTS`.
- [ ] No API route, no change to `src/http/codes.rs`, `src/http/envelope.rs`, `resources/views/app.html`, `src/http/middleware/handle_inertia_requests.rs` or `src/http/middleware/locale.rs`, and no new language file in `lang/`.

## Frontend tasks

- [ ] `resources/js/pages/settings/DeleteAccount.tsx`: new page component for `settings/DeleteAccount`.
  - Use `const form = useRef<ComponentRef<typeof Form>>(null);` (import `type { ComponentRef }` from `react`) and `const [open, setOpen] = useState(false);`. `@inertiajs/react` does not export `FormComponentRef`; `ComponentRef<typeof Form>` resolves to the ref type of Inertia's `<Form>`.
  - Use `SettingsLayout` with `title={t('Delete account')}` and `description={t('Permanently delete your account and all of its data.')}`.
  - Use Inertia `<Form ref={form} action="/settings/delete-account" method="post" resetOnError={['current_password']} className="flex flex-col gap-4">`.
  - Render `Input` with `label={t('Current password')}`, `name="current_password"`, `type="password"`, `autoComplete="current-password"`, `required`, `autoFocus`, `error={errors.current_password}`.
  - Render `Button` with `type="button"`, `variant="destructive"`, `disabled={processing}`, `onClick={() => setOpen(true)}` and the text `t('Delete account')`.
  - Render `ConfirmDialog` with `open={open}`, `onClose={() => setOpen(false)}`, `onConfirm={() => { setOpen(false); form.current?.submit(); }}`, `title={t('Delete account')}`, `description={t('This action cannot be undone. Your account and all of its data will be permanently deleted.')}`, `confirmLabel={t('Delete account')}`, `destructive` and `processing={processing}`. `ConfirmDialog` already provides `t('Cancel')` with focus on open, `Escape` and click on "Cancel" to close.
- [ ] `resources/js/layouts/SettingsLayout.tsx`: add `{ href: '/settings/delete-account', label: t('Delete account') }` to `pages`, after the Password entry. The existing `aria-current="page"` rule stays.
- [ ] `resources/js/types/index.ts`: no change. No new shadcn/ui part and no new shared component; `Input`, `ConfirmDialog`, `components/ui/button` and `SettingsLayout` are used as they are.
- [ ] Check the page at 375 px and 1280 px, in light and dark, and with the keyboard only. Run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/settings/delete-account` | `account_deletions::edit` (`src/http/handlers/account_deletions.rs`) | Signed-in, email-verified group: `Authenticate`, `limits::signed_in()` (120 per minute per user), `RequireVerifiedEmail` | Inertia page `settings/DeleteAccount`, head title `Delete account` (the framework adds ` · APP_NAME`), no page props. A guest goes to `/login`; an unverified user goes to `/verify-email`. |
| POST | `/settings/delete-account` | `account_deletions::destroy` (`src/http/handlers/account_deletions.rs`) | Same group, plus `limits::account_deletions()` (6 per minute per signed-in user, bucket `account-deletion`) | On success, 302 to `/login` with session `status` equal to "Your account has been deleted." in the request language, and the current device signed out. On `current_password` validation error, redirect back with field errors. On `ClosureFailed`, redirect to `/settings/delete-account` with session `status` equal to "We couldn't delete your account. Please try again." in the request language, account intact. Over the limit, 429 with `Retry-After`. |

### Request fields and validation rules

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `current_password` | string (`laravel::hash::Password`) | `required`, `current_password` | "The current password field is required." or "The password is incorrect." under `current_password` |

Form encoding is `application/x-www-form-urlencoded` from the browser form. The password is never flashed to old input. Any extra field in the body is ignored and changes nothing.

### Closure steps service

| Item | Contract |
| --- | --- |
| Service type | `app::actions::account_deletion::ClosureSteps`, registered in `src/app.rs` with `app.instance(ClosureSteps::default())`, injected with `Inject<ClosureSteps>`, swappable in tests with `app.swap(...)`. |
| Step signature | `(&'static str, ClosureStep)` where `ClosureStep` takes `ClosureContext` by value and returns a `Send` future of `laravel::Result<()>`. |
| Default order | `"delete tokens"` → `"delete sessions"` → `"delete stored files"`. A later issue inserts the billing and team closure steps before these. |
| Failure | A step returns `Err`, wrapped as `ClosureFailed(name, error)`; the transaction rolls back, no later step runs, and the handler shows the failure `status` text. |

### Page props

None. The page gets only the shared props, `status` after a redirect and validation `errors`.

### Message codes

None. This issue adds no API route and no `src/http/codes.rs` code. `ClosureFailed` carries `laravel::Error` so a later billing step can return its own code.

### Text keys

Each key is the English text. Keep the two groups apart:

- A **page text** is used with `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`. `PAGE_TEXTS` holds exactly the texts that a page calls `t()` with; `tests/translations.rs` `pages_get_exactly_the_texts_that_they_show` fails when the list and the `t()` calls differ.
- A **server text** is used with `lang::get!` in Rust, `__` in a mail view, `#[mail(subject = "..")]` or a framework validation message. It is not in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Delete account` | Delete account | new; settings link, head title, heading, button, dialog title and dialog confirm label |
| `Permanently delete your account and all of its data.` | Permanently delete your account and all of its data. | new; page description |
| `This action cannot be undone. Your account and all of its data will be permanently deleted.` | This action cannot be undone. Your account and all of its data will be permanently deleted. | new; dialog description |
| `Current password` | Current password | existing; field label |
| `Cancel` | Cancel | existing; `ConfirmDialog` cancel button |

#### Server texts (`lang::get!`, mail views and framework validation; not in `PAGE_TEXTS`)

| Key | English text | Change / source |
| --- | --- | --- |
| `Your account has been deleted.` | Your account has been deleted. | new; success `status` set by `account_deletions::destroy` with `lang::get!`, shown by `AuthLayout` in `role="status"` on `/login` |
| `We couldn't delete your account. Please try again.` | We couldn't delete your account. Please try again. | new; `ClosureFailed` `status` set by `account_deletions::destroy` with `lang::get!`, shown by the layout toast |
| `Your account has been deleted` | Your account has been deleted | new; subject of `AccountDeleted` |
| `Hi :name, your :app account has been deleted.` | Hi :name, your :app account has been deleted. | new; `resources/views/mail/account-deleted.html` |
| `All of your data and active sessions have been removed.` | All of your data and active sessions have been removed. | new; `resources/views/mail/account-deleted.html` |
| `The current password field is required.` | The current password field is required. | framework `required` message for `current_password` |
| `The password is incorrect.` | The password is incorrect. | framework `current_password` rule message |
| `These credentials do not match our records.` | These credentials do not match our records. | existing sign-in error |
| `All rights reserved.` | All rights reserved. | existing `mail.base` footer |

`Delete account` is also the server text of the head title (`lang::get!("Delete account")`); it is already in `PAGE_TEXTS` because the page calls `t('Delete account')`.

This issue adds no new language and no `lang/` file. The German language in tests is the test language built by `tests/translations.rs`, not a file of this issue.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Settings navigation | `navigation` "Settings", links "Appearance", "Profile", "Password" and "Delete account", in this order |
| Current settings link | link "Delete account" has `aria-current="page"` on `/settings/delete-account` |
| Delete page heading | heading "Delete account" |
| Delete form field | control named "Current password" (accessible name from its label) |
| Button that opens the dialog | button "Delete account" on the page |
| Confirmation dialog | `alertdialog` "Delete account", with the description "This action cannot be undone. Your account and all of its data will be permanently deleted.", button "Cancel" (focus on open) and destructive button "Delete account" |
| Field with an error | the control has `aria-invalid="true"` and the error text as its accessible description; the same text shows under the field |
| Failure message | region "Notifications" with the text "We couldn't delete your account. Please try again." |
| Success message on `/login` | element with role `status` and the text "Your account has been deleted." |

## Test plan

The new functional tests go in `tests/auth/account_deletions.rs` (add `mod account_deletions;` to `tests/auth/main.rs`), unless the table names another file. The new browser test file is `e2e/delete-account.spec.ts`.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/auth/account_deletions.rs`: `a_signed_in_user_sees_the_delete_account_page` (component `settings/DeleteAccount`); extend `tests/app_name.rs` `each_page_title_ends_with_the_application_name` with `/settings/delete-account` → `Delete account · Acme`; extend `tests/layout.rs` `settings_opens_the_first_settings_page` with `/settings/delete-account` → component `settings/DeleteAccount` | `e2e/delete-account.spec.ts` test "US1 and US2 a signed-in user deletes the account": step US1 opens through the settings navigation, checks title, heading, description, field, button, `aria-current` and focus on "Current password" | none |
| US1.2 | none: layout and browser-only | the US1 step of that test: `expectFitsEachScreen(page)`, then `Tab` to the button "Delete account", `Enter` to open the dialog, check dialog role, name, description, focus on "Cancel", `Escape` closes it and focus returns to the button | none |
| US1.3 | extend `tests/layout.rs` `the_settings_pages_are_behind_sign_in` path lists with `/settings/delete-account` | extend `e2e/navigation.spec.ts` US2.10 path list with `/settings/delete-account` | none |
| US2.1 | `users_can_delete_their_account`: log in with two sessions; insert a `sessions` row and a `personal_access_tokens` row for the user and one of each for another user; create `users/<id>/avatar.png` with `storage::fake("local")`; post the correct password; assert redirect to `sessions::create`, `status` "Your account has been deleted.", both session cookie sets go to `/login` with `assert_guest()`, `User::find_or_fail` fails, all user rows in `sessions` and `personal_access_tokens` are gone, the other user's rows stay, the `users/<id>` directory is gone, sign-in fails with "These credentials do not match our records." | the US2 step of the same test: confirm with `Secret123`, check `/login`, the `status` text, a second browser context sent to `/login`, and sign-in with `Secret123` refused | none |
| US2.2 | `users_can_delete_their_account`: keep `let email = user.email.clone();` before the delete; after the user row is gone, `mail.assert_queued_times::<AccountDeleted>(1)` and `mail.assert_queued_where::<AccountDeleted>(|sent| sent.has_to(&email) && sent.subject() == "Your account has been deleted" && sent.html().is_some_and(|html| html.contains("Hi Ada,")))` (test uses `QUEUE_CONNECTION=sync`, so a mailable that reloaded the user would fail); each bad case asserts `mail.assert_nothing_sent()` | the US2 step of the same test checks the user's mailbox has one "Your account has been deleted" email with "Hi Ada," | none |
| US2.3 | `a_failed_closure_step_keeps_the_account`: `app.swap(ClosureSteps(...))` with steps that append their names to an `Arc<Mutex<Vec<&'static str>>>` and the second step returning `laravel::Error::new(500, ...)`; assert redirect to route `account_deletions::edit`, `status` "We couldn't delete your account. Please try again.", only the two first step names ran, the user row, `sessions` rows, `personal_access_tokens` rows and stored file all stay, the user is still signed in, `mail.assert_nothing_sent()`, and `Secret123` still signs in | none: a failing step is produced by swapping the service in the container; the browser cannot produce it, and the error display and account state are covered by the functional test | none |
| US2.4 | `tests/translations.rs`: new `the_delete_account_page_and_its_errors_use_the_language` (page texts, wrong-password error, failed-step `ClosureFailed` `status` and success `status` in `[de]`); extend `each_email_shows_only_the_readers_language` with a German user deleting their account and assert the `AccountDeleted` subject is `[de] Your account has been deleted` and `untranslated()` is empty | none: the browser test reads the English names; the second language is covered by the functional test | none |
| US2.5 | `a_wrong_password_deletes_nothing` (invalid on `current_password` with "The password is incorrect.", `current_password` not flashed, user row, sessions, tokens and stored file unchanged, still signed in, no mail, password still signs in) | the US2 step of the same test: submit `Wrong12345` via the dialog, check the error text, `aria-invalid`, accessible description, empty field, URL stays, no success message, second context still signed in | none |
| US2.6 | `an_empty_password_deletes_nothing` (invalid on `current_password` with "The current password field is required.", nothing deleted, no mail) | none: the browser form's `required` attribute stops an empty submit; the error display is covered by US2.5 | none |
| US2.7 | `tests/rate_limits.rs`: `account_deletions_are_limited_for_each_user` (six requests pass, the seventh is 429 with `Retry-After` and changes nothing, another user passes, `app.travel(1.minute())` allows again) | none: the limit is fully covered by the functional test and the 429 error page already exists | none |

Notes for the browser tests:

- All browser tests come from one address. The limits per minute are 6 `POST /register`, 6 verify links, 6 openings of a reset link, 20 sign-ins, 120 signed-in requests per user and 6 account deletions per user. Make one verified account with `createAccount` and use it for the whole `e2e/delete-account.spec.ts` test. Do not make a new account for each step.
- The browser run does not seed the database. Make each account in the test.
- To check a second session, use two browser contexts (two cookie jars) with the same account. Sign both in before the delete.
- The confirmation dialog has two buttons named "Delete account": the page button and the dialog confirm button. Use `page.getByRole('alertdialog', { name: 'Delete account' }).getByRole('button', { name: 'Delete account' })` for the confirm button.
- On success the browser goes to `/login` and reads the message from the element with role `status`.
- The US2 step makes one refused attempt (US2.5) and one successful delete (US2.1): two POSTs to `/settings/delete-account`, under the limit of six.

## Out of scope

- Team rules (#41), team closure steps and the billing closure step with `E_SUBSCRIPTION_CANCEL_FAILED` (#25).
- Enabling `auth.tokens()` or issuing and revoking personal access tokens (a later API issue). This issue only adds the `personal_access_tokens` table and deletes its rows for the user.
- Avatar upload (#12) and its validation. The stored-file closure step uses the `users/<id>` directory so #12 can place files there.
- The email change (#14), profile (#11) and password change (#13) issues.
- A JSON endpoint for account deletion and a new `src/http/codes.rs` code.
- Changing the text of existing mails, `mail.base`, the order of the existing settings entries other than adding "Delete account" after "Password", or `/settings` redirecting to `/settings/appearance`.
- A new shadcn/ui part, a new shared component, or a new language file.

## Decisions

The owner answered all open questions with the recommended answers.

1. **Path and settings entry.** Use `/settings/delete-account` and add `{ href: '/settings/delete-account', label: t('Delete account') }` after the Password entry in `SettingsLayout`.
2. **Rate limit.** Add `limits::account_deletions()` with 6 requests per minute per signed-in user, bucket `account-deletion`, on `POST /settings/delete-account` only.
3. **Failed closure step error.** Show the translated text "We couldn't delete your account. Please try again." in the `status` toast on the delete page, keep the account and the signed-in session, and introduce no message code in #15. `ClosureFailed` wraps `laravel::Error` so #25 can later add a code-specific message for `E_SUBSCRIPTION_CANCEL_FAILED`.
4. **Where user files live.** Delete `users/<user.id>` on the default disk with `storage::delete_directory`, and let #12 store avatars under that prefix. Missing directories succeed without error, so the step is a no-op until #12 lands.
5. **Tokens table.** Add the `personal_access_tokens` migration with `laravel::auth::tokens_table!()` in #15 so the token closure step is real and testable, without enabling `auth.tokens()`.
6. **Confirmation after sign-out.** Redirect to `/login` with `status` "Your account has been deleted." so `AuthLayout` shows it in a `role="status"` alert, the same way as the password reset confirmation.
7. **Destructive confirmation dialog.** Use the existing `ConfirmDialog` before submitting the password form, with the title and confirm button "Delete account".

## Open questions

None.
