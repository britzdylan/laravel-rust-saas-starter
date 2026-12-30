# #40 Let a team manage its members

## Goal

A team member can open a members page to see who is in the team. An owner can make a member an owner, make an owner a member, remove a member, and a member can leave. A team always keeps at least one owner, and a removed member loses access to the team at once and falls back to their personal team.

Depends on #36, #37, #38 and #39 (all in `master`): `Team`, `TeamMembership`, `TeamRole`, `TeamPolicy::view`, `TeamPolicy::manage_members`, `Team::role_of`, `User::current_team`, `users.current_team_id`, the `team::member` middleware, the shared `current_team`, `teams` and `team_permissions` props, `TeamSwitcher`, `AppLayout`, `Button`, `FieldError`, `events/auth.rs` and `tests/unit/team_policy.rs`.

## User stories

### US1: As a team member, I can open the members page and see the members of the team

- Good cases:
  - US1.1: Ada, `owner` of `Acme`, with Grace `member` of `Acme`, opens `GET /teams/{acme}/members`. Result: HTTP 200, Inertia page `teams/Members`, head title `Members · APP_NAME`, the `AppLayout` heading `Members`, and a list with Ada Lovelace (`Owner`) and Grace Hopper (`Member`), each row showing the member's full name, email address and role label. The page prop `members` is `[{ "id": <ada id>, "first_name": "Ada", "last_name": "Lovelace", "email": "<ada email>", "role": "owner" }, { "id": <grace id>, "first_name": "Grace", "last_name": "Hopper", "email": "<grace email>", "role": "member" }]` in the order of the contract. The owner sees a page button `Leave team`, a `Make member` button in Ada's row, a `Make owner` button and a `Remove` button in Grace's row, and no `Remove` button in Ada's own row.
  - US1.2: Grace, a `member` of `Acme`, opens `GET /teams/{acme}/members`. Result: HTTP 200, the same page and the same `members` prop as US1.1. Grace sees no `Make owner`, `Make member` or `Remove` button, and she sees the `Leave team` button. Her shared `team_permissions.manage_members` is `false`.
  - US1.3: Ada opens the team menu on an `AppLayout` page with `Acme` as current team. Result: the menu has a menuitem `Members` between the separator and `Team settings` (or before `Create team` when `team_permissions.update` is `false`), and it links to `/teams/{acme}/members`. Grace's menu on `Acme` also has `Members` and no `Team settings`.
- Bad cases:
  - US1.4: A signed-in user who is not a member of `Acme` opens `GET /teams/{acme}/members`. Result: HTTP 404 with the Inertia `Error` page `Not Found`; no member data of `Acme` is in the response. The same result holds for `/teams/999999999/members` and `/teams/abc/members`.
  - US1.5: A guest opens `GET /teams/{acme}/members`. Result: HTTP 302 to `/login`. A signed-in user with an unverified email opens it. Result: HTTP 302 to `/verify-email`. No member page is rendered.

### US2: As a team owner, I can change a member's role

- Good cases:
  - US2.1: Ada, `owner` of `Acme`, sends `PATCH /teams/{acme}/members/{grace}` with `role=owner` from the members page. Result: HTTP 302 to `/teams/{acme}/members` with status `The member's role has been changed.`; the browser shows the toast `The member's role has been changed.`; the `team_user` row for Grace and `Acme` has `role = "owner"`; the page now shows `Owner` and a `Make member` button in Grace's row. Grace's next request to `/teams/{acme}/dashboard` has `current_team.role = "owner"` and `team_permissions.manage_members = true`. No `MemberRemoved` event is dispatched.
  - US2.2: Ada, `owner` of `Acme`, with Grace also `owner`, sends `PATCH /teams/{acme}/members/{grace}` with `role=member`. Result: HTTP 302 to `/teams/{acme}/members` with status `The member's role has been changed.`; the `team_user` row has `role = "member"`; Grace's next request to `/teams/{acme}/dashboard` has `current_team.role = "member"` and `team_permissions.manage_members = false`; no `MemberRemoved` event is dispatched.
  - US2.3: Ada sends `PATCH /teams/{acme}/members/{grace}` with `role=member` when Grace is already a `member`. Result: HTTP 302 to `/teams/{acme}/members` with status `The member's role has been changed.`; the membership stays `member`; no event is dispatched.
- Bad cases:
  - US2.4: Ada sends `PATCH /teams/{acme}/members/{grace}` with `role=admin` or with no `role`. Result: for `role=admin`, HTTP 302 back to `/teams/{acme}/members` with `errors.role` `The selected role is invalid.`; for no `role`, the same redirect with `errors.role` `The role field is required.`. The page shows the error text once above the members list as an alert. Grace's role does not change and no event is dispatched.
  - US2.5: Grace, a `member` of `Acme`, sends `PATCH /teams/{acme}/members/{ada}` or `PATCH /teams/{acme}/members/{grace}` with `role=owner`. Result: HTTP 403 with the Inertia `Error` page `Forbidden`; no role changes and no event is dispatched. A signed-in user who is not a member of `Acme` sends the same request. Result: HTTP 404 `Not Found`. A guest gets HTTP 302 to `/login`; a signed-in user with an unverified email gets HTTP 302 to `/verify-email`. In each case no role changes.
  - US2.6: Ada sends `PATCH /teams/{acme}/members/{user}` with a valid role for a user who is not a member of `Acme` (for example a user of another team), an unknown user ID, or a non-numeric ID. Result: HTTP 404 with the Inertia `Error` page `Not Found`; `Acme` membership is unchanged and no event is dispatched.

### US3: As a team owner, I can remove a member, and the removed member loses access at once

- Good cases:
  - US3.1: Grace, a `member` of `Acme`, has `users.current_team_id = {acme}`. Ada, `owner` of `Acme`, sends `DELETE /teams/{acme}/members/{grace}` from the members page. Result: HTTP 302 to `/teams/{acme}/members` with status `The member has been removed.`; the browser shows the toast `The member has been removed.`; the row for Grace is gone; `team_user` has no row for Grace and `Acme`; `users.current_team_id` for Grace is now the ID of her personal team; exactly one `MemberRemoved` event with `team_id = {acme}` and `user_id = {grace}` is dispatched. Grace's next request to `/teams/{acme}/dashboard` or `/teams/{acme}/members` gets HTTP 404 `Not Found`; her `GET /dashboard` gets HTTP 302 to her personal team dashboard, which shows `Hello, Grace`; the `teams` prop no longer contains `Acme`.
  - US3.2: Another member of `Acme`, with `users.current_team_id` set to a team other than `Acme` (for example their personal team), is removed by Ada. Result: the same HTTP 302 and status as US3.1; their membership is gone; their `users.current_team_id` stays at their previous team ID; one `MemberRemoved` event is dispatched.
  - US3.3: Ada, `owner` of `Acme`, with Grace also `owner`, sends `DELETE /teams/{acme}/members/{grace}`. Result: HTTP 302 to `/teams/{acme}/members` with status `The member has been removed.`; Grace's owner membership is gone, Ada is still an `owner`, and one `MemberRemoved` event is dispatched. Grace's next request to `/teams/{acme}/dashboard` gets HTTP 404.
- Bad cases:
  - US3.4: Grace, a `member` of `Acme`, sends `DELETE /teams/{acme}/members/{ada}` or `DELETE /teams/{acme}/members/{grace}`. Result: HTTP 403 with the Inertia `Error` page `Forbidden`; the memberships are unchanged and no event is dispatched. A signed-in user who is not a member of `Acme` sends either request. Result: HTTP 404 `Not Found`. A guest gets HTTP 302 to `/login`; a signed-in user with an unverified email gets HTTP 302 to `/verify-email`. In each case no membership changes.
  - US3.5: Ada sends `DELETE /teams/{acme}/members/{user}` for a user who is not a member of `Acme`, an unknown user ID, or a non-numeric ID. Result: HTTP 404 with the Inertia `Error` page `Not Found`; no membership changes and no event is dispatched.

### US4: As a team member, I can leave a team

- Good cases:
  - US4.1: Grace, a `member` of `Acme` with `users.current_team_id = {acme}`, sends `DELETE /teams/{acme}/membership` from the members page. Result: HTTP 302 to `/dashboard` with status `You left the team.`; the browser follows to Grace's personal team dashboard with the toast `You left the team.`; `team_user` has no row for Grace and `Acme`; `users.current_team_id` for Grace is her personal team ID; exactly one `MemberRemoved` event with `team_id = {acme}` and `user_id = {grace}` is dispatched; Grace's next request to `/teams/{acme}/dashboard` or `/teams/{acme}/members` gets HTTP 404 `Not Found`; her `teams` prop no longer contains `Acme`.
  - US4.2: Ada, one of two `owners` of `Acme` (with Grace also `owner`), sends `DELETE /teams/{acme}/membership`. Result: HTTP 302 to `/dashboard` with status `You left the team.`; Ada's membership is gone; Grace is still an `owner` of `Acme`; `users.current_team_id` for Ada is her personal team ID; one `MemberRemoved` event with `team_id = {acme}` and `user_id = {ada}` is dispatched; Ada's next request to `/teams/{acme}/dashboard` gets HTTP 404.
  - US4.3: A removed member whose `users.current_team_id` was a team other than `Acme` (for example their personal team) leaves `Acme`. Result: HTTP 302 to `/dashboard` with status `You left the team.`; their membership is gone; `users.current_team_id` stays at their previous team ID; one `MemberRemoved` event is dispatched.
- Bad cases:
  - US4.4: A signed-in user who is not a member of `Acme` sends `DELETE /teams/{acme}/membership`. Result: HTTP 404 with the Inertia `Error` page `Not Found`; no membership changes and no event is dispatched. A guest gets HTTP 302 to `/login`; a signed-in user with an unverified email gets HTTP 302 to `/verify-email`. In each case no membership changes.

### US5: As the last owner, I cannot leave, be removed or become a member

- Bad cases:
  - US5.1: Ada is the only `owner` (and only member) of `Acme` and sends `PATCH /teams/{acme}/members/{ada}` with `role=member`. Result: HTTP 302 to `/teams/{acme}/members` with status `The last owner cannot become a member.`; the browser shows that toast; Ada's role in `team_user` stays `owner`; no event is dispatched. In the browser, clicking the `Make member` button in Ada's row shows that toast and keeps the row `Owner`.
  - US5.2: Ada is the only `owner` of `Acme` and sends `DELETE /teams/{acme}/members/{ada}`. Result: HTTP 302 to `/teams/{acme}/members` with status `The last owner cannot be removed.`; Ada's membership stays `owner`; no event is dispatched.
  - US5.3: Ada is the only `owner` of `Acme` and sends `DELETE /teams/{acme}/membership`. Result: HTTP 302 to `/teams/{acme}/members` with status `The last owner cannot leave the team.`; the browser shows that toast when Ada clicks `Leave team`; Ada's membership stays `owner`; `users.current_team_id` stays `{acme}`; no event is dispatched.
  - US5.4: Ada is the only `owner` of `Acme` with Grace a `member`, and Ada sends `PATCH /teams/{acme}/members/{grace}` with `role=member`; Grace's role stays `member`. Ada then sends `DELETE /teams/{acme}/members/{grace}`. Result: Grace is removed as in US3.1; Ada stays the only `owner`; a new `Acme` always has at least one `owner`.

## Packages

### Requirements and search

1. List a team's memberships with each member's name, email and role, visible to any member of the team.
2. Let owners change a role and remove a member, and let any member leave, all guarded by policy and team membership.
3. Enforce the last-owner invariant in a transaction, so a team cannot lose its last owner.
4. On removal or leave, end access at once, fall the member's current team back to their personal team, and dispatch `MemberRemoved`.
5. Add a members page with the existing `AppLayout`, `Button` and form patterns, plus a `Members` link in `TeamSwitcher`.

Looked in the installed Laravel for Rust 0.7.0 docs (`models.md`, `model-relationships.md` `update_join_row`/`detach`, `queries.md` locking, `database.md` transactions, `authorization.md`, `validation.md`, `events.md`, `routing.md`, `inertia.md`, `testing.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/models/team.rs`, `src/models/user.rs`, `src/http/handlers/`, `src/events/`, `src/http/middleware/team.rs`, `resources/js/components/` and `resources/js/components/ui/`. Searched crates.io with `cargo search 'laravel-rust team'`, `cargo search 'laravel-rust membership'` and `cargo search 'team member management'`, and read manifests with `cargo info --verbose`. Searched npm with `npm search 'team members react'`; no relevant frontend package and no missing shadcn/ui part: `Button`, `FieldError`, `AppLayout`, `Form` and the list styling already exist, so no new shadcn/ui part or npm package is needed.

| Candidate | Requirements 1–5 | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Met as building blocks: policies, route model binding, transactions, row locks, join-row update/detach, events, validation, Inertia, shared props. The application writes the handlers, event, page and routes. | Already installed. About 100% of the issue-specific work remains. |
| Application code and shadcn/ui | Partly: `Team`, `TeamMembership`, `TeamRole`, `TeamPolicy::manage_members`, `team_user`, `team::member`, `User::current_team`, `TeamSwitcher`, `AppLayout`, `Button`, `FieldError` and `events/auth.rs` exist; the members page, handlers, leave route and `MemberRemoved` event do not. | Build on these parts; the existing parts save well over 80% of the work. |
| [`teams-for-rust-laravel` 0.2.0](https://crates.io/crates/teams-for-rust-laravel) | Partly: teams, members, roles and invites with its own schema, routes and UI, not this app's `Team`/`TeamMembership`/`TeamPolicy`, last-owner rule or Inertia page. | MIT, released 2026-12-18, but requires `laravel-rust` 0.4, not 0.7. Ineligible; more than 20% remains. |
| [`laravel-rust-organization` 0.7.1](https://crates.io/crates/laravel-rust-organization) | Partly: organization-first teams, invitations and RBAC, not this app's model, handlers or page. | MIT, released 2026-12-23, but requires `laravel-rust` 0.5, not 0.7. Ineligible; more than 20% remains. |
| [`laravel-organization` 0.6.1](https://crates.io/crates/laravel-organization) | Partly: organizations, projects, members and roles with its own tenant schema; not this app's `Team`, policies, routes or Inertia page. | MIT, released 2026-12-23, supports `laravel-rust` =0.7.0, but brings its own schema and leaves more than 20% of this issue. Ineligible. |
| [`laravel-tenanted` 0.8.0](https://crates.io/crates/laravel-tenanted) | Not met: database-per-tenant installation, not team memberships, role changes, leave or a page. | MIT, released 2026-12-27, needs `laravel-rust` ^0.7, but solves none of the member page or policy work. More than 20% remains. Ineligible. |

**Decision:** Build on the installed framework and existing application components. Add no Cargo or npm package and no new shadcn/ui part. Framework version check: `node .agents/skills/checking-framework-version/scripts/check.mjs` gives `RESULT: up-to-date` for installed `laravel-rust` 0.7.0.

## Backend tasks

- [ ] Add `src/events/teams.rs` (and `pub mod teams;` in `src/events/mod.rs`) with `#[derive(Event, Clone, Debug)] pub struct MemberRemoved { pub team_id: u64, pub user_id: u64 }`. Do not add a listener in this issue.
- [ ] Add `src/actions/team_members.rs` (and `pub mod team_members;` in `src/actions/mod.rs`) with a shared removal action `pub async fn remove(team: &Team, member: &User) -> laravel::Result<()>`: delete the `team_user` row for `team` and `member`; if `member.current_team_id == Some(team.id)`, set the member's `current_team_id` to the ID of their personal team (the user's team with `personal = true`, ordered by `teams.id`, first), or `NULL` when no personal team exists; if the member's current team is another team, leave it unchanged. Dispatch `MemberRemoved { team_id: team.id, user_id: member.id }` inside the enclosing transaction. Call it only after the caller has locked the team row and checked the last-owner rule.
- [ ] Add `src/http/handlers/team_members.rs` (and `pub mod team_members;` in `src/http/handlers/mod.rs`):
  - `index(Authenticated(user): Authenticated<User>, team: Team)`: authorize `TeamPolicy::view`; set head title `lang::get!("Members")`; query `team_user` joined with `users` for the team, selecting `users.id`, `users.first_name`, `users.last_name`, `users.email` and `team_user.role`, ordered by `users.first_name`, then `users.last_name`, then `users.id`; render `teams/Members` with `members` as JSON `[{ "id", "first_name", "last_name", "email", "role" }]`.
  - `#[laravel::input] #[validate(authorize(TeamPolicy::manage_members, route("team")))] pub struct ChangeRole { #[validate(required, one_of([TeamRole::Owner, TeamRole::Member]))] pub role: TeamRole }`. Extra fields are ignored.
  - `update(team: Team, member: User, Valid(form): Valid<ChangeRole>) -> laravel::Result<Redirect>`: in one `db::transaction`, lock the `Team` row (`lock_for_update`), read the target's role with `team.role_of(&member).await?.or_abort(404)?`; if the target is `owner`, the requested role is `member`, and the team has one owner or fewer, change nothing and return the redirect to `team_members::index` with status `lang::get!("The last owner cannot become a member.")`; otherwise update the join row role with `team.users().update_join_row(&member, joined!(TeamMembership { role })).await?` (a same-role request is a no-op), dispatch no event, and return `redirect!(team_members::index, &team).with("status", lang::get!("The member's role has been changed."))`. A missing target membership returns 404 after the team lock.
  - `destroy(Authenticated(user): Authenticated<User>, team: Team, member: User) -> laravel::Result<Redirect>`: authorize `TeamPolicy::manage_members`; in one `db::transaction`, lock the `Team` row, read the target's role with `team.role_of(&member).await?.or_abort(404)?`; if the target is the last `owner` (one owner or fewer), change nothing and return `redirect!(team_members::index, &team).with("status", lang::get!("The last owner cannot be removed."))`; otherwise call `actions::team_members::remove(&team, &member).await?` and return `redirect!(team_members::index, &team).with("status", lang::get!("The member has been removed."))`. Read no body. The route may target the acting owner when another owner remains; the last-owner check still applies.
- [ ] Add `src/http/handlers/team_memberships.rs` (and `pub mod team_memberships;` in `src/http/handlers/mod.rs`) with `destroy(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Redirect>`: in one `db::transaction`, lock the `Team` row, read the actor's role with `team.role_of(&user).await?.or_abort(404)?`; if the actor is the last `owner` (one owner or fewer), change nothing and return `redirect!(team_members::index, &team).with("status", lang::get!("The last owner cannot leave the team."))`; otherwise call `actions::team_members::remove(&team, &user).await?` and return `Redirect::to("/dashboard").with("status", lang::get!("You left the team."))`. Read no body. The existing `dashboard::show` keeps the flashed status and sends the user to their personal team.
- [ ] Count owners inside the same transaction after locking the team row (`team_user` rows of the team with `role = owner`). Do not rely on a count read before the lock. Keep `TeamPolicy` unchanged (`view` for any member; `manage_members` for owners only, 403 for a member and 404 for a non-member).
- [ ] In `src/routes/web.rs`, inside the existing `team::member` nested group in the `RequireVerifiedEmail` group, add `route.get("/teams/{team}/members", team_members::index);`, `route.patch("/teams/{team}/members/{user}", team_members::update);`, `route.delete("/teams/{team}/members/{user}", team_members::destroy);` and `route.delete("/teams/{team}/membership", team_memberships::destroy);`. Keep all existing routes and middleware; add no rate limit, no API route and no route outside these groups. Import `team_members` and `team_memberships` in the handler import list.
- [ ] In `src/lang.rs`, add to `PAGE_TEXTS` in alphabetical order: `Leave team`, `Make member`, `Make owner`, `Member`, `Members`, `Owner`, `Remove`. Keep the new server texts (`The member's role has been changed.`, `The member has been removed.`, `You left the team.`, `The last owner cannot become a member.`, `The last owner cannot be removed.`, `The last owner cannot leave the team.`) as literal `lang::get!` calls only and do not add them to `PAGE_TEXTS`.
- [ ] No migration, no new model, no config or `.env.example` change, no new message code, no API route, no new rate limit, no mail or notification, and no language file. Do not change `TeamPolicy`, `handle_inertia_requests.rs`, `TeamSwitcher` data, or existing invitation/team settings handlers.

## Frontend tasks

- [ ] `resources/js/components/TeamSwitcher.tsx`: add a menuitem link `t('Members')` with `href={`/teams/${current_team.id}/members`}` for the current team for every member, placed after the `DropdownMenuSeparator` and before the optional `Team settings` item; close the mobile sidebar on click (`setOpenMobile(false)`), the same as the other link items. Keep the existing items and order otherwise.
- [ ] Add `resources/js/pages/teams/Members.tsx` for the `teams/Members` page:
  - Props `{ members: { id: number; first_name: string; last_name: string; email: string; role: 'owner' | 'member' }[] }`. Read `current_team`, `team_permissions` and `auth.user` from `usePage<SharedProps>().props`, and `t` from `useTranslation()`. Return `null` when `current_team` or `auth.user` is missing.
  - Render `AppLayout` with `title={t('Members')}`. Show a list (`ul`/`li`) with one row per `members` entry in the order given. Each row shows the member's full name (`first_name` and `last_name`), email address and role label (`t('Owner')` or `t('Member')`).
  - If `team_permissions.manage_members` is `true`, each row includes an Inertia `<Form action={`/teams/${current_team.id}/members/${member.id}`} method="patch">` with a hidden input `name="role"` holding `member` when the member is `owner` and `owner` when the member is `member`, and a `Button type="submit" disabled={processing}` labelled `t('Make member')` or `t('Make owner')` respectively. Each row except the signed-in user's own row (`member.id !== auth.user.id`) also includes an Inertia `<Form action={`/teams/${current_team.id}/members/${member.id}`} method="delete">` with a button labelled `t('Remove')`. Non-owner viewers get no role or remove forms.
  - Every viewer gets a page-level Inertia `<Form action={`/teams/${current_team.id}/membership`} method="delete">` with a button labelled `t('Leave team')` (shown for owners too; the server enforces the last-owner rule).
  - Read the page validation error `errors.role` (from `usePage` props) and, when present, render it once above the list with `FieldError` (role `alert`) so the server's text is visible. Use no confirmation dialog for remove or leave. Use only the existing `Button`, `FieldError`, `Form`, `AppLayout` and Tailwind tokens; every visible text and attribute goes through `t()`.
- [ ] No new shadcn/ui part, no new component outside `TeamSwitcher.tsx` and `teams/Members.tsx`, and no change to `resources/js/types/index.ts`, `AppLayout.tsx`, `SettingsLayout.tsx` or `teams/Settings.tsx`. Check `/teams/{team}/members` at 375 px and 1280 px, in light and dark, and with the keyboard only; run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

All routes below are inside the existing signed-in, verified group: `Authenticate`, `limits::signed_in()` (120/minute per user), `RequireVerifiedEmail`, and the nested `team::member` group (a non-member, an unknown team ID or a non-numeric team ID gets 404 before the handler). No route returns JSON; there is no API route and no new message code.

| Method and path | Handler | Result |
| --- | --- | --- |
| `GET /teams/{team}/members` | `team_members::index` | Any member: 200, Inertia `teams/Members`, head title `Members`, own prop `members`. Non-member/unknown/non-numeric team: 404 `Error`/`Not Found`. Guest: 302 `/login`. Unverified: 302 `/verify-email`. |
| `PATCH /teams/{team}/members/{user}` | `team_members::update` | Owner with valid `role`: 302 to `/teams/{team}/members` with status `The member's role has been changed.`; changes the target's role; no event. Owner, missing/invalid `role`: 302 back to `/teams/{team}/members` with `errors.role` (`The role field is required.` or `The selected role is invalid.`); no write. Owner, last owner to `member`: 302 to `/teams/{team}/members` with status `The last owner cannot become a member.`; no write. Target not a member of the team, unknown user ID or non-numeric ID: 404. Member actor: 403 `Error`/`Forbidden`. Non-member actor: 404. Guest: 302 `/login`; unverified: 302 `/verify-email`. Reads body `role`; extra fields ignored. |
| `DELETE /teams/{team}/members/{user}` | `team_members::destroy` | Owner, target member not the last owner (including another owner when an owner remains): 302 to `/teams/{team}/members` with status `The member has been removed.`; deletes the membership, sets the removed member's current team to their personal team when it was this team, dispatches `MemberRemoved`. Owner, target is the last owner: 302 to `/teams/{team}/members` with status `The last owner cannot be removed.`; no write/event. Target not a member, unknown user ID or non-numeric ID: 404. Member actor: 403 `Error`/`Forbidden`. Non-member actor: 404. Guest/unverified redirects. Reads no body. |
| `DELETE /teams/{team}/membership` | `team_memberships::destroy` | Any member who is not the last owner (member or owner): 302 to `/dashboard` with status `You left the team.`; deletes the acting membership, sets their current team to their personal team when it was this team, dispatches `MemberRemoved`. Last owner: 302 to `/teams/{team}/members` with status `The last owner cannot leave the team.`; no write/event. Non-member/unknown/non-numeric team: 404. Guest: 302 `/login`; unverified: 302 `/verify-email`. Reads no body. |

### Request fields and validation rules

| Route input | Field | Type | Rules | Error |
| --- | --- | --- | --- | --- |
| `PATCH /teams/{team}/members/{user}` (`ChangeRole`) | `role` | `TeamRole` (`owner` or `member`) | `required`, `one_of([TeamRole::Owner, TeamRole::Member])`; authorization runs before validation via `TeamPolicy::manage_members` for the route team | Under `role`: `The role field is required.` or `The selected role is invalid.` |

`DELETE /teams/{team}/members/{user}` and `DELETE /teams/{team}/membership` read no body. Extra fields on `PATCH` are ignored and change nothing.

### Data model, actions and event

| Item | Contract |
| --- | --- |
| Schema | No migration and no model change. Use the existing `team_user` table (`team_id`, `user_id`, `role` enumeration `owner`/`member`, unique `(team_id, user_id)`) and `users.current_team_id`. |
| Last-owner invariant | Inside one transaction with the `Team` row locked, count the `team_user` rows of the team with `role = owner`. A change that would leave no owner (demoting the last owner to `member`, removing the last owner, or the last owner leaving) is refused and writes nothing. With two or more owners, an owner may be demoted, removed or leave. |
| Removal | `team_members::destroy` and `team_memberships::destroy` delete the `team_user` row and dispatch `MemberRemoved` inside the transaction (so listeners run after commit). If the removed member's `users.current_team_id` equals the team's ID, set it to the member's personal team ID (`teams` joined with `team_user` where `personal = true`, ordered by `teams.id`, first), or `NULL` when they have no personal team; otherwise keep their current team unchanged. |
| Event | `app::events::teams::MemberRemoved { team_id: u64, user_id: u64 }`, `#[derive(Event, Clone, Debug)]`. Dispatched once on each successful remove and leave. Not dispatched on role changes or refused last-owner requests. No listener in this issue. |
| Access after removal | The removed membership gives 404 on the next request to any `/teams/{removed team}/...` route through the existing `team::member` middleware; `/dashboard` redirects to the personal team through `User::current_team`. |

### Page props

| Page | Prop | Shape | Value |
| --- | --- | --- | --- |
| `teams/Members` | `members` | `[{ "id": number, "first_name": string, "last_name": string, "email": string, "role": "owner" \| "member" }]` | All memberships of the team, ordered by `users.first_name`, then `users.last_name`, then `users.id`. No other own prop. |

`teams/Members` also receives the existing shared props `current_team`, `teams`, `team_permissions` and `auth.user` (with the user ID and name). `teams/Settings` keeps its existing `invitations` prop. No shared prop changes shape.

### Message codes

No new or changed code in `src/http/codes.rs`. The routes return Inertia pages, redirects or the existing Inertia `Error` page with status `403` (`Forbidden`) or `404` (`Not Found`). No envelope or API change.

### Text keys

Each key is its English text. Page texts use `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`; server texts use `lang::get!` and framework validation messages and must not be in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Use |
| --- | --- | --- |
| `Leave team` | Leave team | new; members page leave button |
| `Make member` | Make member | new; owner role button for an owner row |
| `Make owner` | Make owner | new; owner role button for a member row |
| `Member` | Member | new; role label for a member |
| `Members` | Members | new; page head title/title and team menu item |
| `Owner` | Owner | new; role label for an owner |
| `Remove` | Remove | new; owner remove button for another member |

#### Server and validation texts (`lang::get!` and framework messages; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `The member's role has been changed.` | The member's role has been changed. | new; role change success `status` |
| `The member has been removed.` | The member has been removed. | new; remove success `status` |
| `You left the team.` | You left the team. | new; leave success `status` |
| `The last owner cannot become a member.` | The last owner cannot become a member. | new; last-owner demotion `status` |
| `The last owner cannot be removed.` | The last owner cannot be removed. | new; last-owner removal `status` |
| `The last owner cannot leave the team.` | The last owner cannot leave the team. | new; last-owner leave `status` |
| `The role field is required.` | The role field is required. | framework `required` message for `role` |
| `The selected role is invalid.` | The selected role is invalid. | framework `one_of` message (`The selected :attribute is invalid.`) for `role` |

No language file is added.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Team menu | menuitem `Members` linking to `/teams/{team id}/members`, between the separator and `Team settings` (before `Create team` when `Team settings` is absent) |
| Members page | `AppLayout` heading `Members`; one list item (`li`) per member containing the full name, email and role label `Owner` or `Member` |
| Owner row controls | within the member's `li`: button `Make member` for an owner row, button `Make owner` for a member row, and button `Remove` for every row except the signed-in user's own row |
| Leave control | page-level button `Leave team` for every viewer (server refuses the last owner) |
| Field error | error `role` rendered once above the list as a `FieldError` with role `alert` |
| Success and failure messages | region `Notifications` toast on `AppLayout` pages with the exact `status` text |
| Error pages | Inertia `Error` page with `404` and `Not Found`, or `403` and `Forbidden` |
| No confirmation dialog | `Remove` and `Leave team` submit directly without a dialog |

## Test plan

Add `tests/team_members.rs` for the functional tests and `e2e/team-members.spec.ts` for the browser tests. Extend `tests/translations.rs`; add `"role"` to `FIELDS` if the German test asserts a `role` validation message. Update the existing `e2e/team-settings.spec.ts` menu assertions and keyboard order to include the new `Members` item (`Members`, `Team settings`, `Create team` for an owner; `Members`, `Create team` for a member), and keep its other checks. No other existing test changes are expected. Use factory users and teams (`User::factory().create()`, `Team::factory().named(..).owner(&user).member(&user)`), real database writes and HTTP requests, and never assume ID 1. Use `event::fake()` for event assertions. Because `MemberRemoved` does not exist in the red phase, red tests must compile without naming its type: assert the event type name `app::events::teams::MemberRemoved` and the dispatch count through the event fake debug data (the debug text of the fake). In the green phase, assert typed `MemberRemoved` with `team_id` and `user_id` and `assert_dispatched_times`. Read `users.current_team_id` from the database after each request. The browser test file uses its own isolated database and app server (same pattern as `e2e/invitations.spec.ts`: `createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `dropDatabase`, `migrate --force`, `startAppServer` with `QUEUE_CONNECTION=sync`, `createAccount`, SQL fixtures for users/teams/memberships, and `dropDatabase` in `finally`). Its registrations stay off the shared server's 6/min limit.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/team_members.rs`: create Ada (`owner`) and Grace (`member`) of `Acme`; `GET /teams/{acme}/members` as Ada → 200 Inertia `teams/Members`, head title `Members · APP_NAME`, `members` equals the exact ordered JSON of both users with `id`, `first_name`, `last_name`, `email`, `role`, and no other own prop; `current_team` is `Acme` with role `owner`. | `e2e/team-members.spec.ts`: on the isolated server, open the team menu on `Acme` as Ada, assert `Members` item and click it; assert URL `/teams/{acme}/members`, title `Members · APP_NAME`, heading `Members`, rows for Ada (`Owner`) and Grace (`Member`) with emails, owner controls on Grace's row, no `Remove` on Ada's row, `Leave team` visible, and the page fits each screen. | None |
| US1.2 | `tests/team_members.rs`: `GET /teams/{acme}/members` as Grace → 200, same `members` prop; shared `team_permissions.manage_members` is `false`. | In the browser test, sign in as Grace, open the team menu on `Acme`, assert `Members` and no `Team settings`, open `/teams/{acme}/members`, assert rows and `Leave team`, and assert no `Make owner`, `Make member` or `Remove` buttons. | None |
| US1.3 | None: the menu item is rendered by the frontend and covered by the browser test; the link target is checked by US1.1. | In US1.1/US1.2, assert the menu item `Members` links to `/teams/{acme}/members` and its position relative to `Team settings`/`Create team`; update `e2e/team-settings.spec.ts` menu order assertions to match the contract. | None |
| US1.4 | `tests/team_members.rs`: precondition: Grace (member) `GET /teams/{acme}/members` → 200 Inertia `teams/Members` (so the 404 checks are red before the route exists); outsider `GET /teams/{acme}/members` → 404 `Error`/`error.status` 404, and the response has no `Acme` member data (for example Ada's email; Grace's own email is in the shared `auth.user` prop); `/teams/999999999/members` and `/teams/abc/members` as Grace → 404 and the responses do not contain Ada's email. | In the browser test, as a member open `/teams/{acme}/members` → 200 heading `Members` (precondition), then open the members URL of a team of another account and assert `404` and `Not Found`. | None |
| US1.5 | `tests/team_members.rs`: guest `GET /teams/{acme}/members` → 302 `/login`; `User::factory().unverified().create()` → 302 `/verify-email`. | None: the existing verified-group redirects are covered functionally and in the auth tests. | None |
| US2.1 | `tests/team_members.rs`: Ada `PATCH /teams/{acme}/members/{grace}` with `role=owner` → 302 to `team_members::index` with status `The member's role has been changed.`; `team_user.role` is `owner`; no `MemberRemoved` event (red: assert the event type name and dispatch count 0 through the event fake debug data; green: assert typed `MemberRemoved` is not dispatched); Grace's `GET /teams/{acme}/dashboard` has `current_team.role = "owner"` and `team_permissions.manage_members = true`. | In the browser test, as Ada click `Make owner` in Grace's row; assert toast `The member's role has been changed.`, Grace's row shows `Owner` and a `Make member` button, and the DB role is `owner`. | None |
| US2.2 | `tests/team_members.rs`: team with Ada and Grace both `owner`; Ada `PATCH .../{grace}` with `role=member` → 302, status; DB role `member`; Grace's `GET /teams/{acme}/dashboard` has role `member` and `team_permissions.manage_members = false`; no `MemberRemoved` (red: assert the event type name and dispatch count 0 through the event fake debug data; green: assert typed `MemberRemoved` is not dispatched). | In the browser test, after Grace is made owner, click `Make member` in Grace's row; assert toast and that the row shows `Member` and the DB role is `member`. | None |
| US2.3 | `tests/team_members.rs`: Ada `PATCH .../{grace}` with `role=member` when Grace is already `member` → 302 to `team_members::index` with status `The member's role has been changed.`; role remains `member`; no event. | None: the same-role path has no separate UI step; the form sends the opposite role. | None |
| US2.4 | `tests/team_members.rs`: Ada `PATCH .../{grace}` with `role=admin` and with no `role` → 302 to `/teams/{acme}/members`, `assert_invalid(&["role"])`, exact messages `The selected role is invalid.` and `The role field is required.`; Grace's role unchanged; no event. | None: the hidden role input always sends a valid role; the functional test covers the input boundary and the page error rendering is a UI contract. | None |
| US2.5 | `tests/team_members.rs`: Grace (`member`) `PATCH /teams/{acme}/members/{ada}` and `.../{grace}` with `role=owner` → 403 `Error`/`error.status` 403; outsider → 404; guest → 302 `/login`; unverified → 302 `/verify-email`; roles unchanged and no event. | In the browser test, as Grace assert the members page has no role buttons; no separate POST boundary step (same pattern as invitations). | None |
| US2.6 | `tests/team_members.rs`: Ada `PATCH` with a `User::factory().create()` outsider, `999999999`, and `abc` as target → 404 `Error`/`error.status` 404; `Acme` memberships unchanged and no event. | None: the functional test covers the nested target boundary. | None |
| US3.1 | `tests/team_members.rs`: set Grace's `current_team_id = acme`; `event::fake()`; Ada `DELETE /teams/{acme}/members/{grace}` → 302 to `team_members::index` with status `The member has been removed.`; membership gone; Grace's `current_team_id = {grace personal team id}`; one `MemberRemoved` event (red: assert the event type name `app::events::teams::MemberRemoved` and dispatch count 1 through the event fake debug data; green: assert typed `MemberRemoved` with `team_id = acme` and `user_id = grace` and `assert_dispatched_times(1)`); Grace's `GET /teams/{acme}/dashboard` and `/teams/{acme}/members` → 404; Grace's `GET /dashboard` → 302 to `team_dashboards::show` for her personal team; `teams` prop no longer contains `Acme`; `GET /teams/{grace personal}/dashboard` shows `Hello, Grace`. | In the browser test, as Ada click `Remove` in Grace's row; assert toast `The member has been removed.`, row gone, DB membership gone, Grace's `current_team_id` is her personal team, then sign in as Grace and assert `/teams/{acme}/members` shows `404`/`Not Found` and `/dashboard` lands on her personal team dashboard. | None |
| US3.2 | `tests/team_members.rs`: a second member Bea has `current_team_id` set to her personal team; Ada removes Bea → 302 status; membership gone; Bea's `current_team_id` stays her personal team ID; one `MemberRemoved` event (red: assert the event type name and dispatch count 1 through the event fake debug data; green: assert typed `MemberRemoved` with `team_id = acme` and `user_id = bea` and `assert_dispatched_times(1)`). | None: the fallback-only-when-current-team case is covered functionally. | None |
| US3.3 | `tests/team_members.rs`: Ada and Grace both `owner`; Ada `DELETE .../{grace}` → 302 to `team_members::index` with status `The member has been removed.`; Grace's row gone; Ada still `owner`; one `MemberRemoved` (red: assert the event type name and dispatch count 1 through the event fake debug data; green: assert typed `MemberRemoved` with `team_id = acme` and `user_id = grace` and `assert_dispatched_times(1)`); Grace `GET /teams/{acme}/dashboard` → 404. | None: the two-owner removal path is functionally covered; the browser covers remove/leave on a member row. | None |
| US3.4 | `tests/team_members.rs`: Grace (`member`) `DELETE .../{ada}` and `.../{grace}` → 403 `Error`/`error.status` 403; outsider → 404; guest → 302 `/login`; unverified → 302 `/verify-email`; memberships unchanged and no event. | In the browser test, as Grace assert no `Remove` buttons; no separate POST boundary step. | None |
| US3.5 | `tests/team_members.rs`: Ada `DELETE` for a non-member user, `999999999`, and `abc` → 404 `Error`/`error.status` 404; no membership change and no event. | None: the functional test covers the target boundary. | None |
| US4.1 | `tests/team_members.rs`: Grace (`member`) with `current_team_id = acme`; `event::fake()`; Grace `DELETE /teams/{acme}/membership` → 302 to `/dashboard` with status `You left the team.`; membership gone; Grace's `current_team_id = {grace personal team id}`; one `MemberRemoved` event (red: assert the event type name `app::events::teams::MemberRemoved` and dispatch count 1 through the event fake debug data; green: assert typed `MemberRemoved` with `team_id = acme` and `user_id = grace` and `assert_dispatched_times(1)`); Grace `GET /dashboard` → 302 to her personal team dashboard with the status kept; `GET /teams/{acme}/dashboard` and `/teams/{acme}/members` → 404; `teams` does not contain `Acme`. | In the browser test, add a member Bea fixture, sign in as Bea, open `/teams/{acme}/members` (via the menu), click `Leave team`; assert personal team dashboard URL, heading `Hello, Bea`, toast `You left the team.`, membership gone in the DB, and `/teams/{acme}/members` shows `404`/`Not Found`. | None |
| US4.2 | `tests/team_members.rs`: Ada and Grace both `owner`; Ada `DELETE /teams/{acme}/membership` → 302 to `/dashboard` with status `You left the team.`; Ada's membership gone; Grace still `owner`; Ada's `current_team_id` is her personal team ID; one `MemberRemoved` (red: assert the event type name and dispatch count 1 through the event fake debug data; green: assert typed `MemberRemoved` with `team_id = acme` and `user_id = ada` and `assert_dispatched_times(1)`); Ada `GET /teams/{acme}/dashboard` → 404. | None: the owner-leave case is functionally covered; the browser covers member leave. | None |
| US4.3 | `tests/team_members.rs`: Grace (`member`) with `current_team_id` set to her personal team leaves `Acme` → 302 status; membership gone; `current_team_id` unchanged (her personal team); one `MemberRemoved` event (red: assert the event type name and dispatch count 1 through the event fake debug data; green: assert typed `MemberRemoved` with `team_id = acme` and `user_id = grace` and `assert_dispatched_times(1)`). | None: fallback-only-when-current-team is covered functionally. | None |
| US4.4 | `tests/team_members.rs`: outsider `DELETE /teams/{acme}/membership` → 404 `Error`/`error.status` 404; guest → 302 `/login`; unverified → 302 `/verify-email`; memberships unchanged and no event. | None: the nested membership boundary is covered functionally and by existing auth tests. | None |
| US5.1 | `tests/team_members.rs`: Ada is the only `owner` of `Acme`; `event::fake()`; `PATCH /teams/{acme}/members/{ada}` with `role=member` → 302 to `team_members::index` with status `The last owner cannot become a member.`; Ada's role stays `owner`; no `MemberRemoved` event (red: assert the event type name and dispatch count 0 through the event fake debug data; green: assert typed `MemberRemoved` is not dispatched). | In the browser test, as Ada on `/teams/{acme}/members`, click `Make member` in Ada's own row; assert toast `The last owner cannot become a member.`, row still `Owner`, DB role still `owner`. | None |
| US5.2 | `tests/team_members.rs`: Ada only owner; `event::fake()`; `DELETE /teams/{acme}/members/{ada}` → 302 to `team_members::index` with status `The last owner cannot be removed.`; Ada's membership stays `owner`; no `MemberRemoved` event (red: assert the event type name and dispatch count 0 through the event fake debug data; green: assert typed `MemberRemoved` is not dispatched). | None: the UI has no `Remove` button on the signed-in user's own row; the direct request is the boundary. | None |
| US5.3 | `tests/team_members.rs`: Ada only owner with `current_team_id = acme`; `event::fake()`; `DELETE /teams/{acme}/membership` → 302 to `team_members::index` with status `The last owner cannot leave the team.`; membership stays `owner`; `current_team_id` stays `acme`; no `MemberRemoved` event (red: assert the event type name and dispatch count 0 through the event fake debug data; green: assert typed `MemberRemoved` is not dispatched). | In the browser test, as Ada on `/teams/{acme}/members`, click `Leave team`; assert toast `The last owner cannot leave the team.`, still on the members page, DB membership still `owner`, `current_team_id` still `acme`. | None |
| US5.4 | `tests/team_members.rs`: Ada only owner with Grace member; Ada `PATCH .../{grace}` with `role=member` leaves Grace `member`; Ada `DELETE .../{grace}` removes Grace as in US3.1 (including the red/green `MemberRemoved` event assertion); Ada remains the only `owner`; assert `team_user` owner count is 1 after each step. | In the browser test, after Grace is demoted to member, click `Remove` in Grace's row, then assert Ada's row still shows `Owner` and the DB has one owner. | None |
| Translation | Extend `tests/translations.rs` with `the_member_page_and_messages_use_the_language`: a German owner opens `/teams/{team}/members` and asserts `PAGE_TEXTS` entries `Members`, `Owner`, `Member`, `Make member`, `Make owner`, `Remove`, `Leave team` are `[de] ...` via `translations`; invalid `role` gives `[de] The selected [de] role is invalid.` (add `"role"` to `FIELDS`); role change, remove, leave and the three last-owner status messages are German. | None: the browser runs in English and reads English names. | None |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build` and `npm run test:e2e` with PostgreSQL and Mailpit. The new browser test file must not use the shared Playwright database.

## Out of scope

- Account-deletion team rules (#41) and team deletion or invitation changes (#38, #39).
- Billing, API keys, webhooks and any listener for `MemberRemoved` (#25 and later); this issue only dispatches the event.
- Changing a team's personal flag, moving ownership between teams, transferring a team, or changing `TeamPolicy` abilities.
- Member avatars or widening `/users/{user}/avatar` access (leave the avatar endpoint unchanged).
- Pagination, search, sorting controls, invite-from-members-page, bulk actions, audit history or notifications/emails for member changes.
- Confirmation dialogs for remove or leave, role labels in other languages, API endpoints, message codes or new rate limits.

## Decisions

The owner answered all open questions with the recommended answers.

1. **Where the members page is linked.** Add a `Members` item to the team switcher menu for the current team, visible to every member, linking to `/teams/{team}/members`. Place it after the separator and before `Team settings` (which stays owner-only).
2. **What the last owner sees on the members page.** Show the `Make member` and `Leave team` controls for the last owner too. The server refuses with the specific status toast, and `Remove` stays hidden on the signed-in user's own row.
3. **What `users.current_team_id` holds after a removed member's current team was the removed team.** Set it to the member's personal team ID, or `NULL` when they have no personal team. If the member's current team is another team, leave it unchanged.
4. **Fields of `MemberRemoved`.** `team_id: u64` and `user_id: u64` only.
5. **Can an owner target themselves with the member remove route.** Yes when another owner remains; the same last-owner check applies and the request returns `The member has been removed.` and dispatches `MemberRemoved`. The UI still shows `Leave team` for the signed-in user and hides `Remove` on their own row.
6. **Do remove and leave need a confirmation dialog.** No. `Remove` and `Leave team` submit directly.
