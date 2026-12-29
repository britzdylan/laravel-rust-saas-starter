# #11 Add the profile settings page

## Goal

A signed-in user with a verified email address can change their first name and last name from `/settings/profile`. The same change is available as a JSON endpoint at `PATCH /api/auth/profile`. When the application has more than one language, the page also lets the user choose the language of the application.

## User stories

### US1: As a signed-in user, I can open the profile page from settings

In the cases below, the signed-in user is Ada Lovelace, unless the case says otherwise.

- Good cases:
  - US1.1: On a wide screen, open `/settings/appearance`, then click the link "Profile" in the navigation "Settings". Result: the URL is `/settings/profile`. The browser title is "Profile · <APP_NAME>". The heading is "Profile" and the description is "Update your name and language.". The fields "First name" and "Last name" have the values "Ada" and "Lovelace". In a default application with one language there is no control "Language". The button is "Save". The link "Profile" has `aria-current="page"`, and the links "Appearance" and "Password" do not. The focus starts on "First name".
  - US1.2: Open `/settings/profile` on a narrow screen (375 px) and a wide screen (1280 px), with a light and a dark device. Result: the page does not scroll sideways (`scrollWidth <= clientWidth` of the document element), the `font-family` of `body` contains `Geist`, and with a dark device `<html>` has the class `dark` and `body` has another background colour than with a light device. With the keyboard, `Tab` goes from "First name" to "Last name" and then to the button "Save", in this order (with a visible "Language" control, the order is "First name", "Last name", "Language", "Save").
- Bad cases:
  - US1.3: Open `/settings/profile` without sign-in. Result: the URL is `/login`. For an account whose email is not verified, the URL is `/verify-email`.

### US2: As a signed-in user, I can change my name

- Good cases:
  - US2.1: Fill "First name" with `Grace` and "Last name" with `Hopper`, then click "Save". Result: the URL stays `/settings/profile`. The region "Notifications" shows "Your profile has been saved.". The fields show "Grace" and "Hopper". In the header, the button "Account menu" has the accessible name "Account menu Grace" from 640 px, and its menu shows "Grace Hopper" with the same email address. `/dashboard` shows the heading "Hello, Grace". The shared prop `auth.user` has the new values. After sign-out and sign-in, the names are still "Grace" and "Hopper".
  - US2.2: Send `PATCH /api/auth/profile` as a signed-in, verified user with the JSON body `{"first_name":"Grace","last_name":"Hopper"}`. Result: status 200 with `{"success":true,"message":"M_AUTH_UPDATE_PROFILE","data":{...}}`. `data` has `first_name` "Grace", `last_name` "Hopper" and the same email address. `data` has no `password` and no `remember_token`. `GET /api/auth/me` then returns the new names, and `/settings/profile` shows them.
  - US2.3: Add `email`, `email_verified_at`, `id`, `password`, `remember_token`, `created_at` and `updated_at` to the body of US2.1 or US2.2, with other values. Result: the request is successful, and only `first_name`, `last_name` and (when sent) `language` change. The email address, verification date, ID, password, remember token and timestamps keep their values. The old password still signs in, and the email address stays verified. An omitted `language` keeps the stored `users.locale` value.
  - US2.4: With the German language (browser `Accept-Language: de` or `users.locale = "de"`), open the page, submit an invalid name, and then save a valid name. Result: the heading, description, labels and button are German. The validation error is German. The success message "Your profile has been saved." is German.
- Bad cases:
  - US2.5: Submit the form with "First name" empty and with "Last name" empty. Result: the URL stays `/settings/profile` (for the API, status 422 with `message` `E_VALIDATION_ERROR`). `first_name` has the error "The first name field is required." and `last_name` has the error "The last name field is required.". The names do not change, and no message "Your profile has been saved." shows.
  - US2.6: Fill "First name" with 31 characters (`"a".repeat(31)`) and submit the form with valid "Last name". Result: "First name" has `aria-invalid="true"`, the accessible description "The first name field must not be greater than 30 characters.", and the same text shows under the field. The URL stays `/settings/profile`, the names do not change, and no success message shows. The same rule and message apply to `last_name` when it has 31 characters (as `"The last name field must not be greater than 30 characters."`).
  - US2.7: Send `PATCH /api/auth/profile` without sign-in. Result: status 401 with `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`. Send it as a signed-in user whose email is not verified. Result: status 403 with `{"success":false,"message":"E_FORBIDDEN","status":403}`. The name does not change.

### US3: As a signed-in user of an application with more than one language, I can choose my language

"Available language" means `APP_LOCALE` or a language with a file `lang/<code>.json`.

- Good cases:
  - US3.1: Open `/settings/profile`. Result: the page prop `languages` lists the default language first and the other language files after it, such as `[{"code":"en","name":"English"},{"code":"de","name":"Deutsch"}]`. The field "Language" is a control named "Language" with the options "English" and "Deutsch". Its selected value is the user's stored locale when it is available, and otherwise the language of the request. In an application with only the default language, `languages` has one entry and the field "Language" is not on the page.
  - US3.2: With "de" available, choose "Deutsch" and click "Save". Result: `users.locale` becomes `"de"`. The URL stays `/settings/profile`. The status message is "Your profile has been saved." in German, the page has `<html lang="de">`, and the page texts are German. A later request with `Accept-Language: en` still shows German.
  - US3.3: Send `PATCH /api/auth/profile` as a signed-in, verified user with `{"first_name":"Ada","last_name":"Lovelace","language":"de"}` while "de" is available. Result: status 200 with `message` `M_AUTH_UPDATE_PROFILE` and `data.locale` equal to `"de"`. `users.locale` is `"de"`.
- Bad cases:
  - US3.4: Submit `language` with `"fr"` when "fr" is not an available language (for example, an application with only `en`, or with `en` and `de`). Result: the form redirects back to `/settings/profile` with the error "The selected language is invalid." under `language`; the API answers status 422 with `message` `E_VALIDATION_ERROR` and the same error under `language`. The names and `users.locale` do not change.
  - US3.5: Submit the form or API request without a `language` field. Result: the request is successful and the stored `users.locale` value stays the same, including `null`.

## Packages

### Requirements

1. A settings page with a form for first name and last name.
2. The sign-up rules for first and last name: required, at most 30 characters.
3. Update only the allowed fields on the signed-in user; other submitted fields cannot change the account.
4. The same update as a JSON endpoint under `/api`, with the `Envelope` shape and a `message` code.
5. A settings navigation entry, fields with labels and errors, and a success message.
6. The language setting: list the available languages, show the setting only when there is more than one, and store the choice in `users.locale`.
7. A name for each language in its own language, such as "English" and "Deutsch".
8. The existing signed-in rate limit on the route.

### Candidates

| Candidate | Meets | Notes |
| --- | --- | --- |
| Framework `laravel-rust` 0.7.0 (`validation.md` "Fill structs" and "Authorization and rules from the request", `models.md` "Updating models", `localization.md` "Choosing the language of a request", `inertia.md`) | 1 (server side), 2, 3, 4, 6 (stored locale and request language) | A fill struct `#[laravel::input(fills = User)]` writes only the fields it declares, so an extra field such as `email` cannot change the user. A `language` field with `#[fill(column = "locale")]` and `Sometimes<Option<String>>` keeps `users.locale` when the request omits it. `ValidatesRequest::rules` adds `Rule::one_of(languages)` from the request. `update!` writes the changed columns. The `localize` middleware in the application already uses `users.locale`. The framework does not list the application's languages or give their names. |
| Application: `resources/js/components/Input.tsx`, `resources/js/components/ui/select.tsx`, `resources/js/components/ui/field.tsx`, `resources/js/components/ui/button.tsx`, `resources/js/layouts/SettingsLayout.tsx`, Inertia `<Form>` | 1 (screen), 5, 6 (screen) | No new screen part is needed. The form uses the existing `Input`, `ui/select` (already installed by #57), `Button`, `SettingsLayout` and toast through `status`. |
| Application: `src/http/envelope.rs`, `src/http/codes.rs`, `src/http/limits.rs`, `src/lang.rs`, `src/http/middleware/locale.rs` | 4, 6, 8 | The envelope, limits and `is_supported` exist. `src/lang.rs` gets the list of available languages and the native names. |
| Rust package for language names (for example ICU display names) | 7 | Only the display names would come from a package. We would still write all the rest of the feature, so the package saves much less than 90% of the work. The native-name table for "en" and "de", with the code as the fallback, is a few lines. No package is needed. |

Share of work that we must write: about 10% or less for the framework parts (one input struct, two handlers, one route per group, one function in `src/lang.rs`, one code, one page and one settings entry). The framework supplies validation, the fill struct, the model update, the locale middleware and the Inertia response. No external package was needed after looking in the framework docs, the application code, `Cargo.toml`, `package.json`, `packages/` and shadcn/ui.

**Decision: build the feature with the framework and the existing application parts. Add no package.**

## Backend tasks

- [ ] `src/lang.rs`:
  - Add `#[derive(Serialize)] pub struct Language { pub code: String, pub name: String }`.
  - Add `pub fn languages() -> Vec<Language>`: put `laravel::config().app.locale` first, then each non-hidden `*.json` file name (without `.json`) in `app.base_path/lang`, sorted by code, without duplicates. The name is the language's own name from a small function: `"en"` gives `"English"`, `"de"` gives `"Deutsch"`, and any other code gives the code itself. `is_supported` keeps its current behaviour.
- [ ] `src/http/codes.rs`: add `M_AUTH_UPDATE_PROFILE => "Your profile has been saved."` in the existing alphabetical order (after `M_AUTH_UPDATE_PASSWORD`).
- [ ] `src/http/handlers/profiles.rs`: new module and `pub mod profiles;` in `src/http/handlers/mod.rs`.
  - `#[laravel::input(fills = User)] pub struct UpdateProfile` with:
    - `#[validate(required, max_length(30))] pub first_name: String`
    - `#[validate(required, max_length(30))] pub last_name: String`
    - `#[fill(column = "locale")] pub language: Sometimes<Option<String>>`
  - Implement `ValidatesRequest` on `UpdateProfile` and do not also use a `#[validate(...)]` attribute on the struct: `authorize` returns true when `request.user::<User>().await?.is_some()`, and `rules` adds `Rule::one_of(languages().into_iter().map(|language| language.code))` to `language`. Do not declare a static list of codes.
  - `pub async fn edit() -> Page`: set the head title with `head::merge(Head::new().title(lang::get!("Profile")))` and render `"settings/Profile"` with `props! { languages => languages() }`.
  - `pub async fn update(Authenticated(mut user): Authenticated<User>, Valid(form): Valid<UpdateProfile>) -> laravel::Result<Redirect>`: call `update!(user { ..&form }).await?`, then set the request language to `user.locale` when it is present and `is_supported`, then return `Ok(redirect!(profiles::edit).with("status", lang::get!("Your profile has been saved.")))`. The status text must be in the language of the redirected page. Keep `..&form` or read `user.locale` after the update; do not write a second update for the status.
- [ ] `src/http/handlers/api/profile.rs`: new module and `pub mod profile;` in `src/http/handlers/api/mod.rs`.
  - `pub async fn update(Authenticated(mut user): Authenticated<User>, Valid(form): Valid<UpdateProfile>) -> laravel::Result<Envelope<User>>`: call `update!(user { ..form }).await?` and return `Ok(Envelope::ok(codes::M_AUTH_UPDATE_PROFILE, user))`. Import `UpdateProfile` from `crate::http::handlers::profiles` so the web and API routes use the same rules.
- [ ] `src/routes/web.rs`: inside the signed-in, verified group that holds `/settings/appearance` and `/settings/password`, add:
  - `route.get("/settings/profile", profiles::edit);`
  - `route.post("/settings/profile", profiles::update);`
  Import `profiles` from `crate::http::handlers`. The group's `Authenticate`, `limits::signed_in()` and `RequireVerifiedEmail` stay as they are. The route uses the existing signed-in limit; add no new function in `src/http/limits.rs`.
- [ ] `src/routes/api.rs`: inside the `Authenticate` and `limits::signed_in()` group under `/auth`, add `route.patch("/profile", profile::update).middleware(RequireVerifiedEmail);`. Import `RequireVerifiedEmail` from `laravel::auth` and `profile` from `crate::http::handlers::api`.
- [ ] `src/lang.rs` `PAGE_TEXTS`: add `"Language"`, `"Profile"`, `"Save"` and `"Update your name and language."` in the list's alphabetical order. The texts `"First name"` and `"Last name"` are already in the list. The success text `"Your profile has been saved."` is a server text only; do not add it to `PAGE_TEXTS`.
- [ ] No database migration, model change, mail view change, mailable change or change to `src/http/middleware/locale.rs`.

## Frontend tasks

- [ ] `resources/js/pages/settings/Profile.tsx`: new page component for `settings/Profile`.
  - Read `auth.user` and `locale` from the shared props, and type the page props as `{ languages: { code: string; name: string }[] }`.
  - Use `SettingsLayout` with `title={t('Profile')}` and `description={t('Update your name and language.')}`.
  - Use Inertia `<Form action="/settings/profile" method="post" className="flex flex-col gap-4">`. Do not set `resetOnSuccess`.
  - Render these fields in this order:
    1. `Input` with `label={t('First name')}`, `name="first_name"`, `defaultValue={user.first_name}`, `autoComplete="given-name"`, `required`, `autoFocus`, `error={errors.first_name}`.
    2. `Input` with `label={t('Last name')}`, `name="last_name"`, `defaultValue={user.last_name}`, `autoComplete="family-name"`, `required`, `error={errors.last_name}`.
    3. Only when `languages.length > 1`: a language field built from `components/ui/select` with `name="language"`, the label `t('Language')`, and one option for each entry of `languages` with value `language.code` and text `language.name`. Use `aria-label` or a connected label so the control has the accessible name "Language". Its initial value is `user.locale` when that code is in `languages`, and otherwise the shared `locale`. Show `errors.language` as the field error, and connect it with `aria-invalid` and `aria-describedby` like `Input` does.
    - The field is not rendered when `languages.length <= 1`, so the form then sends no `language` field.
  - Render `Button` with `type="submit" disabled={processing}` and the text `t('Save')`.
- [ ] `resources/js/layouts/SettingsLayout.tsx`: add `{ href: '/settings/profile', label: t('Profile') }` to `pages` between the Appearance and Password entries. The existing `aria-current="page"` rule stays.
- [ ] `resources/js/types/index.ts`: no change (`User` already has `first_name`, `last_name` and `locale`). Add the `languages` prop type in `Profile.tsx`.
- [ ] No new shadcn/ui part and no new shared component. Use `Input`, `components/ui/select`, `components/ui/field` and `components/ui/button` as they are.
- [ ] Check the page at 375 px and 1280 px, in light and dark, and with the keyboard only. Run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/settings/profile` | `profiles::edit` (`src/http/handlers/profiles.rs`) | Signed-in, email-verified group: `Authenticate`, `limits::signed_in()` (120 per minute per user), `RequireVerifiedEmail` | Inertia page `settings/Profile`, head title `Profile` (the framework adds ` · APP_NAME`), page prop `languages`. A guest goes to `/login`; an unverified user goes to `/verify-email`. |
| POST | `/settings/profile` | `profiles::update` (`src/http/handlers/profiles.rs`) | Same group | On success, 302 to `/settings/profile` with session `status` equal to "Your profile has been saved." in the language of the redirected page. On a validation error, redirect back with field errors. |
| PATCH | `/api/auth/profile` | `profile::update` (`src/http/handlers/api/profile.rs`) | `Authenticate`, `limits::signed_in()` (120 per minute per user), `RequireVerifiedEmail` | On success, 200 with `{"success":true,"message":"M_AUTH_UPDATE_PROFILE","data":{...user...}}`. On a validation error, 422 with `message` `E_VALIDATION_ERROR` and `errors`. A guest gets 401 with `E_UNAUTHENTICATED`; an unverified user gets 403 with `E_FORBIDDEN`. |

The web route and the API route share the `UpdateProfile` input struct and its validation rules.

### Request fields and validation rules

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `first_name` | string | `required`, `max_length(30)` (the same rules as sign-up) | "The first name field is required." or "The first name field must not be greater than 30 characters." under `first_name` |
| `last_name` | string | `required`, `max_length(30)` (the same rules as sign-up) | "The last name field is required." or "The last name field must not be greater than 30 characters." under `last_name` |
| `language` | string or null, optional | When present and not null, one of the codes from `languages()` in `src/lang.rs`. Omitted keeps the stored `users.locale` value. Null clears it to `None`. The fill struct maps it to the `locale` column of `User`. | "The selected language is invalid." under `language` |

Only these three fields fill the `User` model. Any other submitted field, such as `email`, `email_verified_at`, `id`, `password`, `remember_token`, `created_at` or `updated_at`, is ignored and changes nothing; it is not an error.

The web form is `application/x-www-form-urlencoded`. The API request body is JSON. The web form sends `language` only when the "Language" field is shown; a single-language application therefore sends no `language` and keeps the stored value.

### Page props

| Prop | Type | Value |
| --- | --- | --- |
| `languages` | `Array<{ code: string; name: string }>` | The available languages: the default language first, then the `lang/<code>.json` languages sorted by code. `name` is the language's own name: `"en"` gives `"English"`, `"de"` gives `"Deutsch"`, and another code gives the code. In a default application the value is `[{"code":"en","name":"English"}]`. |

The page also gets the shared props. It reads `auth.user.first_name`, `auth.user.last_name`, `auth.user.locale` and `locale` from them. No other page prop is added.

### Message codes

| Code | English text | Change |
| --- | --- | --- |
| `M_AUTH_UPDATE_PROFILE` | Your profile has been saved. | new; the success `message` of `PATCH /api/auth/profile` |

The errors use the existing codes `E_VALIDATION_ERROR`, `E_UNAUTHENTICATED` and `E_FORBIDDEN`.

### Text keys

Each key is the English text. Keep the two groups apart:

- A **page text** is used with `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`. `PAGE_TEXTS` holds exactly the texts that a page calls `t()` with; `tests/translations.rs` `pages_get_exactly_the_texts_that_they_show` fails when the list and the `t()` calls differ.
- A **server text** is used with `lang::get!` in Rust or is a framework validation message. It is not in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Profile` | Profile | new; the settings link, page title and heading |
| `Update your name and language.` | Update your name and language. | new |
| `First name` | First name | existing |
| `Last name` | Last name | existing |
| `Language` | Language | new; the label of the language field |
| `Save` | Save | new |

The language option names (`English`, `Deutsch`) come from the `languages` prop as data. They are not translation keys and are not in `PAGE_TEXTS`.

#### Server texts (`lang::get!` and framework validation; not in `PAGE_TEXTS`)

| Key | English text | Change / source |
| --- | --- | --- |
| `Your profile has been saved.` | Your profile has been saved. | new; success `status` set by `profiles::update` with `lang::get!`, and the English text of `M_AUTH_UPDATE_PROFILE` in `src/http/codes.rs` |
| `The first name field is required.` | The first name field is required. | framework `required` message for `first_name` |
| `The last name field is required.` | The last name field is required. | framework `required` message for `last_name` |
| `The first name field must not be greater than 30 characters.` | The first name field must not be greater than 30 characters. | framework `max_length` message for `first_name` |
| `The last name field must not be greater than 30 characters.` | The last name field must not be greater than 30 characters. | framework `max_length` message for `last_name` |
| `The selected language is invalid.` | The selected language is invalid. | framework `one_of` message with the label `language` |

`Profile` is also the server text of the head title (`lang::get!("Profile")`); it is already in `PAGE_TEXTS` because the page calls `t('Profile')`.

This issue adds no new language and no `lang/` file. The repository has no language files in `lang/` (only `.gitkeep`) because English needs no file. The German language that the tests use is the test language built by `tests/translations.rs`, not a file of this issue.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Settings navigation | `navigation` "Settings", links "Appearance", "Profile" and "Password", in this order |
| Current settings link | link "Profile" has `aria-current="page"` on `/settings/profile` |
| Profile page heading | heading "Profile" |
| Profile form fields | controls named "First name" and "Last name" (accessible name from their labels) |
| Language field | control named "Language" with role `combobox` when `languages.length > 1`; its options have role `option` and the names from `languages` (`English`, `Deutsch`); the control is absent when `languages.length <= 1` |
| Submit button | button "Save" |
| Field with an error | the control has `aria-invalid="true"` and the error text as its accessible description; the same text shows under the field |
| Success message | region "Notifications" with the text "Your profile has been saved." |
| Name in the header | the account menu button has the accessible name "Account menu <first name>" from 640 px; its menu shows "<first name> <last name>" |

## Test plan

The new functional tests go in `tests/auth/profile_updates.rs` (add `mod profile_updates;` to `tests/auth/main.rs`) and `tests/auth_api/profile.rs` (add `mod profile;` to `tests/auth_api/main.rs`), unless the table names another file. The new browser test file is `e2e/profile.spec.ts`.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/auth/profile_updates.rs`: `a_signed_in_user_sees_the_profile_page` (component `settings/Profile`; `languages` prop is `[{"code":"en","name":"English"}]`); extend `tests/app_name.rs` `each_page_title_ends_with_the_application_name` with `/settings/profile` → `Profile · Acme`; extend `tests/layout.rs` `settings_opens_the_first_settings_page` with `/settings/profile` → component `settings/Profile` | `e2e/profile.spec.ts` test "US1 and US2 a signed-in user changes the name": step US1 opens the page through the settings navigation, checks title, heading, description, field values, no "Language" control, button, `aria-current`, and focus on "First name" | none |
| US1.2 | none: layout and browser-only | the US1 step of that test: `expectFitsEachScreen(page)`, then `Tab` from "First name" to "Last name" to "Save" in order | none |
| US1.3 | extend `tests/layout.rs` `the_settings_pages_are_behind_sign_in` path lists with `/settings/profile` | extend `e2e/navigation.spec.ts` US2.10 path list with `/settings/profile` | none |
| US2.1 | `tests/auth/profile_updates.rs`: `users_can_change_their_name` (redirect to route `profiles::edit`, status message, user names in the database, `auth.user` on `/dashboard` has the new names, sign-in shows the same names) | the US2 step of the same test: save "Grace" and "Hopper", the toast, the header account menu name "Account menu Grace", the menu text "Grace Hopper", the fields, and `/dashboard` heading "Hello, Grace" | none |
| US2.2 | `tests/auth_api/profile.rs`: `users_can_update_their_profile` (200, `message` `M_AUTH_UPDATE_PROFILE`, `data` names and email, `data.password` and `data.remember_token` missing, database names, `/api/auth/me` returns the new names) | none: the browser uses the web form; the API contract is fully covered by the functional test | none |
| US2.3 | `users_can_change_their_name` sends extra fields (`email`, `email_verified_at`, `id`, `password`, `remember_token`, `created_at`, `updated_at`) and asserts each keeps its value and the old password still signs in; `tests/auth_api/profile.rs` `a_profile_update_cannot_change_other_fields` does the same on the API; both assert an omitted `language` keeps `users.locale` | the US2 step of the browser test: after the save, the email address in the account menu is unchanged | none |
| US2.4 | `tests/translations.rs`: new `the_profile_page_and_its_errors_use_the_language` (page texts, the invalid-name error and the success status in `[de]`) | none: the browser test reads the English names; the second language is covered by the functional test | none |
| US2.5 | `tests/auth/profile_updates.rs`: `profile_names_use_the_sign_up_rules` (empty `first_name` and `last_name`: invalid on both with "The first name field is required." and "The last name field is required."; names unchanged); `tests/auth_api/profile.rs` `invalid_profile_updates_list_each_field` (422 `E_VALIDATION_ERROR`, invalid on `first_name`, `last_name` and `language`) | none: the browser form's `required` attribute stops an empty submit; the error display is covered by US2.6 | none |
| US2.6 | `profile_names_use_the_sign_up_rules` (31 characters in `first_name` and in `last_name`: invalid with the `max_length` messages; names unchanged); `invalid_profile_updates_list_each_field` (the same for the API) | the US2 step of the browser test: fill "First name" with `'a'.repeat(31)`, submit, and check the error text, `aria-invalid`, accessible description, the field order of the message under the field, unchanged account menu name and no success message | none |
| US2.7 | `tests/auth_api/profile.rs`: `guests_cannot_update_a_profile` (401 `E_UNAUTHENTICATED`); `unverified_users_cannot_update_a_profile` (403 `E_FORBIDDEN`; name unchanged) | none: the web guest case is US1.3; the API is covered by the functional tests | none |
| US3.1 | `a_signed_in_user_sees_the_profile_page` (default app: one `languages` entry); `tests/translations.rs` `the_profile_page_and_its_errors_use_the_language` (with German available: `languages` equals `[{"code":"en","name":"English"},{"code":"de","name":"Deutsch"}]` and the page texts include "Language") | step US3 of the browser test: on `/settings/profile` there is no control or text "Language" in the default one-language application | none |
| US3.2 | `the_profile_page_and_its_errors_use_the_language` (select `language` `"de"`: `users.locale` is `"de"`, status is `[de] Your profile has been saved.`, the next page has `locale` `"de"` and German texts, and an `Accept-Language: en` request stays German) | none: the default application has one language, and the second language is covered by the functional test | none |
| US3.3 | `the_profile_page_and_its_errors_use_the_language` (API `PATCH /api/auth/profile` with `language` `"de"` in the German test application: 200, `message` `M_AUTH_UPDATE_PROFILE`, `data.locale` `"de"`, `users.locale` `"de"`) | none: the API is covered by the functional test | none |
| US3.4 | `the_profile_page_and_its_errors_use_the_language` (web and API with `language` `"fr"` when only `en` and `de` are available: invalid on `language` with `[de] The selected language is invalid.`, names and locale unchanged); `invalid_profile_updates_list_each_field` (API with the unsupported `language` `"de"` in the default one-language application) | none: the browser form has no option for an unavailable language | none |
| US3.5 | `a_profile_update_cannot_change_other_fields` (web and API without `language` keep a stored locale, including `None`); `tests/auth_api/profile.rs` `a_profile_update_keeps_the_language_when_locale_is_omitted` | none: covered by the functional tests | none |

Extend `tests/translations.rs` `each_field_error_of_each_form_uses_the_language` with signed-in profile form and API cases (empty names, 31-character names and an unsupported `language`) and collect their messages in the same `all` list, so that the new `The selected :attribute is invalid.` template is reached by the test. Add `"The selected :attribute is invalid."` to `FORM_MESSAGES` and `"language"` to `FIELDS`.

Notes for the browser tests:

- All browser tests come from one address. The limits per minute are 6 `POST /register`, 6 verify links, 6 openings of a reset link, 20 sign-ins, 120 signed-in requests per user and 6 password changes per user. Make one verified account with `createAccount` and use it for the whole `e2e/profile.spec.ts` test. Do not make a new account for each step.
- The browser run does not seed the database. Make each account in the test.
- In the default application the language setting is hidden, so the browser test checks that the control "Language" is absent. The test with a second language is the functional test `the_profile_page_and_its_errors_use_the_language`.
- The browser form has `required` on the name fields, so the browser stops an empty submit. For the server validation error in the browser, use a 31-character name, which passes `required` and fails `max_length(30)`.
- On success the page stays `/settings/profile`; read the message in the region "Notifications". The fields keep the new values because the form does not reset on success.
- The profile step makes one refused submit (US2.6) and one successful save (US2.1): two `POST /settings/profile` requests, under the signed-in limit.

## Out of scope

- Avatar upload (#12), email change (#14) and account deletion (#15).
- Changing the rules of sign-up (`Registration` in `src/http/handlers/registrations.rs`). The profile input uses the same rules for the two names.
- Changing where `/settings` redirects. It still goes to `/settings/appearance`.
- Changing the existing entries of the settings navigation other than adding "Profile" between "Appearance" and "Password".
- Adding a language file or shipping a second language. Without a `lang/<code>.json` file the application has one language and the language field is hidden.
- A "use the browser language" option in the UI. The API can send `language: null` to clear the stored value, but the page shows only the available languages.
- A new rate limit function in `src/http/limits.rs`. The route uses `limits::signed_in()`.
- Changing `src/http/middleware/locale.rs`, `src/lang.rs::is_supported` or `src/lang.rs::account_locale`.
- A new shadcn/ui part or a new shared component.
- Changing the API endpoint for another profile field or adding `/api/v1`.

## Decisions

The owner answered the open questions of this spec.

1. **Web path and settings entry.** Use `/settings/profile` with the settings navigation link "Profile" between "Appearance" and "Password", and keep `/settings` redirecting to `/settings/appearance`.
2. **API path, method and message code.** Use `PATCH /api/auth/profile` with the new code `M_AUTH_UPDATE_PROFILE` and the English text "Your profile has been saved.". The response `data` is the updated user, like `GET /api/auth/me`.
3. **Success text, description and button.** Success is "Your profile has been saved.", the description is "Update your name and language.", and the button is "Save".
4. **Language setting in the same form.** The language field is part of the same profile form and the same endpoint; it is stored in `users.locale` as the chosen code (also `"en"` when English is chosen); the options show each language's own name ("English", "Deutsch"); there is no browser-default option; the success message uses the language after the save.
5. **Verified email on the API route.** Apply `RequireVerifiedEmail` to `PATCH /api/auth/profile`, the same as the web settings route.
