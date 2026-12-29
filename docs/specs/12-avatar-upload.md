# #12 Add avatar upload to the profile

## Goal

A signed-in user with a verified email address can upload, replace, and remove a profile picture (JPEG or PNG up to 1 MB) from `/settings/profile`. When the user has no avatar, the user's initials are shown wherever the user's avatar appears.

## User stories

In the cases below, the signed-in user is Ada Lovelace (`ada@example.com`, verified), unless the case says otherwise. A "valid JPEG" is bytes starting with the JPEG signature (`\xFF\xD8\xFF...`); a "valid PNG" is bytes starting with the PNG signature (`\x89PNG\r\n\x1a\n...`).

### US1: As a signed-in user, I can upload a JPEG avatar

- Good cases:
  - US1.1: On `/settings/profile`, select a valid JPEG file (at most 1,024 KB / 1,048,576 bytes) in the avatar control and click "Upload avatar". Result: the URL stays `/settings/profile`. The region "Notifications" shows "Your avatar has been updated.". A file with a random 40-character name ending in `.jpg` exists under `users/<user.id>/` on the configured default disk (`storage::default_disk()`). `users.avatar_path` stores that relative path. The preview on `/settings/profile` and the avatar in the header `UserMenu` show the uploaded image served from `/users/<user.id>/avatar?v=<stem>`. The image persists after reloading the page.
  - US1.2: Open `/settings/profile` on a narrow screen (375 px) and a wide screen (1280 px), with a light and a dark device. Result: the page does not scroll sideways (`scrollWidth <= clientWidth` of the document element), the `font-family` of `body` contains `Geist`, and with a dark device `<html>` has the class `dark` and `body` has another background colour than with a light device. With the keyboard, `Tab` reaches the file input / "Upload avatar" button (and "Remove avatar" button when an avatar is set) in visual order, and `Enter`/`Space` activates them.
- Bad cases:
  - US1.3: Submit `POST /settings/profile/avatar` with no file (empty or missing `avatar` field). Result: the URL stays `/settings/profile` (redirect back with errors). `avatar` has the error "The avatar field is required.". `users.avatar_path` does not change, no file is stored, and no success message shows.

### US2: As a signed-in user, I can upload a PNG avatar

- Good cases:
  - US2.1: On `/settings/profile`, select a valid PNG file (at most 1,024 KB / 1,048,576 bytes) and submit. Result: the URL stays `/settings/profile`. The region "Notifications" shows "Your avatar has been updated.". A file with a random 40-character name ending in `.png` exists under `users/<user.id>/` on the configured disk. `users.avatar_path` stores that path. The preview on `/settings/profile` and the avatar in `UserMenu` show the image.
- Bad cases:
  - US2.2: Submit a valid PNG file whose client-supplied name ends in `.txt` (or `.gif` / `.webp`) or has no extension. Result: because validation applies both `mimes("jpg", "png")` (content check via `infer`) and `extensions("jpg", "jpeg", "png")` (client filename extension check), the file fails `extensions` with "The avatar field must have one of the following extensions: jpg, jpeg, png.". `users.avatar_path` does not change and no file is stored.

### US3: As a signed-in user, replacing my avatar deletes the old file

- Good cases:
  - US3.1: With an existing avatar stored at `old_path` (`users/<user.id>/<old>.jpg`), upload a new valid PNG image. Result: the URL stays `/settings/profile`. The region "Notifications" shows "Your avatar has been updated.". The new file exists at `new_path` (`users/<user.id>/<new>.png`, different random name from `old_path`). `users.avatar_path` is `new_path`. The old file at `old_path` is deleted from the configured disk (`disk.assert_missing(old_path)`). Only the new file remains in `users/<user.id>/`.
- Bad cases:
  - US3.2: With an existing avatar stored at `old_path`, upload an invalid file (for example, too large or not a JPEG/PNG by content). Result: the request fails validation with a field error on `avatar`. `users.avatar_path` stays `old_path`, `old_path` still exists on the disk (`disk.assert_exists(old_path)`), and no new file is created.
  - US3.3: With `users.avatar_path` pointing to a path whose file is already missing on disk, upload a new valid image. Result: the upload succeeds without error (`storage::delete` succeeds when a file is missing), `users.avatar_path` updates to the new path, and the new file exists on disk.

### US4: As a signed-in user, I can remove my avatar and see initials instead

- Good cases:
  - US4.1: With an existing avatar stored at `old_path`, click "Remove avatar" (or send `DELETE /settings/profile/avatar`). Result: the URL stays `/settings/profile`. The region "Notifications" shows "Your avatar has been removed.". `users.avatar_path` becomes `None`. The file at `old_path` is deleted from the configured disk (`disk.assert_missing(old_path)`). The preview on `/settings/profile` and the avatar in `UserMenu` show the initials `AL` (uppercase first letter of `first_name` + first letter of `last_name`) instead of an `<img>`. The "Remove avatar" button is no longer shown when there is no avatar.
  - US4.2: A user with no avatar visits `/settings/profile` and `/dashboard`. Result: both the profile avatar preview and the header `UserMenu` show the initials `AL` (using `AvatarFallback`), with no broken `<img>`.
- Bad cases:
  - US4.3: Send `DELETE /settings/profile/avatar` when the user already has no avatar (`avatar_path` is `None`). Result: redirects back to `/settings/profile` with status `"Your avatar has been removed."`, no error and no crash; `users.avatar_path` stays `None` and no other user's file is touched.

### US5: As a signed-in user, a file larger than 1 MB is rejected with a field error

- Good cases:
  - US5.1: Upload a valid JPEG or PNG file of exactly 1,024 KB (1,048,576 bytes). Result: accepted (`max_kilobytes(1024)` checks `size <= 1024 * 1024`), stored on the disk, and `users.avatar_path` updates.
- Bad cases:
  - US5.2: Upload a file of 1,025 KB (1,049,600 bytes, or `Attachment::fake("big.png", 1025)` / a > 1 MB image in the browser). Result: redirects back to `/settings/profile` with a field error on `avatar`: "The avatar field must not be greater than 1024 kilobytes.". The file input/control has `aria-invalid="true"` and the error text as its accessible description, and the same text shows under the field. `users.avatar_path` does not change, any existing avatar file stays on disk, and no success message shows.
  - US5.3: Note on multipart middleware limit: the framework's default `LimitUploads` is 16 MB (`docs/middleware.md#body-size`), so files between 1 MB and 16 MB reach validation and receive the field error on `avatar` rather than a 413 response.

### US6: As a signed-in user, a file that is not a JPEG or PNG by content is rejected even if named `.jpg` or `.png`

- Good cases:
  - US6.1: Upload a real JPEG renamed to `.jpeg` (for example, `photo.jpeg`) with valid JPEG bytes. Result: accepted (the framework `mimes` rule normalizes `jpeg` to `jpg`), stored with content-derived extension `.jpg`.
- Bad cases:
  - US6.2: Upload plain text (e.g. `b"not an image"`) named `fake.jpg` or `fake.png`. Result: rejected with field error on `avatar`: "The avatar field must be a file of type: jpg, png.". `users.avatar_path` does not change, any existing avatar stays on disk, and no new file is stored.
  - US6.3: Upload a valid GIF, BMP, WebP, SVG, or PDF file named `pic.png` or `pic.jpg`. Result: rejected with field error on `avatar`: "The avatar field must be a file of type: jpg, png.". (SVG is rejected because `infer` detects it as XML/SVG, and GIF/BMP/WebP are rejected because `mimes("jpg", "png")` only allows JPEG and PNG, unlike the broader `image` rule which allows GIF/BMP/WebP.)

### US7: As a signed-in user, a file with a wrong extension is rejected with a field error

- Good cases:
  - US7.1: Upload a file with `.jpg`, `.jpeg`, or `.png` extension (case-insensitive, e.g. `.JPG`, `.PNG`) and matching JPEG/PNG bytes. Result: accepted.
- Bad cases:
  - US7.2: Upload a file named `avatar.gif`, `avatar.webp`, `avatar.svg`, or `avatar.txt` containing valid PNG or JPEG bytes. Result: rejected with field error on `avatar`: "The avatar field must have one of the following extensions: jpg, jpeg, png.". `users.avatar_path` does not change, any existing avatar stays on disk, and no new file is stored.

### US8: As a guest or unverified user, I cannot upload, replace, or remove an avatar

- Good cases:
  - US8.1: A signed-in, verified user can upload (`POST /settings/profile/avatar`) and remove (`DELETE /settings/profile/avatar`) their own avatar. Result: succeeds as described in US1–US4.
- Bad cases:
  - US8.2: Send `POST /settings/profile/avatar` or `DELETE /settings/profile/avatar` without sign-in. Result: redirected (302) to `/login`. No file is stored or deleted.
  - US8.3: Send `POST /settings/profile/avatar` or `DELETE /settings/profile/avatar` as a signed-in user whose email is not verified. Result: redirected (302) to `/verify-email`. No file is stored or deleted.
  - US8.4: Authorization policy: only the owner of the profile (`UserPolicy::update_avatar(actor: &User, target: &User) -> bool { actor.id == target.id }`) may change or remove that user's avatar. Because `/settings/profile/avatar` acts on `Authenticated<User>`, another user cannot target someone else's avatar through this route. On the avatar serving route `GET /users/{user}/avatar`, a user requesting another user's avatar gets 404, matching `AGENTS.md` ownership rules.

### US9: Rate limiting and account deletion cleanup

- Good cases:
  - US9.1: When a user with an avatar deletes their account via `POST /settings/delete-account` (implemented by #15 / PR #68), the existing `"delete stored files"` closure step calls `laravel::storage::delete_directory(&format!("users/{}", context.user_id))`. Because #12 stores avatars under `users/<user.id>/`, deleting the account automatically deletes the avatar file(s) with no change to `src/actions/account_deletion.rs`.
  - US9.2: Upload a valid avatar and then wait one minute after hitting the rate limit. Result: requests succeed again.
- Bad cases:
  - US9.3: Send `POST /settings/profile/avatar` or `DELETE /settings/profile/avatar` eleven times in one minute for the same user (`limits::avatar_updates()` is `per_minute(10, "avatar-update")` per signed-in user). Result: the eleventh request answers with status 429 and a `Retry-After` header, no file is stored or deleted, and `users.avatar_path` is unchanged. Another signed-in user is not affected.

### US10: Production deployment docs explain required storage

- Good cases:
  - US10.1: Read `DEPLOY.md`. Result: it has a "Storage" section stating which storage a production install needs (local disk with shared `/app/storage` volume for single-host deploys vs S3-compatible object storage with the `s3` Cargo feature enabled for multi-instance/stateless deploys), the exact `FILESYSTEM_DISK` and `AWS_*` environment variables that the framework's `Filesystems::from_env` and `S3Disk::from_env` read, and a note that `Cargo.toml` does not enable the `s3` feature by default so it must be added to `laravel-rust` features before using `FILESYSTEM_DISK=s3`.

## Packages

### Requirements

1. A nullable `avatar_path` column on `users`.
2. Accept only JPEG and PNG images up to 1 MB (1,024 KB).
3. Check the file **content** (magic bytes), not only the filename/extension or client `Content-Type`.
4. Store the file on the configured disk (`FILESYSTEM_DISK`) with a random name, supporting both `local` and `s3` (S3-compatible storage via the `s3` Cargo feature).
5. Delete the old file when replacing or removing an avatar, and on account deletion.
6. Generate a browser-loadable URL for the avatar, and show initials when there is no avatar.
7. Upload UI with preview, remove button, validation error display, and accessibility using existing shadcn/ui components.
8. Rate limit in `src/http/limits.rs` and authorization policy for the profile owner.

### Candidates

| Candidate | Meets | Notes |
| --- | --- | --- |
| Framework `laravel-rust` 0.7.0 (`docs/validation.md#files`, `docs/requests.md#files`, `docs/filesystem.md#file-uploads`, `docs/filesystem.md#s3-compatible-disks`, `docs/filesystem.md#deleting-files`, `docs/filesystem.md#testing`, `docs/schema.md`, `docs/authorization.md`) | 1, 2, 3, 4, 5, 6 (storage API + `storage::response` / `Disk::url`), 8 | Built-in `UploadedFile`, `#[validate(required, mimes("jpg", "png"), extensions("jpg", "jpeg", "png"), max_kilobytes(1024))]`, and `file.store(&format!("users/{}", user.id))` cover upload parsing, **magic-byte content sniffing via `infer` 0.19** (already a direct dependency of `laravel-rust-http` 0.7.0), size limit (1,024 * 1,024 bytes), random 40-char filename with content-derived extension, unified local/S3 disk API, `storage::delete`, `storage::fake`, and `#[policy]`. |
| `infer` (0.19.0 bundled in `laravel-rust-http`; 0.22.0 on crates.io, MIT) | 3 (content sniffing only) | Already used internally by `laravel-rust-http`'s `UploadedFile::extension()` / `content_type()` (`src/http/upload.rs:395`). Adding it directly to the app's `Cargo.toml` is unnecessary because `Rule::mimes("jpg", "png")` already calls it. |
| `tpt-mime-pure` (0.3.0, MIT OR Apache-2.0) | 3 (content sniffing only) | Redundant with `laravel-rust-http`'s built-in `infer`-based sniffing; would cover < 10% of the feature by itself. |
| `laravel-fileable` (2.0.0, MIT) | 4, 5 (partial) | Targets `laravel-rust = "0.2.0"`, **incompatible** with this app's `laravel-rust 0.7.0`. |
| `media-library-for-rust-laravel` (0.2.0, MIT) | 4, 5 (partial) | Targets `laravel-rust = "0.4"`, **incompatible** with this app's `laravel-rust 0.7.0`. |
| Application: `resources/js/components/ui/avatar.tsx`, `resources/js/components/ui/button.tsx`, `resources/js/components/ui/field.tsx`, `resources/js/components/UserMenu.tsx`, `resources/js/components/Input.tsx`, `resources/js/layouts/SettingsLayout.tsx`, Inertia `<Form>` | 6 (initials + image), 7 | `Avatar`, `AvatarImage`, and `AvatarFallback` (shadcn/ui on Base UI, preset `base-nova`) are **already installed** in `resources/js/components/ui/avatar.tsx`. No new shadcn/ui part is needed. |
| Application: `src/actions/account_deletion.rs`, `src/http/limits.rs`, `src/lang.rs` | 5 (account deletion), 8 | `ClosureSteps` already deletes `users/{user_id}` on the default disk! |

**Magic-byte sniffing check:** The framework already uses `infer` (`laravel-rust-http-0.7.0/src/http/upload.rs`, `infer::get(&sniffed)`) to detect file content when parsing every `UploadedFile`. `#[validate(mimes("jpg", "png"))]` uses that content-detected extension (normalizing `jpeg` → `jpg`) — never the client filename or client `Content-Type`. No separate sniffing crate and no hand-written magic-byte check are needed.

Share of work that we must write: about 10% or less (one migration, one nullable field + computed/shared `avatar_url` + `UserPolicy`, one small handler module with upload/destroy/show, routes, one rate limit helper, UI section on `settings/Profile.tsx`, updating `UserMenu.tsx`, `DEPLOY.md` section, and translations/tests).

**Decision: build the feature with the framework (`laravel-rust` 0.7.0) and existing application parts. Add no package.** Do not add `infer`, `tpt-mime-pure`, `laravel-fileable`, or `media-library-for-rust-laravel`. Keep `Cargo.toml` unchanged without the `s3` feature; document enabling `s3` in `DEPLOY.md`.

## Framework docs consulted

All paths under `/home/dmb/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/laravel-rust-0.7.0/docs/`:

- `validation.md` (`#files`, lines 1594–1639): `UploadedFile`, `file`, `image`, `mimes("jpg", "png")`, `extensions(...)`, `min_kilobytes`, `max_kilobytes(1024)`. Notes that `image` allows JPEG/PNG/GIF/BMP/WebP (too broad for this issue) and `mimes` inspects file contents (magic bytes), rejecting renamed text files and SVGs.
- `requests.md` (`#files`, lines 334–433): `multipart/form-data`, `UploadedFile::client_name()`, `client_extension()`, `content_type()`, `extension()`, `size()`, `store(directory)`, `store_as(directory, name)`. Confirms `store` uses a random 40-char filename (`laravel-rust-http-0.7.0/src/storage/disk.rs:274`) with content-detected extension.
- `middleware.md` (`#body-size`, lines 410–432): default `LimitUploads` is 16 MB, so uploads > 1 MB and ≤ 16 MB reach validation and produce a field error on `avatar` rather than 413.
- `filesystem.md` (`#configuration`, `#the-public-disk`, `#s3-compatible-disks`, `#file-urls`, `#temporary-urls`, `#file-uploads`, `#deleting-files`, `#directories`, `#testing`): `FILESYSTEM_DISK`, `local`/`public`/`s3` disks, `S3Disk` env vars (`AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, `AWS_BUCKET`, `AWS_PREFIX`, `AWS_ENDPOINT`, `AWS_USE_PATH_STYLE_ENDPOINT`, `AWS_URL`, `AWS_SESSION_TOKEN` — verified in `laravel-rust-core-0.7.0/src/config/filesystems.rs:244-265`), `s3` Cargo feature, `storage::put` / `storage::delete` / `storage::delete_directory` / `storage::response` / `Disk::url` / `storage::fake` (`assert_exists`, `assert_missing`, `assert_contents`).
- `schema.md`: `table.string("avatar_path").nullable()` in an `alter("users", ...)` forward-only migration (matching `database/migrations/2026_12_22_000000_add_locale_to_users_table.rs`).
- `authorization.md`: `#[policy]` on a unit struct (`UserPolicy`) co-located in `src/models/user.rs` and re-exported from `src/models/mod.rs`.
- `testing.md`: `Attachment::from_path`, `Attachment::from_data`, `Attachment::fake(name, kilobytes)`, `Attachment::fake_image(name, width, height)` (note: `fake_image` only generates PNGs; `fake` fills with zero bytes so fails content checks).

## Backend tasks

- [ ] `database/migrations/2026_12_30_000000_add_avatar_path_to_users_table.rs`: new forward-only migration (use the actual date/sequence matching existing migrations in `database/migrations/`, after `2026_12_29_000002_create_lifecycle_emails_table.rs`):
  ```rust
  use laravel::db::Transaction;

  pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
      tx.schema()
          .alter("users", |table| {
              table.string("avatar_path").nullable();
          })
          .await
  }
  ```
- [ ] `src/models/user.rs` and `src/models/mod.rs`:
  - Add `pub avatar_path: Option<String>,` to `User` with `#[serde(skip)]` so raw internal storage paths are not leaked to JSON clients (matching `pending_email_token`, `password`, and `remember_token`). Expose `avatar_url` via `HandleInertiaRequests`.
  - Add a `User::avatar_url(&self) -> Option<String>` helper returning `Some(format!("/users/{}/avatar?v={stem}", self.id))` where `stem` is the stored random filename without extension, so the browser reloads the new image immediately after replace without keeping a stale cached avatar.
  - Add `UserPolicy` in `src/models/user.rs` (following `AGENTS.md` convention: model, policy, factory in one file) and re-export `UserPolicy` from `src/models/mod.rs`:
    ```rust
    pub struct UserPolicy;

    #[policy]
    impl UserPolicy {
        pub fn update_avatar(actor: &User, target: &User) -> bool {
            actor.id == target.id
        }
    }
    ```
  - Check `User::factory()` — `avatar_path` is `Option<String>`, so no factory change is needed (defaults to `None`), and optionally add `.state(|user, _| user.avatar_path(...))` in tests.
- [ ] Account deletion check: verified `src/actions/account_deletion.rs` line 67 already runs `laravel::storage::delete_directory(&format!("users/{}", context.user_id)).await?;` on the **default disk** (`FILESYSTEM_DISK`). Storing avatars at `users/<user.id>/<random>.<ext>` on the **default disk** means account deletion (#15 / PR #68) automatically removes the avatar file(s) with **zero changes** to `src/actions/account_deletion.rs`. (Note: do **not** hardcode `.disk("public")`, because both the issue scope "Store the file on the configured disk" and `account_deletion.rs` use the default disk!)
- [ ] `src/http/limits.rs`: add a rate limit for avatar mutations following `AGENTS.md` ("Every limit is in `src/http/limits.rs`"):
  ```rust
  pub fn avatar_updates() -> Throttle {
      per_minute(10, "avatar-update")
  }
  ```
  (Counts per signed-in user because the route runs after `Authenticate`, matching `password_changes()` and `email_changes()`.)
- [ ] `src/http/handlers/avatars.rs`: new focused sub-resource handler module and `pub mod avatars;` in `src/http/handlers/mod.rs` (following `writing-laravel-rust-apps`: extract a sub-resource module rather than adding custom verb functions to `profiles.rs`):
  - Input struct:
    ```rust
    #[laravel::input]
    #[validate(authenticated)]
    pub struct UpdateAvatar {
        #[validate(
            required,
            mimes("jpg", "png"),
            extensions("jpg", "jpeg", "png"),
            max_kilobytes(1024)
        )]
        pub avatar: UploadedFile,
    }
    ```
    Note: `mimes("jpg", "png")` inspects the file bytes via `infer` (rejecting text/SVG/GIF/BMP/WebP even when renamed `.jpg`/`.png`, and accepting both `.jpg`/`.jpeg` content). `extensions("jpg", "jpeg", "png")` ensures wrong client extensions (like `.txt` or `.gif` containing PNG bytes) are also rejected with a field error. `max_kilobytes(1024)` checks `size <= 1024 * 1024` (1 MB).
  - `pub async fn store(Authenticated(mut user): Authenticated<User>, Valid(form): Valid<UpdateAvatar>) -> laravel::Result<Redirect>`:
    - Authorize: `user.authorize(UserPolicy::update_avatar, &user).await?;`
    - Capture `let old_path = user.avatar_path.clone();`
    - Store new file on the configured default disk with a random name under `users/{user.id}`: `let new_path = form.avatar.store(&format!("users/{}", user.id)).await?;`
    - Save `update!(user { avatar_path: Some(new_path) }).await?;` (if the DB update fails, best-effort delete `new_path` before returning the error so no orphan file is left behind).
    - If `let Some(old) = old_path`, call `storage::delete(&old).await?`. (`storage::delete` already succeeds when the file is missing on disk.)
    - Return `Ok(redirect!(profiles::edit).with("status", lang::get!("Your avatar has been updated.")))`.
  - `pub async fn destroy(Authenticated(mut user): Authenticated<User>) -> laravel::Result<Redirect>`:
    - Authorize: `user.authorize(UserPolicy::update_avatar, &user).await?;`
    - If `let Some(old_path) = user.avatar_path.clone()`:
      - Call `update!(user { avatar_path: None::<String> }).await?;`
      - Call `storage::delete(&old_path).await?;`
    - Return `Ok(redirect!(profiles::edit).with("status", lang::get!("Your avatar has been removed.")))`.
  - `pub async fn show(Authenticated(actor): Authenticated<User>, target: User) -> laravel::Result<FileResponse>`:
    - Authorize: return `404` if `actor.id != target.id` (only the profile owner may view their avatar; matching `AGENTS.md` ownership rules).
    - Look up `let Some(path) = target.avatar_path else { laravel::abort!(404); };`
    - Before writing the handler, check the installed signature of `laravel::storage::response` in `laravel-rust-http` 0.7.0 (`src/storage.rs:437`): it is synchronous (`pub fn response(path: &str) -> Result<FileResponse>`), returns `Result<FileResponse>`, streams inline with `X-Content-Type-Options: nosniff`, and returns 404 if the file is missing on disk. Do not `.await` it.
    - Return `Ok(storage::response(&path)?)`. Serving through `GET /users/{user}/avatar` works uniformly for the default `local` (private) disk, private `s3` buckets, and `storage::fake("local")`/`storage::fake("s3")` in tests, with no extra route mounts or public ACLs needed.
- [ ] `src/routes/web.rs`: inside the signed-in, `RequireVerifiedEmail` group (with `/settings/profile`):
  - `route.post("/settings/profile/avatar", avatars::store).middleware(limits::avatar_updates());`
  - `route.delete("/settings/profile/avatar", avatars::destroy).middleware(limits::avatar_updates());`
  - Inside the `Authenticate` + `limits::signed_in()` group (so unverified users can still see their own avatar in `UserMenu` on `/verify-email`):
    - `route.get("/users/{user}/avatar", avatars::show);`
- [ ] `src/http/middleware/handle_inertia_requests.rs`:
  - Include `avatar_url` inside the shared `auth.user` object (for example, serialize `user` to JSON and insert `"avatar_url": user.avatar_url()`, or add a small `SharedUser` struct). Keep all existing fields (`id`, `first_name`, `last_name`, `email`, `email_verified_at`, `pending_email`, `locale`, `created_at`, `updated_at`) intact so existing pages and tests keep working unchanged.
- [ ] **API route check**: The issue does **not** ask for an API endpoint (`PATCH`/`POST`/`DELETE /api/auth/profile/avatar`). Following the spec rules ("Plan what the issue asks, and no more") and matching #13 (`docs/specs/13-change-password.md`), #14, and #15 (`docs/specs/15-account-deletion.md`), add **no** API route and **no** new `M_*`/`E_*` code in `src/http/codes.rs`.
- [ ] `src/lang.rs` `PAGE_TEXTS`: add the new page texts used by `t()` in alphabetical order (exact list in Contract below). Do **not** add server texts (`lang::get!` and framework validation messages) to `PAGE_TEXTS`.
- [ ] `DEPLOY.md`: add a `## Storage` section documenting:
  - What production storage options exist:
    1. **Single-host deploy (local disk, default):** keep `FILESYSTEM_DISK=local` and mount a persistent volume at `/app/storage` on `web` (and `queue` if jobs touch files), as shown in the service table. Files are stored in `storage/app/private/users/<id>/` and served inline by the app at `/users/{id}/avatar`. Do **not** use local disk across multiple `web` replicas or containers without shared storage.
    2. **Multi-instance / stateless deploy (S3-compatible object storage):** enable the `s3` Cargo feature on `laravel-rust` in `Cargo.toml` (currently not enabled in default features: `["database-postgres", "redis", "sqs", "opentelemetry"]` → add `"s3"`), rebuild the image, and set `FILESYSTEM_DISK=s3` plus the `AWS_*` variables read by `S3Disk::from_env`.
  - Exact environment variable table (verified from `laravel-rust-core-0.7.0/src/config/filesystems.rs` lines 14 and 244–265 — do not invent keys):
    - `FILESYSTEM_DISK` (`local` default, or `s3`)
    - `AWS_BUCKET` (required for `s3`)
    - `AWS_DEFAULT_REGION` (default `us-east-1`)
    - `AWS_ACCESS_KEY_ID` (optional; falls back to AWS SDK default credential chain / IAM role)
    - `AWS_SECRET_ACCESS_KEY` (optional; paired with `AWS_ACCESS_KEY_ID`)
    - `AWS_SESSION_TOKEN` (optional)
    - `AWS_ENDPOINT` (optional; for S3-compatible stores such as Cloudflare R2, DigitalOcean Spaces, MinIO)
    - `AWS_USE_PATH_STYLE_ENDPOINT` (optional boolean, default `false`; set `true` for MinIO/path-style providers)
    - `AWS_PREFIX` (optional object key prefix)
    - `AWS_URL` (optional public/CDN base URL)
  - Note: `src/http/handlers/readiness.rs` is left unchanged because `s3` is not enabled by default (see Out of scope).
- [ ] `.env.example`: already has `FILESYSTEM_DISK=local`, `AWS_ACCESS_KEY_ID`, `AWS_SECRET_ACCESS_KEY`, `AWS_DEFAULT_REGION`, `AWS_BUCKET`, and `AWS_USE_PATH_STYLE_ENDPOINT`. Optionally add commented `AWS_ENDPOINT=`, `AWS_PREFIX=`, and `AWS_URL=` lines to match `S3Disk::from_env`.
- [ ] `Cargo.toml`: keep unchanged (do not enable `"s3"` by default; document enabling it in `DEPLOY.md`). `Filesystems::from_env` always registers the `s3` disk config, and `storage::fake("s3")` works in tests without the feature.

## Frontend tasks

- [ ] `resources/js/types/index.ts`: add `avatar_url: string | null;` to `User`.
- [ ] Audit every place a user is shown in `resources/js/` (verified with grep):
  - `resources/js/components/UserMenu.tsx` — **only** current place rendering `Avatar`. Update it to render `<AvatarImage src={avatar_url} alt="" />` when `avatar_url` is set, alongside `<AvatarFallback className="uppercase">{first_name.charAt(0)}{last_name.charAt(0)}</AvatarFallback>` (keeping `aria-hidden` on `Avatar` inside the `Account menu` button so the accessible name remains `"Account menu"` / `"Account menu Grace"` and does not break existing tests in `e2e/navigation.spec.ts` and `e2e/profile.spec.ts`!).
  - `resources/js/pages/settings/Profile.tsx` — add the avatar upload/preview/remove section **below** the existing name/language `<Form>` (so the existing keyboard order `First name` → `Last name` → `Save` and initial focus on `First name` required by `e2e/profile.spec.ts` US1.1 and US1.2 stay completely unchanged!).
  - No team member list exists yet (#40 is not built). When #40 builds team members, it should reuse the same `Avatar` + `AvatarImage` + `AvatarFallback` pattern.
  - Note: check `resources/js/components/ui/avatar.tsx` — it already has `Avatar`, `AvatarImage`, `AvatarFallback` from shadcn/ui (`base-nova`). Do **not** hand-write an avatar component. Consider extracting a tiny shared helper function or keeping the 2-char initials computation consistent (`${first_name.charAt(0)}${last_name.charAt(0)}` with `uppercase` class).
- [ ] `resources/js/pages/settings/Profile.tsx`: add an `AvatarSection` component rendered below the existing profile `<Form>` (separated by `<Separator />` from `components/ui/separator`, already installed):
  - Section heading (`<h3 className="text-base font-semibold">{t('Avatar')}</h3>`) and helper description (`<p className="text-sm text-muted-foreground">{t('JPEG or PNG, up to 1 MB.')}</p>`).
  - Preview using `<Avatar size="lg">` (40×40 px, or `className="size-16"` for a clearer preview while keeping `Avatar`, `AvatarImage`, `AvatarFallback` tokens):
    - Show `<AvatarImage src={previewUrl ?? user.avatar_url ?? undefined} alt={t('Profile picture')} />` when there is a local selected preview (`URL.createObjectURL`) or a stored `user.avatar_url`.
    - Always render `<AvatarFallback className="uppercase">{first_name.charAt(0)}{last_name.charAt(0)}</AvatarFallback>` so initials show when there is no avatar (or while loading / on error).
    - Revoke any `URL.createObjectURL` URL in a `useEffect` cleanup (and when cleared/after successful upload) so there is no memory leak.
  - Upload form using Inertia `<Form action="/settings/profile/avatar" method="post" className="flex flex-col gap-4" ...>` (Inertia v3 automatically submits `multipart/form-data` when a file input has a selected file):
    - File input rendered with the existing `Input` component (`type="file"`, `name="avatar"`, `label={t('Profile picture')}`, `accept="image/jpeg,image/png,.jpg,.jpeg,.png"`, `error={errors.avatar}`, `onChange={...}`). Note: `Input` automatically wires `id`, `<FieldLabel htmlFor={id}>`, `aria-invalid={error ? true : undefined}`, `aria-describedby={errorId}`, and `<FieldError id={errorId}>`.
    - Do not add HTML `required` on the file input, so server-side validation returns `"The avatar field is required."` on an empty submit (making US1.3 testable in the browser).
    - Clear the selected local preview and reset the `<input type="file">` value on successful upload (`onSuccess`).
    - Submit button: `<Button type="submit" disabled={processing}>{t('Upload avatar')}</Button>`.
  - Remove action (rendered **only** when `user?.avatar_url` is truthy):
    - Separate Inertia `<Form action="/settings/profile/avatar" method="delete">` with `<Button type="submit" variant="outline" disabled={processing}>{t('Remove avatar')}</Button>`. Submit directly with no `ConfirmDialog`.
  - Layout: wrap preview + controls responsively (`flex flex-col gap-4 sm:flex-row sm:items-start`) so it fits cleanly at 375 px without horizontal overflow and aligns nicely at 1280 px.
  - Ensure all colours use shadcn/ui tokens (`bg-muted`, `text-muted-foreground`, `border-border`, `text-foreground`, etc.) so both light and dark modes work.
  - Ensure every visible text, `label`, and `alt` attribute goes through `t()`.
- [ ] Do **not** add any new shadcn/ui package (`ui/avatar`, `ui/button`, `ui/field`, `ui/input`, `ui/separator` are all already installed).
- [ ] Check `resources/js/pages/settings/Profile.tsx` at 375 px and 1280 px, in light and dark, and with keyboard only (`Tab` order: `First name` → `Last name` → `[Language]` → `Save` → `Profile picture` file input → `Upload avatar` → `[Remove avatar]`). Run `npm run check:fix`, `npm run types:check`, and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/users/{user}/avatar` | `avatars::show` (`src/http/handlers/avatars.rs`) | Signed-in group: `Authenticate`, `limits::signed_in()` (120/min per user) | If `actor.id != target.id` or `target.avatar_path` is `None` or file missing on disk, 404. Otherwise 200 inline `FileResponse` with `X-Content-Type-Options: nosniff`. Guest redirects to `/login`. |
| POST | `/settings/profile/avatar` | `avatars::store` (`src/http/handlers/avatars.rs`) | Signed-in, email-verified group: `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail`, plus `limits::avatar_updates()` (10/min per user, bucket `avatar-update`) | Validates `avatar` (`multipart/form-data`). On success, stores file under `users/{user.id}/` with random name on default disk, updates `users.avatar_path`, deletes previous file if present, returns 302 to `/settings/profile` with session `status` `"Your avatar has been updated."`. On validation error, redirects back with field error on `avatar`. Guest → `/login`; unverified → `/verify-email`; over limit → 429 with `Retry-After`. |
| DELETE | `/settings/profile/avatar` | `avatars::destroy` (`src/http/handlers/avatars.rs`) | Same group, plus `limits::avatar_updates()` (10/min per user, bucket `avatar-update`) | If `user.avatar_path` is set, sets it to `None` and deletes the file from default disk (missing file is no-op). Returns 302 to `/settings/profile` with session `status` `"Your avatar has been removed."`. Guest → `/login`; unverified → `/verify-email`; over limit → 429 with `Retry-After`. |

No API route (`/api/...`) is added by this issue.

### Request fields and validation rules

| Field | Route | Encoding | Type | Rules | Error message(s) |
| --- | --- | --- | --- | --- | --- |
| `avatar` | `POST /settings/profile/avatar` | `multipart/form-data` | `UploadedFile` | `required`, `mimes("jpg", "png")`, `extensions("jpg", "jpeg", "png")`, `max_kilobytes(1024)` | `"The avatar field is required."`, `"The avatar field must be a file of type: jpg, png."`, `"The avatar field must have one of the following extensions: jpg, jpeg, png."`, `"The avatar field must not be greater than 1024 kilobytes."` |

No body fields are required for `DELETE /settings/profile/avatar`. Any extra fields submitted to either route are ignored.

### Storage layout

- **Disk:** default disk (`laravel::storage::default_disk()`, configured by `FILESYSTEM_DISK`; `local` in development, `local` with volume or `s3` in production).
- **Path format:** `users/<user.id>/<40-random-chars>.<jpg|png>` (produced by `form.avatar.store(&format!("users/{}", user.id)).await?`; extension comes from `infer` content detection, never from `client_name`).
- **Account deletion:** `src/actions/account_deletion.rs` already deletes `users/<user.id>` on the default disk via `laravel::storage::delete_directory`.

### Page props and shared props

No new page prop is added to `settings/Profile`.

Shared prop change in `HandleInertiaRequests`:

| Prop | Field | Type | Value |
| --- | --- | --- | --- |
| `auth.user` | `avatar_url` | `string \| null` | `null` when `users.avatar_path` is `None`; otherwise `"/users/<id>/avatar?v=<stem>"` (where `<stem>` is the stored filename without extension, e.g. the 40-char random string) for cache busting on replace. |

`users.avatar_path` is marked `#[serde(skip)]` on `User` so raw internal storage paths are not exposed to the client or API responses.

### Redirect behaviour

- `POST /settings/profile/avatar` success: 302 to `/settings/profile` (`profiles::edit`) with session flash `status = lang::get!("Your avatar has been updated.")`.
- `DELETE /settings/profile/avatar` success: 302 to `/settings/profile` (`profiles::edit`) with session flash `status = lang::get!("Your avatar has been removed.")`.
- Validation error on `POST /settings/profile/avatar`: 302 back to `/settings/profile` with error under `avatar` and no `status` flash.

### Message codes

None. This issue adds no API route and no new `M_*` or `E_*` code in `src/http/codes.rs`. Rate-limit and auth errors on web routes use existing framework middleware behaviour.

### Text keys

Each key is the English text.

#### Page texts (`PAGE_TEXTS` in `src/lang.rs` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Avatar` | Avatar | new; heading of the avatar section |
| `JPEG or PNG, up to 1 MB.` | JPEG or PNG, up to 1 MB. | new; helper description |
| `Profile picture` | Profile picture | new; file input label and avatar preview `alt` |
| `Upload avatar` | Upload avatar | new; submit button |
| `Remove avatar` | Remove avatar | new; remove button |

#### Server texts (`lang::get!` and framework validation; not in `PAGE_TEXTS`)

| Key | English text | Change / source |
| --- | --- | --- |
| `Your avatar has been updated.` | Your avatar has been updated. | new; success `status` of `avatars::store` |
| `Your avatar has been removed.` | Your avatar has been removed. | new; success `status` of `avatars::destroy` |
| `The avatar field is required.` | The avatar field is required. | framework `required` rule |
| `The avatar field must be a file of type: :values.` | The avatar field must be a file of type: jpg, png. | framework `mimes` rule |
| `The avatar field must have one of the following extensions: :values.` | The avatar field must have one of the following extensions: jpg, jpeg, png. | framework `extensions` rule |
| `The avatar field must not be greater than :max kilobytes.` | The avatar field must not be greater than 1024 kilobytes. | framework `max_kilobytes` rule |

Field name for `tests/translations.rs` `FIELDS`: `"avatar"`.
Rule templates for `tests/translations.rs` `FORM_MESSAGES`: `"The :attribute field must be a file of type: :values."`, `"The :attribute field must have one of the following extensions: :values."`, `"The :attribute field must not be greater than :max kilobytes."`.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Avatar section heading | heading "Avatar" |
| File input | control named "Profile picture" (accessible name from its label) |
| Upload button | button "Upload avatar" |
| Remove button | button "Remove avatar" (only present when `auth.user.avatar_url` is non-null) |
| Field with an error | the "Profile picture" input has `aria-invalid="true"` and the error text as its accessible description; the same text shows under the field |
| Success message | region "Notifications" with "Your avatar has been updated." or "Your avatar has been removed." |
| Avatar in header | inside `UserMenu`, `Avatar` stays `aria-hidden`, so the button accessible name stays `"Account menu"` (narrow) / `"Account menu <first name>"` (from 640 px) |

## Test plan

The new functional tests go in `tests/auth/avatars.rs` (add `mod avatars;` to `tests/auth/main.rs`). The browser tests go in `e2e/avatar.spec.ts` (keeping `e2e/profile.spec.ts` focused on #11). Create tiny valid JPEG and PNG byte fixtures in the test helper (no binary files needed if defined as `const JPEG: &[u8]` / `const PNG: &[u8]`, or reuse `Attachment::fake_image` for PNG).

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/auth/avatars.rs`: `users_can_upload_a_jpeg_avatar` (`storage::fake("local")`, attach valid JPEG bytes as `photo.jpg`, assert redirect to `profiles::edit`, `status` `"Your avatar has been updated."`, `users.avatar_path` matches `users/<id>/*.jpg` with 40-char random stem, `disk.assert_exists(path)`, `GET /users/<id>/avatar` returns 200 image bytes with `nosniff`, `GET /settings/profile` has `auth.user.avatar_url` starting with `/users/<id>/avatar?v=`) | `e2e/avatar.spec.ts` test "US1–US7 a signed-in user manages the avatar": upload a valid JPEG, assert toast "Your avatar has been updated.", preview `<img>` visible and loaded (`naturalWidth > 0`), header `UserMenu` shows `<img>`, survives `page.reload()` | none |
| US1.2 | none: layout and browser-only | `e2e/avatar.spec.ts`: `expectFitsEachScreen(page)` at 375 px and 1280 px in light and dark, check keyboard `Tab` reaches file input → "Upload avatar" (→ "Remove avatar" when set) | none |
| US1.3 | `tests/auth/avatars.rs`: `an_empty_avatar_upload_is_rejected` (no `avatar` attached, assert invalid on `avatar` with `"The avatar field is required."`, `avatar_path` unchanged, no file stored, no `status`) | none: covered by functional test and error display is covered by US5.2 / US6.2 | none |
| US2.1 | `tests/auth/avatars.rs`: `users_can_upload_a_png_avatar` (`Attachment::fake_image("photo.png", 64, 64)`, assert `.png` stored under `users/<id>/`, `disk.assert_exists`, `avatar_url` set) | `e2e/avatar.spec.ts`: upload a valid PNG, assert toast and updated `<img>` src | none |
| US2.2 | `tests/auth/avatars.rs`: `a_wrong_extension_is_rejected` (valid PNG bytes named `notes.txt`, assert invalid on `avatar` with `"The avatar field must have one of the following extensions: jpg, jpeg, png."`, unchanged DB and disk) | none: browser test covers error rendering in US6.2 | none |
| US3.1 | `tests/auth/avatars.rs`: `replacing_an_avatar_deletes_the_old_file` (`storage::fake("local")`, upload JPEG → record `old_path`, upload PNG → record `new_path`, assert `old_path != new_path`, `disk.assert_missing(&old_path)`, `disk.assert_exists(&new_path)`, `users.avatar_path == Some(new_path)`, `avatar_url` changed) | `e2e/avatar.spec.ts`: after uploading JPEG, upload PNG, assert `src` changed and image loaded | none |
| US3.2 | `tests/auth/avatars.rs`: `a_failed_replace_keeps_the_old_avatar` (upload valid JPEG → record `old_path`, then upload invalid text file named `bad.jpg`, assert invalid on `avatar`, `users.avatar_path == Some(old_path)`, `disk.assert_exists(&old_path)`) | none: covered by functional test | none |
| US3.3 | `tests/auth/avatars.rs`: `replacing_when_the_old_file_is_missing_succeeds` (set `avatar_path` to missing path on `storage::fake("local")`, upload valid PNG, assert success and new file exists) | none: covered by functional test | none |
| US4.1 | `tests/auth/avatars.rs`: `users_can_remove_their_avatar` (upload JPEG → `DELETE /settings/profile/avatar`, assert redirect to `profiles::edit`, `status` `"Your avatar has been removed."`, `users.avatar_path.is_none()`, `disk.assert_missing(&old_path)`, `auth.user.avatar_url` is `null`, `GET /users/<id>/avatar` returns 404) | `e2e/avatar.spec.ts`: click "Remove avatar", assert toast `"Your avatar has been removed."`, "Remove avatar" button disappears, preview and `UserMenu` show initials `AL` with no `<img>` | none |
| US4.2 | `tests/auth/avatars.rs`: `users_without_an_avatar_have_no_avatar_url` (assert `auth.user.avatar_url` is `null` on `/settings/profile` and `/dashboard`, `GET /users/<id>/avatar` returns 404) | `e2e/avatar.spec.ts`: before uploading, verify initials `AL` show on `/settings/profile` preview and `UserMenu` | none |
| US4.3 | `tests/auth/avatars.rs`: `removing_when_no_avatar_exists_succeeds` (user has `avatar_path: None`, `DELETE /settings/profile/avatar` succeeds cleanly without touching another user's file) | none: covered by functional test | none |
| US5.1 | `tests/auth/avatars.rs`: `a_1024_kb_image_is_accepted` (valid PNG padded to exact 1,048,576 bytes, assert accepted and stored) | none: boundary size covered by functional test | none |
| US5.2 | `tests/auth/avatars.rs`: `a_file_larger_than_1_mb_is_rejected` (PNG/bytes of 1,049,600 bytes / 1,025 KB, assert invalid on `avatar` with `"The avatar field must not be greater than 1024 kilobytes."`, `avatar_path` unchanged, no file stored) | `e2e/avatar.spec.ts`: select a 1,025 KB file, click "Upload avatar", assert `aria-invalid="true"`, accessible description, visible error text under the field, and no success message | none |
| US5.3 | included in `a_file_larger_than_1_mb_is_rejected` (asserts 302 validation error, NOT 413) | included in US5.2 browser step | none |
| US6.1 | `tests/auth/avatars.rs`: `a_jpeg_with_jpeg_extension_is_accepted` (valid JPEG bytes named `photo.jpeg`, assert accepted and stored with `.jpg` extension) | none: covered by functional test | none |
| US6.2 | `tests/auth/avatars.rs`: `a_non_image_disguised_as_jpg_or_png_is_rejected` (plain text named `fake.jpg` and `fake.png`, assert invalid on `avatar` with `"The avatar field must be a file of type: jpg, png."`, unchanged DB and disk) | `e2e/avatar.spec.ts`: upload a text file named `fake.jpg`, assert `aria-invalid="true"`, visible field error `"The avatar field must be a file of type: jpg, png."`, no success message | none |
| US6.3 | `tests/auth/avatars.rs`: `other_image_and_svg_formats_disguised_as_png_are_rejected` (valid GIF bytes and SVG XML bytes named `pic.png` and `pic.jpg`, assert invalid on `avatar` with `"The avatar field must be a file of type: jpg, png."`) | none: covered by functional test | none |
| US7.1 | covered by US1.1, US2.1, US6.1 (plus uppercase `PHOTO.PNG` assertion) | covered by US1.1 / US2.1 | none |
| US7.2 | `tests/auth/avatars.rs`: `a_wrong_extension_is_rejected` (valid PNG bytes named `pic.gif`, `pic.webp`, `pic.svg`, `pic.txt`, assert invalid on `avatar` with `"The avatar field must have one of the following extensions: jpg, jpeg, png."`) | none: covered by functional test | none |
| US8.1 | covered by US1.1 / US4.1 | covered by US1.1 / US4.1 | none |
| US8.2 | `tests/auth/avatars.rs`: `guests_cannot_manage_avatars` (`POST`/`DELETE /settings/profile/avatar` and `GET /users/<id>/avatar` redirect to `/login`) | none: web auth redirects already covered by `e2e/navigation.spec.ts` | none |
| US8.3 | `tests/auth/avatars.rs`: `unverified_users_cannot_manage_avatars` (`POST`/`DELETE /settings/profile/avatar` redirect to `/verify-email`) | none: covered by functional test | none |
| US8.4 | `tests/auth/avatars.rs`: `users_cannot_view_another_users_avatar` (user A uploads avatar, user B calls `GET /users/<A.id>/avatar`, assert 404) | none: covered by functional test | none |
| US9.1 | `tests/auth/account_deletions.rs`: existing `users_can_delete_their_account` already tests `users/<id>/avatar.png` deletion via `storage::fake("local")`. Extend or add an assertion in `tests/auth/avatars.rs` `deleting_the_account_deletes_the_uploaded_avatar` (upload via `POST /settings/profile/avatar`, then delete account via `POST /settings/delete-account`, assert `disk.assert_missing(&path)`). | none: covered by functional test | none |
| US9.2 / US9.3 | `tests/rate_limits.rs`: `avatar_updates_are_limited_for_each_user` (10 requests pass across upload/remove, 11th returns 429 with `Retry-After` and leaves avatar unchanged, another user passes, `app.travel(1.minute())` allows again) | none: rate limit covered by functional test | none |
| US10.1 | none: documentation check during review (`DEPLOY.md` has `## Storage` with local vs S3-compatible instructions and exact `FILESYSTEM_DISK` / `AWS_*` keys) | none | none |

Also extend `tests/translations.rs`:
- Add `"avatar"` to `FIELDS`, and add `"The :attribute field must be a file of type: :values."`, `"The :attribute field must have one of the following extensions: :values."`, `"The :attribute field must not be greater than :max kilobytes."` to `FORM_MESSAGES`.
- Add `the_avatar_messages_use_the_language` (checks page texts on `/settings/profile`, upload validation error in `[de]`, upload success `status` in `[de]`, remove success `status` in `[de]`).

Notes for `e2e/avatar.spec.ts`:
- Create one verified account with `createAccount(page, request)` and reuse it for all steps to stay within the rate limits (1 `POST /settings/profile/avatar` for bad non-image, 1 for too-large, 1 for JPEG, 1 for PNG, 1 `DELETE` = 5 requests, well under 10/min).
- Do not modify `e2e/profile.spec.ts` except verifying it still passes (the existing `First name` → `Last name` → `Save` tab order is preserved because the avatar section goes below the profile `<Form>`).

## Out of scope

- Image cropping, resizing, thumbnail generation, or server-side re-encoding.
- Gravatar or external avatar URLs.
- API endpoints (`/api/auth/profile/avatar`) or new `src/http/codes.rs` codes.
- Enabling the `s3` Cargo feature in `Cargo.toml` by default (documented in `DEPLOY.md` instead).
- Adding an S3 readiness check to `src/http/handlers/readiness.rs`.
- Public / unauthenticated avatar URLs or team member lists (#40).
- Changing `src/actions/account_deletion.rs` (it already deletes `users/<id>` on the default disk).
- Drag-and-drop upload widget or progress bar.
- New shadcn/ui component or new language file in `lang/`.

## Decisions

All open questions are resolved with the recommended answers.

1. **Serving avatars.** Store avatars on the default disk (`FILESYSTEM_DISK`, `local` in dev / `local` or `s3` in prod) under `users/<id>/<random>.<ext>` and serve them inline through authenticated `GET /users/{user}/avatar` (`storage::response(&path)`, returning 404 for another user or missing file). Matches #15's default-disk account deletion step and works uniformly for private `local` disk, private `s3` buckets, and `storage::fake` without extra mounts or bucket ACL changes.
2. **Client filename extension check.** Apply both `mimes("jpg", "png")` (content check via `infer`) and `extensions("jpg", "jpeg", "png")` (client filename extension check), with `max_kilobytes(1024)`.
3. **`s3` Cargo feature.** Document enabling the `"s3"` Cargo feature in `DEPLOY.md` and keep `Cargo.toml` unchanged for now.
4. **Rate limit.** Set `limits::avatar_updates()` to `per_minute(10, "avatar-update")` per signed-in user on `POST` and `DELETE /settings/profile/avatar`.
5. **Serialization of `users.avatar_path`.** Mark `User.avatar_path` with `#[serde(skip)]` and expose `avatar_url: string | null` in the shared Inertia `auth.user` prop.
6. **Remove confirmation dialog.** Submit "Remove avatar" directly without a `ConfirmDialog`.
7. **Who can view `/users/{user}/avatar`?** Restrict `GET /users/{user}/avatar` to the profile owner only (404 for other signed-in users). When team member pages (#40) are added later, that issue can widen access for fellow team members.

## Open questions

None.
