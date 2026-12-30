# #37 Add team routes and access rules

## Goal

Each team page lives under `/teams/{team}/...`, where only a member of that team can open it. The dashboard is the first page there, `/dashboard` sends a signed-in user to the dashboard of their current team, and every page receives the current team, the teams of the user and the permissions of the user in that team.

Depends on #36 (in `master`): `Team`, `TeamMembership`, `TeamRole`, `TeamFactory::owner` and `TeamFactory::member` in `src/models/team.rs`, and `users.current_team_id`.

## User stories

### US1: As a member of a team, I can open the dashboard of that team under its URL

- Good cases:
  - US1.1: Ada, `owner` of team `Acme` (a team made with `Team::factory().named("Acme").owner(&ada)`), signs in with a verified address and opens `GET /teams/{team}/dashboard`. Result: HTTP 200, Inertia page `Dashboard` with the title `Dashboard · APP_NAME`, the heading `Hello, Ada` and the text `You're signed in as :email.`. The shared props are `current_team = { "id": <team id>, "name": "Acme", "personal": false, "role": "owner" }`, `teams` holds one item `{ "id": <team id>, "name": "Acme", "role": "owner" }`, and `team_permissions` is `{ "view": true, "manage_billing": true, "manage_members": true, "update": true, "delete": true }`.
  - US1.2: Grace, `member` of `Acme` (`Team::factory().named("Acme").owner(&ada).member(&grace)`), opens the same URL. Result: HTTP 200 and the same page; `current_team.role` is `"member"`, `teams` holds `Acme` with `"role": "member"`, and `team_permissions` is `{ "view": true, "manage_billing": false, "manage_members": false, "update": false, "delete": false }`.
  - US1.3: Ada, verified, with her personal team as `current_team_id`, opens `GET /dashboard`. Result: HTTP 302 with `Location: /teams/{personal team id}/dashboard`; that page answers as in US1.1 with `name` `Ada Lovelace` and `personal: true`.
  - US1.4: Ada has `current_team_id` set to a team she is not a member of (the test sets it with `update!`). She opens `GET /dashboard`. Result: HTTP 302 to `/teams/{her personal team}/dashboard`, and `GET /settings/profile` shows `current_team` = her personal team with `role: "owner"`.
  - US1.5: A guest opens `GET /teams/{team}/dashboard`, then signs in as Grace on `/login`. Result: the guest is sent to `/login` with HTTP 302; after the sign-in, `Redirect::intended` sends Grace to `/teams/{team}/dashboard` (HTTP 302 to that URL), and she sees the page of US1.2.
- Bad cases:
  - US1.6: A signed-in user who is not a member of `Acme` opens `GET /teams/{team}/dashboard`. Result: HTTP 404, the Inertia error page `Error` with `error.status` 404 and the text `Not Found`; `current_team` is `null`, `teams` does not contain the team, and `team_permissions` has five `false` values. No name or role of that team is in the response.
  - US1.7: A member opens `GET /teams/999999999/dashboard` (no such team) or `GET /teams/abc/dashboard`. Result: HTTP 404 and the error page of US1.6.
  - US1.8: A signed-in user with an unverified address opens `GET /teams/{team}/dashboard` or `GET /dashboard`. Result: HTTP 302 to `/verify-email`; no team page is rendered.
  - US1.9: A guest opens `GET /dashboard`. Result: HTTP 302 to `/login`.

### US2: As a team owner, only I can do the actions of an owner

The actions of an owner are `manage_billing`, `manage_members`, `update` (the team name) and `delete`. No route of this issue uses one of them; the pages get the result in `team_permissions`.

- Good cases:
  - US2.1: Ada, `owner`, opens the dashboard. Result: `team_permissions.manage_billing`, `manage_members`, `update` and `delete` are `true` (US1.1).
- Bad cases:
  - US2.2: Grace, `member`, opens the dashboard. Result: the same four permissions are `false` (US1.2), and `TeamPolicy::manage_billing`, `manage_members`, `update` and `delete` deny her with a 403.
  - US2.3: A user who is not a member is denied by each ability with a 404. (Through HTTP the middleware answers first, see US1.6.)

### US3: As a page, I get the current team, the teams of the user and the permissions

- Good cases:
  - US3.1: Ada opens `GET /settings/profile`. Result: HTTP 200; `current_team` is the team of `users.current_team_id` with her role in it, `teams` lists each team she belongs to, and `team_permissions` is for that team.
  - US3.2: Ada is `owner` of `Ada Lovelace` and `member` of `Acme`. Result: `teams` is `[{ "id": <Acme>, "name": "Acme", "role": "member" }, { "id": <personal>, "name": "Ada Lovelace", "role": "owner" }]`, ordered by `name`, then by `id`.
  - US3.3: Grace opens `GET /teams/{team}/dashboard` as a `member`. Result: `current_team` is that team (the URL), not the team of `current_team_id`.
- Bad cases:
  - US3.4: A guest opens `GET /login`. Result: `current_team` is `null`, `teams` is `[]`, and `team_permissions` has five `false` values.
  - US3.5: A user who is not a member opens a team URL. Result: `current_team` is `null` and `teams` does not contain that team (US1.6).

## Packages

### Requirements and search

1. Resolve `{team}` from the URL with one lookup that answers 404 to a user who is not a member.
2. Authorize team actions by role, with a 403 for a member on an action of an owner.
3. Share the current team, the teams of the user and the permissions with Inertia pages.
4. Redirect `/dashboard` to the team of the user.

Looked in the installed Laravel for Rust 0.7.0 docs (`models.md` route model binding, `authorization.md`, `inertia.md` shared data, `session.md`, `middleware.md`, `errors.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/models/`, and crates.io with `cargo search 'laravel-rust team'`, `cargo search 'laravel-rust tenan'`, `cargo search 'laravel-rust middleware scope'`, `cargo search 'laravel-rust policy'`; read each candidate's README and manifest with `cargo info` and the crates.io API. No new screen part: the navigation link and the dashboard page exist, so shadcn/ui and npm were not searched.

| Candidate | Requirement 1 | Requirement 2 | Requirement 3 | Requirement 4 | Eligibility and work left |
| --- | --- | --- | --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Met: route model binding with a 404, `or_abort(404)`, middleware arguments | Met: `#[policy]`, async abilities, `Access::deny_as_not_found()`, `authorize` | Met: `Middleware::share`, `request.route("team")` | Met: `Redirect`, `redirect!` | Already installed. The application writes the team lookup, the policy, the props and the routes on these APIs; about 100% of the issue-specific work remains. |
| [`laravel-tenancy-rs` 0.8.0](https://crates.io/crates/laravel-tenancy-rs) | Partly: `InitializeTenancy::by_path()` identifies a tenant from `/{tenant}/…` and answers 404 | Not met: no user membership, no roles, no policy | Not met: no Inertia props | Not met | MIT, released 2026-12-27, needs `laravel-rust` ^0.7. It brings its own `tenants` table, lifecycle, bootstrappers and commands, and still needs the membership, role, policy, props and redirect of this issue. More than 20% remains. Ineligible. |
| [`teams-for-rust-laravel` 0.2.0](https://crates.io/crates/teams-for-rust-laravel) | Partly | Partly | Not met | Not met | MIT, released 2026-12-18; its manifest needs Laravel for Rust ^0.4. Ineligible. |
| [`laravel-rust-organization` 0.7.1](https://crates.io/crates/laravel-rust-organization) | Partly | Partly | Not met | Not met | MIT, released 2026-12-23; its manifest needs Laravel for Rust ^0.5. Ineligible. |

**Decision:** Build on the installed framework. Add no Cargo or npm package. Framework version check: installed 0.7.0 is up to date.

## Backend tasks

- [ ] In `src/models/team.rs`, add `Team::role_of(&self, user: &User) -> laravel::Result<Option<TeamRole>>`: one query on `team_user` for `(team_id, user_id)`, `None` when there is no row. This is the only place that looks up a membership.
- [ ] In `src/models/team.rs`, add `TeamPolicy` between `Team`/`TeamMembership` and `TeamFactory`, and re-export it from `src/models/mod.rs`. It is a `#[policy] impl TeamPolicy` with async abilities that return `laravel::Result<Access>`, each reading `team.role_of(user)`: `view` (any member), and `manage_billing`, `manage_members`, `update` and `delete` (owners only). Put the decision in a private `fn decide(role: Option<TeamRole>, owners_only: bool) -> Access` in a second `impl TeamPolicy` block without `#[policy]`: `Some(Owner)` allows, `Some(Member)` allows when `!owners_only` and else denies with a 403 (`Access::deny_with_status(403)`), and `None` denies with `Access::deny_as_not_found()`.
- [ ] In `src/models/user.rs`, add `User::current_team(&self) -> laravel::Result<Option<(Team, TeamRole)>>`: the team of `current_team_id` when the user is still a member of it (checked with `role_of`), else the personal team of the user (the team with `personal = true` of which the user is a member), else `None`. Keep `current_team_id` out of the serialized `User`.
- [ ] Add `src/http/middleware/team.rs` with the middleware `member`, re-exported from `src/http/middleware/mod.rs`. It takes `Authenticated(user): Authenticated<User>`, `request: Request` and `next: Next`; it reads `{team}` with `request.bound::<Team>().await?` (the framework answers 404 for an unknown or non-numeric ID) and then `team.role_of(&user).await?.or_abort(404)?`. It changes nothing else. This middleware and `Team::role_of` are the one place that finds the team and the membership.
- [ ] In `src/routes/web.rs`, inside the `RequireVerifiedEmail` group, nest `route.middleware(team::member).group(..)` with `GET /teams/{team}/dashboard` → `team_dashboards::show`. Keep the group `Authenticate` → `limits::signed_in()` → `RequireVerifiedEmail` around it; no new limit.
- [ ] Add `src/http/handlers/team_dashboards.rs` (`mod` in `handlers/mod.rs`) with `show(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Page>`: `user.authorize(TeamPolicy::view, &team).await?`, then the title and the page that `dashboard::show` renders today (`inertia::render("Dashboard", props! {})`, `head::merge(Head::new().title(lang::get!("Dashboard")))`).
- [ ] Change `src/http/handlers/dashboard.rs::show` to `show(Authenticated(user): Authenticated<User>, session: Session) -> laravel::Result<Redirect>` at `GET /dashboard`: call `session.keep(["status"])` so a flashed `status` (such as `"Your email is verified."` from `email_verifications::show`) survives the second redirect to the team dashboard; then `user.current_team().await?` → `Some((team, _))` → `Ok(redirect!(team_dashboards::show, &team))`; `None` → `Ok(Redirect::to("/"))`. Move `#[laravel::auth::page(home)]` to this handler; `home` stays a route without a parameter, so `RedirectIfAuthenticated` and the existing `Redirect::intended(dashboard::show, ())` in `sessions::store` and `email_verifications` keep their target and need no change. Keep `route!(dashboard::show)` in `src/listeners/auth.rs` and the `/dashboard` URL in `src/notifications/inbox.rs`.
- [ ] In `src/http/middleware/handle_inertia_requests.rs::share`, for a signed-in user add the three props of the contract. `current_team`: when the request has a route parameter `team` (`request.route("team")`), parse it as `u64`, `Team::find`, then `role_of(user)`; `Some(role)` gives that team, anything else gives `null`. Without the parameter, use `user.current_team()`. `teams` comes from one query on `team_user` joined with `teams` for the user, ordered by `teams.name`, then `teams.id`. `team_permissions` is `user.can(TeamPolicy::<ability>, &current_team)` for the five abilities, or five `false` values when `current_team` is `null`. A guest gets `null`, `[]` and five `false` values. Build the values as JSON; do not serialize the `Team` model (it must not carry `created_at`, `updated_at` or relations). `share` must not abort: a user who is not a member gets `null`, and the handler or the middleware answers the 404.
- [ ] No new text, code, migration or `PAGE_TEXTS` entry. `E_FORBIDDEN` and `E_NOT_FOUND` exist in `src/http/codes.rs`; no API route of this issue uses them.
- [ ] Update the existing functional tests that `GET /dashboard` and expect HTTP 200 and the Inertia page `Dashboard` (`tests/layout.rs`, `tests/app_name.rs`, `tests/rate_limits.rs`, `tests/notifications_inbox.rs`, `tests/translations.rs`, `tests/personal_teams.rs`, `tests/auth/*.rs`, `tests/auth_api/sessions.rs`) to `GET /teams/{id}/dashboard` with the ID of the current team of the user. `assert_redirect_to_route(dashboard::show, ())` stays valid and is unchanged.

## Frontend tasks

- [ ] In `resources/js/types/index.ts`, add `TeamRole = 'owner' | 'member'`, `TeamSummary { id: number; name: string; role: TeamRole }`, `CurrentTeam extends TeamSummary { personal: boolean }` and `TeamPermissions { view: boolean; manage_billing: boolean; manage_members: boolean; update: boolean; delete: boolean }`, and add `current_team: CurrentTeam | null`, `teams: TeamSummary[]` and `team_permissions: TeamPermissions` to `SharedProps`.
- [ ] In `resources/js/layouts/AppLayout.tsx`, build the `Dashboard` link from `current_team`: `href` is `/teams/${current_team.id}/dashboard` when `current_team` is set, else `/dashboard`. Keep `isActive` as `url.startsWith(link.href)`. The label stays `t('Dashboard')`. `UserMenu` and `Dashboard.tsx` do not change.
- [ ] No new text: `Dashboard`, `Hello, :name` and `You're signed in as :email.` are already in `PAGE_TEXTS`.

## Contract

### Routes

| Method and path | Handler; middleware and limit | Result |
| --- | --- | --- |
| `GET /dashboard` | `dashboard::show` (marked `#[laravel::auth::page(home)]`); `Authenticate`, `limits::signed_in()` (120/min/user), `RequireVerifiedEmail` | HTTP 302 to `/teams/{team}/dashboard` of `User::current_team`. The flashed `status` of the request is kept to the team dashboard page. Guest: 302 to `/login`. Unverified: 302 to `/verify-email`. |
| `GET /teams/{team}/dashboard` | `team_dashboards::show`; `Authenticate`, `limits::signed_in()`, `RequireVerifiedEmail`, then `team::member` on the nested group | Member: 200, Inertia `Dashboard`. Unknown or non-numeric `{team}`, or a user who is not a member: 404. Guest: 302 `/login`. Unverified: 302 `/verify-email`. |
| `GET /settings/*` and the other signed-in routes | Unchanged | Now also carry the three team props. |

No request field, form or validation rule is added or changed. No API route is added.

### The team and the membership

- `Team::role_of(&self, user: &User) -> laravel::Result<Option<TeamRole>>` (`src/models/team.rs`): one query on `team_user` with `team_id = team.id` and `user_id = user.id`.
- The middleware `team::member` (`src/http/middleware/team.rs`) is on the group of every `/teams/{team}/...` route: `request.bound::<Team>()` (404 when the ID is unknown or not a number) and `team.role_of(&user).await?.or_abort(404)?`. A handler on a team route also calls `user.authorize(TeamPolicy::<ability>, &team)`.
- `User::current_team(&self) -> laravel::Result<Option<(Team, TeamRole)>>` (`src/models/user.rs`): the team of `current_team_id` when the user is a member of it, else the personal team of the user, else `None`.
- The current team of a request: the `{team}` of the URL when the route has one and the user is a member; else `User::current_team()`. The session stores no team. `users.current_team_id` is the default for `/dashboard` and for pages outside `/teams/{team}/...`; nothing in this issue writes it.

### `TeamPolicy` (`src/models/team.rs`)

| Ability | Owner | Member | Not a member |
| --- | --- | --- | --- |
| `view` | Allow | Allow | 404 (`Access::deny_as_not_found()`) |
| `manage_billing` | Allow | 403 | 404 |
| `manage_members` | Allow | 403 | 404 |
| `update` (the team name) | Allow | 403 | 404 |
| `delete` | Allow | 403 | 404 |

Each ability is `async`, takes `(&User, &Team)`, reads `role_of` once and returns `laravel::Result<Access>`. The 403 page shows the text of the status (`Forbidden`), not a message of the policy.

### Shared props (every Inertia page)

| Prop | Shape | Value |
| --- | --- | --- |
| `current_team` | `{ "id": number, "name": string, "personal": boolean, "role": "owner" \| "member" }` or `null` | The current team of the request; `null` for a guest, and for a user who is not a member of the `{team}` in the URL. |
| `teams` | `[{ "id": number, "name": string, "role": "owner" \| "member" }]` | One item for each membership of the user, ordered by `name`, then `id`; `[]` for a guest. |
| `team_permissions` | `{ "view": boolean, "manage_billing": boolean, "manage_members": boolean, "update": boolean, "delete": boolean }` | `user.can(TeamPolicy::<ability>, &current_team)` for each ability; five `false` values when `current_team` is `null`. |

`auth.user` keeps its shape (no `current_team_id`). The three props are not `always`: they are sent with each full page load, as `auth` is.

### Message codes and text keys

- Codes (existing): `E_NOT_FOUND` → `We couldn't find this.`; `E_FORBIDDEN` → `You don't have permission to do this.`. No API route of this issue returns them.
- Error page texts (existing, `Error.tsx`): 404 → `Not Found`; 403 → `Forbidden`.
- Page texts (existing, in `PAGE_TEXTS`): `Dashboard` → `Dashboard`; `Hello, :name` → `Hello, :name`; `You're signed in as :email.` → `You're signed in as :email.`. No new text key.

## Test plan

`tests/unit/` does not exist yet; create it for the one unit test below. Use factory users (`User::factory().create()` makes a verified user with a personal team) and teams made with `Team::factory().named(..).owner(&user)` and `.member(&user)`. Use IDs from the models; never assume ID 1. In e2e, `e2e/team-routes.spec.ts` uses its own database (`createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `migrate --force`) and its own app server (`startAppServer` from `e2e/app.ts`), as `personal-teams.spec.ts` does, and signs up on that server's base URL, so its registration does not count towards the shared server's `limits::registrations()` count (6/min stays unchanged). Make the teams and memberships of its fixture with `executeSql` from `e2e/database.ts` in that isolated database. The other browser tests of `team-routes.spec.ts` that do not need the shared database can run on the isolated server too.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/team_routes.rs`: as Ada, `GET /teams/{team}/dashboard` → `assert_ok().assert_inertia().component("Dashboard")`; assert `current_team`, `teams[0]` and the five `true` permissions; assert `auth.user` has no `current_team_id`. | In `e2e/team-routes.spec.ts`, US1: sign up on the isolated server's base URL (`createAccount` still applies on that base URL), ending on `/teams/{id}/dashboard` (the personal team, read from the fixture); `expectDashboard(page)` and the heading `Hello, Ada`. | None |
| US1.2 | `tests/team_routes.rs`: as Grace (`member`), the same request → 200 and `role: "member"`; the four owner permissions `false`; `view` `true`. | In US1, insert a team `Acme` and a `team_user` row with role `member` for the account with `executeSql`; open `/teams/{id}/dashboard`; `expectDashboard(page)`. | None |
| US1.3 | `tests/team_routes.rs`: `GET /dashboard` as a verified user → `assert_redirect_to_route(team_dashboards::show, &team)` with the personal team; the follow-up `GET` is 200. | In US1, after `signOut` and sign-in, `page.goto('/dashboard')`; `expectDashboard(page)` (Playwright follows the redirect). Also click `Dashboard` in the main navigation and assert the same URL. | None |
| US1.4 | `tests/team_routes.rs`: set `current_team_id` to a team of another user with `update!`; `GET /dashboard` → 302 to the personal team; `GET /settings/profile` has `current_team.id` = the personal team. | None: the fixture would change `current_team_id` by SQL; the functional test covers the fallback. | None |
| US1.5 | `tests/auth/sessions.rs`: as a guest `GET /teams/{team}/dashboard` → `assert_redirect_to("/login")`; then `POST /login` as a member → 302 to `/teams/{team}/dashboard` (the intended URL). | In US1, `signOut(page)`, `page.goto('/teams/{id}/dashboard')` → URL `/login`; sign in as Grace → the dashboard. | None |
| US1.6 | `tests/team_routes.rs`: a third user, not a member, `GET /teams/{team}/dashboard` → `assert_not_found()`; the Inertia error page has `error.status` 404; `current_team` is `null`; no item of `teams` has that `id`; five `false` permissions; the response body does not contain the team name `Acme`. | In US1, open the URL of a team of another account (fixture SQL); the page shows `404` and `Not Found`. | None |
| US1.7 | `tests/team_routes.rs`: `GET /teams/999999999/dashboard` and `GET /teams/abc/dashboard` as a member → 404. | None: the same page as US1.6. | None |
| US1.8 | `tests/team_routes.rs`: `User::factory().unverified().create()`; `GET /teams/{team}/dashboard` and `GET /dashboard` → `assert_redirect_to_route(email_verifications::create, ())`. | None: covered by the existing browser tests of verification. | None |
| US1.9 | `tests/auth/sessions.rs` (`guests_are_sent_to_login_from_the_dashboard`): a guest `GET /dashboard` → 302 `/login`. | `signOut` in `e2e/support.ts` keeps this check. | None |
| US2.1 | Covered by the `team_permissions` assertions of US1.1 (the abilities run through `can`). | In US1, the owner account: the fixture asserts `role: "owner"`; the page shows no permission. | None |
| US2.2, US2.3 | None: no route of this issue calls an owner ability, so HTTP cannot reach the 403. | None: same reason. | `tests/unit/team_policy.rs`: for owner, member and non-member, call `TeamPolicy::manage_billing`, `manage_members`, `update` and `delete` with the built records; `Access::authorize()` gives `Ok` for the owner, an error with status 403 for the member and status 404 for the non-member; `view` allows both members and gives 404 for the non-member. Reason: no HTTP route reaches these abilities until #38, #39 and #41. |
| US3.1 | `tests/team_routes.rs`: `GET /settings/profile` → `assert_inertia()` with `current_team.id` = the user's `current_team_id` and the role `owner`; `teams` has one item. | In US1, open `/settings/profile`; the page loads and the navigation link `Dashboard` points to `/teams/{id}/dashboard` (`href` attribute). | None |
| US3.2 | `tests/team_routes.rs`: a user with two memberships (`owner` of the personal team, `member` of `Acme`) → `teams` has the two items in the order of the contract. | None: `expectDashboard` reads the team from the fixture. | None |
| US3.3 | `tests/team_routes.rs`: Grace with `current_team_id` = her personal team opens Ada's team dashboard → `current_team.id` is the team in the URL. | None: US1.2 asserts the URL and the fixture. | None |
| US3.4 | `tests/layout.rs`: a guest `GET /login` → `current_team` `null`, `teams` `[]`, five `false`. | None: the public page has no team to see. | None |
| US3.5 | Covered by US1.6. | Covered by US1.6. | None |

Update `e2e/support.ts`: `expectDashboard(page)` asserts `page` has a URL that matches `/\/teams\/\d+\/dashboard$/` and the heading `Hello, Ada`; `signOut` keeps `page.goto('/dashboard')` → `/login`. Update `e2e/navigation.spec.ts`: the `Dashboard` link of the main navigation has `aria-current="page"` on `/teams/{id}/dashboard`, and the tests that assert `toHaveURL('/dashboard')` assert the team URL. Update `e2e/personal-teams.spec.ts`: in `signInAt`, assert that the URL matches `/\/teams\/\d+\/dashboard$/` (at `baseUrl`) instead of `${baseUrl}/dashboard`; do not change the rest of that file. `e2e/messages.spec.ts` stays unchanged and passes (the existing US3.1 covers the flashed `status` kept across the `/dashboard` redirect). The dashboard is not a new page, so `navigation.spec.ts` keeps the checks at 375 px and 1280 px, light and dark, and with the keyboard.

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build` and `npm run test:e2e` with PostgreSQL and Mailpit.

## Out of scope

- A team switcher, a page for the team name, members, billing or team deletion (#38, #39, #40, #41), and any route that uses an owner ability.
- Showing the team name on the dashboard.
- Changing the `Dashboard` component or its file.
- Team API routes, a team prop on `GET /api/auth/me`, or a `current_team_id` in `auth.user`.
- Changing the `/dashboard` URL in the welcome email (`src/listeners/auth.rs`), in the welcome inbox notification (`src/notifications/inbox.rs`) or in `Redirect::intended(dashboard::show, ())`.
- Writing `users.current_team_id` from a request, and a `team_id` in the session.

## Open questions

1. Where the "current team" of a request outside `/teams/{team}/...` comes from. Recommended: `users.current_team_id` (the column of #36, "the default for future redirects"), with the personal team as fallback when the user is no longer a member of that team. It is the same on every device of the user, and no request writes the session. The alternative is a session value `team_id` that the team middleware sets on each team request; then `/dashboard` goes to the team that the browser visited last, and each team page writes the session. This spec uses the column.
2. Whether `Dashboard.tsx` moves to `resources/js/pages/teams/Dashboard.tsx` with the component name `teams/Dashboard`. Recommended: no, keep `Dashboard`; the issue asks to move the route, not the file, and #38 can move it with the first team settings page.
