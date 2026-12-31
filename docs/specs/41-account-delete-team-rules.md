# #41 Apply team rules when a user deletes the account

## Goal

Account deletion applies the team ownership rules: the personal team and teams where the user is the only member are deleted with their team closure steps, the user leaves other teams, and the delete stops with an error when the user is the only owner of a team that has other members or when a team closure step fails.

Depends on #15, #38 and #40 (all in `master`): `ClosureSteps`, `ClosureFailed` and the account deletion handler; `TeamClosureSteps`, `TeamClosureFailed` and `actions::team_deletion::delete`; `actions::team_members::remove`, `MemberRemoved`, `Team`, `TeamRole` and `TeamMembership`.

## User stories

In the cases below the signed-in user is Ada Lovelace with the password `Secret123`, unless the case says otherwise. A "team closure recorder" is a `TeamClosureSteps` swapped in a test with one or more steps that record their name and `context.team_id`.

### US1: As a signed-in user, I cannot delete my account while I am the only owner of a team with other members

- Good cases:
  - US1.1: Ada is the only `owner` of `Acme`, where Grace is a `member`. Ada makes Grace an owner with `PATCH /teams/{acme}/members/{grace}` (`role=owner`), then deletes her account. Result: the URL is `/login` and the status is "Your account has been deleted."; Ada's user row, sessions, tokens and personal team are gone; `Acme` remains with Grace as its only `owner` and Ada's `team_user` row is gone; Grace's membership and `current_team_id` are unchanged; one `AccountDeleted` email is queued.
  - US1.2: Ada is the only `owner` of `Acme`, where Grace is a `member`. Ada deletes `Acme` with `DELETE /teams/{acme}/settings`, then deletes her account. Result: the URL is `/login` and the status is "Your account has been deleted."; Ada's personal team and `Acme` are gone; Ada's `team_user` rows are gone; Grace's `team_user` row for `Acme` is gone and Grace's `current_team_id` is `NULL` (her next `GET /dashboard` goes to her personal team); one `AccountDeleted` email is queued.
- Bad cases:
  - US1.3: Ada is the only `owner` of `Acme` with Grace a `member`, and is a `member` of `Beta` with Grace its `owner`. Ada has a personal team, a `sessions` row, a `personal_access_tokens` row, a stored `users/<id>/avatar.png`, and the team closure recorder has steps. Ada submits `Secret123` on `/settings/delete-account` and confirms. Result: the URL stays `/settings/delete-account`, the region "Notifications" shows "You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.", and Ada stays signed in. Ada's user row and password, her personal team, `Acme`, `Beta`, every membership of those teams, her session row, token rows and stored file stay unchanged. No team closure step ran, no account closure step after the team step ran, and no email is queued.

### US2: As a signed-in user, deleting my account deletes the teams I am the only member of and leaves my other teams

- Good cases:
  - US2.1: Ada has her personal team `Ada Lovelace` and a non-personal team `Acme` where she is the only member. A team closure recorder is installed. Ada deletes her account. Result: the URL is `/login` and the status is "Your account has been deleted."; Ada's user row, personal team and `Acme` are gone and their `team_user` rows are gone; the recorder shows every step once for the personal team, then every step once for `Acme`, in step order and with ascending `teams.id`; one `AccountDeleted` email is queued; another user's account and teams are unchanged.
  - US2.2: Ada is a `member` of `Acme` where Grace and Ada are both `owner` and Bea is a `member`, and Ada is a `member` of `Beta` where Grace is `owner`. Grace's `current_team_id` is `Acme`. A team closure recorder and `event::fake()` are installed. Ada deletes her account. Result: the URL is `/login` and the status is "Your account has been deleted."; Ada's personal team is gone and the recorder ran only for the personal team, never for `Acme` or `Beta`; `Acme` and `Beta` remain; Ada's `team_user` rows are gone, while Grace's and Bea's memberships and Grace's `current_team_id` stay unchanged; exactly two `MemberRemoved` events are dispatched, one with `team_id = {acme}` and `user_id = {ada}`, and one with `team_id = {beta}` and `user_id = {ada}`, and none for the deleted personal team; no email is queued for another user.
  - US2.3: Ada's personal team `Ada Lovelace` has Grace as a `member` (an extra `team_user` row with role `member`) and Grace's `current_team_id` is Ada's personal team. Ada deletes her account. Result: the URL is `/login` and the status is "Your account has been deleted."; the personal team is gone, both its `team_user` rows are gone, Grace's `current_team_id` is `NULL`, and Grace still reaches her own personal team at `/dashboard`; the team closure recorder ran once for the personal team.
- Bad cases:
  - US2.4: Ada has her personal team and a sole-member non-personal team `Acme`. `TeamClosureSteps` is replaced by three steps: `first` records and succeeds, `second` records and returns an error, `third` records and would succeed. Ada has a session, a token row and a stored `users/<id>/avatar.png`. Ada deletes her account with `Secret123`. Result: the URL stays `/settings/delete-account` and the region "Notifications" shows "We couldn't delete your account. Please try again."; only `first` and `second` ran, both for the personal team (the lower team ID); `third` did not run and no step ran for `Acme`. Ada's user row and password, personal team, `Acme`, memberships, sessions, tokens and stored file all stay, Ada stays signed in, the account closure steps after the team step did not run, and no email is queued.

## Packages

### Requirements

1. Find the teams of the deleting user, their role in each, and the team member and owner counts inside the account deletion transaction, with the team rows locked.
2. Refuse the delete before any change when the user is the only owner of a non-personal team with other members.
3. Delete the personal team and every team where the user has no other members, running the existing `TeamClosureSteps` for each deleted team in order.
4. Remove the user's membership from every other team using the existing leave semantics, including the `MemberRemoved` event.
5. Wrap the team rules as the first step of the account closure list, keep the existing account closure steps, transaction rollback, sign-out and error behaviour, and add one server text for the refused delete.

### Search and candidates

Looked in the installed Laravel for Rust 0.7.0 docs (`database.md` transactions and savepoints, `queries.md` `lock_for_update`, `models.md` deleting models, `container.md` `resolve` and service swapping, `events.md`, `testing.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/actions/account_deletion.rs`, `src/actions/team_deletion.rs`, `src/actions/team_members.rs`, `src/http/handlers/account_deletions.rs`, `src/models/team.rs` and the existing account-deletion, team-settings and team-members tests. Searched crates.io with `cargo search laravel-rust team` and `cargo search laravel-rust account` and read the candidate manifests. No new screen part is added, so no shadcn/ui part or npm package is needed.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Requirement 1 (transactions, savepoints, `db::query!`, `lock_for_update`), requirement 5 (transactions, `laravel::resolve`, `app.swap` in tests); building blocks for 2–4 | Already installed; about 95% of this issue's app-specific rules and tests remain. |
| Application code: `ClosureSteps`, `TeamClosureSteps`, `actions::team_deletion::delete`, `actions::team_members::remove`, account deletion handler and page | Requirements 3 and 4 directly; requirement 5 partly | Build on the existing actions and closure services; only the team-rule step, error type, handler branch and tests are new. |
| [`teams-for-rust-laravel` 0.2.0](https://crates.io/crates/teams-for-rust-laravel) | Not met: its own teams/roles/invitations schema, not this app's account deletion rules or closure services | MIT, released 2026-12-18; manifest requires `laravel-rust` 0.4, not 0.7. Ineligible. |
| [`laravel-rust-organization` 0.7.1](https://crates.io/crates/laravel-rust-organization) | Not met: organization-first schema and RBAC, not these account deletion rules | MIT, released 2026-12-23; manifest requires `laravel-rust` 0.5, not 0.7. Ineligible. |
| [`jeffersongoncalves-laravel-rust-teams` 0.2.0](https://crates.io/crates/jeffersongoncalves-laravel-rust-teams) | Not met: its own personal teams and invitations, not this app's closure and deletion rules | Released 2026; manifest requires `laravel-rust` 0.2. Ineligible. |
| [`laravel-tenancy-rs` 0.8.0](https://crates.io/crates/laravel-tenancy-rs) | Not met: database-per-tenant bootstrapping, not team membership rules | Supports 0.7 but solves none of this issue; more than 20% remains. |

Share of work that we must write: 100% of the issue-specific rules, because no candidate implements account deletion team rules; the framework and existing application actions supply transactions, locking, closure services and leave semantics. **Decision: build the feature with the installed framework and existing application actions. Add no package. Framework version check: installed 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`).**

## Backend tasks

- [ ] `src/actions/account_deletion.rs`:
  - Add `#[derive(Debug, thiserror::Error)] #[error("the user is the only owner of a team with other members")] pub struct OnlyOwnerOfTeam(pub u64);` (the field is the blocked team ID).
  - Add a `"delete teams"` step as the **first** entry of `ClosureSteps::default()`, before `"delete tokens"`. Use `laravel::resolve::<TeamClosureSteps>().await?` inside the step so `app.swap(TeamClosureSteps(...))` in tests controls the team closure steps.
  - Implement the team rules inside that step, inside the account deletion transaction:
    1. Load the user's `team_user` rows joined with `teams`, ordered by `teams.id`. For each team, lock the `teams` row with `lock_for_update` before reading its counts; if the membership disappeared, skip the team. Count members (`team_user` rows for the team) and owners (`role = 'owner'`).
    2. Before any write, check every non-personal team where the user is `owner`, the team has at least one other member, and the owner count is 1. If any exists, return `Err(OnlyOwnerOfTeam(team_id).into())`. The personal team is not checked for this rule.
    3. In ascending `teams.id`, process the teams to delete: every team with `personal = true`, and every team with exactly one member (the user). For each, call `actions::team_deletion::delete(team, team_steps.clone())` (a cloned `Inject<TeamClosureSteps>`; nested `db::transaction` is a savepoint inside the account transaction). Do not delete a team before its team closure steps succeed.
    4. Then, in ascending `teams.id`, leave every remaining team with `actions::team_members::remove(&team, &user).await?` (reload the user with `User::find_or_fail(context.user_id)` before the loop). This removes the membership, dispatches `MemberRemoved` and, when needed, updates `current_team_id`; the user is deleted later in the same transaction. Do not dispatch `MemberRemoved` for teams that are deleted and do not run team closure steps for teams that are only left.
  - Change the step loop in `delete` so a step error that `is::<OnlyOwnerOfTeam>()` returns unwrapped; every other step error is still wrapped as `ClosureFailed(name, error)`. Keep queueing `AccountDeleted` and `user.delete()` after all steps; keep the transaction around all writes.
- [ ] `src/http/handlers/account_deletions.rs`: import `OnlyOwnerOfTeam` and add a match arm before the `ClosureFailed` arm: on `Ok(())` continue as now; on `error.is::<OnlyOwnerOfTeam>()` return `Ok(redirect!(account_deletions::edit).with("status", lang::get!("You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.")))`; keep the existing `ClosureFailed` arm and its text for every closure failure. Do not change validation, sign-out, history clearing or the success redirect.
- [ ] Add no migration, model, route, middleware, rate-limit function, service registration or message code. `TeamClosureSteps` is already registered in `src/app.rs`; `ClosureSteps::default()` now contains the team step. Do not change `src/actions/team_deletion.rs`, `src/actions/team_members.rs` or `src/models/team.rs`.
- [ ] Do not add the new server text to `PAGE_TEXTS` in `src/lang.rs`; it is a `lang::get!` literal only. Add no language file in `lang/`.
- [ ] Tests:
  - Extend `tests/auth/account_deletions.rs` with the functional cases in the test plan. Use factory users and teams (`User::factory().create()` creates a personal team; `Team::factory().named(..).owner(&user).member(&user).create()`); read IDs from the models and never assume ID 1. Use `app.swap(TeamClosureSteps(...))` for the recorder and failing step, `event::fake()` for `MemberRemoved`, `mail::fake()` and `storage::fake("local")` as the existing account deletion tests do.
  - Extend `tests/translations.rs` with `the_only_owner_account_deletion_error_uses_the_language` (German user, sending the same POST, asserts the new server text is `[de] ...`). Existing account deletion tests stay valid; `users_can_delete_their_account` now also deletes the personal team, and `a_failed_closure_step_keeps_the_account` swaps `ClosureSteps` and still bypasses the default team step.

## Frontend tasks

None. The delete account page, its form, confirmation dialog and the `status` toast region already exist. This issue adds no page text, page prop, route or component. The browser test file is test work, not a new screen part.

## Contract

### Routes and request fields

No new route and no route or limit change. `POST /settings/delete-account` keeps its validation and behavior:

| Method and path | Handler | Middleware and limit | Result |
| --- | --- | --- | --- |
| `POST /settings/delete-account` | `account_deletions::destroy` | Existing signed-in, verified group: `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail`, plus `limits::account_deletions()` (6 per minute per signed-in user, bucket `account-deletion`) | Success: 302 to `/login` with session `status` "Your account has been deleted." in the request language, current device signed out. Only-owner block: 302 to `/settings/delete-account` with session `status` "You are the only owner of a team with other members. Add another owner or delete the team before you delete your account." in the request language, account and teams intact, user still signed in. Team or account closure failure: 302 to `/settings/delete-account` with session `status` "We couldn't delete your account. Please try again." in the request language, account intact. Wrong or missing `current_password`: unchanged field error. Over the limit: 429 with `Retry-After`. |

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `current_password` | string (`laravel::hash::Password`) | `required`, `current_password` | Existing "The current password field is required." or "The password is incorrect." under `current_password` |

No new request fields. Extra fields are ignored.

### Account closure step contract

| Item | Contract |
| --- | --- |
| Service | Existing `app::actions::account_deletion::ClosureSteps`, registered in `src/app.rs` as `ClosureSteps::default()`, injected with `Inject<ClosureSteps>`, swappable in tests. |
| Default order | `"delete teams"` → `"delete tokens"` → `"delete sessions"` → `"delete stored files"`. |
| Team step | Resolves `TeamClosureSteps` from the container (`laravel::resolve::<TeamClosureSteps>().await?`), so a test `app.swap(TeamClosureSteps(...))` changes the steps that run for each deleted team. |
| Team selection | All teams where the user has a `team_user` row, processed in ascending `teams.id`. Teams with `personal = true` and teams with no member other than the user are deleted; other teams are left. A `lock_for_update` lock on each `teams` row runs before member/owner counts are read. |
| Only-owner rule | If the user is `owner` of a non-personal team with at least one other member and is its only `owner`, the step returns `OnlyOwnerOfTeam(team_id)` before any write; the transaction rolls back and no team closure step runs. The personal team is deleted with the account even when it has other members (see Decisions). |
| Deleted teams | For each deleted team in ascending `teams.id`, `actions::team_deletion::delete` runs `TeamClosureSteps` in list order with `TeamClosureContext { team_id }`, then deletes the `teams` row; foreign keys cascade `team_user` and null `users.current_team_id`. |
| Left teams | For each remaining team in ascending `teams.id`, `actions::team_members::remove` deletes the user's `team_user` row, updates `current_team_id` if needed, and dispatches `MemberRemoved { team_id, user_id }` once. No team closure step runs for a left team and no `MemberRemoved` is dispatched for a deleted team. |
| Failure | A team closure step returning `Err` becomes `TeamClosureFailed`, then `ClosureFailed("delete teams", error)` in the account deletion action; the account transaction rolls back, later teams and later account steps do not run, no email is queued and the handler shows "We couldn't delete your account. Please try again.". `OnlyOwnerOfTeam` is propagated unwrapped and the handler shows the only-owner text. |

### Page props, message codes and text keys

- **Page props:** none new; `settings/DeleteAccount` keeps only shared props, `status` after a redirect and validation `errors`.
- **Message codes:** none new; no `src/http/codes.rs` change and no API route.
- **Page texts (`PAGE_TEXTS` and `t()`):** none new. Existing keys `Delete account`, `Permanently delete your account and all of its data.`, `This action cannot be undone. Your account and all of its data will be permanently deleted.`, `Current password` and `Cancel` stay unchanged.
- **Server texts (`lang::get!`; not in `PAGE_TEXTS`):**

| Key | English text | Change / use |
| --- | --- | --- |
| `You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.` | You are the only owner of a team with other members. Add another owner or delete the team before you delete your account. | new; only-owner blocked `status` set in `account_deletions::destroy` with `lang::get!` |
| `We couldn't delete your account. Please try again.` | We couldn't delete your account. Please try again. | existing; team closure failure and other closure failure `status` |
| `Your account has been deleted.` | Your account has been deleted. | existing; success `status` on `/login` |
| `The current password field is required.` | The current password field is required. | existing framework validation message |
| `The password is incorrect.` | The password is incorrect. | existing framework validation message |

### Roles and names the frontend and tester share

| Element | Role and name |
| --- | --- |
| Delete page | heading `Delete account`, control `Current password`, button `Delete account`, confirmation `alertdialog` `Delete account` |
| Error and status messages | region `Notifications` toast with the exact `status` text on `/settings/delete-account`; element with role `status` on `/login` after success |
| Team members page (used by the browser test to resolve the block) | row for the member's email with button `Make owner`, toast `The member's role has been changed.` |

## Test plan

Functional tests go in `tests/auth/account_deletions.rs` (already included by `tests/auth/main.rs`), except the translation test in `tests/translations.rs`. The browser test file is `e2e/delete-account-teams.spec.ts`, with its own isolated database and app server (`openIsolatedApp` pattern from `e2e/team-members.spec.ts`, `createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `dropDatabase`, `migrate --force`, `startAppServer` with `QUEUE_CONNECTION=sync`, `createAccount`, SQL fixtures, `dropDatabase` in `finally`). This keeps the two account-deletion attempts and registrations off the shared server's limits. Use `User::factory()` and `Team::factory()` in functional tests; never assume ID 1.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/auth/account_deletions.rs`: `adding_an_owner_unblocks_account_deletion` — Ada with personal team and `Acme` (`Ada owner`, `Grace member`), log in; `PATCH /teams/{acme}/members/{grace}` with `role=owner` as Ada returns 302 with `The member's role has been changed.`; `POST /settings/delete-account` with `Secret123` returns 302 to `/login` with `Your account has been deleted.`; assert Ada gone, Ada's personal team gone, `Acme` exists, Ada's `team_user` row gone, Grace's role is `owner`, Grace's membership and `current_team_id` unchanged, one `AccountDeleted` queued. | `e2e/delete-account-teams.spec.ts` US1 step: after US1.3, open `/teams/{acme}/members`, click `Make owner` in Grace's row, assert toast and row shows `Owner`, return to `/settings/delete-account`, confirm deletion; assert `/login`, role `status` text, DB user/teams/memberships as in the functional case. | none |
| US1.2 | `tests/auth/account_deletions.rs`: `deleting_the_blocking_team_unblocks_account_deletion` — Ada with personal team and `Acme` (`Ada owner`, `Grace member`); `DELETE /teams/{acme}/settings` as Ada returns 302 with `The team has been deleted.`; then delete the account returns 302 to `/login` with `Your account has been deleted.`; assert Ada and personal team gone, `Acme` gone, Grace's membership gone, Grace's `current_team_id` `NULL`. | None: the browser covers the other resolution path (US1.1) in the shared US1 story; the delete-team route itself is covered by `e2e/team-settings.spec.ts`. | none |
| US1.3 | `tests/auth/account_deletions.rs`: `the_only_owner_of_a_team_with_other_members_cannot_delete_the_account` — Ada has personal team, `Acme` (`Ada owner`, `Grace member`), `Beta` (`Grace owner`, `Ada member`), a session row, a token row, stored avatar; swap `TeamClosureSteps` with a recorder; `mail::fake()`; log in; `POST /settings/delete-account` with `Secret123` returns 302 to route `account_deletions::edit` with session `status` `You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.`; assert authenticated as Ada, recorder empty, Ada row and password still sign in, personal team/`Acme`/`Beta`, all memberships, session, token and avatar unchanged; no mail. | `e2e/delete-account-teams.spec.ts` US1 step: on `/settings/delete-account` fill `Current password`, open dialog and confirm; assert URL stays `/settings/delete-account`, region `Notifications` shows the exact text, `/dashboard` still works, and SQL rows for Ada, personal team, `Acme`, `Beta` and their memberships are unchanged. | none |
| US2.1 | `tests/auth/account_deletions.rs`: `deleting_the_account_deletes_teams_with_no_other_members_and_runs_closure_steps` — Ada with personal team and sole-member `Acme`; swap `TeamClosureSteps` with two recording steps; `POST /settings/delete-account` with `Secret123` -> 302 `/login` with `Your account has been deleted.`; assert Ada gone, personal team and `Acme` gone, their `team_user` rows gone, recorder equals `[("first", personal), ("second", personal), ("first", acme), ("second", acme)]` (ascending team ID), one `AccountDeleted` queued, another user's data unchanged. | `e2e/delete-account-teams.spec.ts` US2 step (after US1.1 resolves and deletes the account): assert in SQL that Ada's user row, personal team and sole-member team `Solo` are gone, `Acme` and `Beta` remain, and Ada has no `team_user` rows. Default team closure steps are empty, so recording them is functional-only. | none |
| US2.2 | `tests/auth/account_deletions.rs`: `deleting_the_account_leaves_other_teams` — Ada with personal team, `Acme` (`Ada owner`, `Grace owner`, `Bea member`) and `Beta` (`Grace owner`, `Ada member`), Grace's `current_team_id = Acme`; `event::fake()`, `TeamClosureSteps` recorder; delete account -> 302 `/login` with `Your account has been deleted.`; assert personal team gone, `Acme` and `Beta` remain, Ada memberships gone, Grace/Bea memberships and Grace `current_team_id` unchanged, recorder only for personal team, exactly two `MemberRemoved` events with the two team IDs and Ada's user ID, none for the personal team. | `e2e/delete-account-teams.spec.ts` US2 step: assert in SQL that `Beta` (Grace `owner`, Ada was `member`) remains with Grace's membership and Ada's membership gone; Grace's `current_team_id` unchanged. | none |
| US2.3 | `tests/auth/account_deletions.rs`: `personal_team_is_deleted_when_it_has_other_members` — Ada's personal team has a `Grace member` `team_user` row, Grace's `current_team_id` is Ada's personal team; swap `TeamClosureSteps` recorder; delete account -> 302 `/login` with `Your account has been deleted.`; assert personal team gone, both its membership rows gone, Grace `current_team_id` `NULL`, Grace's `GET /dashboard` redirects to her own personal team, recorder ran once for Ada's personal team. | None: the fixture needs another member on a personal team; the functional test covers the rule and the browser US2 step covers personal-team deletion. | none |
| US2.4 | `tests/auth/account_deletions.rs`: `a_failed_team_closure_step_keeps_the_account` — Ada with personal team and sole-member `Acme`, session, token, stored avatar; `TeamClosureSteps(vec![("first", recording ok), ("second", recording error), ("third", recording ok)])`; delete account -> 302 to route `account_deletions::edit` with session `status` `We couldn't delete your account. Please try again.`; assert recorder equals `[("first", personal), ("second", personal)]`, Ada/personal team/`Acme`/memberships/session/token/avatar stay, Ada still signed in, no mail. | None: a failing step is produced only by swapping `TeamClosureSteps` in the container; the error toast and intact account are covered functionally, and the `Notifications` toast region is covered in US1.3. | none |
| Translation | `tests/translations.rs`: `the_only_owner_account_deletion_error_uses_the_language` — German user with `Secret123`, personal team and `Acme` (`owner` user, `Grace member`); POST `/settings/delete-account` with `Secret123` and `Accept-Language: en` returns 302 to `account_deletions::edit` with session `status` `[de] You are the only owner of a team with other members. Add another owner or delete the team before you delete your account.`; existing `the_delete_account_page_and_its_errors_use_the_language` stays green. | None: the browser runs in English. | none |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build`, and `npm run test:e2e` with PostgreSQL and Mailpit. The new browser test file must not use the shared Playwright database.

## Out of scope

- Billing closure steps or any billing, subscription, API key or webhook data (#25 and later). `TeamClosureSteps` stays empty by default.
- Changing `TeamPolicy`, team settings deletion behavior, member role/removal behavior (#40), invitations (#39), team creation limits or the team switcher.
- New routes, API endpoints, message codes, page props, page texts, frontend components, shadcn/ui parts, packages, migrations or language files.
- Changing the existing account deletion email, its subject, body or notification preference behavior.
- Concurrency beyond locking each team row before reading its membership and owner counts; no new retry or deadlock policy.
- Notifying other team members (email, Inertia notification or toast) when a team is deleted or a membership is removed by account deletion.

## Decisions

The owner answered all open questions with the recommended answers.

1. **Only-owner error.** Show the status toast text "You are the only owner of a team with other members. Add another owner or delete the team before you delete your account." on `/settings/delete-account`, naming no team. It uses the same `status` toast as other account deletion failures.
2. **Personal team with other members.** Always delete the personal team with the account, as the first scope bullet says. Other members lose their membership and fall back to their own personal team when `users.current_team_id` becomes `NULL`.
3. **`MemberRemoved` events when the account leaves teams.** Dispatch one `MemberRemoved` per left team by reusing `actions::team_members::remove`, with no event for deleted teams and none when the delete is refused.

## Open questions

None.
