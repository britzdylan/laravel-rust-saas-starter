# #38 Add the team switcher, create team and team settings

## Goal

A user with more than one team can switch the team that the application uses from the sidebar, create a new team where they are the owner, and open the settings of a team to change its name or delete it. A team deletion runs closure steps first and cannot delete a personal team.

Depends on #36 and #37 (both in `master`): `Team`, `TeamMembership`, `TeamRole`, `TeamPolicy`, `TeamFactory`, `users.current_team_id`, `Team::role_of`, `User::current_team`, the `team::member` middleware, the shared props `current_team`, `teams` and `team_permissions`, and the `Dashboard` and team dashboard pages.

## User stories

### US1: As a signed-in user, I can switch my current team from the layout

- Good cases:
  - US1.1: Ada, owner of her personal team `Ada Lovelace` and of the team `Acme`, opens an `AppLayout` page (for example her dashboard). Result: the sidebar has a team menu button with accessible name `Team menu Ada Lovelace`. Opening it shows the label `Teams`, a menu item `Acme`, a menu item `Ada Lovelace` with a check icon, then `Team settings` and `Create team`. She clicks `Acme`. Result: the browser is at `/teams/{acme}/dashboard` with the heading `Hello, Ada`; `users.current_team_id` is `{acme}`; the page prop `current_team` is `{ "id": <acme>, "name": "Acme", "personal": false, "role": "owner" }`; the `Dashboard` link of the main navigation has `href` `/teams/{acme}/dashboard`; and `/settings/profile` has `current_team` = `Acme` with role `owner`.
  - US1.2: Ada then opens the team menu and clicks `Ada Lovelace`. Result: the browser is at `/teams/{personal}/dashboard`; `users.current_team_id` is the personal team ID; `current_team` is the personal team with role `owner`; the `Dashboard` navigation link has `href` `/teams/{personal}/dashboard`.
  - US1.3: Grace is a `member` of `Acme` and her current team is her personal team `Grace Hopper`. On an `AppLayout` page the team menu button has accessible name `Team menu Grace Hopper`. Opening it shows `Acme`, `Grace Hopper`, `Team settings` (for her own personal team, where she is owner) and `Create team`. She clicks `Acme`. Result: the browser is at `/teams/{acme}/dashboard` with the heading `Hello, Grace`; `users.current_team_id` is `{acme}`; `current_team` is `{ "id": <acme>, "name": "Acme", "personal": false, "role": "member" }`; `team_permissions.update` and `team_permissions.delete` are `false`. Opening the team menu now shows `Acme` (current), `Grace Hopper` and `Create team`, with no `Team settings` item.
- Bad cases:
  - US1.4: A signed-in user who is not a member of `Acme` sends `POST /teams/{acme}/switch`. Result: HTTP 404, the Inertia error page `Error` with `error.status` 404 and the text `Not Found`; the user's `current_team_id` does not change. The same result holds for `/teams/999999999/switch` and `/teams/abc/switch`.
  - US1.5: A guest sends `POST /teams/{acme}/switch`. Result: HTTP 302 to `/login`. A signed-in user with an unverified email sends it. Result: HTTP 302 to `/verify-email`. In both cases no `current_team_id` changes.

### US2: As a signed-in user, I can create a team and become its owner

- Good cases:
  - US2.1: Ada, signed in with a verified email, opens the team menu and clicks `Create team`. Result: HTTP 200 at `/teams/create`, head title `Create team · APP_NAME`, heading `Create team`, a field labelled `Team name` with focus, and a button `Create team`; the page has no page-specific prop. She fills `Acme` and clicks `Create team`. Result: HTTP 302 to `/teams/{acme}/dashboard`, which shows `Hello, Ada`; a team row `Acme` with `personal = false` exists with exactly one `team_user` row for Ada with role `owner`; `users.current_team_id` is `{acme}`; the shared props have `current_team = { "id": <acme>, "name": "Acme", "personal": false, "role": "owner" }`, `teams` holds `Acme` and `Ada Lovelace` ordered by name, and all five `team_permissions` are `true`. Renaming Ada's profile does not rename the team.
- Bad cases:
  - US2.2: Ada sends `POST /teams` with `name` empty, and then with `name` of 256 characters. Result: each time HTTP 302 back to `/teams/create` with the field error `The name field is required.` or `The name field must not be greater than 255 characters.` under `name` (the control has `aria-invalid="true"` and the error as its accessible description, and the text shows under the field); the submitted name stays in the field. No team or membership is added and `users.current_team_id` does not change.
  - US2.3: Ada already owns 10 teams, including her personal team. She sends `POST /teams` with `name=Eleventh`. Result: HTTP 302 back to `/teams/create` with the field error `You can own at most 10 teams.` under `name`; no team or membership is added and `users.current_team_id` does not change. A user who owns 9 teams can create the 10th.
  - US2.4: `POST /teams` also sends `personal=1`, `id=7` and `current_team_id=7` with a valid `name`. Result: the team is created with `personal = false`, its own new ID, one `owner` membership for the acting user, and `personal`, `id` and `current_team_id` in the request change nothing else.
  - US2.5: A guest sends `GET /teams/create` or `POST /teams`. Result: HTTP 302 to `/login` and no team is added. A signed-in user with an unverified email sends either request. Result: HTTP 302 to `/verify-email` and no team is added.

### US3: As a team owner, I can open the team settings and change the team name

- Good cases:
  - US3.1: Ada, `owner` of `Acme`, opens the team menu on a team page and clicks `Team settings`. Result: HTTP 200 at `/teams/{acme}/settings`, head title `Team settings · APP_NAME`, heading `Team settings`, a field labelled `Team name` with value `Acme`, a button `Save`, a heading `Delete team`, the text `This action cannot be undone. All members will lose access to this team.`, and a button `Delete team`. There is no settings navigation (`Appearance`, `Profile` and the other account settings links are absent). The shared prop `current_team` is `Acme` with role `owner` and all five `team_permissions` are `true`.
  - US3.2: Ada fills the `Team name` field with `Acme Inc` and clicks `Save`. Result: HTTP 302 to `/teams/{acme}/settings` with status `Your team has been saved.`; the page shows the toast `Your team has been saved.` and the field has value `Acme Inc`; the team's name in the database is `Acme Inc`; the `teams` and `current_team` props show `Acme Inc`; the personal team `Ada Lovelace` is unchanged.
  - US3.3: Ada, `owner` of her personal team `Ada Lovelace`, opens `/teams/{personal}/settings`. Result: the field `Team name` has value `Ada Lovelace`, the personal note `This is your personal team. It cannot be deleted.` is visible, there is no button `Delete team`, and `team_permissions.delete` is `false`. She changes the name to `Ada's Team` and clicks `Save`. Result: the team is renamed to `Ada's Team` and the status is `Your team has been saved.`.
- Bad cases:
  - US3.4: Grace, a `member` of `Acme`, sends `GET /teams/{acme}/settings`, `POST /teams/{acme}/settings` with `name=Changed`, or `DELETE /teams/{acme}/settings`. Result: HTTP 403, the Inertia error page `Error` with `error.status` 403 and the text `Forbidden`; the team name is unchanged and the team still exists. Her team menu for `Acme` has no `Team settings` item (US1.3).
  - US3.5: A signed-in user who is not a member of `Acme` sends `GET`, `POST` or `DELETE /teams/{acme}/settings`. Result: HTTP 404, the Inertia error page `Error` with `error.status` 404 and the text `Not Found`; the team is unchanged.
  - US3.6: Ada sends `POST /teams/{acme}/settings` with `name` empty, and then with `name` of 256 characters. Result: each time HTTP 302 back to `/teams/{acme}/settings` with the field error `The name field is required.` or `The name field must not be greater than 255 characters.` under `name`, the control has `aria-invalid="true"` and the error as its accessible description, the old name stays in the field, and the team name in the database does not change.
  - US3.7: A guest sends `GET`, `POST` or `DELETE /teams/{acme}/settings`. Result: HTTP 302 to `/login` and the team is unchanged. A signed-in user with an unverified email sends any of them. Result: HTTP 302 to `/verify-email` and the team is unchanged.

### US4: As a team owner, I can delete a non-personal team with a confirmation, and its members fall back to their personal team

- Good cases:
  - US4.1: Ada, `owner` of the non-personal team `Acme`, opens `/teams/{acme}/settings` and clicks the page button `Delete team`. Result: an `alertdialog` named `Delete team` opens with the description `This action cannot be undone. All members will lose access to this team.`, a `Cancel` button with focus, and a destructive `Delete team` button. `Escape` or `Cancel` closes it and the team still exists. She opens it again and presses the dialog's `Delete team` button. Result: HTTP 302 to `/dashboard` with status `The team has been deleted.`; the browser follows to `/teams/{ada personal}/dashboard` and shows the toast `The team has been deleted.`; the `teams` row for `Acme` and all its `team_user` rows are gone; `users.current_team_id` for Ada and for Grace is `NULL`.
  - US4.2: Grace was a `member` of the deleted `Acme` and her `current_team_id` was `{acme}` before the delete. After US4.1 she opens `GET /dashboard`. Result: HTTP 302 to `/teams/{grace personal}/dashboard`, the page shows `Hello, Grace` and `current_team` is her personal team `Grace Hopper` with role `owner`. `GET /settings/profile` also has `current_team` = her personal team. `GET /teams/{acme}/dashboard` answers 404.
- Bad cases:
  - US4.3: Ada sends `DELETE /teams/{acme}/settings` while `TeamClosureSteps` is replaced by steps where the first step records its name and succeeds, the second step records its name and returns an error, and a third step records its name and succeeds. Result: HTTP 302 to `/teams/{acme}/settings` with status `We couldn't delete your team. Please try again.`; only the first and second steps ran; the team row, its `team_user` rows and the `current_team_id` values of its members are unchanged; the team dashboard still answers 200.
  - US4.4: Ada, `owner` of her personal team `Ada Lovelace`, sends `DELETE /teams/{personal}/settings`. Result: HTTP 403, the Inertia error page `Error` with `error.status` 403 and the text `Forbidden`; the personal team and its owner membership still exist and Ada's `current_team_id` is unchanged. The settings page shows the personal note and no `Delete team` button (US3.3).

## Packages

### Requirements and search

1. A team switcher in the sidebar layout: list the teams of the user, mark the current one, switch `users.current_team_id`, and link to team settings and team creation.
2. A create-team page with a name form, owner membership, current-team update and a per-user team limit.
3. A team settings page for owners: rename, delete with a confirmation dialog, and hide delete for a personal team; deny members and non-members.
4. Team deletion through a list of closure steps where a failed step stops the delete and keeps the team; the default list is empty until billing adds a step (#25).
5. The existing shadcn/ui parts on Base UI, Inertia forms, shared team props/types from #37 and the closure-step pattern of #15.

Looked in the installed Laravel for Rust 0.7.0 docs (`validation.md`, `authorization.md`, `models.md`, `queries.md` pessimistic locking, `database.md` transactions, `middleware.md`, `inertia.md`, `responses.md`, `testing.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `resources/js/components/ui/`, `resources/js/components/`, `src/models/`, `src/actions/account_deletion.rs`, `src/http/handlers/`, and crates.io with `cargo search 'laravel-rust team'`, `cargo search 'laravel-rust tenan'`, `cargo search 'laravel-rust closure'`, and `cargo info` on the candidates. There is no new screen part to add: `dropdown-menu`, `alert-dialog`, `button`, `input`, `field` and `separator` are already installed, and `ConfirmDialog`, `Input`, `Sidebar` and `AppLayout` are already composed. No npm package was searched because no new library function is needed.

| Candidate | Requirements 1–5 | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Met as building blocks: validation, transactions, `lock_for_update`, models, `#[policy]`, middleware, injectable services, Inertia props/redirect/status, and testing fakes. The application writes the switcher data change, create flow, settings handlers, pages and closure service. | Already installed. About 100% of the issue-specific work remains. |
| Application code and shadcn/ui | Partly: `AppLayout`, `Sidebar`, `dropdown-menu`, `alert-dialog`, `ConfirmDialog`, `Input`, `Button`, `Separator`, `Form`, shared props/types and `TeamPolicy` exist; team pages, switcher component and settings handlers do not. | Build the new composition and pages from these parts; the framework parts save well over 80% of the work. |
| [`laravel-tenancy-rs` 0.8.0](https://crates.io/crates/laravel-tenancy-rs) | Not met: database-per-tenant bootstrapping, not this app's team switcher, create page, settings page or closure steps. | MIT, released 2026-12-27, needs `laravel-rust` ^0.7, but brings its own `tenants` model and solves none of this issue's UI or closure work. More than 20% remains. Ineligible. |
| [`teams-for-rust-laravel` 0.2.0](https://crates.io/crates/teams-for-rust-laravel) | Partly: teams, roles and switching; no app pages, forms or deletion closure service. | MIT, released 2026-12-18; its manifest requires Laravel for Rust ^0.4, not 0.7. Ineligible; more than 20% remains. |
| [`laravel-rust-organization` 0.7.1](https://crates.io/crates/laravel-rust-organization) | Partly: organizations, teams and RBAC with a different organization-first model; no app pages or closure service. | MIT, released 2026-12-23; its manifest requires Laravel for Rust ^0.5, not 0.7. Ineligible; more than 20% remains. |

**Decision:** Build on the installed framework and existing application components. Add no Cargo or npm package. Framework version check: installed 0.7.0 is up to date.

## Backend tasks

- [ ] `src/models/team.rs`: change `TeamPolicy::delete` so that a `Team` with `personal = true` is denied with `Access::deny_with_status(403)` for a member or an owner, while `None` (not a member) still gives `Access::deny_as_not_found()` (404). A non-personal team keeps the rule: owner allowed, member 403, non-member 404. Do not change `view`, `manage_billing`, `manage_members` or `update`. `team_permissions.delete` from `handle_inertia_requests.rs` therefore becomes `false` for a personal team and stays `true` only for an owner of a non-personal team. Do not add a personal-team check in the deletion action: #41 deletes personal teams through the same action when the account is deleted.
- [ ] `src/actions/team_deletion.rs`: new module and `pub mod team_deletion;` in `src/actions/mod.rs`, following `src/actions/account_deletion.rs`:
  - `#[derive(Clone)] pub struct TeamClosureContext { pub team_id: u64 }` with `impl From<&Team> for TeamClosureContext`.
  - `pub type TeamClosureStep = Arc<dyn Fn(TeamClosureContext) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>> + Send + Sync>;`
  - `pub struct TeamClosureSteps(pub Vec<(&'static str, TeamClosureStep)>);` with an empty `Vec` default: either `impl Default` under `#[allow(clippy::derivable_impls)]` or a derived `Default`. Keep the comment that #25 inserts the billing step before any later step.
  - `#[derive(Debug, thiserror::Error)] #[error("closure step failed")] pub struct TeamClosureFailed(pub &'static str, pub laravel::Error);` (no `#[source]`, the same as `ClosureFailed` in `src/actions/account_deletion.rs`, because `laravel::Error` does not implement `std::error::Error`).
  - `pub async fn delete(team: Team, steps: Inject<TeamClosureSteps>) -> laravel::Result<()>`: build the context from `&team`; in one `db::transaction`, await each `(name, step)` in order with `context.clone()`, map an error to `TeamClosureFailed(name, error)` and stop on the first failure; after every step succeeds, call `team.delete().await?`. Do not delete the team if a step fails. Do not manually delete `team_user` rows or update `users.current_team_id`: the database foreign keys cascade the join rows and set referencing `users.current_team_id` to `NULL`. Return `Ok(())`.
- [ ] `src/app.rs`: in `.with_services`, register `app.instance(TeamClosureSteps::default());` next to the existing `ClosureSteps::default()` and `PasswordRule` registrations. In `.with_middleware`, replace the `ConvertEmptyStringsToNull` middleware with `ConvertEmptyStringsToNull::except(["name"])` via `middleware.replace(...)` so an empty submitted team `name` stays `""` in old input (the validation cases assert that the submitted name stays in the field). Import `ConvertEmptyStringsToNull` from `laravel::http::middleware` (or the path the installed framework uses).
- [ ] `src/http/handlers/teams.rs`: new module and `pub mod teams;` in `src/http/handlers/mod.rs`.
  - `#[laravel::input(fills = Team)] #[validate(authenticated)] pub struct TeamName { #[validate(required, max_length(255))] pub name: String }`. Use this input for both create and rename. Only `name` fills the model; every other submitted field is ignored.
  - `pub const MAX_OWNED_TEAMS: i64 = 10;` (the limit includes a personal team).
  - `pub async fn create() -> Page`: `head::merge(Head::new().title(lang::get!("Create team")))` and `inertia::render("teams/Create", props! {})`.
  - `pub async fn store(Authenticated(mut user): Authenticated<User>, Valid(form): Valid<TeamName>) -> laravel::Result<Redirect>`: in one `db::transaction`, lock the acting user's row (`users` where `id = user.id` with `lock_for_update`), count the `team_user` rows of the user with `role = owner`, and when the count is `>= MAX_OWNED_TEAMS` return the validation error `invalid!(name => lang::get!("You can own at most :max teams.", max = MAX_OWNED_TEAMS))` without creating anything. Otherwise `create!(Team { name: &form.name, personal: false })`, attach one `TeamMembership` with role `TeamRole::Owner` for the user, `update!(user { current_team_id: Some(team.id) })`, and return the team. After the transaction, return `redirect!(team_dashboards::show, &team)`. A second concurrent request must wait on the user lock before it counts.
- [ ] `src/http/handlers/team_settings.rs`: new module and `pub mod team_settings;` in `src/http/handlers/mod.rs`. Import `TeamName` from `crate::http::handlers::teams` so the rules are shared.
  - `pub async fn edit(Authenticated(user): Authenticated<User>, team: Team) -> laravel::Result<Page>`: `user.authorize(TeamPolicy::update, &team).await?`; `head::merge(Head::new().title(lang::get!("Team settings")))`; `inertia::render("teams/Settings", props! {})`. The page reads the team from the shared `current_team` prop; add no page prop.
  - `pub async fn update(Authenticated(user): Authenticated<User>, mut team: Team, Valid(form): Valid<TeamName>) -> laravel::Result<Redirect>`: authorize `TeamPolicy::update`; `update!(team { ..&form }).await?`; return `redirect!(team_settings::edit, &team).with("status", lang::get!("Your team has been saved."))`.
  - `pub async fn destroy(Authenticated(user): Authenticated<User>, team: Team, steps: Inject<TeamClosureSteps>) -> laravel::Result<Redirect>`: authorize `TeamPolicy::delete` (this gives 403 for a member and for a personal team, and the middleware gives 404 for a non-member); keep the team ID for the failure redirect, then call `actions::team_deletion::delete(team, steps).await`. On `Err(error)` where `error.is::<TeamClosureFailed>()`, return `Ok(redirect!(team_settings::edit, &team).with("status", lang::get!("We couldn't delete your team. Please try again.")))`. Propagate any other error. On success return `Ok(Redirect::to("/dashboard").with("status", lang::get!("The team has been deleted.")))`; the existing `dashboard::show` keeps the flashed `status` across its redirect to the current team dashboard, and `users.current_team_id` was set to `NULL` by the foreign key, so the user lands on their personal team.
- [ ] `src/http/handlers/team_switches.rs`: new module and `pub mod team_switches;` in `src/http/handlers/mod.rs`. `pub async fn store(Authenticated(mut user): Authenticated<User>, team: Team) -> laravel::Result<Redirect>`: the `team::member` middleware already gives 404 for a non-member; `update!(user { current_team_id: Some(team.id) }).await?`; return `redirect!(team_dashboards::show, &team)`. Read no request body.
- [ ] `src/routes/web.rs`: import `team_settings`, `team_switches` and `teams` from `crate::http::handlers`. Inside the existing `RequireVerifiedEmail` group, before the `team::member` nested group, add `route.get("/teams/create", teams::create);` and `route.post("/teams", teams::store);`. Inside the existing `route.middleware(team::member).group(..)` with `/teams/{team}/dashboard`, add `route.get("/teams/{team}/settings", team_settings::edit);`, `route.post("/teams/{team}/settings", team_settings::update);`, `route.delete("/teams/{team}/settings", team_settings::destroy);` and `route.post("/teams/{team}/switch", team_switches::store);`. Keep the outer `Authenticate` and `limits::signed_in()` (120/min/user) and `RequireVerifiedEmail`; add no new limit function. No API route and no route outside these groups.
- [ ] `src/lang.rs` `PAGE_TEXTS`: add the new page texts in alphabetical order: `"Create team"`, `"Delete team"`, `"Team menu"`, `"Team name"`, `"Team settings"`, `"Teams"`, `"This action cannot be undone. All members will lose access to this team."`, `"This is your personal team. It cannot be deleted."`. The server texts (`Your team has been saved.`, `The team has been deleted.`, `We couldn't delete your team. Please try again.`, `You can own at most :max teams.`) are `lang::get!` literals only and must not be in `PAGE_TEXTS`.
- [ ] No new migration, model, code in `src/http/codes.rs`, envelope, mail, notification, language file in `lang/`, change to `User::current_team` or change to `dashboard::show`.

## Frontend tasks

- [ ] `resources/js/components/TeamSwitcher.tsx`: new component in the components folder (every visible text must use `t()`).
  - Read `current_team`, `teams`, `team_permissions` from `usePage<SharedProps>().props` and `t` from `useTranslation()`. If `current_team` is `null`, return `null`.
  - Use `DropdownMenu`/`DropdownMenuTrigger`/`DropdownMenuContent`/`DropdownMenuLabel`/`DropdownMenuGroup`/`DropdownMenuItem`/`DropdownMenuSeparator` from `./ui/dropdown-menu`, `Button` from `./ui/button`, and `Link`/`router` from `@inertiajs/react`. Use `ChevronsUpDownIcon` and `CheckIcon` from `lucide-react` with `aria-hidden`.
  - The trigger is `<DropdownMenuTrigger render={<Button variant="ghost" className="w-full min-w-0 justify-between" />}>` with `<span className="sr-only">{t('Team menu')}</span>`, `<span className="truncate">{current_team.name}</span>` and the chevron icon. Its accessible name is `Team menu <current team name>`.
  - Content: `align="start"` and `className="w-64"`. First a `DropdownMenuLabel` with `t('Teams')`. Then one `DropdownMenuItem` per `teams` array item, in the order given: a truncated `team.name` span, and for the item whose `id` equals `current_team.id` a `CheckIcon` (accessible name stays the team name). On click call `router.post(`/teams/${team.id}/switch`)` and close the mobile sidebar with `useSidebar().setOpenMobile(false)`.
  - After a `DropdownMenuSeparator`: when `team_permissions.update` is `true`, a `DropdownMenuItem render={<Link href={`/teams/${current_team.id}/settings`} />}` with `t('Team settings')`; always a `DropdownMenuItem render={<Link href="/teams/create" />}` with `t('Create team')`. Close the mobile sidebar on link click too.
- [ ] `resources/js/layouts/AppLayout.tsx`: import `TeamSwitcher` and render it in `SidebarContent`, in a `SidebarGroup` of its own above the existing `Navigation` group, so it shows in the sidebar on wide screens and in the sheet on narrow screens. Keep the app name in `SidebarHeader` and keep the `Main` navigation with `Dashboard` and `Settings` as they are.
- [ ] `resources/js/pages/teams/Create.tsx`: new page for `teams/Create`.
  - Render `AppLayout` with `title={t('Create team')}`. Inside, an Inertia `<Form action="/teams" method="post" className="flex flex-col gap-4">` with an `Input` labelled `t('Team name')`, `name="name"`, `required`, `autoFocus`, `error={errors.name}`, and a `Button type="submit" disabled={processing}` labelled `t('Create team')`. Show no other text.
- [ ] `resources/js/pages/teams/Settings.tsx`: new page for `teams/Settings`.
  - Render `AppLayout` with `title={t('Team settings')}`. Read `current_team` from `SharedProps`; if it is `null`, return `null`.
  - First section: heading `h2` with `t('Team name')`, then an Inertia `<Form action={`/teams/${current_team.id}/settings`} method="post" className="flex flex-col gap-4">` with an `Input` labelled `t('Team name')`, `name="name"`, `defaultValue={current_team.name}`, `required`, `autoFocus`, `error={errors.name}`, and a `Button type="submit" disabled={processing}` labelled `t('Save')`.
  - Then a `Separator`, a heading `h2` with `t('Delete team')`, and:
    - When `current_team.personal` is `true`: a paragraph with `t('This is your personal team. It cannot be deleted.')` and no button or form.
    - When `current_team.personal` is `false`: a paragraph with `t('This action cannot be undone. All members will lose access to this team.')`, then an Inertia `<Form ref={form} action={`/teams/${current_team.id}/settings`} method="delete">` (with the same `ComponentRef<typeof ...>` ref pattern as `settings/DeleteAccount.tsx`) rendering a `Button type="button" variant="destructive" disabled={processing} onClick={() => setOpen(true)}` labelled `t('Delete team')` and a `ConfirmDialog` with `open`, `onClose={() => setOpen(false)}`, `onConfirm={() => { setOpen(false); form.current?.submit(); }}`, `title={t('Delete team')}`, `description={t('This action cannot be undone. All members will lose access to this team.')}`, `confirmLabel={t('Delete team')}`, `destructive` and `processing={processing}`.
- [ ] No change to `resources/js/types/index.ts` (`TeamRole`, `TeamSummary`, `CurrentTeam`, `TeamPermissions` and the shared props exist from #37), to `SettingsLayout.tsx`, or to any page outside `teams/`. No new shadcn/ui part and no new shared component: use `DropdownMenu`, `ConfirmDialog`, `Input`, `Button`, `Separator` and `AppLayout` as they are.
- [ ] Check the new pages and the sidebar switcher at 375 px and 1280 px, in light and dark, and with the keyboard only: the team menu opens with Enter and moves with arrows, long names do not scroll sideways, and the delete dialog starts on `Cancel` and closes with `Escape`. Run `npm run check:fix`, `npm run types:check` and `npm run build`.

## Contract

### Routes

All routes below are inside the existing signed-in, verified group: `Authenticate`, `limits::signed_in()` (120/minute per user), `RequireVerifiedEmail`. Team routes also have `team::member` on the nested group: a non-member gets 404 before the handler, an unknown or non-numeric `{team}` gets 404, and guest/unverified requests get the outer redirects.

| Method and path | Handler | Extra middleware | Result |
| --- | --- | --- | --- |
| `GET /teams/create` | `teams::create` | none | HTTP 200, Inertia `teams/Create`, head title `Create team`. Guest: 302 `/login`; unverified: 302 `/verify-email`. |
| `POST /teams` | `teams::store` | none | Success: 302 to `/teams/{new team id}/dashboard`; creates a non-personal team, one `owner` membership, and sets `users.current_team_id` to it. Invalid or over the limit: 302 back to `/teams/create` with `errors.name` and no writes. |
| `POST /teams/{team}/switch` | `team_switches::store` | `team::member` | Member: 302 to `/teams/{team}/dashboard`; sets `users.current_team_id = team.id`. Non-member or unknown ID: 404. |
| `GET /teams/{team}/settings` | `team_settings::edit` | `team::member` | Owner: HTTP 200, Inertia `teams/Settings`, head title `Team settings`. Member: 403. Non-member: 404. |
| `POST /teams/{team}/settings` | `team_settings::update` | `team::member` | Owner, valid: 302 to `/teams/{team}/settings` with `status` `Your team has been saved.`. Owner, invalid: 302 back with `errors.name`. Member: 403. Non-member: 404. |
| `DELETE /teams/{team}/settings` | `team_settings::destroy` | `team::member` | Owner of a non-personal team: 302 to `/dashboard` with `status` `The team has been deleted.`; on failed closure step: 302 to `/teams/{team}/settings` with `status` `We couldn't delete your team. Please try again.`. Owner of a personal team: 403. Member: 403. Non-member: 404. |

No route returns JSON; there is no new API route. Existing routes and limits are unchanged.

### Request fields and validation rules

Both `POST /teams` and `POST /teams/{team}/settings` use the same input `TeamName` (`#[laravel::input(fills = Team)]`, `#[validate(authenticated)]`).

| Field | Type | Rules | Error |
| --- | --- | --- | --- |
| `name` | string | `required`, `max_length(255)` | `The name field is required.` or `The name field must not be greater than 255 characters.` under `name` |

`POST /teams` also rejects a user who already owns `MAX_OWNED_TEAMS` (10) teams, personal included, with the field error `You can own at most 10 teams.` under `name`. Every other submitted field (`personal`, `id`, `current_team_id`, …) is ignored and changes nothing. `POST /teams/{team}/switch` reads no body. `DELETE /teams/{team}/settings` reads no body.

### `TeamPolicy::delete` change

| Team | Owner | Member | Not a member |
| --- | --- | --- | --- |
| non-personal | Allow | 403 | 404 |
| personal | 403 | 403 | 404 |

`team_permissions.delete` in the shared props is `true` only for an owner of a non-personal team; it is `false` for a member, for a personal team, and when `current_team` is `null`. `view`, `manage_billing`, `manage_members` and `update` keep the rules of #37.

### Closure steps service

| Item | Contract |
| --- | --- |
| Service type | `app::actions::team_deletion::TeamClosureSteps`, registered in `src/app.rs` with `app.instance(TeamClosureSteps::default())`, injected with `Inject<TeamClosureSteps>`, swappable in tests with `app.swap(...)`. |
| Context | `TeamClosureContext { pub team_id: u64 }`, built from `&Team`. |
| Step signature | `(&'static str, TeamClosureStep)` where `TeamClosureStep` takes `TeamClosureContext` by value and returns a `Send` future of `laravel::Result<()>`. |
| Default order | Empty list. #25 adds the billing step here before any other step. |
| Order and failure | Steps run in list order inside one transaction. A step returning `Err` becomes `TeamClosureFailed(name, error)`, the transaction rolls back, no later step runs, the team stays, and the handler shows `We couldn't delete your team. Please try again.`. |
| Success | After every step succeeds, the team row is deleted in the same transaction. Foreign keys cascade its `team_user` rows and set `users.current_team_id` of members whose current team was this team to `NULL`. |

### Page props, message codes and shared props

- No new page prop. `teams/Create` and `teams/Settings` receive only the shared props (`teams/Settings` reads `current_team` and `team_permissions`).
- No new or changed message code in `src/http/codes.rs`. No new API route or envelope.
- `current_team`, `teams` and `team_permissions` keep their #37 shapes; only `team_permissions.delete` changes for personal teams as above.

### Text keys

Each key is its English text. Page texts are used with `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`; server texts are used with `lang::get!` or are framework validation messages and must not be in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()` only)

| Key | English text | Use |
| --- | --- | --- |
| `Create team` | Create team | new; team menu item, create page head title/title, create submit button |
| `Delete team` | Delete team | new; settings section heading, delete page button, dialog title and dialog confirm label |
| `Team menu` | Team menu | new; screen-reader label in the team switcher trigger |
| `Team name` | Team name | new; label of the name field on both team pages and heading of the name section |
| `Team settings` | Team settings | new; team menu link, team settings head title/title |
| `Teams` | Teams | new; label at the top of the team menu |
| `This action cannot be undone. All members will lose access to this team.` | This action cannot be undone. All members will lose access to this team. | new; delete section paragraph and confirmation dialog description |
| `This is your personal team. It cannot be deleted.` | This is your personal team. It cannot be deleted. | new; personal team settings note |
| `Save` | Save | existing; rename submit button |
| `Cancel` | Cancel | existing; `ConfirmDialog` cancel button |

#### Server texts (`lang::get!` and validation; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `Your team has been saved.` | Your team has been saved. | new; rename success `status` |
| `The team has been deleted.` | The team has been deleted. | new; deletion success `status` on `/dashboard` and the team dashboard |
| `We couldn't delete your team. Please try again.` | We couldn't delete your team. Please try again. | new; failed closure step `status` on team settings |
| `You can own at most :max teams.` | You can own at most :max teams. | new; team limit validation error under `name`, passed `max = MAX_OWNED_TEAMS` (`You can own at most 10 teams.`) |
| `The name field is required.` | The name field is required. | framework `required` message for `name` |
| `The name field must not be greater than 255 characters.` | The name field must not be greater than 255 characters. | framework `max_length` message for `name` |

`Create team` and `Team settings` are also the head-title server texts; they are already in `PAGE_TEXTS` because the pages call `t()`. No new language file is added.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Team menu button | `button` with accessible name `Team menu <current team name>`, for example `Team menu Ada Lovelace` |
| Team menu | `menu` with group label `Teams`; one `menuitem` per team with accessible name equal to the team name; current team marked with a check icon; then `menuitem` `Team settings` only when `team_permissions.update` is `true`; then `menuitem` `Create team` |
| Create page | heading `Create team`, control `Team name`, button `Create team` |
| Team settings page | heading `Team settings`, control `Team name`, button `Save`, heading `Delete team`; for a non-personal team a button `Delete team` and the confirmation description; for a personal team the note `This is your personal team. It cannot be deleted.` and no button `Delete team` |
| Delete confirmation | `alertdialog` named `Delete team` with description `This action cannot be undone. All members will lose access to this team.`, button `Cancel` focused on open, and button `Delete team` |
| Field with an error | the control has `aria-invalid="true"` and the error text as its accessible description; the same text shows under the field |
| Success and failure messages | region `Notifications` toast with the exact `status` text |

## Test plan

Add `tests/team_settings.rs` (top-level test file, auto-discovered) for the new functional tests, `e2e/team-settings.spec.ts` for the browser tests, and extend `tests/translations.rs`. In `tests/team_routes.rs`, update the expected `team_permissions` for personal teams (`delete` is now `false`; a non-personal owner team still has `delete` `true`): the personal-team dashboard and profile assertions must change, while the `Acme` owner assertions stay all `true`. No other existing test changes are expected; `tests/unit/team_policy.rs` uses a non-personal `Acme` team and keeps passing.

Use factory users and teams (`Team::factory().named(..).owner(&user).member(&user)`), real database writes and HTTP requests; never assume ID 1. For the closure failure, use `app.swap(TeamClosureSteps(...))` as `tests/auth/account_deletions.rs` swaps `ClosureSteps`. The browser test file uses its own isolated database and app server (`createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `dropDatabase`, `migrate --force`, `startAppServer` with `QUEUE_CONNECTION=sync`, as `e2e/team-routes.spec.ts` does), one Ada account made with `createAccount`, SQL fixtures for Grace and extra teams, and `dropDatabase` in `finally`. This keeps its registrations off the shared server's 6/min limit.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/team_settings.rs`: as Ada (`owner` of personal and `Acme`), `GET /settings/profile` has `teams` ordered `Acme`, `Ada Lovelace`; `POST /teams/{acme}/switch` → 302 to route `team_dashboards::show` with `&acme`; assert `users.current_team_id` = `acme` and `GET /teams/{acme}/dashboard` has `current_team` `Acme` owner. | In `e2e/team-settings.spec.ts`, US1: after creating `Acme` in US2, open the team menu on a page, assert button name `Team menu Acme` or `Team menu Ada Lovelace` as current, menu label/items and check, click `Ada Lovelace`/`Acme`; assert URL, `Hello, Ada`, and `Dashboard` link `href`. | None |
| US1.2 | `tests/team_settings.rs`: Ada switches back to the personal team → 302 to personal dashboard, `current_team_id` = personal ID, shared props personal. | In US1, click the other team in the menu and assert the URL and dashboard. | None |
| US1.3 | `tests/team_settings.rs`: as Grace (`member` of `Acme`, current team personal), `POST /teams/{acme}/switch` → 302 to Acme dashboard with `current_team.role` `member`, `team_permissions.update/delete` `false`, `current_team_id` = `acme`. | In US1, sign in as the SQL fixture Grace, open the menu on her personal page (items `Acme`, `Grace Hopper`, `Team settings`, `Create team`); click `Acme`; assert URL and `Hello, Grace`; open the menu on the Acme page and assert `Team settings` is absent and `Create team` is present. | None |
| US1.4 | `tests/team_settings.rs`: outsider `POST /teams/{acme}/switch` → 404 `Error`/`error.status` 404; also `/teams/999999999/switch` and `/teams/abc/switch` as a member → 404; outsider `current_team_id` unchanged. | In US1, open a team of another account and assert `404`/`Not Found` (fixture, as in team-routes). | None |
| US1.5 | `tests/team_settings.rs`: guest `POST /teams/{acme}/switch` → 302 `/login`; `User::factory().unverified().create()` → 302 `/verify-email`; no `current_team_id` change. | None: the browser covers sign-in/verification redirects elsewhere; the functional test covers this POST. | None |
| US2.1 | `tests/team_settings.rs`: `GET /teams/create` as verified Ada → 200 Inertia `teams/Create`, no page prop; `POST /teams` with `name=Acme` → 302 to `team_dashboards::show` for the new team; assert team `personal=false`, one `owner` row, Ada `current_team_id`; `GET /teams/{id}/dashboard` has owner permissions with `delete: true`, `teams` ordered; renaming profile does not change the team name. | In US2, open `Create team` from the team menu, check title/heading/field/button and focus, submit `Acme`, assert the team dashboard URL, `Hello, Ada`, `Dashboard` link, and the DB graph with `queryRows`. | None |
| US2.2 | `tests/team_settings.rs`: `POST /teams` with empty and 256-char `name` from `/teams/create` → invalid `name` with the exact two messages; no team/membership added, `current_team_id` unchanged, old input present. | In US2, submit an empty `Team name` (browser `required` stops it, so use the 256-char value through the form) and assert the field error text, `aria-invalid`, accessible description, URL `/teams/create`, and no new team. | None |
| US2.3 | `tests/team_settings.rs`: create 9 non-personal teams owned by Ada (with her personal team = 10 owned), `POST /teams` with `name=Eleventh` → invalid `name` message `You can own at most 10 teams.`; no new team/membership, `current_team_id` unchanged; a user with 9 owned teams (personal + 8) can create a 10th. | In US2, after the delete step insert 9 owned teams for Ada with SQL (`MAX_OWNED_TEAMS - 1` = 9, so with her personal team she has 10), open `/teams/create`, submit `Eleventh`, assert the error text and DB team count unchanged. Restore/delete fixture rows only in the isolated DB. | None |
| US2.4 | `tests/team_settings.rs`: `POST /teams` with `name=Acme`, `personal=1`, `id=7`, `current_team_id=7` → created team has a new ID, `personal=false`, one owner membership for Ada; no other rows change. | None: form submission cannot send the extra fields; the functional test covers the input boundary. | None |
| US2.5 | `tests/team_settings.rs`: guest and unverified `GET /teams/create` and `POST /teams` → 302 `/login` / `/verify-email`, no team added. | None: covered by existing navigation/verification tests; create page uses the same verified group. | None |
| US3.1 | `tests/team_settings.rs`: as `owner` of `Acme`, `GET /teams/{acme}/settings` → 200 Inertia `teams/Settings`, head title `Team settings`, shared `current_team` `Acme` owner, all five permissions `true`, no page prop; `team_permissions.delete` `true` for non-personal. | In US3, open `Team settings` from the team menu, assert title/heading, `Team name` value `Acme`, `Save`, `Delete team` heading/text/button, no account settings navigation. | None |
| US3.2 | `tests/team_settings.rs`: `POST /teams/{acme}/settings` with `name=Acme Inc` → 302 to `team_settings::edit` with status `Your team has been saved.`; DB name updated; personal team unchanged; `teams` prop shows the new name. | In US3, change the name to `Acme Inc`, click `Save`, assert URL, toast, field value, and the DB name; assert the switcher trigger shows `Team menu Acme Inc`. | None |
| US3.3 | `tests/team_settings.rs`: as `owner` of the personal team, `GET /teams/{personal}/settings` → 200 with `current_team.personal=true` and `team_permissions.delete=false`; `POST` with `name=Ada's Team` → status `Your team has been saved.`, DB renamed. | In US3, open the personal team's settings page, assert field value `Ada Lovelace`, note `This is your personal team. It cannot be deleted.`, and no button `Delete team`; rename it and assert the toast. | None |
| US3.4 | `tests/team_settings.rs`: Grace (`member`) `GET`, `POST`, `DELETE /teams/{acme}/settings` → 403 `Error`/`error.status` 403; team name and row unchanged. | In US3/US4, as Grace open `/teams/{acme}/settings` and assert `403` and `Forbidden` (and menu has no `Team settings` in US1.3). | None |
| US3.5 | `tests/team_settings.rs`: outsider `GET`, `POST`, `DELETE /teams/{acme}/settings` → 404 `Error`/`error.status` 404; team unchanged. | In US1.4, outsider's team URL shows 404; settings URL is covered functionally. | None |
| US3.6 | `tests/team_settings.rs`: `POST /teams/{acme}/settings` with empty and 256-char name from `/teams/{acme}/settings` → invalid `name` with the exact messages; team name unchanged; old input present. | In US3, submit a 256-char name and assert the field error text, `aria-invalid`, accessible description, URL, and unchanged DB name. | None |
| US3.7 | `tests/team_settings.rs`: guest and unverified `GET`/`POST`/`DELETE` team settings → 302 `/login` / `/verify-email`, team unchanged. | None: same verified group; covered by US2.5 functional and existing navigation tests. | None |
| US4.1 | `tests/team_settings.rs`: create `Acme` with Ada owner and Grace member, set Grace and Ada `current_team_id = acme`; `DELETE /teams/{acme}/settings` → 302 to `/dashboard` with status `The team has been deleted.`; follow: `GET /dashboard` redirects to Ada personal dashboard, and `current_team` on `/settings/profile` is her personal team; team row and `team_user` rows gone; Ada and Grace `current_team_id` `NULL`; Grace `GET /dashboard` redirects to Grace's personal team dashboard; Grace `GET /teams/{acme}/dashboard` → 404. | In US4, as Ada open settings, click `Delete team`, assert dialog role/name/description, focus on `Cancel`, `Escape` and `Cancel` close it and the team remains; open again, confirm the dialog's `Delete team`, assert the dashboard URL, toast, and DB team/user rows; then sign in as Grace and assert her personal dashboard and switcher `Team menu Grace Hopper`. | None |
| US4.2 | Covered by US4.1 assertions for Grace. | In US4, Grace's step after the delete: `/dashboard` ends at her personal team dashboard with `Hello, Grace`, and her `/teams/{acme}/dashboard` shows 404. | None |
| US4.3 | `tests/team_settings.rs`: `app.swap(TeamClosureSteps(vec![("first", recording ok), ("second", recording error), ("third", recording ok)]))`; `DELETE /teams/{acme}/settings` → 302 back to `team_settings::edit` with status `We couldn't delete your team. Please try again.`; only `first` and `second` ran; team row, memberships and `current_team_id` unchanged; `GET /teams/{acme}/dashboard` still 200. | None: a failing step is produced only by swapping the service in the container; the error display and state are covered by the functional test. | None |
| US4.4 | `tests/team_settings.rs`: owner of personal team `DELETE /teams/{personal}/settings` → 403 `Error`/`error.status` 403; personal team, owner membership and `current_team_id` unchanged; `GET /teams/{personal}/dashboard` still 200. | In US3.3, assert the personal settings page has the note and no `Delete team` button; the direct 403 is functional-only. | None |
| US4.5 | `tests/team_settings.rs`: member `DELETE /teams/{acme}/settings` → 403 and outsider → 404; team remains (same test as US3.4/US3.5). | Covered by US3.4/3.5 browser steps. | None |
| Translation | Extend `tests/translations.rs` with `the_team_pages_and_messages_use_the_language`: German user opens `/teams/create` and `/teams/{team}/settings`, assert the new page texts are `[de] ...`; invalid `name` gives `[de] The [de] name field is required.` (add `"name"` to `FIELDS` in the test); the limit gives `[de] You can own at most 10 teams.`; rename gives `[de] Your team has been saved.`; failed closure gives `[de] We couldn't delete your team. Please try again.`; delete gives `[de] The team has been deleted.`. | None: the browser runs in English and reads the English names. | None |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build` and `npm run test:e2e` with PostgreSQL and Mailpit. The new browser test file must not use the shared Playwright database.

## Out of scope

- Invitations (#39), member listing, role changes, removal and leaving (#40), and account-deletion team rules (#41).
- The billing closure step or any billing, subscription, API key or webhook data (#25 and later). The default `TeamClosureSteps` is empty.
- API endpoints or message codes for teams, and showing the team name on the dashboard.
- Moving the personal team or forcing a personal team name, making team names unique, or renaming a personal team automatically when the user changes their profile name.
- Changing `SettingsLayout` to show team settings in the account settings navigation, changing the `/dashboard` redirect, or writing a `team_id` in the session.
- New rate-limit buckets, migrations, models, factories, mails, notifications, packages or language files.

## Decisions

The owner answered all open questions with the recommended answers.

1. **Team creation limit.** One user may own at most 10 teams in total, including the personal team, so a user can create 9 more. `MAX_OWNED_TEAMS = 10` in `src/http/handlers/teams.rs`; count `team_user` rows with `role = owner` inside the creation transaction with the user row locked.
2. **Create team entry and result.** Use a page at `/teams/create` (`POST /teams`) reached from the team switcher's `Create team` item. After creation the new team becomes `users.current_team_id` and the user lands on `/teams/{new}/dashboard`.
3. **Team settings entry and personal team rename.** Use `/teams/{team}/settings` reached from a `Team settings` item in the team switcher, shown only when `team_permissions.update` is true, using `AppLayout` and not the account settings navigation. A personal team can be renamed but shows a note instead of the delete controls.
