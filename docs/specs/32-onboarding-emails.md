# #32 Add the onboarding email sequence

## Goal

A verified user with the onboarding preference on receives a short sequence of four help emails at 1 hour, 1 day, 3 days and 7 days after email verification. An hourly scheduled task sends at most one due step per user per run, claims each step in `lifecycle_emails` before queueing the email, skips a step that is more than 48 hours late, sends no duplicates when two runs overlap, and keeps processing other users when one user fails.

## User stories

In the cases below, Ada is a verified user made with `User::factory().create()`, unless the case says otherwise. A new factory user has `email_verified_at = now`, `locale = NULL`, no avatar, one personal team with only Ada as a member, and `notification_preferences.onboarding = true`. The scheduled task is called directly as `app::console::send_onboarding_emails()`. "Onboarding email" means one of the four new mailables below.

### US1: As a verified user, I receive each onboarding step at its delay after verification, once

- Good cases:
  - US1.1: Run the task 59 minutes after Ada verifies her email. Result: no onboarding email is queued and `lifecycle_emails` has no row for Ada with `period = "onboarding"`.
  - US1.2: Run the task 1 hour after verification. Result: `GettingStarted` is queued to Ada with subject `Getting started`, heading `Getting started`, body `Hi Ada, your <APP_NAME> account is ready. Open your dashboard to see your team and get started.`, and button `Open your dashboard` with link `<APP_URL>/dashboard`. `lifecycle_emails` has exactly one row for Ada with `scope_type = "user"`, `scope_id = Ada.id`, `kind = "getting_started"` and `period = "onboarding"`.
  - US1.3: After US1.2, run the task 1 day after verification. Result: `CompleteProfile` is queued with subject `Complete your profile`, heading `Complete your profile`, body `Hi Ada, add a profile picture so your team knows who you are.`, and button `Update your profile` with link `<APP_URL>/settings/profile`. One row with `kind = "complete_profile"` exists. No other onboarding email is queued.
  - US1.4: After US1.3, run the task 3 days after verification. Result: `InviteYourTeam` is queued with subject `Invite your team`, heading `Invite your team`, body `Hi Ada, you can invite people to <team name> by email from your team settings.`, and button `Open team settings` with link `<APP_URL>/teams/<Ada's current team id>/settings`. One row with `kind = "invite_team"` exists. No other onboarding email is queued.
  - US1.5: After US1.4, run the task 7 days after verification. Result: `OnboardingCheckIn` is queued with subject `Your first week`, heading `Your first week`, body `Hi Ada, you have had your <APP_NAME> account for a week. Open your dashboard to see what is new.`, and button `Go to your dashboard` with link `<APP_URL>/dashboard`. One row with `kind = "check_in"` exists.
  - US1.6: Run the task again at the same clock after a step was queued. Result: no additional onboarding email is queued, the `lifecycle_emails` row count does not change, and the existing row's `claimed_at` does not change.
- Bad cases:
  - US1.7: An unverified user has `email_verified_at = NULL`. Run the task 10 days after the user's `created_at`. Result: no onboarding email is queued and no `lifecycle_emails` row is inserted for that user.
  - US1.8: Ada has `avatar_path` set before 1 day, and step 1 has already been sent. Run the task at 1 day. Result: `CompleteProfile` is not queued and no `complete_profile` row is inserted; `InviteYourTeam` is still sent at 3 days when its condition holds.
  - US1.9: Ada's current team has two members (for example, a team shared with Grace) before 3 days, and steps 1 and 2 have already been sent. Run the task at 3 days. Result: `InviteYourTeam` is not queued and no `invite_team` row is inserted; `OnboardingCheckIn` is still sent at 7 days.

### US2: As a user, the onboarding preference controls the sequence

- Good cases:
  - US2.1: `notification_preferences.onboarding = true`. Run the task 1 hour after verification. Result: `GettingStarted` is queued and the `getting_started` row exists.
  - US2.2: `notification_preferences.onboarding = false`. Run the task 1 hour after verification. Result: no onboarding email is queued and no `lifecycle_emails` row is inserted. Set `onboarding = true` and run the task again at the same clock. Result: `GettingStarted` is queued and the `getting_started` row is inserted.
- Bad cases:
  - US2.3: Ada has no row in `notification_preferences`. Run the task 1 hour after verification. Result: no onboarding email is queued and no `lifecycle_emails` row is inserted (the existing fail-closed preference check suppresses it).

### US3: As an operator, late steps are skipped and at most one step is sent per run and user

- Good cases:
  - US3.1: Run the task exactly 49 hours after verification (1 hour delay plus 48 hours late). Result: `GettingStarted` is queued and its row exists, because exactly 48 hours late is allowed.
  - US3.2: A fresh user has no claims. Run the task 3 days after verification. Result: only `CompleteProfile` is queued (the earliest eligible step: its 1-day due time is exactly 48 hours late), no `InviteYourTeam` email is queued, and only the `complete_profile` row is inserted. Run the task again 1 hour later. Result: `InviteYourTeam` is queued and its row is inserted.
- Bad cases:
  - US3.3: `GettingStarted` was sent at 1 hour. Run the task at 1 day plus 48 hours plus 1 minute after verification. Result: `CompleteProfile` is skipped (more than 48 hours late): no `CompleteProfile` email is queued and no `complete_profile` row exists. `InviteYourTeam` is queued in that same run because its due time is less than 48 hours late.
  - US3.4: A fresh user has no claims. Run the task 10 days after verification. Result: no onboarding email is queued and no `lifecycle_emails` row is inserted for any step, because every step is more than 48 hours late.

### US4: As an operator, two runs at the same time send no duplicate

- Good cases:
  - US4.1: Run `app::console::send_onboarding_emails()` twice at the same time with `tokio::join!` 1 hour after Ada's verification. Result: both calls return `Ok(())`, exactly one `GettingStarted` email is queued to Ada, `CompleteProfile` is not queued, and exactly one `getting_started` row exists in `lifecycle_emails`.
  - US4.2: After US4.1, run the task again 1 day after verification. Result: exactly one `CompleteProfile` email is queued and exactly one `complete_profile` row exists.
- Bad cases:
  - US4.3: Run the task twice with `tokio::join!` at the same clock after `GettingStarted` was already sent and claimed. Result: no new onboarding email is queued, the `getting_started` row count stays one, and `claimed_at` does not change.

### US5: As an operator, a failure for one user does not stop the others

- Good cases:
  - US5.1: Two verified users exist, the earlier user has an invalid email address (`secret-recipient`) and the later user has a valid email address (`ada@example.com`). Run the task 1 hour after verification. Result: the task returns `Ok(())`, the later user's `GettingStarted` is queued, the earlier user's email is not queued, and the earlier user has one `getting_started` row because the claim happens before queueing. The structured error log line has the earlier user's `user_id` and a non-empty `error`.
- Bad cases:
  - US5.2: The failure in US5.1 is logged while the failed user's email string is `secret-recipient` and the body contains a token-like URL. Result: the structured error line has `user_id` and `error`, message `Onboarding email failed`, and contains neither `secret-recipient` nor any token or secret.

### US6: As a recipient, onboarding emails use the shared layout, `APP_URL` links and my language

- Good cases:
  - US6.1: Render each of the four onboarding mailables from the scheduled task with `APP_URL = https://app.example.test:8443`. Result: each HTML body has the dark-mode meta tags and CSS, the footer copyright and the link to `https://app.example.test:8443/settings/notifications`, and the action URL starts with that origin. Each plain-text body is non-empty, contains the action URL and footer text, and contains no HTML tags.
  - US6.2: A user with `locale = "de"` receives each onboarding step from the scheduled task (there is no request context). Result: subject, heading, body, button, footer text and plain-text body use `[de]` translations for every new text key, and no English body text remains in the HTML.
- Bad cases:
  - US6.3: A user with `locale = NULL` receives an onboarding step. Result: the email uses `APP_LOCALE` (English), not another language.

## Packages

### Requirements

1. One ordered list of onboarding steps, each with a key, a delay after verification, a condition and an email.
2. An hourly scheduled task that runs on the scheduler service already deployed (`app schedule:work`).
3. Atomic once-only claiming of each step per user in the existing `lifecycle_emails` table before the send.
4. Skip a step that is more than 48 hours late and send at most one step per run and user.
5. Obey the existing `Onboarding` preference gate (`NotificationPreferences`, `should_send`, `queue_if_allowed`).
6. Translated emails using the shared `mail.base` layout and `APP_URL` links, with no new database table or migration.

### Where we looked

- Installed framework docs (`laravel-rust` 0.7.0, located with `node .agents/skills/writing-laravel-rust-apps/scripts/docs-path.mjs`): `scheduling.md`, `mail.md`, `queues.md`, `models.md`, `queries.md`, `time.md`, `testing.md`, `console.md`, `localization.md`, `configuration.md`.
- This application: `Cargo.toml`, `package.json`, `packages/` (empty), `src/models/lifecycle_email.rs`, `src/models/notification_preferences.rs`, `src/notifications.rs`, `src/mail.rs`, `src/listeners/auth.rs`, `src/app.rs`, `src/lib.rs`, `resources/views/mail/`, `tests/lifecycle_emails.rs`, `tests/notifications.rs`, `tests/translations.rs`, `DEPLOY.md`, `src/lang.rs`.
- crates.io: `cargo search "laravel-rust onboarding"`, `cargo search "laravel-rust campaign"`, `cargo search "laravel-rust workflow"`, `cargo search "drip email rust"`, and `cargo info` on `onboarding-for-rust-laravel`, `campaigns-for-rust-laravel`, `workflows-for-rust-laravel`, and `laravel-mailing-list`.

### Candidates

| Candidate | Coverage | Notes |
| --- | --- | --- |
| `laravel-rust` 0.7.0 (installed) | 1, 2 (mechanism), 5, 6; 3 via existing app `LifecycleEmail::claim`; 4 must be written | `#[schedule::tasks]` + `schedule.call(..).hourly()` gives the hourly scheduled callback and the scheduler service already runs `schedule:work`. `mail::to(..).queue(..)`, `#[derive(Mailable)]`, `mail.base`, `laravel::lang`, and `app.travel` cover the email and test requirements. The step list, selection, late skip, one-step-per-run rule and failure isolation are application logic. |
| `onboarding-for-rust-laravel` 0.2.0 (MIT) | not met | UI onboarding progress flows and redirecting middleware, with no tables or email sending. Its Cargo.toml depends on `laravel-rust` 0.4, not 0.7. |
| `campaigns-for-rust-laravel` 0.2.0 (MIT) | not met | Bulk campaigns with contacts/options packages, own storage and batch delivery, not a per-user delayed sequence with the existing `lifecycle_emails` claim and hourly scheduler. Requires `laravel-rust` 0.4 in its README/Cargo.toml. |
| `workflows-for-rust-laravel` 0.2.0 (MIT) | not met | Durable graph workflows with their own tables, provider, config and delay worker. It cannot use the existing `lifecycle_emails` claim (`(scope_type, scope_id, kind, period)`), and it requires `laravel-rust` 0.4. |
| `laravel-mailing-list` 0.6.0 (MIT OR Apache-2.0) | not met | Newsletter/mailing-list management (double opt-in, campaigns, Mailchimp), not a per-user onboarding step sequence with claim-before-send and late skipping. |
| `packages/` | No candidate | The workspace has no notification or scheduling package. |

Share of work we must write with the closest candidate: **>= 20%** (all step selection, delay/late rules, one-step-per-run behavior, failure isolation, four mailables/views, translations and tests; the framework already supplies the scheduler, mail, claim and preference primitives).

**Decision: Build on `laravel-rust` 0.7.0 and the existing application models/utilities. Add no Cargo or npm package.**

## Backend tasks

- [ ] Add `src/console/mod.rs` and declare `pub mod console;` in `src/lib.rs`:
  - `#[schedule::tasks] fn schedule(schedule: &mut Schedule) { schedule.call(send_onboarding_emails).hourly(); }`
  - `pub async fn send_onboarding_emails() -> laravel::Result<()>` that calls `crate::onboarding::send_due_emails().await`.
  - Do not add `without_overlapping`, `on_one_runner`, or another scheduler lock: `LifecycleEmail::claim` is the concurrency guard required by the issue.
- [ ] Add `src/onboarding.rs` and declare `pub mod onboarding;` in `src/lib.rs`:
  - `pub const ONBOARDING_PERIOD: &str = "onboarding";`
  - `pub enum StepCondition { Always, MissingAvatar, SingleMemberTeam }`
  - `pub enum StepEmail { GettingStarted, CompleteProfile, InviteYourTeam, CheckIn }`
  - `pub struct OnboardingStep { pub key: &'static str, pub delay: Span, pub condition: StepCondition, pub email: StepEmail }` (using `laravel::time::Span`) and `pub fn steps() -> Vec<OnboardingStep>` returning the four steps in delay order: `getting_started` (1 hour, `Always`, `StepEmail::GettingStarted`), `complete_profile` (1 day, `MissingAvatar` = `user.avatar_path.is_none()`, `StepEmail::CompleteProfile`), `invite_team` (3 days, `SingleMemberTeam` = `user.current_team()` is `Some((team, _))` and `team.users().query().count().await? == 1`, `StepEmail::InviteYourTeam`), `check_in` (7 days, `Always`, `StepEmail::CheckIn`).
  - `pub async fn send_due_emails() -> laravel::Result<()>`: load users with `email_verified_at IS NOT NULL` and `email_verified_at <= now - 1 hour`, ordered by `id` (use `laravel::now()` so `app.travel` works). For each user call the per-user work inside `match`; on `Err(error)` log `tracing::error!(user_id = user.id, error = %error, "Onboarding email failed")` and continue to the next user. Return `Ok(())` after the loop even when some users failed; return `Err` only when loading the user list fails. Never log an email address, token or secret.
  - Per-user work: run inside `queue_if_allowed(user, NotificationKind::Onboarding, async || { ... })` so a disabled, missing or unreadable preference suppresses the user without claiming any step. Inside the closure:
    - Read the user's claimed `kind` values for `scope_type = "user"`, `scope_id = user.id`, `period = "onboarding"`.
    - Walk `steps()` in order; skip a step already claimed, a step whose due time (`email_verified_at + delay`) is after `laravel::now()`, a step whose due time is more than 48 hours before `laravel::now()` (at exactly 48 hours late it is still eligible), and a step whose condition is false. A skipped step is not claimed and inserts no row.
    - Take the first remaining step. Call `LifecycleEmail::claim(Scope::User(user.id), step.key, ONBOARDING_PERIOD).await?`. If it returns `true`, build the mailable selected by `step.email` and queue it with `mail::to(user).queue(..).await?`; if it returns `false` (another run won), stop processing this user and queue nothing. Stop processing the user after one claim attempt so at most one step is sent per run and user.
  - Build the step links with `email_url(&route!(..)?)` so every link uses `APP_URL`: `GettingStarted` uses `dashboard::show`; `CompleteProfile` uses `profiles::edit`; `InviteYourTeam` uses the user's `current_team()` and `team_settings::edit` for that team, with the team name in the mailable; `OnboardingCheckIn` uses `dashboard::show`.
- [ ] Add the four mailables to `src/mail.rs`:
  - `GettingStarted { first_name: String, dashboard_url: String }` with `#[mail(subject = "Getting started")]`, view `mail.getting-started`.
  - `CompleteProfile { first_name: String, profile_url: String }` with `#[mail(subject = "Complete your profile")]`, view `mail.complete-profile`.
  - `InviteYourTeam { first_name: String, team_name: String, settings_url: String }` with `#[mail(subject = "Invite your team")]`, view `mail.invite-your-team`.
  - `OnboardingCheckIn { first_name: String, dashboard_url: String }` with `#[mail(subject = "Your first week")]`, view `mail.onboarding-check-in`.
  - Add them to the mailables table in the doc comment of `src/notifications.rs` as `Onboarding` mailables.
- [ ] Add four views under `resources/views/mail/` that extend `mail.base` and import `laravel::mail.components as mail`, using `__()` for every literal text key from the Contract:
  - `getting-started.html`: heading `Getting started`, paragraph `Hi :name, your :app account is ready. Open your dashboard to see your team and get started.` with `name=first_name, app=app_name`, button `Open your dashboard` with `dashboard_url`.
  - `complete-profile.html`: heading `Complete your profile`, paragraph `Hi :name, add a profile picture so your team knows who you are.` with `name=first_name`, button `Update your profile` with `profile_url`.
  - `invite-your-team.html`: heading `Invite your team`, paragraph `Hi :name, you can invite people to :team by email from your team settings.` with `name=first_name, team=team_name`, button `Open team settings` with `settings_url`.
  - `onboarding-check-in.html`: heading `Your first week`, paragraph `Hi :name, you have had your :app account for a week. Open your dashboard to see what is new.` with `name=first_name, app=app_name`, button `Go to your dashboard` with `dashboard_url`.
  - Keep the existing footer from `mail.base`; do not change `mail.base` or any existing view.
- [ ] Update `DEPLOY.md`: replace the line "The application has no scheduled tasks yet, so `scheduler` does no work until you add one." with a statement that the scheduler runs the hourly onboarding email task. No new environment variables or config sections are added; `.env.example` and `.env.production.example` stay unchanged.
- [ ] No migration, no new model, no route, no controller, no API code, and no change to `src/notifications.rs`'s preference gate except the doc-comment table.

## Frontend tasks

None. The change only adds server-side scheduling, mailables, mail views and tests. It adds no page, component, route, page prop, translation of a page text, npm package or shadcn/ui part.

## Contract

### Routes

No route changes. The scheduler callback is not an HTTP route.

### Request fields and validation rules

None. The scheduled task has no HTTP request body or query parameters.

### Page props

None. No Inertia page changes and no shared prop changes.

### Message codes

None. No API response codes change.

### Step list

`src/onboarding.rs` has one ordered list of four steps. All steps use `scope = Scope::User(user.id)` and `period = "onboarding"` in `lifecycle_emails`, and all are gated by `NotificationKind::Onboarding`.

| Order | `key` | Delay after `email_verified_at` | Condition | Mailable | Subject | View | CTA text and URL |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | `getting_started` | 1 hour | `Always` | `GettingStarted` | `Getting started` | `mail.getting-started` | `Open your dashboard` → `<APP_URL>/dashboard` |
| 2 | `complete_profile` | 1 day | `MissingAvatar`: `user.avatar_path.is_none()` | `CompleteProfile` | `Complete your profile` | `mail.complete-profile` | `Update your profile` → `<APP_URL>/settings/profile` |
| 3 | `invite_team` | 3 days | `SingleMemberTeam`: `user.current_team()` is `Some` and its member count is 1 | `InviteYourTeam` | `Invite your team` | `mail.invite-your-team` | `Open team settings` → `<APP_URL>/teams/<current team id>/settings` |
| 4 | `check_in` | 7 days | `Always` | `OnboardingCheckIn` | `Your first week` | `mail.onboarding-check-in` | `Go to your dashboard` → `<APP_URL>/dashboard` |

The existing immediate `Welcome` email at verification is not one of these steps and keeps its current behavior.

### Schedule and selection contract

- Schedule entry: `app::console::send_onboarding_emails()` is scheduled with `schedule.call(send_onboarding_emails).hourly()` in `src/console/mod.rs`.
- Eligible users: `users.email_verified_at IS NOT NULL` and `users.email_verified_at <= now - 1 hour`, processed in `users.id` order. `now` comes from `laravel::now()` so `app.travel` moves it.
- For each user, the first step in list order that is not claimed, has `now >= email_verified_at + delay`, has `now <= email_verified_at + delay + 48 hours`, and has a true condition is attempted. At most one step per user is attempted per run; after a successful claim and queue, or after a lost claim race, the task moves to the next user.
- A step more than 48 hours late is skipped without a claim and inserts no `lifecycle_emails` row.
- `queue_if_allowed(user, NotificationKind::Onboarding, ...)` is the only preference gate. When it suppresses the user, no step is claimed and no email is queued.
- `LifecycleEmail::claim(Scope::User(user.id), step.key, "onboarding")` is called before `mail::to(user).queue(..)`. If queueing fails after the claim, the row remains and the step is not retried on a later run; the error is logged and processing continues to the next user.
- Per-user error log: `tracing::error!(user_id = user.id, error = %error, "Onboarding email failed")`; no email address, token or secret in the line.
- A failure to load the user list returns `Err` from `send_onboarding_emails()`.

### Mailables and links

| Mailable | Fields | Subject | View |
| --- | --- | --- | --- |
| `GettingStarted` | `first_name: String`, `dashboard_url: String` | `Getting started` | `resources/views/mail/getting-started.html` |
| `CompleteProfile` | `first_name: String`, `profile_url: String` | `Complete your profile` | `resources/views/mail/complete-profile.html` |
| `InviteYourTeam` | `first_name: String`, `team_name: String`, `settings_url: String` | `Invite your team` | `resources/views/mail/invite-your-team.html` |
| `OnboardingCheckIn` | `first_name: String`, `dashboard_url: String` | `Your first week` | `resources/views/mail/onboarding-check-in.html` |

All four views extend `mail.base` and use `mail.button` from `laravel::mail.components`, so they get the existing HTML/plain-text layout, dark-mode CSS, footer copyright and footer link to `<APP_URL>/settings/notifications`. All action URLs are built with `email_url(&route!(..)?)` and therefore use the `APP_URL` origin, never a request `Host` header.

### Database contract

The existing `lifecycle_emails` table from #16 is used without a migration:

- `scope_type = "user"`
- `scope_id = user.id` (as bigint)
- `kind` = the step key: `"getting_started"`, `"complete_profile"`, `"invite_team"` or `"check_in"`
- `period = "onboarding"`
- `claimed_at` = claim time (existing database/claim behavior)
- The unique constraint on `(scope_type, scope_id, kind, period)` prevents duplicates.
- A row exists only after `LifecycleEmail::claim` returns `true`. Suppressed, not-due, skipped-late, condition-false and not-yet-sent steps have no row.

### Text keys

All new text keys are server texts used with `__()` in mail views or as mailable subjects; none is added to `PAGE_TEXTS`, because the frontend has no new page or component. English needs no language file; `tests/translations.rs` builds its German test language from `app_texts()`.

| Key | English text | Change / source |
| --- | --- | --- |
| `Getting started` | Getting started | new; subject and heading of `GettingStarted` |
| `Hi :name, your :app account is ready. Open your dashboard to see your team and get started.` | Hi :name, your :app account is ready. Open your dashboard to see your team and get started. | new; `getting-started.html` (`name`, `app`) |
| `Open your dashboard` | Open your dashboard | new; `getting-started.html` button |
| `Complete your profile` | Complete your profile | new; subject and heading of `CompleteProfile` |
| `Hi :name, add a profile picture so your team knows who you are.` | Hi :name, add a profile picture so your team knows who you are. | new; `complete-profile.html` (`name`) |
| `Update your profile` | Update your profile | new; `complete-profile.html` button |
| `Invite your team` | Invite your team | new; subject and heading of `InviteYourTeam` |
| `Hi :name, you can invite people to :team by email from your team settings.` | Hi :name, you can invite people to :team by email from your team settings. | new; `invite-your-team.html` (`name`, `team`) |
| `Open team settings` | Open team settings | new; `invite-your-team.html` button |
| `Your first week` | Your first week | new; subject and heading of `OnboardingCheckIn` |
| `Hi :name, you have had your :app account for a week. Open your dashboard to see what is new.` | Hi :name, you have had your :app account for a week. Open your dashboard to see what is new. | new; `onboarding-check-in.html` (`name`, `app`) |
| `Go to your dashboard` | Go to your dashboard | existing from `Welcome`; reused in `onboarding-check-in.html` |
| `All rights reserved.` | All rights reserved. | existing from `mail.base`; unchanged |
| `Manage email preferences` | Manage email preferences | existing from `mail.base`; unchanged |

`tests/translations.rs` `every_translation_call_has_a_literal_text_and_the_right_parameters` checks that each key above is a literal with exactly the placeholders shown, and `every_language_file_translates_each_text` checks any `lang/*.json` file.

## Test plan

New functional tests go in `tests/onboarding_emails.rs` (a top-level test binary). Do not invoke `schedule:run` or `schedule:work` in tests; call `app::console::send_onboarding_emails()` directly. Use `mail::fake()`, `User::factory().create()` / `.unverified()`, `NotificationPreferences::save_for(..)`, `app.travel(..)`, and read `LifecycleEmail` rows or `db::query!` for assertions. For the failure test, create a user with an invalid email with `create!(User { email: "secret-recipient", ... })` or `User::factory().state(|user, _| user.email("secret-recipient"))` so the mail layer rejects the addressed recipient. For the condition tests, set `avatar_path` with SQL/factory state and make the current team have two members with a shared team and `current_team_id` (or attach a second member to the personal team).

No browser tests are added: the issue adds no page or UI, and the scheduled task cannot be triggered from the browser (it depends on server time and `schedule:work`). Existing `e2e/` tests are unchanged.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/onboarding_emails.rs`: `no_step_is_sent_before_its_delay` (travel 59 minutes, run `console::send_onboarding_emails()`, assert no onboarding mailable queued and `lifecycle_emails` has 0 rows for the user with `period = "onboarding"`) | none: no page or UI change; server-time schedule cannot be driven from the browser | none |
| US1.2–US1.6 | `each_step_sends_at_its_delay_and_only_once` (one user; travel 1 hour, run → `GettingStarted` queued once with subject, heading/body, button/link, row `getting_started`; run again → no new email and `claimed_at` unchanged; travel to 1 day, run → `CompleteProfile` and row; stay 1 day, run again → no duplicate; travel to 3 days, run → `InviteYourTeam` with team name and `/teams/<id>/settings` link and row; travel to 7 days, run → `OnboardingCheckIn` and row) | none: no page or UI change | none |
| US1.7 | `unverified_users_are_skipped` (`User::factory().unverified()`, travel 10 days, run → no onboarding email and no `lifecycle_emails` row) | none: covered by the functional test | none |
| US1.8 | `complete_profile_requires_no_avatar` (run at 1 hour to claim step 1; set `avatar_path`; travel to 1 day and run → no `CompleteProfile`, no `complete_profile` row; travel to 3 days and run → `InviteYourTeam` is queued) | none: covered by the functional test | none |
| US1.9 | `invite_team_requires_a_single_member_team` (run at 1 hour and 1 day to claim steps 1–2; set `current_team_id` to a team with two members; travel to 3 days and run → no `InviteYourTeam`, no `invite_team` row; travel to 7 days and run → `OnboardingCheckIn` is queued) | none: covered by the functional test | none |
| US2.1 / US2.2 | `onboarding_preference_controls_the_sequence` (user A with onboarding true at 1 hour → `GettingStarted` and row; user B with onboarding false at 1 hour → no email and no row; set B onboarding true and run again at the same clock → `GettingStarted` and row for B) | none: covered by the functional test | none |
| US2.3 | `a_missing_preference_suppresses_the_sequence` (delete the user's `notification_preferences` row with `db::query!`, travel 1 hour, run → no onboarding email and no `lifecycle_emails` row) | none: covered by the functional test | none |
| US3.1 | `a_step_exactly_48_hours_late_is_sent` (travel 49 hours, run → `GettingStarted` queued and row exists) | none: no page or UI change | none |
| US3.2 | `at_most_one_step_is_sent_per_run_and_user` (fresh user, travel 3 days, run → `CompleteProfile` queued once, `InviteYourTeam` not queued, only `complete_profile` row; travel 1 hour, run → `InviteYourTeam` queued and row exists) | none: covered by the functional test | none |
| US3.3 | `steps_more_than_48_hours_late_are_skipped` (run at 1 hour to claim `getting_started`; travel to 1 day + 48 hours + 1 minute from verification; run → no `CompleteProfile`, no `complete_profile` row, `InviteYourTeam` queued) | none: covered by the functional test | none |
| US3.4 | `all_late_steps_are_skipped` (fresh user, travel 10 days, run → no onboarding emails and no `lifecycle_emails` rows) | none: covered by the functional test | none |
| US4.1 / US4.2 | `two_concurrent_runs_send_no_duplicate` (travel 1 hour; `tokio::join!(console::send_onboarding_emails(), console::send_onboarding_emails())` → both `Ok(())`, `GettingStarted` queued exactly once, `CompleteProfile` 0, one `getting_started` row; travel to 1 day, run once → `CompleteProfile` queued exactly once and one `complete_profile` row) | none: concurrency of the scheduled task is not reachable from the browser | none |
| US4.3 | `two_concurrent_runs_after_a_send_send_nothing` (run once at 1 hour, then `tokio::join!` two more runs at the same clock → no new email, one `getting_started` row, `claimed_at` unchanged) | none: covered by the functional test | none |
| US5.1 / US5.2 | `a_failure_for_one_user_does_not_stop_the_others` (single logging test with `app.init_logging()` in `logging_app`; create the earlier user with invalid email `secret-recipient` and the later user with valid email; travel 1 hour; run → returns `Ok(())`, later user's `GettingStarted` queued, earlier user's no email, earlier user has one `getting_started` row; error log has `fields.user_id = earlier.id`, non-empty `fields.error`, message `Onboarding email failed`, and the line does not contain `secret-recipient` or a token/secret) | none: failure logging is not reachable from the browser | none |
| US6.1 | Extend `tests/mail.rs` `each_email_renders_with_layout_dark_mode_and_text_part` with `GettingStarted`, `CompleteProfile`, `InviteYourTeam` and `OnboardingCheckIn` (dark-mode meta/CSS, footer link, body copy, action URL, plain-text part with no HTML); `tests/onboarding_emails.rs`: `links_use_app_url` (with `APP_URL = https://app.example.test:8443`, run the task for each step and assert each CTA URL starts with that origin and has the expected path) | none: email rendering has no web page | none |
| US6.2 / US6.3 | Extend `tests/translations.rs` with `the_onboarding_emails_use_the_reader_language` (German `locale = "de"` user runs all four steps → all four subjects and HTML/text bodies are `[de]` and `untranslated(html, &app_name)` is empty; a user with `locale = NULL` receives the English subject) | none: browser tests read English names; the second language and the missing-locale fallback are covered by the functional test | none |

## Out of scope

- Adding a migration, a new table, a new column, a new model or a new config section/env variable (the existing `lifecycle_emails` table, notification preferences and scheduler configuration are reused).
- Changing the existing immediate `Welcome` email, the existing `WelcomeNotice` inbox entry, or adding inbox entries for the new onboarding emails.
- Adding a page, navigation entry, settings control or API endpoint for the sequence; the existing `/settings/notifications` preference is the only control.
- Sending marketing or product-update campaigns, building an email builder, A/B tests, unsubscribe headers, or retrying a claimed step after a queue failure.
- Changing `DEPLOY.md`'s service layout, Docker commands, health checks, or adding a new scheduler service.
- Adding a browser test file or changing existing `e2e/` tests.
- Changing the email layout (`mail.base`, vendor layout), `LifecycleEmail::claim`, `should_send`, `queue_if_allowed`, or `src/http/codes.rs`.

## Open questions

None.

### Resolved decisions

1. Use the four steps in the Contract table: `getting_started` at 1 hour (always), `complete_profile` at 1 day (no avatar), `invite_team` at 3 days (current team has one member), and `check_in` at 7 days (always), with the listed subjects, views, links and text keys.
2. Keep the existing immediate `Welcome` email unchanged and outside the delayed step list. The onboarding sequence starts at 1 hour after verification.
3. A step more than 48 hours late is skipped without inserting a `lifecycle_emails` row; a row is inserted only immediately before queueing an email. At exactly 48 hours late, the step is still eligible.
4. `ONBOARDING_PERIOD = "onboarding"` is the `period` for every step, making the existing `(scope_type, scope_id, kind, period)` unique constraint the once-only key for each user and step.
5. The scheduler uses `queue_if_allowed(user, NotificationKind::Onboarding, ...)` as the single preference gate; it does not add a second preference query or claim rows for suppressed users.
6. The task processes users one by one and catches per-user errors, logging them and continuing; only a failure to load the user list returns `Err` from the scheduled callback.
7. No frontend or browser-test work is needed; the feature is server-rendered scheduled email and backend functional tests.
