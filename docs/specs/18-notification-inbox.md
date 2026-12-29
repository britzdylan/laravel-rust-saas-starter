# #18 Add the in-app notification inbox

## Goal

A signed-in user sees a bell with their unread notification count in the header, opens a list of their 50 newest unread notifications, and marks one or all of them as read. Notifications are stored without text: the app builds each title, body, and link from the type, the structured data, and the reader's language. One notification definition delivers both an email and an inbox entry through a custom notification channel.

## User stories

In the cases below, Ada Lovelace is a verified user with `locale = NULL` unless the case says otherwise, and Grace Hopper is a second verified user. "Unread" means `read_at IS NULL`. "Newest" means `created_at DESC, id DESC`. The queue worker writes inbox rows, so a browser test polls with reloads after a send.

### US1: As a signed-in user, I can see my unread count in the header and open my unread inbox

- Good cases:
  - US1.1: On `/dashboard` with no unread notifications, the header shows a bell button with accessible name `Notifications` and visible count `0`, between the page title and `Account menu`. Click the bell. Result: a popover titled `Notifications` shows `You have no unread notifications.` and a disabled button `Mark all as read`.
  - US1.2: Ada has two unread notifications: a `welcome` row created first and a `password_changed` row created second. She also has one read row, and Grace has one unread row. Reload `/dashboard`. Result: the bell shows `2`. Click the bell → `GET /api/notifications` answers 200 with `message = "M_NOTIFICATIONS"`, `data.unread_count = 2`, and `data.notifications` with exactly two items in this order: (1) title `Your password was changed`, body `If you didn't make this change, reset your password again right away and contact support.`, `url = "/settings/password"`; (2) title `Welcome aboard`, body `Your email address is verified and your account is ready to use.`, `url = "/dashboard"`. Each item shows its `created_at` date formatted in Ada's language, and the popover shows the two items in that order. Grace's row and Ada's read row do not appear.
  - US1.3: Ada has 60 unread rows. Result: `GET /api/notifications` returns `data.notifications.len() == 50` (the 50 newest by `created_at DESC, id DESC`) and `data.unread_count == 60`.
  - US1.4: Ada sets `locale = "de"` and sends `Accept-Language: en`. Result: the bell's accessible name is `[de] Notifications`, the popover texts are German, and the two inbox items show `[de] Your password was changed` / `[de] If you didn't make this change, reset your password again right away and contact support.` and `[de] Welcome aboard` / `[de] Your email address is verified and your account is ready to use.` — never the English text of the browser.
  - US1.5: At 375 px and 1280 px, in light and dark, and with the keyboard only. Result: the header and popover do not scroll sideways, `body` uses `Geist`, dark mode adds `dark` to `<html>` and changes the background; `Tab` reaches the bell, `Mark all as read`, then for each item its title link and `Mark as read` in order; `Enter` or `Space` on the bell opens the popover and `Esc` closes it.
- Bad cases:
  - US1.6: Send `GET /api/notifications` without sign-in. Result: 401 `{"success":false,"message":"E_UNAUTHENTICATED","status":401}`. On `/login`, no bell is shown.
  - US1.7: A `team_invitation` row with `team_id = 99` belongs to Grace, and a `welcome` row of Ada has `read_at` set. Result: neither appears in Ada's list, and `data.unread_count` does not include either row.

### US2: As a signed-in user, I can mark one notification as read

- Good cases:
  - US2.1: In the popover, click `Mark as read` on one of Ada's two unread items. Result: `POST /api/notifications/{id}/read` answers 200 with `message = "M_NOTIFICATION_READ"` and `data = {"unread_count": 1}`, the row's `read_at` is set to the current time, the item disappears from the popover, and the bell shows `1`. The other unread row of Ada and all rows of Grace are unchanged.
  - US2.2: Click the title link of a `password_changed` notification (`/settings/password`). Result: a `POST /api/notifications/{id}/read` with `keepalive: true` marks it as read and Inertia opens `/settings/password`; the bell shows the reduced count after the next page load.
  - US2.3: Call `POST /api/notifications/{id}/read` again on Ada's own row whose `read_at` is already set. Result: 200 `M_NOTIFICATION_READ`, `read_at` keeps its first value, and `data.unread_count` is unchanged.
- Bad cases:
  - US2.4: Call `POST /api/notifications/{id}/read` with the id of Grace's unread notification while signed in as Ada. Result: 404 `{"success":false,"message":"E_NOT_FOUND","status":404}`, Grace's `read_at` stays NULL, and Ada's unread count is unchanged.
  - US2.5: Call `POST /api/notifications/{id}/read` without sign-in. Result: 401 `E_UNAUTHENTICATED`. Call it with a non-numeric id. Result: 404 `E_NOT_FOUND`.

### US3: As a signed-in user, I can mark all my notifications as read

- Good cases:
  - US3.1: In the popover, click `Mark all as read`. Result: `POST /api/notifications/read-all` answers 200 with `message = "M_NOTIFICATIONS_READ_ALL"` and `data = {"unread_count": 0}`, every unread row of Ada has `read_at` set, the popover shows `You have no unread notifications.`, and the bell shows `0`. All unread rows of Grace stay unread.
  - US3.2: Call `POST /api/notifications/read-all` again when Ada has no unread rows. Result: 200 `M_NOTIFICATIONS_READ_ALL`, `data = {"unread_count": 0}`, and no existing `read_at` value changes.
- Bad cases:
  - US3.3: Call `POST /api/notifications/read-all` without sign-in. Result: 401 `E_UNAUTHENTICATED` and no rows change.

### US4: As a user, one notification definition sends an email and an inbox entry, with no text stored in the database

- Good cases:
  - US4.1: With `notification::fake()`, verify Ada's email address through the verification link. Result: `WelcomeNotice` is sent to Ada on both `Mail` and `Inbox`; `sent.mail()` has subject `Welcome aboard`, and `sent.message::<Inbox>()` equals `InboxMessage::Welcome {}`. With `mail::fake()` and `notification::to(&ada).queue(WelcomeNotice { .. }).on_connection("sync")`, the `notifications` table has one row for Ada with `type = "welcome"`, `data = {}`, `read_at = NULL`, and no title, body, or other text column; the `Welcome` email is queued with subject `Welcome aboard` and the same links as before.
  - US4.2: With `mail::fake()` and `notification::to(&ada).queue(TeamInvited { team_id: 42 }).on_connection("sync")`, the `notifications` table has one row with `type = "team_invitation"` and `data = {"team_id": 42}`. The rendered view for that row has `url = "/teams/42"`; the same dispatch with `team_id = 99` produces `url = "/teams/99"`. `TeamInvited` defines no mail channel. With `mail::fake()` and `notification::to(&ada).queue(PasswordChangedNotice {}).on_connection("sync")`, one `password_changed` row is stored with `data = {}` and `url = "/settings/password"`, while the existing `PasswordChanged` email path is unchanged.
  - US4.3: Set Ada's `onboarding` preference to `false` and verify her email through the verification link, with `notification::fake()`. Result: no `WelcomeNotice` is sent on either channel, no `notifications` row is created, and no `Welcome` email is queued.
- Bad cases:
  - US4.4: A `notifications` row with an unknown `type` (for example `"future_kind"`) or non-object `data` is present for Ada. Result: `render` returns `None`, the row is skipped in both the list and `unread_count`, and no invented title or body text appears.

## Packages

### Requirements

1. A `notifications` table with user, type, structured data, and read time, and no stored title or body text.
2. A custom notification channel that writes one row per recipient, works with queued delivery, and can live in one `#[notification]` definition beside `mail`.
3. Rendering of translated title, body, and link from the type and data in the language of the reader, including a team link built from a stored `team_id`.
4. JSON endpoints for unread list (newest 50) with unread count, mark one as read, and mark all as read, with 404 across users and the application's `Envelope`, code, and limit conventions.
5. A header bell with a count and an inbox popover in the shadcn/ui Base UI Nova theme, translated through `t()`.

### Where we looked

- Installed framework docs (`laravel-rust` 0.7.0, located with `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`): `notifications.md` (notably "Writing a channel", "Package channels", "Testing"), `models.md`, `migrations.md`, `schema.md`, `queries.md`, `inertia.md`, `localization.md`, `rate-limiting.md`, `csrf.md`; framework crate source `laravel-rust-notifications-0.7.0/src/notification.rs` and `laravel-rust-0.7.0/tests/notifications.rs`.
- This application: `Cargo.toml`, `package.json`, `components.json`, `packages/` (empty), `src/notifications.rs`, `src/models/`, `src/http/codes.rs`, `src/http/limits.rs`, `src/http/envelope.rs`, `src/http/middleware/handle_inertia_requests.rs`, `src/routes/`, `src/listeners/auth.rs`, `src/lang.rs`, `resources/js/layouts/AppLayout.tsx`, `resources/js/components/ui/`, `e2e/`.
- crates.io: `cargo search "laravel-rust notification inbox"`, `cargo search "laravel-rust database channel"`, `cargo info` on `laravel-rust-notification-delivery`, `notifications-for-rust-laravel`, `inertiaui-notifications-core`, `laracrust-alerts`.
- Frontend: shadcn/ui base-nova registry (`popover.json`, `badge.json`) and npm (`npm search "notification inbox react"`).

### Candidates

| Candidate | Coverage | Notes |
| --- | --- | --- |
| `laravel-rust` 0.7.0 (installed) | 1 (storage), 2 (channel macro), 3 (localization), 4 (routing/Envelope/limits), 5 (Inertia) | `#[notification::channel(name = "inbox")]` gives the custom channel and auto-registers its queued delivery job; `Receives<Inbox>` and `ReceivesMail` give the route and recipient language; `notification::fake()` inspects both `mail()` and `message::<Inbox>()`. No database inbox channel or inbox endpoints exist. |
| Application parts: `Envelope`, `codes`, `limits`, `HandleInertiaRequests`, `PAGE_TEXTS`, `AppLayout`, `Button`, `ui/tooltip`, `ui/sidebar` | 4, 5 | All API and layout parts already exist. |
| shadcn/ui `popover` (`base-nova`, `cn` dependency) | 5 | Available in the base-nova registry, uses `@base-ui/react/popover`, has no fixed English text, and fits the preset theme. Add with `npx shadcn@latest add popover`. `BellIcon` comes from the installed `lucide-react`. |
| `laravel-rust-notification-delivery` 0.2.0 (MIT, `laravel-rust@0.7.0`) | 1 (partly), 2 (partly) | Ships its own `delivered_notifications` migration with `notifiable_type`, `notifiable_key`, `type`, `payload`, `read_at`, plus a gate chain, deferred delivery, and pruning. It requires `Notifiable`, `NotificationType`, `TypedNotification`, a provider with its own config and tables that conflict with the `notification_preferences` table built in #72, and its own `delivers` gate instead of this app's `queue_if_allowed`. It has no HTTP list/count/mark-read endpoints, no reader-language renderer, and no bell. Using it means rewriting the existing notification path and still writing > 50% of this issue. |
| `notifications-for-rust-laravel` 0.2.0 (MIT) | not met | Depends on `laravel-rust@0.4`, so it cannot be used with 0.7.0. |
| `inertiaui-notifications-core` 0.1.0-beta.1 (MIT) | not met | Uses its own SQLite `NotificationCenter` and stores rendered text (`InboxMessage::new("Invoice paid")`), not this app's Postgres `notifications` table with `user, type, data, read_at`. |
| `laracrust-alerts` 0.2.0 (MIT) | not met | Session flash alerts, not a persistent notification inbox. |
| `@novu/react`, `@trycourier/courier-react` (ISC/MIT) | not met | External notification services with their own inbox store and UI; they conflict with the shadcn/ui theme and the local `notifications` table. |

Share of work we must write with the closest backend candidate: **>= 50%** (channel, model, renderer, endpoints, isolation, bell, tests, translations). With `laravel-rust` 0.7.0 we write all of that on top of standard model, channel, and Inertia APIs.

**Decision: Build on `laravel-rust` 0.7.0. Add no Cargo or npm package. Add the one shadcn/ui part `popover` with `npx shadcn@latest add popover`.**

## Backend tasks

- [ ] Add migration `database/migrations/<timestamp>_create_notifications_table.rs`:
  - Create `notifications`: `id` (`table.id()`), `user_id` (`foreign_id("user_id").constrained().cascade_on_delete()`), `type` (`string`, not null), `data` (`jsonb`, not null, default `'{}'`), `read_at` (`timestamp`, nullable), `timestamps()`.
  - Add indexes `["user_id", "read_at"]` and `["user_id", "created_at", "id"]`. No title, body, or other text column; no unique constraint.
- [ ] Add `src/models/notification.rs` and re-export `InboxNotification` from `src/models/mod.rs`:
  - `#[model(table = "notifications")] pub struct InboxNotification` with `id: u64`, `user_id: u64`, `#[column("type")] pub kind: String`, `pub data: serde_json::Value`, `pub read_at: Option<Timestamp>`, `created_at: Timestamp`, `updated_at: Timestamp`. No `#[default]` on `data`.
  - `pub async fn unread_count(user_id: u64) -> laravel::Result<u64>`: count rows with `user_id = user_id`, `read_at IS NULL`, and `type IN ('welcome', 'password_changed', 'team_invitation')`.
  - `pub async fn unread_newest(user_id: u64, limit: u64) -> laravel::Result<Vec<Self>>`: rows with the same filter, ordered `created_at DESC, id DESC`, with `.limit(limit)` (called with `50`).
- [ ] Add `src/notifications/inbox.rs` and `pub mod inbox;` in `src/notifications.rs`:
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Inbox;`
  - `#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(tag = "type", content = "data", rename_all = "snake_case")] pub enum InboxMessage { Welcome {}, PasswordChanged {}, TeamInvitation { team_id: u64 } }`. No string fields; only `team_id`.
  - `#[notification::channel(name = "inbox")] impl Inbox { async fn send(user_id: u64, message: InboxMessage) -> laravel::Result<()> { ... } }`. `send` inserts one row with `create!(InboxNotification { user_id, kind, data, read_at: None::<Timestamp> })` where `kind` and `data` come from `serde_json::to_value(&message)` (`{"type":"welcome","data":{}}`, `{"type":"password_changed","data":{}}`, or `{"type":"team_invitation","data":{"team_id":42}}`). Keep `name = "inbox"` stable for queued jobs.
  - `impl Receives<Inbox> for User`: `route(&self) -> Option<u64>` returns `Some(self.id)`; `preferred_locale(&self) -> Option<String>` returns `Some(self.locale.clone().unwrap_or_else(|| laravel::config().app.locale.clone()))`.
  - `impl ReceivesMail for User`: `mail_address(&self) -> Option<Address>` returns `Some(Address::from(self))`; `preferred_locale` returns the same locale as above.
  - `#[derive(Serialize)] pub struct InboxNotificationView { pub id: u64, pub title: String, pub body: String, pub url: String, pub created_at: String }` and `#[derive(Serialize)] pub struct NotificationInbox { pub notifications: Vec<InboxNotificationView>, pub unread_count: u64 }`.
  - `pub fn render(notification: &InboxNotification) -> Option<InboxNotificationView>`: deserialize `notification.data` together with `notification.kind` into `InboxMessage`; return `None` for an unknown type. Build `title`, `body`, and `url` with `lang::get!` literals in `lang::locale()` (the reader's language: `users.locale`, then `Accept-Language`, then `APP_LOCALE`), and `created_at` with `crate::lang::date(notification.created_at)`:
    - `Welcome {}`: title `lang::get!("Welcome aboard")`, body `lang::get!("Your email address is verified and your account is ready to use.")`, url `"/dashboard"`.
    - `PasswordChanged {}`: title `lang::get!("Your password was changed")`, body `lang::get!("If you didn't make this change, reset your password again right away and contact support.")`, url `"/settings/password"`.
    - `TeamInvitation { team_id }`: title `lang::get!("Team invitation")`, body `lang::get!("You have been invited to join a team.")`, url `format!("/teams/{team_id}")`.
  - `pub fn inbox_for(user: &User) -> laravel::Result<NotificationInbox>`: call `InboxNotification::unread_newest(user.id, 50)` and `InboxNotification::unread_count(user.id)`, map each row through `render(row)` with `filter_map`, and return the struct.
- [ ] Add `src/notifications/welcome.rs` (or keep in `src/notifications/inbox.rs`) and register the module in `src/notifications.rs`:
  - `pub struct WelcomeNotice { pub first_name: String, pub dashboard_url: String }` with `#[notification] impl WelcomeNotice`:
    - `fn mail(&self, _user: &User) -> Welcome` returning `Welcome { first_name: self.first_name.clone(), dashboard_url: self.dashboard_url.clone() }` (the existing mailable, with its existing `mail.base` view and subject `Welcome aboard`).
    - `#[via(Inbox)] fn inbox(&self, _user: &User) -> InboxMessage { InboxMessage::Welcome {} }`.
  - `pub struct PasswordChangedNotice;` with `#[notification] impl PasswordChangedNotice` and only `#[via(Inbox)] fn inbox(&self, _user: &User) -> InboxMessage { InboxMessage::PasswordChanged {} }`. No `mail` method: the existing `PasswordChanged` mailable stays on its current `mail::to(...).queue(...)` path.
  - `pub struct TeamInvited { pub team_id: u64 }` with `#[notification] impl TeamInvited` and only `#[via(Inbox)] fn inbox(&self, _user: &User) -> InboxMessage { InboxMessage::TeamInvitation { team_id: self.team_id } }`. No `mail` method; this definition exists so team notifications are typed and testable before team pages exist.
- [ ] Update `src/listeners/auth.rs`:
  - In `send_welcome_email`, keep `queue_if_allowed(&event.user, NotificationKind::Onboarding, ...)` unchanged, and inside the closure replace `mail::to(&event.user).queue(welcome).await` with `notification::to(&event.user).queue(WelcomeNotice { first_name, dashboard_url }).await`. The rendered email subject, body, links, and preference gate stay identical; the inbox entry is skipped when `onboarding = false`.
  - In `queue_password_changed`, keep the existing `queue_if_allowed(user, NotificationKind::Always, ...)` mail call unchanged and add `notification::to(user).queue(PasswordChangedNotice).await?` after it. Both password-reset and password-update listeners call this helper, so a real password change produces an inbox entry without changing the existing email.
- [ ] `src/http/codes.rs`: add, in alphabetical order, `M_NOTIFICATIONS => "These are your unread notifications."`, `M_NOTIFICATION_READ => "The notification has been marked as read."`, `M_NOTIFICATIONS_READ_ALL => "All notifications have been marked as read."`.
- [ ] `src/http/limits.rs`: add `pub fn notification_reads() -> Throttle { per_minute(60, "notification-read") }` for the two POST endpoints (shared count). All three endpoints also use `limits::signed_in()` (120/min/user).
- [ ] Add `src/http/handlers/api/notifications.rs` (`pub mod notifications;` in `src/http/handlers/api/mod.rs`):
  - `pub async fn index(Authenticated(user): Authenticated<User>) -> laravel::Result<Envelope<NotificationInbox>>`: `inbox::inbox_for(&user)`, return `Envelope::ok(codes::M_NOTIFICATIONS, inbox)`.
  - `pub async fn mark_read(Authenticated(user): Authenticated<User>, notification: InboxNotification) -> laravel::Result<Envelope<serde_json::Value>>`: if `notification.user_id != user.id`, return `Err(envelope::fail(404, codes::E_NOT_FOUND))`. If `notification.read_at.is_none()`, `update!(notification { read_at: Some(laravel::now()) }).await?`. Return `Envelope::ok(codes::M_NOTIFICATION_READ, json!({ "unread_count": InboxNotification::unread_count(user.id).await? }))`.
  - `pub async fn mark_all_read(Authenticated(user): Authenticated<User>) -> laravel::Result<Envelope<serde_json::Value>>`: update `notifications` set `read_at = now(), updated_at = now()` where `user_id = user.id AND read_at IS NULL`, return `Envelope::ok(codes::M_NOTIFICATIONS_READ_ALL, json!({ "unread_count": 0 }))`.
- [ ] `src/routes/api.rs`: in the existing `Authenticate` + `limits::signed_in()` group, add:
  - `route.get("/notifications", notifications::index);`
  - `route.post("/notifications/read-all", notifications::mark_all_read).middleware(limits::notification_reads());`
  - `route.post("/notifications/{notification}/read", notifications::mark_read).middleware(limits::notification_reads());`
  No `RequireVerifiedEmail` on these routes, matching `GET /api/auth/me` and `GET /users/{user}/avatar`.
- [ ] `src/http/middleware/handle_inertia_requests.rs`: add `unread_count => inertia::always(if let Some(user) = &user { InboxNotification::unread_count(user.id).await? } else { 0 })` to `props!` (reuse the `user` already read for `auth.user`), so every page and partial reload gets the count. Guests get `0`.
- [ ] `src/lang.rs` `PAGE_TEXTS`: add `"Mark all as read"`, `"Mark as read"`, `"You have no unread notifications."` in alphabetical order. `"Notifications"` and `"We could not load this."` are already present.
- [ ] Functional tests and existing test updates listed in the test plan (new `tests/notifications_inbox.rs`; updates to `tests/notifications.rs`, `tests/app_name.rs`, `tests/translations.rs`, `tests/mail.rs`, `tests/auth/email_verifications.rs`).

## Frontend tasks

- [ ] Add `popover` with `npx shadcn@latest add popover` (base-nova preset, `resources/js/components/ui/popover.tsx`). Do not change the theme. Run `npm run check:fix` after the `add` and make sure any text in the part goes through `t()` (the registry part has no fixed English text).
- [ ] `resources/js/types/index.ts`: add `unread_count: number` to `SharedProps`, and add `export interface InboxNotification { id: number; title: string; body: string; url: string; created_at: string }` (used by the bell component).
- [ ] Add `resources/js/components/NotificationBell.tsx`:
  - Reads `unread_count` from `usePage<SharedProps>().props`, and `t` from `useTranslation()`.
  - Uses `Popover`, `PopoverTrigger`, `PopoverContent` from `components/ui/popover`, `Button` from `components/ui/button`, `BellIcon` from `lucide-react`, and Inertia `<Link>` and `router`.
  - Trigger: `<Button variant="ghost" size="icon" aria-label={t('Notifications')}>` containing `<BellIcon />` and a visible `<span aria-hidden="true">{unread_count}</span>` (always shown, including `0`).
  - State: `items: InboxNotification[]`, `loading: boolean`, `failed: boolean`.
  - On open (`onOpenChange`): when `open` becomes `true`, `fetch('/api/notifications', { credentials: 'same-origin' })`; on `res.ok`, set `items` from `body.data.notifications` and `loading = false`; otherwise set `failed = true` and `loading = false`. Show `t('We could not load this.')` when `failed`.
  - Popover content in this order: `<PopoverTitle>{t('Notifications')}</PopoverTitle>`; `<Button type="button" disabled={items.length === 0} onClick={markAll}>{t('Mark all as read')}</Button>`; while `loading`, no items and no empty-state text; when `failed`, `<p>{t('We could not load this.')}</p>`; when `!loading && !failed && items.length === 0`, `<p>{t('You have no unread notifications.')}</p>`; then each item in API order: `<Link href={item.url} onClick={() => markRead(item.id, true)}>{item.title}</Link>`, `<p>{item.body}</p>`, `<span>{item.created_at}</span>`, `<Button type="button" onClick={() => markRead(item.id, false)}>{t('Mark as read')}</Button>`.
  - `markRead(id, keepalive)` and `markAll()` send `POST /api/notifications/{id}/read` or `POST /api/notifications/read-all` with `credentials: 'same-origin'`, `headers: { 'X-XSRF-TOKEN': decodeURIComponent(document.cookie.match(/(?:^|;\s*)XSRF-TOKEN=([^;]*)/)?.[1] ?? '') }`, and `keepalive` only when `keepalive` is `true`. On success, remove the item or clear `items`, then call `router.reload({ only: ['unread_count'], preserveScroll: true })` so the header count follows the shared prop. `markRead` with `keepalive: true` runs before Inertia's `<Link>` navigation; the click is not prevented.
- [ ] `resources/js/layouts/AppLayout.tsx`: render `<NotificationBell />` in `<header>` between `<h1>` and `<UserMenu />`. Keep the existing skip link as the first keyboard stop and the existing tab order of `UserMenu`.
- [ ] No new shared composition folder and no npm package. Check the header and popover at 375 px and 1280 px, in light and dark, and with the keyboard only. Run `npm run check:fix`, `npm run types:check`, and `npm run build`.

## Contract

### Routes

| Method | Path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- | --- |
| GET | `/api/notifications` | `api::notifications::index` (`src/http/handlers/api/notifications.rs`) | `Authenticate`, `limits::signed_in()` (120/min/user) | 200 `{"success":true,"message":"M_NOTIFICATIONS","data":{"notifications":[...],"unread_count":N}}`. Guest 401 `E_UNAUTHENTICATED`. |
| POST | `/api/notifications/{notification}/read` | `api::notifications::mark_read` | Same group + `limits::notification_reads()` (60/min/user, shared with read-all) | 200 `{"success":true,"message":"M_NOTIFICATION_READ","data":{"unread_count":N}}`. Other user's row or non-numeric id 404 `E_NOT_FOUND`; guest 401 `E_UNAUTHENTICATED`; over limit 429 `E_TOO_MANY_REQUESTS`. |
| POST | `/api/notifications/read-all` | `api::notifications::mark_all_read` | Same as mark-one | 200 `{"success":true,"message":"M_NOTIFICATIONS_READ_ALL","data":{"unread_count":0}}`; guest 401 `E_UNAUTHENTICATED`; over limit 429 `E_TOO_MANY_REQUESTS`. |

All API errors have the shape `{"success":false,"message":"E_…","status":…}` from `envelope::render_error`.

### Request fields and validation rules

None of the three endpoints takes a body or query parameter. `{notification}` is a `u64` route key; a non-numeric value gives 404 `E_NOT_FOUND`. Browser `POST` requests carry `X-XSRF-TOKEN` (URL-decoded `XSRF-TOKEN` cookie) because the `api` group has `EncryptCookies`, `StartSession`, and `PreventRequestForgery` (`src/app.rs`).

### Database and shared Rust contract

- Table `notifications`:
  - `id` — bigserial primary key.
  - `user_id` — bigint not null, foreign key to `users(id)` with `ON DELETE CASCADE`.
  - `type` — varchar not null; only `"welcome"`, `"password_changed"`, or `"team_invitation"` in this issue.
  - `data` — jsonb not null default `'{}'`; `{}` for `"welcome"` and `"password_changed"`, `{"team_id": <u64>}` for `"team_invitation"`. No title, body, or other text is stored.
  - `read_at` — timestamp with time zone, nullable.
  - `created_at`, `updated_at` — timestamps, default now.
  - Indexes on `(user_id, read_at)` and `(user_id, created_at, id)`.
- `src/models/notification.rs`:
  - `InboxNotification` (`#[model(table = "notifications")]`) with `#[column("type")] pub kind: String`, `pub data: serde_json::Value`, `pub read_at: Option<Timestamp>`.
  - `InboxNotification::unread_count(user_id: u64) -> laravel::Result<u64>`
  - `InboxNotification::unread_newest(user_id: u64, limit: u64) -> laravel::Result<Vec<InboxNotification>>`
- `src/notifications/inbox.rs`:
  - `pub struct Inbox;`
  - `#[notification::channel(name = "inbox")] impl Inbox` with `async fn send(user_id: u64, message: InboxMessage) -> laravel::Result<()>`.
  - `pub enum InboxMessage { Welcome {}, PasswordChanged {}, TeamInvitation { team_id: u64 } }` with `#[serde(tag = "type", content = "data", rename_all = "snake_case")]`, `Serialize + Deserialize`.
  - `impl Receives<Inbox> for User` (route `Some(user.id)`, preferred locale from `user.locale` or `app.locale`); `impl ReceivesMail for User` (`Address::from(self)`, same preferred locale).
  - `pub struct InboxNotificationView { id: u64, title: String, body: String, url: String, created_at: String }`
  - `pub struct NotificationInbox { notifications: Vec<InboxNotificationView>, unread_count: u64 }`
  - `pub fn render(notification: &InboxNotification) -> Option<InboxNotificationView>`
  - `pub fn inbox_for(user: &User) -> laravel::Result<NotificationInbox>`
- `src/notifications/welcome.rs` (or in `inbox.rs`):
  - `pub struct WelcomeNotice { pub first_name: String, pub dashboard_url: String }` with `#[notification]` methods `fn mail(&self, _user: &User) -> Welcome` and `#[via(Inbox)] fn inbox(&self, _user: &User) -> InboxMessage`.
  - `pub struct PasswordChangedNotice;` with `#[notification]` method `#[via(Inbox)] fn inbox(&self, _user: &User) -> InboxMessage`.
  - `pub struct TeamInvited { pub team_id: u64 }` with `#[notification]` method `#[via(Inbox)] fn inbox(&self, _user: &User) -> InboxMessage`.

### Page props

No new Inertia page. The shared props gain one key:

| Prop | Type | Value |
| --- | --- | --- |
| `unread_count` | `number` | `InboxNotification::unread_count(user.id)` for a signed-in user, `0` for a guest; shared with `inertia::always` so partial reloads refresh it. |

The bell component also consumes the `data.notifications` items returned by `GET /api/notifications`. Each item has exactly `id` (number), `title` (string), `body` (string), `url` (string), `created_at` (formatted date string in the reader's language). `title`, `body`, and `url` are built at read time from `type`, `data`, and the reader's language:

| `type` | `data` | `title` (English) | `body` (English) | `url` |
| --- | --- | --- | --- | --- |
| `welcome` | `{}` | Welcome aboard | Your email address is verified and your account is ready to use. | `/dashboard` |
| `password_changed` | `{}` | Your password was changed | If you didn't make this change, reset your password again right away and contact support. | `/settings/password` |
| `team_invitation` | `{"team_id": 42}` | Team invitation | You have been invited to join a team. | `/teams/42` |

### Message codes

| Code | English text | Change |
| --- | --- | --- |
| `M_NOTIFICATIONS` | These are your unread notifications. | new; success `message` of `GET /api/notifications` |
| `M_NOTIFICATION_READ` | The notification has been marked as read. | new; success `message` of `POST /api/notifications/{notification}/read` |
| `M_NOTIFICATIONS_READ_ALL` | All notifications have been marked as read. | new; success `message` of `POST /api/notifications/read-all` |

Errors use the existing codes `E_UNAUTHENTICATED`, `E_NOT_FOUND`, `E_TOO_MANY_REQUESTS`, `E_SERVER_ERROR`, `E_TOKEN_MISMATCH`.

### Text keys

Each key is the English text. Keep the two groups apart:

- A **page text** is used with `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`.
- A **server text** is used with `lang::get!` and is not in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Change |
| --- | --- | --- |
| `Notifications` | Notifications | existing (bell `aria-label`, popover title) |
| `Mark all as read` | Mark all as read | new (popover button) |
| `Mark as read` | Mark as read | new (item button) |
| `You have no unread notifications.` | You have no unread notifications. | new (empty state) |
| `We could not load this.` | We could not load this. | existing (load error) |

#### Server texts (`lang::get!` in Rust; not in `PAGE_TEXTS`)

| Key | English text | Source |
| --- | --- | --- |
| `Welcome aboard` | Welcome aboard | existing `Welcome` mail subject; `welcome` inbox title |
| `Your email address is verified and your account is ready to use.` | Your email address is verified and your account is ready to use. | existing `resources/views/mail/welcome.html`; `welcome` inbox body |
| `Your password was changed` | Your password was changed | existing `PasswordChanged` mail subject; `password_changed` inbox title |
| `If you didn't make this change, reset your password again right away and contact support.` | If you didn't make this change, reset your password again right away and contact support. | existing `resources/views/mail/password-changed.html`; `password_changed` inbox body |
| `Team invitation` | Team invitation | new; `team_invitation` inbox title |
| `You have been invited to join a team.` | You have been invited to join a team. | new; `team_invitation` inbox body |
| `These are your unread notifications.` | These are your unread notifications. | English text of `M_NOTIFICATIONS` |
| `The notification has been marked as read.` | The notification has been marked as read. | English text of `M_NOTIFICATION_READ` |
| `All notifications have been marked as read.` | All notifications have been marked as read. | English text of `M_NOTIFICATIONS_READ_ALL` |

This issue adds no `lang/<code>.json` file: English needs no file, and `tests/translations.rs` builds its own German test language from `app_texts()`. `tests/translations.rs` `pages_get_exactly_the_texts_that_they_show` fails when the three new `t()` calls and `PAGE_TEXTS` differ; `every_translation_call_has_a_literal_text_and_the_right_parameters` fails on a non-literal `lang::get!` or `t()`.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Header bell | `button` with `aria-label` `Notifications` (exact), containing `BellIcon` and a visible count (`0` when empty); between the `h1` and `button` `Account menu` |
| Popover | `dialog` with title `Notifications` |
| Mark all button | `button` `Mark all as read`, disabled when there are no items |
| Empty state | text `You have no unread notifications.` |
| Load error | text `We could not load this.` |
| Each item | link with `href` = `url` and text = `title`; paragraph with `body`; `created_at` date text; `button` `Mark as read` |
| Keyboard order | bell → `Mark all as read` → item 1 title link → item 1 `Mark as read` → item 2 title link → item 2 `Mark as read` |

## Test plan

New functional tests go in `tests/notifications_inbox.rs` (top-level test binary). New browser tests go in `e2e/inbox.spec.ts`; `e2e/navigation.spec.ts` keeps its existing assertions and gains none, because the bell comes after the skip link and before `Account menu`. The existing tests that assert a queued `Welcome` mailable (`tests/notifications.rs`, `tests/app_name.rs`, `tests/translations.rs`, `tests/mail.rs`, `tests/auth/email_verifications.rs`) are updated to assert `notification::fake()` (`sent.mail()` and `sent.mailable::<Welcome>()`) or `mail::queued::<mail::Message>()` by subject `Welcome aboard`; the rendered email, subject, links, and preference behaviour stay the same. No existing `PasswordChanged` email test changes, because that mailable path is untouched.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/notifications_inbox.rs`: `the_bell_and_empty_inbox_show_for_a_signed_in_user` (`GET /dashboard` → shared prop `unread_count = 0`; `GET /api/notifications` → 200 `M_NOTIFICATIONS`, `data` exactly `{"notifications":[],"unread_count":0}`) | `e2e/inbox.spec.ts` test "US1 a signed-in user sees the bell and the unread list": step US1.1, after step US3.1 clears the inbox on `/dashboard`, opens the bell, checks the `0` count, `Notifications` title, empty text, and disabled `Mark all as read` | none |
| US1.2 / US1.7 | `unread_list_shows_only_the_readers_newest_notifications` (insert Ada's welcome, Ada's `password_changed`, Ada's `team_invitation` with `team_id = 42`, Ada's read row, and Grace's unread row; assert `data.unread_count = 3`, three items in newest-first order with exact `title`, `body`, `url`, `created_at` via `lang::date`, and no other keys) | step US1.2 polls `/dashboard` until the bell shows `1`, changes the password in `/settings/password`, polls until the bell shows `2`, opens the bell, checks `GET /api/notifications` response via `page.waitForResponse` (`unread_count = 2`), both titles, bodies, links `"/settings/password"` and `"/dashboard"`, and `expectFitsEachScreen(page)` | none |
| US1.3 | `the_list_is_capped_at_50_while_the_count_is_exact` (insert 60 unread rows for Ada with distinct `created_at`; assert 50 items, `unread_count = 60`, first and last item ids) | none: 60 rows cannot be created through the browser in this issue | none |
| US1.4 | `the_inbox_renders_in_the_readers_language` (extend `tests/translations.rs` with `the_notification_inbox_texts_use_the_language`: German `locale = "de"` user, `Accept-Language: en`, assert bell `translations`, API `codes`, and German `title`/`body`/`created_at` for all three types) | none: the second language is covered by the functional test; the browser reads English names | none |
| US1.5 | none: browser-only layout and keyboard | step US1.5, with the two items from step US1.2 open: `Tab` order, `Enter`/`Space` opens, `Esc` closes | none |
| US1.6 | `guests_cannot_read_or_change_notifications` (`GET /api/notifications`, `POST /api/notifications/1/read`, `POST /api/notifications/read-all` → 401 `E_UNAUTHENTICATED`; no rows change) | step US1.6 signs out, checks no bell on `/login` and 401 on `GET /api/notifications` | none |
| US2.1 / US2.3 | `marking_one_notification_as_read_is_idempotent` (POST read on one of Ada's two rows → 200 `M_NOTIFICATION_READ`, `data.unread_count = 1`, `read_at` set, other rows unchanged; second POST → 200, same `read_at`, same count) | step US2.1 clicks `Mark as read` on `Your password was changed`, checks count drops to `1`, item disappears, and reload confirms | none |
| US2.2 | `a_notification_link_points_to_its_target` (assert `url = "/dashboard"` for `welcome`, `url = "/settings/password"` for `password_changed`, and `url = "/teams/{team_id}"` for two `team_invitation` rows with `team_id = 42` and `99`) | step US2.2, after step US1.1, changes the password once more, polls until the bell shows `1`, clicks the `Your password was changed` link, checks URL `/settings/password` and count `0` after load; `Welcome aboard` link `/dashboard` is asserted in step US1.2 | none |
| US2.4 / US2.5 | `a_user_cannot_mark_another_users_notification_as_read` (Ada POSTs Grace's row id → 404 `E_NOT_FOUND`, Grace's `read_at` stays NULL, Ada's count unchanged; non-numeric id → 404 `E_NOT_FOUND`) | none: the other user's id is not offered by the UI; the isolation case is covered by the functional test | none |
| US3.1 / US3.2 | `marking_all_notifications_as_read_only_touches_the_reader` (Ada has 2 unread, Grace has 1; POST read-all → 200 `M_NOTIFICATIONS_READ_ALL`, `data.unread_count = 0`, all Ada rows `read_at` set, Grace unchanged; second POST → 200, `read_at` values unchanged) | step US3.1, after step US2.1 leaves `Welcome aboard` unread, clicks `Mark all as read`, checks empty state, count `0`, navigates to `/dashboard`, and reload confirms | none |
| US3.3 | covered by `guests_cannot_read_or_change_notifications` | none: covered by the functional test | none |
| AC1: one definition sends email + inbox | `one_notification_definition_sends_mail_and_an_inbox_entry`: (a) `notification::fake()` + verification link → `WelcomeNotice` sent on `Mail` and `Inbox`, `sent.mail()` subject `Welcome aboard`, `sent.message::<Inbox>() == Some(&InboxMessage::Welcome {})`; (b) `mail::fake()` + `notification::to(&ada).queue(WelcomeNotice { .. }).on_connection("sync")` → one `notifications` row (`type = "welcome"`, `data = {}`, `read_at = NULL`, no text columns) and `Welcome` email queued with the same subject/links; (c) `TeamInvited { team_id: 42 }` stores `data = {"team_id":42}` and `PasswordChangedNotice` stores `type = "password_changed"`, `data = {}` | step US1.2: `createAccount` triggers `WelcomeNotice` through the queue worker; poll the bell until it shows `1`, open the popover and see `Welcome aboard` and `/dashboard` | none |
| AC1: preferences still apply | `an_onboarding_preference_off_suppresses_both_channels` (extend the existing test in `tests/notifications.rs`: `notification::fake()`, `onboarding = false`, verify email → no `WelcomeNotice`, no `notifications` row, no `Welcome` email) | none: the preference is set in `e2e/notifications.spec.ts`; no browser step is needed here | none |
| US4.4 | `unknown_notification_types_are_ignored` (insert one row with `type = "future_kind"` and `data = {}` for Ada → `inbox_for` omits it and `unread_count` does not include it; no invented title or body) | none: not reachable from the browser | none |
| AC2: cross-user 404 | `a_user_cannot_mark_another_users_notification_as_read` (above) and `unread_list_shows_only_the_readers_newest_notifications` (above) | none: covered by the functional test | none |
| AC3: tests cover list, count, mark one, mark all | rows US1.1, US1.2 / US1.7, US1.3, US2.1 / US2.3, US3.1 / US3.2 | one browser test "US1 a signed-in user sees the bell and the unread list" with steps US1, US2, US3 | none |

Notes for the browser test:

- `createAccount` in `e2e/support.ts` verifies the account and triggers `WelcomeNotice`; the queue worker writes inbox rows asynchronously. Use `expect.poll` with `page.reload()` (up to 30 s) after each trigger. Change the password through `/settings/password` twice (`Secret123` → `Changed456` → `FinalSecret123`, then `FinalSecret123` → `AgainSecret123` → `AnotherSecret123`), under `limits::password_changes()` 6/min/user. Use one account for the whole test (under `limits::signed_in()` 120/min/user and `limits::notification_reads()` 60/min/user).
- Step order for the single browser test: US1.2 (welcome + first password change) → US1.5 → US2.1 (mark one) → US3.1 (mark all) → navigate to `/dashboard` → US1.1 (empty bell) → US2.2 (second password change, title link) → US1.6 (sign out).
- Use `page.waitForResponse` on `/api/notifications` to check the list response once, and `request.get('/api/notifications')` for the guest 401 case.
- Do not change the existing tab order of `e2e/profile.spec.ts`, `e2e/navigation.spec.ts`, or `e2e/notifications.spec.ts`.

## Out of scope

- Live updates, broadcasting, polling, or a live toast for new inbox notifications (the issue excludes live updates; the bell updates on page load and partial reload).
- A full inbox page, pagination of the inbox, search or filters on notifications, archive, or deleting notifications.
- Adding team models, team pages, team invitations, or sending team notification emails (`TeamInvited` has only the inbox channel; `/teams/{team_id}` is a stored link target for later issues).
- Converting any other existing email send site (`AccountDeleted`, `VerifyYourEmail`, `ResetYourPassword`, email change mailables) to `#[notification]`, or converting the existing `PasswordChanged` mailable to `#[notification]` (only the inbox entry is added for password changes).
- Changing `src/notifications.rs`'s existing `NotificationKind` / `queue_if_allowed` preference gate or the mail views in `resources/views/mail/`.
- Adding a new language file, a new API version (`/api/v1`), or a rate limit outside `src/http/limits.rs`.

## Open questions

None.

### Resolved decisions

1. `EmailVerified` → `WelcomeNotice` (email + inbox, behind the `Onboarding` preference gate) and password reset/update → `PasswordChangedNotice` (inbox only, leaving the existing `PasswordChanged` mailable path untouched). Two real triggers let the browser test cover mark-one and mark-all with one account.
2. A team notification opens `/teams/{team_id}` (the team's main page per issue #4). Team pages do not exist yet, so the browser test checks the `href` and does not navigate; functional tests check the exact URL for two different `team_id` values.
3. The inbox is a bell and popover, plus the three JSON endpoints; no dedicated inbox page.
4. The count badge is always visible, including `0`, so the header always shows a count and the browser test can assert an exact number.
