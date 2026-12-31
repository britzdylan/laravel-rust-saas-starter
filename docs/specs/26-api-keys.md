# #26 Let teams create and revoke API keys

## Goal

A team owner can create an API key for a team, see the plain key one time, list the keys of the team, and revoke a key with a confirmation. The database stores only a SHA-256 hash of each key. Removing a member revokes the keys that the member made for that team.

Depends on #6, #40 and #41 (all in `master`): `AppLayout`, `ConfirmDialog`, `Input`, `Checkbox`, `Alert`, `Team`, `TeamMembership`, `TeamRole`, `TeamPolicy`, `MemberRemoved`, `team::member`, `Team::role_of`, `team_settings::edit` and the team settings page.

## User stories

In the cases below, `Ada` is the `owner` of `Acme` (`Team::factory().named("Acme").owner(&ada).create()`), `Grace` is a `member` or `owner` of `Acme` as the case says, and `Outsider` is a user who is not a member of `Acme`. The team settings URL is `/teams/{acme}/settings`, and the API key URLs are `/teams/{acme}/api-keys` and `/teams/{acme}/api-keys/{key}`. The default prefix is `sk_`. The plain key has the prefix and 64 letters and digits.

### US1: As a team owner, I can create an API key and see it one time only

- Good cases:
  - US1.1: Ada opens `GET /teams/{acme}/settings`. Result: HTTP 200, Inertia page `teams/Settings` with the heading `API keys`, a field labelled `Name`, checkboxes `Read` (checked) and `Write` (not checked), a button `Create API key`, and the page prop `api_keys` is `[]` when the team has no keys. The page shows no key hash and no plain key.
  - US1.2: Ada submits `POST /teams/{acme}/api-keys` with `name=CI` and `scopes[]=read`, `scopes[]=write`. Result: HTTP 302 to `/teams/{acme}/settings` with session `status` `The API key has been created.`. The follow-up `GET /teams/{acme}/settings` has Inertia flash `api_key` equal to a string with the prefix `sk_` and 64 letters and digits; the page shows the title `New API key`, the text `Copy this key now. It will not be shown again.`, and the plain key. The page lists one key `CI` with the labels `Read` and `Write`, a `Created` date, and `Never used`. The `api_keys` prop has one item and no `key_hash` field. The `api_keys` row has `team_id = {acme}`, `created_by = {ada}`, `name = "CI"`, `scopes = ["read", "write"]`, `last_used_at = NULL`, and `key_hash` equal to the lowercase hex SHA-256 of the plain key (64 characters). The plain key is not in any column of the table. A second `GET /teams/{acme}/settings` (a reload) has no flash `api_key`, does not contain the plain key in the response, and still lists `CI`.
  - US1.3: Ada creates a key with `name=Read only` and only `scopes[]=read`. Result: the row has `scopes = ["read"]`; the list shows `Read only` with `Read` and no `Write`; the response is as in US1.2.
  - US1.4: `Acme` has 9 API keys. Ada creates a 10th key with valid fields. Result: HTTP 302 to `/teams/{acme}/settings` with status `The API key has been created.`; `Acme` has 10 API keys; the new key is in the list.
  - US1.5: Ada creates a key with `name=CI`, `scopes[]=write`, `team_id={other team}`, `created_by={other user}`, `key_hash=deadbeef`, `last_used_at=2020-01-01`. Result: the new row has `team_id = {acme}`, `created_by = {ada}`, a generated 64-character `key_hash` (not `deadbeef`), `scopes = ["write"]`, and `last_used_at = NULL`. The extra fields change nothing.
- Bad cases:
  - US1.6: Ada submits `POST /teams/{acme}/api-keys` with `name=""` and with a 256-character `name`. Result: each time HTTP 302 to `/teams/{acme}/settings` with `errors.name` `The name field is required.` or `The name field must not be greater than 255 characters.`; no key row is added; there is no flash `api_key` and no success status.
  - US1.7: Ada submits `POST /teams/{acme}/api-keys` with `name=CI` and no scopes, and then with `scopes[]=admin` and with `scopes[]=read` and `scopes[]=admin`. Result: each time HTTP 302 to `/teams/{acme}/settings` with `errors.scopes` `Choose at least one scope.` for no scopes, or `Choose only the read and write scopes.` for `admin`; no key row is added; there is no flash `api_key` and no success status.
  - US1.8: `Acme` has 10 API keys. Ada submits `POST /teams/{acme}/api-keys` with a valid name and scope. Result: HTTP 302 to `/teams/{acme}/settings` with `errors.name` `You can have at most 10 API keys per team.`; the team still has 10 keys; there is no flash `api_key` and no success status.
  - US1.9: Grace (`member`) sends `GET /teams/{acme}/settings` and `POST /teams/{acme}/api-keys` with valid fields. Result: each is HTTP 403, Inertia page `Error` with `error.status` 403 and text `Forbidden`; no key is added. Outsider sends either request. Result: HTTP 404 with `Error` and text `Not Found`; no key is added. A guest sends either request. Result: HTTP 302 to `/login`; no key is added. A signed-in user with an unverified address sends either request. Result: HTTP 302 to `/verify-email`; no key is added.

### US2: As a team owner, I can list and revoke my team's API keys

- Good cases:
  - US2.1: `Acme` has key `First` (`read`, created by Ada), key `Second` (`read` and `write`, created by Grace), and key `Never used` with `last_used_at = NULL`; key `Used` has `last_used_at` set to a known time. Ada opens `GET /teams/{acme}/settings`. Result: `api_keys` has all keys of `Acme`, newest first (`id` descending), each with `id`, `name`, `scopes` in the order `read` then `write`, `created_at` formatted by the server with `crate::lang::date`, and `last_used_at` formatted the same way or `null`. No item has `key_hash`, `created_by` or a plain key. The page shows each key name, its scope labels, `Created :date`, and `Last used :date` or `Never used`. Keys of a different team are not in the prop or the page.
  - US2.2: Ada clicks the `Revoke` button in the row of key `CI`. Result: an `alertdialog` named `Revoke API key` opens with the description `This key will stop working immediately.`, a `Cancel` button with focus, and a destructive `Revoke` button. `Escape` or `Cancel` closes the dialog and the key row stays. Ada opens the dialog again and presses the dialog's `Revoke` button. Result: HTTP 302 to `/teams/{acme}/settings` with status `The API key has been revoked.`; the page shows the toast `The API key has been revoked.`; the `CI` row is gone; the `api_keys` row is deleted; the other keys of `Acme` remain; there is no flash `api_key`.
- Bad cases:
  - US2.3: Grace (`member`) sends `DELETE /teams/{acme}/api-keys/{key}` for a key of `Acme`. Result: HTTP 403, Inertia page `Error` with `error.status` 403 and text `Forbidden`; the key row stays. Outsider sends the same request. Result: HTTP 404 with `Error` and text `Not Found`; the key row stays. A guest sends it. Result: HTTP 302 to `/login`; the key row stays. A signed-in user with an unverified address sends it. Result: HTTP 302 to `/verify-email`; the key row stays.
  - US2.4: `Beta` belongs to Grace and has key `Beta key`. Ada sends `DELETE /teams/{acme}/api-keys/{beta_key}` and `DELETE /teams/{beta}/api-keys/{beta_key}`. Result: each is HTTP 404, `Error` and `Not Found`; `Beta key` stays. Ada sends `DELETE /teams/{acme}/api-keys/999999999` and `DELETE /teams/{acme}/api-keys/abc`. Result: HTTP 404, `Error` and `Not Found`; the keys of `Acme` stay.
  - US2.5: Outsider opens `GET /teams/{acme}/settings`. Result: HTTP 404, `Error` and `Not Found`; the response body does not contain the name of a key of `Acme`. Grace (`member`) opens `GET /teams/{acme}/settings`. Result: HTTP 403, `Error` and `Forbidden`; the response body does not contain the name of a key of `Acme`.

### US3: As a team owner, the keys of a removed member stop working

- Good cases:
  - US3.1: `Acme` has Ada (`owner`), Grace (`owner`), key `Ada CI` made by Ada, key `Grace CI` made by Grace, and key `Other team` made by Grace for `Beta`. Ada sends `DELETE /teams/{acme}/members/{grace}`. Result: HTTP 302 to `/teams/{acme}/members` with status `The member has been removed.`; the `Grace CI` row is gone from `api_keys`; lookup of `Grace CI` by its `key_hash` in `api_keys` finds no row; `Ada CI` and `Other team` stay. The team settings list shows `Ada CI` and does not show `Grace CI`.
  - US3.2: `Acme` has Ada (`owner`), Grace (`member`), key `Grace CI` made by Grace, and key `Ada CI` made by Ada. Grace sends `DELETE /teams/{acme}/membership`. Result: HTTP 302 to `/dashboard` with status `You left the team.`; the `Grace CI` row is gone; `Ada CI` stays.
- Bad cases:
  - US3.3: Ada is the only `owner` of `Acme` and has key `Ada CI`. Ada sends `DELETE /teams/{acme}/members/{ada}` and `DELETE /teams/{acme}/membership`. Result: each is HTTP 302 to `/teams/{acme}/members` with status `The last owner cannot be removed.` or `The last owner cannot leave the team.`; the `team_user` row and key `Ada CI` stay.

## Packages

### Requirements

1. A team-owned table for API keys with team, creator, name, SHA-256 hash, scopes, last use and creation time; cascade on team deletion.
2. Key generation with a configurable prefix and a random secret; store only the SHA-256 hash and show the plain key once.
3. Scopes defined in one place (`read`, `write`) and validated on create.
4. At most 10 keys per team, enforced under a lock.
5. A section on the owner-only team settings page to list keys, create a key and revoke a key with a confirmation; 404 for a key of another team or a non-member, 403 for a member.
6. A listener on `MemberRemoved` that deletes the keys of the removed member for that team.

### Search and candidates

Looked in the installed `laravel-rust` 0.7.0 docs (`api-authentication.md`, `hashing.md`, `inertia.md` flash data, `session.md`, `events.md`, `validation.md`, `schema.md`, `models.md`, `queries.md`, `authorization.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/models/`, `src/http/handlers/`, `resources/js/components/` and `resources/js/components/ui/`. Ran `cargo search laravel-rust api`, `cargo search api-key` and an npm search for `laravel api key`.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 (`PersonalAccessToken` and `api-authentication.md`) | Partly: prefix (`auth.tokens().prefix(..)`), SHA-256 hash, scopes, `last_used_at`, `created_at` and `inertia::flash` for one-time plain text. Not met: tokens belong to a user (`user_id`), not a team; no `team_id` or `created_by`; no team policy; no member-removal hook. | Already installed. Reusing the token store needs a new schema and custom queries, and leaves more than 20% of the issue. The framework's `inertia::flash`, `db::transaction`, `lock_for_update`, policies and event listeners still save part of the work. |
| Application code and shadcn/ui | Partly: `TeamPolicy`, `team::member`, `team_settings::edit`, `MemberRemoved`, `ConfirmDialog`, `Checkbox`, `Input`, `Button`, `Alert`, `Separator`, `FieldError` and `Form` exist. | Build the new model, migration, key actions, handlers, listener and page section on these parts. No new shadcn/ui part or npm package is needed. |
| [`api_key`](https://crates.io/crates/api_key) 0.1.0 | Not met: generates random API key strings only; no table, team ownership, scopes, UI or revocation. | Released 2026; no team or storage model. More than 20% remains. Ineligible. |
| [`rupirate-sanctum`](https://crates.io/crates/rupirate-sanctum) 0.8.0 | Not met: its own description says to use the framework personal access tokens from 0.6. | Deprecated for `laravel-rust` 0.7. Ineligible. |
| npm packages | No screen part needs a library: all controls exist in shadcn/ui and the application components. | No npm package. |

Share of work that we must write: about 70% of the issue is application code (schema, model, key actions, handlers, listener, page, tests). **Decision: build the feature with the installed framework, existing application components and the existing `sha2` dependency. Add no package.** Framework version check: installed `laravel-rust` 0.7.0 (the same as the latest release noted in `docs/specs/41-account-delete-team-rules.md`).

## Backend tasks

- [ ] Add forward-only migration `database/migrations/2026_12_31_000000_create_api_keys_table.rs` that creates `api_keys` with: `id`; `team_id` foreign key to `teams.id` with cascade on delete; `created_by` foreign key to `users.id` with cascade on delete; `name` string length 255; `key_hash` string length 64 with a unique index; `scopes` `jsonb`; `last_used_at` nullable timestamp; `timestamps()`. Add an index on `team_id`. Do not edit shipped migrations.
- [ ] Add `src/models/api_key.rs` and re-export `ApiKey` and `ApiKeyScope` from `src/models/mod.rs`:
  - `ApiKeyScope` enum (`Read`, `Write`) with `Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum` and `#[serde(rename_all = "snake_case")]`. Add `pub const ALL: [ApiKeyScope; 2] = [Self::Read, Self::Write];`, `pub fn name(self) -> &'static str` (`"read"` or `"write"`), and a shared parser that returns `Option<Vec<ApiKeyScope>>` in `ALL` order from submitted text values (`None` when any value is not in `ALL`; duplicates collapse to one). This enum and `ALL` are the one place that defines the scopes.
  - `#[model] pub struct ApiKey { pub id: u64, pub team_id: u64, pub created_by: u64, pub name: String, #[serde(skip)] pub key_hash: String, pub scopes: db::Json<Vec<ApiKeyScope>>, pub last_used_at: Option<Timestamp>, pub created_at: Timestamp, pub updated_at: Timestamp }`.
  - Do not add a factory unless the tests need one; tests can insert rows with `create!(ApiKey { .. })` and `actions::api_keys::new_key()`.
- [ ] Add `src/config/api_keys.rs` with `#[derive(Debug, Clone, Section)] pub struct ApiKeys { #[env("API_KEY_PREFIX", default = "sk_")] pub prefix: String }`, export `api_keys` from `src/config/mod.rs`, add `API_KEY_PREFIX=sk_` to `.env.example`, and add one bullet for `API_KEY_PREFIX` to the `Settings` list in `README.md`.
- [ ] Add `src/actions/api_keys.rs` and `pub mod api_keys;` in `src/actions/mod.rs`:
  - `pub fn hash_key(plain: &str) -> String`: lowercase hex SHA-256 of the UTF-8 plain key with `sha2::{Digest, Sha256}`. Return 64 characters.
  - `pub struct NewKey { pub plain_text: String, pub key_hash: String }` and `pub async fn new_key() -> laravel::Result<NewKey>`: plain text is the configured prefix followed by `str::random(64)`; `key_hash = hash_key(&plain_text)`. No database write here.
- [ ] In `src/models/team.rs`, add `TeamPolicy::manage_api_keys` as an owner-only ability that uses the same `decide(role, true)` rule (owner allowed, member 403, non-member 404). Do not add it to `team_permissions` in `handle_inertia_requests.rs`; the shared prop keeps its five keys.
- [ ] Add `src/http/handlers/api_keys.rs` and `pub mod api_keys;` in `src/http/handlers/mod.rs`:
  - `#[laravel::input] #[validate(authenticated)] pub struct CreateApiKey { #[validate(required, max_length(255))] pub name: String, #[serde(default)] pub scopes: Vec<String> }`. A missing list is `vec![]`.
  - `pub const MAX_KEYS_PER_TEAM: i64 = 10;`.
  - `pub async fn store(Authenticated(user): Authenticated<User>, team: Team, Valid(form): Valid<CreateApiKey>) -> laravel::Result<Redirect>`: authorize `TeamPolicy::manage_api_keys`; parse `form.scopes` with the shared parser and return `invalid!(scopes => lang::get!("Choose at least one scope."))` for an empty list and `invalid!(scopes => lang::get!("Choose only the read and write scopes."))` for an unknown value; then in one `db::transaction`, lock the `teams` row (`id = team.id`, 404 if gone), count `api_keys` of the team, and if the count is `>= MAX_KEYS_PER_TEAM` return `invalid!(name => lang::get!("You can have at most :max API keys per team.", max = MAX_KEYS_PER_TEAM))`; otherwise generate a key with `actions::api_keys::new_key().await?` and `create!(ApiKey { team_id: team.id, created_by: user.id, name: &form.name, key_hash: &new.key_hash, scopes: &scopes, last_used_at: None::<Timestamp> })`. After the transaction, call `inertia::flash("api_key", &new.plain_text)?` and return `redirect!(team_settings::edit, &team).with("status", lang::get!("The API key has been created."))`. Do not store the plain key.
  - `pub async fn destroy(Authenticated(user): Authenticated<User>, team: Team, api_key: ApiKey) -> laravel::Result<Redirect>`: if `api_key.team_id != team.id`, return `Err(laravel::abort(404))` before the policy check; then authorize `TeamPolicy::manage_api_keys`; delete the `api_key` row; return `redirect!(team_settings::edit, &team).with("status", lang::get!("The API key has been revoked."))`. Read no body.
- [ ] In `src/http/handlers/team_settings.rs::edit`, load the `api_keys` of the team ordered by `id` descending and pass the `api_keys` page prop from the contract. Build each item as JSON with `id`, `name`, `scopes` (array of lowercase scope names in stored order), `created_at` = `crate::lang::date(key.created_at)`, and `last_used_at` = `crate::lang::date(at)` or `null`. Keep `invitations` and the existing authorization and head title. Never include `key_hash` or `created_by`.
- [ ] In `src/routes/web.rs`, inside the existing `team::member` group, add `route.post("/teams/{team}/api-keys", api_keys::store);` and `route.delete("/teams/{team}/api-keys/{api_key}", api_keys::destroy);`. Keep the existing `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail` and `team::member` middleware. Add no API route and no new limit function.
- [ ] Add `src/listeners/teams.rs` with `pub mod teams;` in `src/listeners/mod.rs` and `#[listener] pub async fn revoke_keys_of_removed_member(event: Event<MemberRemoved>) -> laravel::Result<()>`: delete from `api_keys` where `team_id = event.team_id` and `created_by = event.user_id`; return `Ok(())` when no row matches. This listener runs after the commit of `MemberRemoved`. Do not subscribe it again in `src/app.rs`.
- [ ] Add the new page texts to `PAGE_TEXTS` in `src/lang.rs` in alphabetical order (the list in the contract). Keep the server and validation texts as literal `lang::get!` calls and do not put them in `PAGE_TEXTS`. Add no `src/http/codes.rs` code, no envelope change, no mail or notification and no language file in `lang/`.

## Frontend tasks

- [ ] In `resources/js/pages/teams/Settings.tsx`, add the types `ApiKey { id: number; name: string; scopes: ('read' | 'write')[]; created_at: string; last_used_at: string | null }` and add `api_keys: ApiKey[]` to `Props`. Keep the existing team name, invitations and delete-team sections.
- [ ] Add an `API keys` section between the `Invitations` section and the `Delete team` section, with a `Separator` above it. Use the existing `Input`, `Checkbox`, `Button`, `Form`, `Field`/`FieldError`, `Alert`/`AlertTitle`/`AlertDescription` and `ConfirmDialog` components. Use `t()` for each visible text and attribute.
  - Heading `h2` `t('API keys')`.
  - When `usePage().flash.api_key` is a string, show an `Alert` with title `t('New API key')`, description text `t('Copy this key now. It will not be shown again.')`, and the plain key text in a `<code>` element. Show no other key value.
  - Create form: Inertia `<Form action={`/teams/${current_team.id}/api-keys`} method="post" resetOnSuccess className="flex flex-col gap-4">` with `Input` labelled `t('Name')`, `name="name"`, required, `error={errors.name}`; a scopes fieldset/group with legend or label `t('Scopes')`; `Checkbox` `label={t('Read')}`, `name="scopes[]"`, `value="read"`, default checked; `Checkbox` `label={t('Write')}`, `name="scopes[]"`, `value="write"`, default not checked; when `errors.scopes` is set, show a `FieldError` with the text; and a submit `Button` labelled `t('Create API key')`.
  - Key list: when `api_keys` is not empty, a `ul` with one `li` per key (in the prop order). Each `li` shows the key `name`, the scope labels (`Read`/`Write` in the prop order), `t('Created :date', { date: key.created_at })`, and `t('Last used :date', { date: key.last_used_at })` when `last_used_at` is set or `t('Never used')` when it is `null`, plus a `Button` labelled `t('Revoke')`.
  - Revoke confirmation: each `Revoke` button opens a `ConfirmDialog` named `t('Revoke API key')` with description `t('This key will stop working immediately.')`, confirm label `t('Revoke')`, and `destructive`. Cancel and `Escape` close it without a request. Confirm sends `DELETE` to `/teams/${current_team.id}/api-keys/${key.id}`. Follow the delete-team pattern: the `Cancel` button takes focus, and the dialog closes before submit.
- [ ] Do not add a new shadcn/ui part, an npm package, a change to `resources/js/types/index.ts`, or a change to another page or layout. Check `/teams/{team}/settings` at widths of 375 px and 1280 px, in light and dark, and with the keyboard only.

## Contract

### Routes

All routes below are in the existing signed-in, verified group: `Authenticate`, `limits::signed_in()` (120/minute per user), `RequireVerifiedEmail`. The team routes also have `team::member` on the nested group.

| Method and path | Handler | Extra middleware / limit | Result |
| --- | --- | --- | --- |
| `GET /teams/{team}/settings` | `team_settings::edit` (changed) | `team::member` | Owner: 200, Inertia `teams/Settings`, own props `invitations` and `api_keys`. Member: 403 `Error`/`Forbidden`. Non-member or unknown/non-numeric team: 404 `Error`/`Not Found`. Guest: 302 `/login`. Unverified: 302 `/verify-email`. |
| `POST /teams/{team}/api-keys` | `api_keys::store` | `team::member`; no new limit | Owner, valid: 302 to `/teams/{team}/settings` with session `status` `The API key has been created.` and, on the next page, Inertia flash `api_key` = plain key; creates one row. Owner, invalid name or scopes: 302 to `/teams/{team}/settings` with the field errors in the contract; no row, no flash, no success status. Owner, team has 10 keys: 302 to `/teams/{team}/settings` with `errors.name` `You can have at most 10 API keys per team.`; no row, no flash. Member: 403. Non-member or unknown/non-numeric team: 404. Guest: 302 `/login`. Unverified: 302 `/verify-email`. |
| `DELETE /teams/{team}/api-keys/{api_key}` | `api_keys::destroy` | `team::member`; no new limit | Owner, key belongs to this team: 302 to `/teams/{team}/settings` with status `The API key has been revoked.`; deletes the row. Key of another team, unknown key or non-numeric key: 404 `Error`/`Not Found`; the key stays. Member with a key of their own team: 403 `Error`/`Forbidden`; the key stays. Member with a key of another team: 404; the key stays. Non-member or unknown/non-numeric team: 404. Guest: 302 `/login`. Unverified: 302 `/verify-email`. Reads no body. |

No route shows a plain key after creation. No API route is added and no `src/http/codes.rs` code is added.

### Request fields and validation rules

| Route input | Field | Type | Rules | Error |
| --- | --- | --- | --- | --- |
| `POST /teams/{team}/api-keys` (`CreateApiKey`) | `name` | string | `required`, `max_length(255)` | Under `name`: `The name field is required.` or `The name field must not be greater than 255 characters.` |
| `POST /teams/{team}/api-keys` (`CreateApiKey`) | `scopes[]` | list of strings | At least one value from `ApiKeyScope::ALL` (`read`, `write`); unknown values are refused; duplicates collapse to one value; stored in the order `read` then `write` | Under `scopes`: `Choose at least one scope.` for a missing or empty list; `Choose only the read and write scopes.` for a value other than `read` or `write` |

The handler checks `scopes` and then the 10-key limit. The limit error is under `name`. Extra submitted fields (`team_id`, `created_by`, `key_hash`, `last_used_at`, `id`, …) are ignored and change nothing. `DELETE` reads no body.

### Data model and key format

| Item | Contract |
| --- | --- |
| Table `api_keys` | `id`; `team_id` → `teams.id` cascade on delete; `created_by` → `users.id` cascade on delete; `name` string(255); `key_hash` string(64) unique; `scopes` `jsonb`; `last_used_at` nullable timestamp; `created_at`, `updated_at`. Index on `team_id`. |
| `ApiKey` model | `src/models/api_key.rs`; `scopes` is `db::Json<Vec<ApiKeyScope>>`; `key_hash` has `#[serde(skip)]`. |
| Scopes | `ApiKeyScope::Read` = `"read"`, `ApiKeyScope::Write` = `"write"`; `ApiKeyScope::ALL` is `[Read, Write]`. This enum and `ALL` are the one definition. |
| Config | `ApiKeys { prefix }` in `src/config/api_keys.rs`, env `API_KEY_PREFIX`, default `sk_`. Changing the prefix affects only new keys. |
| Plain key | `{prefix}{str::random(64)}`: the configured prefix and 64 letters and digits. The plain key is never stored. |
| Hash | `actions::api_keys::hash_key(plain)` returns the lowercase hex SHA-256 of the UTF-8 plain key (64 characters). `key_hash` holds this value and has a unique index. The plain key is shown only in the Inertia flash `api_key` on the page after creation and is absent on a later request. |
| Creation limit | At most 10 rows per team (`MAX_KEYS_PER_TEAM = 10`). The `teams` row is locked with `lock_for_update` before the count and insert, so concurrent creates cannot exceed 10. |
| Revoke | `DELETE` deletes the row. A lookup by `key_hash` after revoke finds no row. |
| Member removal | The listener on `MemberRemoved { team_id, user_id }` deletes `api_keys` rows where `team_id = event.team_id` and `created_by = event.user_id`. Other keys and keys in other teams stay. A team delete cascades its keys. |

### `TeamPolicy`

| Ability | Owner | Member | Not a member |
| --- | --- | --- | --- |
| `manage_api_keys` | Allow | 403 | 404 |

`team_permissions` in the shared props does not change; it keeps `view`, `manage_billing`, `manage_members`, `update` and `delete`.

### Page props

`teams/Settings` has its existing props `invitations` and the new prop below. It keeps the shared props `current_team`, `teams`, `team_permissions`, `auth.user`, `status`, `locale`, `dir`, `translations` and `codes`.

| Prop | Shape | Value |
| --- | --- | --- |
| `api_keys` | `[{ "id": number, "name": string, "scopes": ["read" \| "write"], "created_at": string, "last_used_at": string \| null }]` | All keys of the team ordered by `id` descending. `created_at` and `last_used_at` are formatted with `crate::lang::date`; `last_used_at` is `null` when never used. No `key_hash`, `created_by` or plain key. |

### Flash data

| Page | Key | Value |
| --- | --- | --- |
| The page after `POST /teams/{team}/api-keys` | `api_key` | The plain key string. It is present on the first page after the redirect and absent on a reload. |

### Message codes and text keys

No new message code. No API route returns an envelope.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Use |
| --- | --- | --- |
| `API keys` | API keys | new; section heading |
| `Copy this key now. It will not be shown again.` | Copy this key now. It will not be shown again. | new; new-key alert description |
| `Create API key` | Create API key | new; submit button |
| `Created :date` | Created :date | new; key row created date |
| `Last used :date` | Last used :date | new; key row last use date |
| `Name` | Name | new; key name input label |
| `Never used` | Never used | new; key row with `last_used_at = null` |
| `New API key` | New API key | new; new-key alert title |
| `Read` | Read | new; scope checkbox label and scope row label |
| `Revoke` | Revoke | new; row button and dialog confirm button |
| `Revoke API key` | Revoke API key | new; confirmation dialog title |
| `Scopes` | Scopes | new; scope group label |
| `This key will stop working immediately.` | This key will stop working immediately. | new; confirmation dialog description |
| `Write` | Write | new; scope checkbox label and scope row label |

#### Server and validation texts (`lang::get!` and framework messages; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `The API key has been created.` | The API key has been created. | new; create success `status` |
| `The API key has been revoked.` | The API key has been revoked. | new; revoke success `status` |
| `You can have at most :max API keys per team.` | You can have at most :max API keys per team. | new; create limit field error under `name` (with `max = 10`) |
| `Choose at least one scope.` | Choose at least one scope. | new; create field error under `scopes` |
| `Choose only the read and write scopes.` | Choose only the read and write scopes. | new; create field error under `scopes` |
| `The name field is required.` | The name field is required. | existing framework `required` message for `name` |
| `The name field must not be greater than 255 characters.` | The name field must not be greater than 255 characters. | existing framework `max_length` message for `name` |

No language file is added. `The API key has been created.`, `The API key has been revoked.`, `You can have at most :max API keys per team.`, `Choose at least one scope.` and `Choose only the read and write scopes.` are literal `lang::get!` calls.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| API keys section | heading `API keys`; list is a `ul` with one `li` per key in the `api_keys` order |
| Create form | field `Name`; checkboxes `Read` and `Write` (`Read` checked by default); button `Create API key`; error under `Name` or under the scope group as a `FieldError` with role `alert` |
| New key display | `Alert` with title `New API key`, text `Copy this key now. It will not be shown again.`, and the plain key in a `<code>` element |
| Key row | within the key's `li`: key name, labels `Read` and/or `Write`, `Created :date`, `Last used :date` or `Never used`, and button `Revoke` |
| Revoke dialog | `alertdialog` named `Revoke API key`, description `This key will stop working immediately.`, buttons `Cancel` (focused) and `Revoke` (destructive) |
| Success and failure messages | existing `Notifications` toast region with the exact `status` text |
| Error pages | existing Inertia `Error` page with `404` and `Not Found`, or `403` and `Forbidden` |
| One-time key after reload | the plain key and the `New API key` alert are absent after `page.reload()` |

## Test plan

Add `tests/api_keys.rs` for the functional tests and `e2e/api-keys.spec.ts` for the browser tests. Use factory users and teams (`User::factory().create()`, `Team::factory().named(..).owner(..).member(..)`), real database writes and HTTP requests, and never assume ID 1. Read the plain key from the follow-up settings page with `assert_inertia().page().flash["api_key"]`; compare `key_hash` with `actions::api_keys::hash_key(&plain)`. Do not fake `MemberRemoved` in the removal tests, because the listener must run. The browser test file uses its own isolated database and app server, as `e2e/team-members.spec.ts` does (`createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `dropDatabase`, `migrate --force`, `startAppServer` with `QUEUE_CONNECTION=sync`, `createAccount` or SQL fixtures, and `dropDatabase` in `finally`). Use `node:crypto` `createHash('sha256')` in the browser test to check the stored hash. Extend `tests/translations.rs` with a German test for the new page and server texts. Change `tests/team_settings.rs::an_owner_opens_team_settings` to expect `api_keys` `[]` and own props `["api_keys", "invitations"]`. Update `tests/personal_teams.rs::migrate_to_pre_teams_state` so it drops `api_keys` before `DROP TABLE teams`, adds `2026_12_31_000000_create_api_keys_table` to the `DELETE FROM migrations WHERE migration IN (...)` list, and asserts `api_keys` does not exist; without this, the helper fails on the `api_keys` foreign key and `migrate --force` cannot reapply the teams migration. The existing `e2e/team-settings.spec.ts` stays valid.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/api_keys.rs`: Ada opens `GET /teams/{acme}/settings` → 200 Inertia `teams/Settings`, `api_keys` `[]`, own props `["api_keys", "invitations"]`. | In `e2e/api-keys.spec.ts`, US1: sign in as Ada on the isolated server, open `/teams/{acme}/settings`; assert heading `API keys`, `Name` field, `Read` checked, `Write` not checked, button `Create API key`, and no key rows. | None |
| US1.2 | `tests/api_keys.rs`: Ada `POST /teams/{acme}/api-keys` with `name=CI` and both scopes → 302 to `team_settings::edit` with status `The API key has been created.`; follow-up `GET` has flash `api_key` (prefix `sk_`, 64 random characters), `api_keys` item `CI` with scopes `["read","write"]`, `last_used_at` `null`, formatted `created_at`; DB row has `team_id`, `created_by`, `scopes` JSON `["read","write"]`, `last_used_at` NULL, `key_hash = hash_key(plain)`, and no column contains the plain key; a second `GET` has `missing_flash("api_key")`, no plain key in the body, and still shows `CI`. | In US1, fill `Name` with `CI`, tick `Write`, submit `Create API key`; assert toast `The API key has been created.`, URL `/teams/{acme}/settings`, `New API key` alert with `Copy this key now. It will not be shown again.` and a key that matches `/^sk_[A-Za-z0-9]{64}$/`; assert the `CI` row with `Read`, `Write`, `Created`, `Never used`; compare SQL `key_hash` with `createHash('sha256').update(key).digest('hex')` and assert no column contains the plain key; reload and assert the alert and plain key are gone and the `CI` row stays. | None |
| US1.3 | `tests/api_keys.rs`: Ada creates a key with only `scopes[]=read` → 302 success; row `scopes = ["read"]`; page prop scopes `["read"]`. | In US1, create a second key `Read only` with `Read` checked only; assert its row shows `Read` and no `Write`. | None |
| US1.4 | `tests/api_keys.rs`: 9 keys in `Acme`; Ada creates a 10th → 302 success; count is 10; 10th row exists. | None: the browser US1 bad case covers the limit at 10 keys. | None |
| US1.5 | `tests/api_keys.rs`: Ada posts a valid key with extra `team_id`, `created_by`, `key_hash`, `last_used_at` fields → row uses the URL team, Ada as creator, generated hash and scopes, `last_used_at` NULL. | None: extra fields have no UI control; the functional test covers the input boundary. | None |
| US1.6 | `tests/api_keys.rs`: Ada posts `name=""` and a 256-character name → 302 to `team_settings::edit`, `assert_invalid(&["name"])`, exact messages `The name field is required.` and `The name field must not be greater than 255 characters.`; no row, no flash `api_key`, no status. | In US1, submit with empty `Name`; assert `The name field is required.` under the field and no new row. | None |
| US1.7 | `tests/api_keys.rs`: Ada posts with no scopes → `errors.scopes` `Choose at least one scope.`; posts `scopes[]=admin` and `scopes[]=read` plus `scopes[]=admin` → `errors.scopes` `Choose only the read and write scopes.`; no row, no flash. | In US1, uncheck `Read`, submit with `Name` filled → assert `Choose at least one scope.` and no new row. | None |
| US1.8 | `tests/api_keys.rs`: 10 keys in `Acme`; Ada posts a valid new key → 302 to `team_settings::edit`, `errors.name` `You can have at most 10 API keys per team.`; count stays 10; no flash. | In US1, insert a team `Full` with Ada as owner and 10 `api_keys` rows for `Full` with SQL; open `/teams/{full}/settings`, fill `Name` with `Eleventh`, keep `Read` checked, submit; assert `You can have at most 10 API keys per team.` under `Name` and SQL count for `Full` is 10. | None |
| US1.9 | `tests/api_keys.rs`: Grace (member) `GET /teams/{acme}/settings` and `POST /teams/{acme}/api-keys` → 403 `Error`/`error.status` 403; Outsider → 404; guest → 302 `/login`; unverified → 302 `/verify-email`; no new key. | In US1, sign in as Grace and open `/teams/{acme}/settings` → `403`/`Forbidden`; sign in as an outsider and open it → `404`/`Not Found`. | None |
| US2.1 | `tests/api_keys.rs`: insert keys with known names, scopes, `created_at` and `last_used_at`; Ada `GET /teams/{acme}/settings` → `api_keys` equals the exact JSON in `id` descending order with formatted dates and `last_used_at` `null` where unset; no `key_hash`; keys of another team are absent. | In `e2e/api-keys.spec.ts`, US2: insert keys `First` (`last_used_at = NULL`) and `Used` (`last_used_at` set to a known time) for `Acme` with SQL; open `/teams/{acme}/settings`; assert both rows show name, scope labels, `Created` text, `Never used` for `First`, `Last used` for `Used`, and `Revoke` buttons. | None |
| US2.2 | `tests/api_keys.rs`: Ada `DELETE /teams/{acme}/api-keys/{key}` → 302 to `team_settings::edit` with status `The API key has been revoked.`; key row gone; other keys stay; no flash `api_key`. | In US2, click `Revoke` in the `First` row; assert dialog name, description, focused `Cancel`, and destructive `Revoke`; press `Escape`, assert dialog hidden and row stays; open again and confirm; assert toast `The API key has been revoked.`, `First` row gone, other row stays, and SQL row deleted. | None |
| US2.3 | `tests/api_keys.rs`: Grace (member) `DELETE /teams/{acme}/api-keys/{key}` → 403 `Error`/`error.status` 403; Outsider → 404; guest → 302 `/login`; unverified → 302 `/verify-email`; key row stays. | None: the functional test covers the boundary; the browser US1 bad case covers the member settings page. | None |
| US2.4 | `tests/api_keys.rs`: Ada `DELETE /teams/{acme}/api-keys/{beta_key}` and `DELETE /teams/{beta}/api-keys/{beta_key}` → 404 `Error`/`error.status` 404; `DELETE /teams/{acme}/api-keys/999999999` and `.../abc` → 404; `Beta key` and `Acme` keys stay. | None: the functional test covers the nested key boundary. | None |
| US2.5 | `tests/api_keys.rs`: Outsider `GET /teams/{acme}/settings` → 404 `Error`/`error.status` 404 and the body does not contain an `Acme` key name; Grace `GET /teams/{acme}/settings` → 403 and the body does not contain an `Acme` key name. | In US2, sign in as another account and open `/teams/{acme}/settings` → `404`/`Not Found`. | None |
| US3.1 | `tests/api_keys.rs`: `Acme` has Ada owner, Grace owner, `Ada CI` by Ada, `Grace CI` by Grace, and `Other team` by Grace in `Beta`; Ada `DELETE /teams/{acme}/members/{grace}` → 302 to `team_members::index` with status `The member has been removed.`; `Grace CI` row gone; `ApiKey::query().filter(ApiKey::key_hash.eq(hash_key(grace_plain))).first()` is `None`; `Ada CI` and `Other team` stay; Ada's settings list has `Ada CI` and no `Grace CI`. | In `e2e/api-keys.spec.ts`, US3: insert `Ada CI` (`created_by` Ada) and `Grace CI` (`created_by` Grace) for `Acme` with SQL; sign in as Ada; open `/teams/{acme}/members` and remove Grace; assert toast `The member has been removed.`; open `/teams/{acme}/settings`; assert `Ada CI` visible and `Grace CI` absent; assert SQL count of `Grace CI` is 0. | None |
| US3.2 | `tests/api_keys.rs`: `Acme` has Ada owner, Grace member, `Grace CI` by Grace, `Ada CI` by Ada; Grace `DELETE /teams/{acme}/membership` → 302 `/dashboard` with status `You left the team.`; `Grace CI` gone; `Ada CI` stays. | None: the browser US3 covers removal by an owner; the leave flow is covered functionally. | None |
| US3.3 | `tests/api_keys.rs`: Ada is the only owner of `Acme` with key `Ada CI`; `DELETE /teams/{acme}/members/{ada}` → 302 to `team_members::index` with status `The last owner cannot be removed.`; `DELETE /teams/{acme}/membership` → 302 to `team_members::index` with status `The last owner cannot leave the team.`; membership and `Ada CI` stay. | None: the refused last-owner request is covered functionally and by `e2e/team-members.spec.ts`. | None |
| Translation | `tests/translations.rs`: a German owner opens `/teams/{team}/settings` and asserts `PAGE_TEXTS` entries `API keys`, `Name`, `Scopes`, `Read`, `Write`, `Create API key`, `Revoke`, `Revoke API key`, `This key will stop working immediately.`, `New API key`, `Copy this key now. It will not be shown again.`, `Created :date`, `Last used :date` and `Never used` are `[de] ...`; create a key → status `[de] The API key has been created.`; revoke it → status `[de] The API key has been revoked.`; create with no scopes → error `[de] Choose at least one scope.`; create 10 keys then an 11th → error `[de] You can have at most 10 API keys per team.`. | None: the browser runs in English. | None |

## Out of scope

- `/api/v1`, a `RequestGuard`, `Authorization: Bearer` authentication, scope enforcement, per-key rate limits, `last_used_at` updates (all #27), OpenAPI (#28) and webhooks (#30, #31).
- Updating `last_used_at`: #26 only creates, lists and revokes keys; `last_used_at` starts `NULL` and #27 updates it.
- Editing a key name or its scopes, a key detail page, a show route, key expiry, per-key prefix, audit history of revoked keys, or a paginated/searchable list.
- Billing, plan limits or usage (#19 to #25); the 10-key limit is the only limit of this issue.
- Changes to `TeamPolicy` abilities other than `manage_api_keys`, and changes to the five-key `team_permissions` shared prop.
- A change to `MemberRemoved` or to the member remove/leave actions of #40; the listener only reacts to the existing event.
- A language file in `lang/`, new message codes in `src/http/codes.rs`, email or notification text, and a new shadcn/ui part or npm package.
- A confirmation dialog for delete-team or invitation cancel; only key revoke gets the confirmation this issue asks for.

## Decisions

1. **Who can manage API keys:** Owners only, through `TeamPolicy::manage_api_keys` (owner allow, member 403, non-member 404). The team settings page remains owner-only.
2. **Prefix configuration:** Application setting `API_KEY_PREFIX` in `src/config/api_keys.rs`, default `sk_`. A new key is the prefix and 64 random letters and digits. The hash is SHA-256 of the full key. Changes affect new keys only.
3. **Revoke behavior:** Revoke deletes the `api_keys` row. A lookup by `key_hash` then finds no row.
4. **Scope selection:** `Read` and `Write` are independent checkboxes. `Read` is checked by default and `Write` is not. At least one scope is required.
5. **Key row contents:** Each key row shows the key name, scopes, created date, and last-used date or `Never used`. It does not show the creator, prefix or hash.
