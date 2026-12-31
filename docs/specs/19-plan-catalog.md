# #19 Add the plan catalog, the subscription model and feature checks

## Goal

The application can ask what plan a team has, whether the plan permits a feature, and what a plan limit is. A team without an active subscription uses the default `Free` plan. A protected route refuses a plan without the feature with `E_PLAN_REQUIRED`, and an invitation cannot create a member above the plan's member limit.

Depends on #7 and #40 (both in `master`): `Team`, `TeamMembership`, `TeamRole`, `TeamPolicy`, `Team::role_of`, `User::current_team`, the shared `current_team`, `teams` and `team_permissions` props, the `team::member` middleware, the `Invitation` model and the invitation creation/accept handlers. Framework version check: installed `laravel-rust` 0.7.0 is up to date.

## User stories

### US1: As a member of a team, I can see the plan of the team in the application

- Good cases:
  - US1.1: Ada is a member of a team `Acme` with no subscription. She opens `GET /teams/{acme}/dashboard`. Result: HTTP 200 and the shared prop `plan` is `{ "name": "Free", "features": [], "limits": { "members": 3 } }`. A guest opens `GET /login`. Result: the shared prop `plan` is `null`. A signed-in user with no current team also gets `plan: null`.
  - US1.2: `Acme` has an active subscription with product id `prod_pro_monthly`. Ada opens `GET /teams/{acme}/dashboard` while her own current team is her personal team. Result: the shared prop `plan` is `{ "name": "Pro", "features": ["api_keys"], "limits": { "members": 10 } }`; the plan follows the route team `{acme}`, the same as `current_team`. With `prod_pro_yearly` the plan is also `Pro`. With `prod_business_monthly` or `prod_business_yearly` the plan is `{ "name": "Business", "features": ["api_keys", "webhooks"], "limits": { "members": "unlimited" } }`.
  - US1.3: A team has an active subscription with status `active`, `trialing`, `paid` or `scheduled_cancel` and a product id of `Pro`. Result: the team's plan is `Pro`. The statuses `paused`, `expired` and `canceled` do not count as active: with one of those, the team's plan is `Free`.
  - US1.4: A team has two subscriptions, an older active `Pro` subscription and a newer `canceled` `Business` subscription. Result: the plan is `Pro`. A newer active `Business` subscription makes the plan `Business`. The newest active subscription by `id` is used.
  - US1.5: An active subscription has product id `prod_unknown`. Result: the team's plan is `Free`, and a warning is logged with the structured fields `product_id` (`prod_unknown`) and `team_id` and the message `Unknown Creem product id; using the default plan`. The warning is not logged for a team without a subscription or for an inactive subscription.
- Bad cases:
  - US1.6: A team has no subscription, has a subscription with an active status, or has a subscription with an unknown product id; `GET /teams/{team}/dashboard` as a non-member of the team still answers 404 `Not Found` and does not expose the team's plan. A guest on a page without a current team gets `plan: null`.
  - US1.7: The product id is matched against the catalog product ids only, never against a plan name or a product name. A subscription with no product id or with a product id that is not in the catalog gives the default `Free` plan as in US1.5; it never raises an error.

### US2: As a developer, a route can require a plan feature and refuses a plan without it

- Good cases:
  - US2.1: A route has the `team::member` middleware and then `plan::feature("api_keys")`. A team member with an active `Pro` or `Business` plan gets the route response. Result: HTTP 200.
  - US2.2: A route has `plan::feature("webhooks")`. A team member with an active `Business` plan gets the route response. Result: HTTP 200.
- Bad cases:
  - US2.3: The same route with `plan::feature("api_keys")` is requested for a team on the default `Free` plan, a team whose subscription is `paused`, `expired` or `canceled`, or a team whose active subscription has an unknown product id. Result: HTTP 403 with the JSON body `{ "success": false, "message": "E_PLAN_REQUIRED", "status": 403 }`; the route handler does not run.
  - US2.4: The `webhooks` route is requested for a team with an active `Pro` plan. Result: HTTP 403 with the JSON body `{ "success": false, "message": "E_PLAN_REQUIRED", "status": 403 }`; the route handler does not run.
  - US2.5: A signed-in user who is not a member of the route's team requests either protected route. Result: HTTP 404 `Not Found` (the `team::member` middleware runs before the plan middleware), not `403 E_PLAN_REQUIRED`. A guest requests either API route. Result: HTTP 401 with `{ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }`; the route handler does not run.
  - US2.6: A web page route has `plan::feature(..)` and the team does not have the feature. Result: HTTP 403 with the Inertia `Error` page `Forbidden`; a JSON API route answers with `E_PLAN_REQUIRED` as in US2.3.

### US3: As a team owner, invitations obey the member limit of my plan

- Good cases:
  - US3.1: A `Free` team has an owner and one member (2 `team_user` rows). Ada, its owner, submits `POST /teams/{team}/invitations` for a new address. Result: HTTP 302 to `/teams/{team}/settings` with status `The invitation has been sent.`; one invitation row exists and one `TeamInvitation` email is queued. When the invited user accepts, HTTP 302 to `/teams/{team}/dashboard` with status `You joined :team.`; the team has 3 `team_user` rows and the new member has `users.current_team_id = team.id`.
  - US3.2: A team has an active `Business` plan with unlimited members, 4 existing members and a new invitation. The new person accepts. Result: the invitation is accepted and the team has 5 members. The `Free` member count (3) does not apply.
  - US3.3: A team has an active `Business` plan and 4 members (more than the `Free` limit of 3), and it has a pending invitation created while the plan was `Business`. The subscription becomes `canceled` (a downgrade to `Free`). Result: all 4 memberships remain, their `users.current_team_id` values do not change, and the shared prop `plan` becomes `Free`. The pending invitation cannot be accepted (US3.5) and a new invitation is refused (US3.4).
  - US3.8: A team has an active `Pro` subscription and 9 `team_user` rows. Ada, its owner, submits `POST /teams/{team}/invitations` for a new address. Result: HTTP 302 to `/teams/{team}/settings` with status `The invitation has been sent.`; one invitation row exists and one `TeamInvitation` email is queued. When the invited user accepts, HTTP 302 to `/teams/{team}/dashboard` with status `You joined :team.`; the team has 10 `team_user` rows. The `Pro` member limit of 10 applies, not the `Free` limit of 3.
- Bad cases:
  - US3.4: A `Free` team has 3 `team_user` rows (owner and two members). Ada submits `POST /teams/{team}/invitations` with a new email address. Result: HTTP 302 back to `/teams/{team}/settings` with the field error `This team has reached its member limit.` under `email`; the control has `aria-invalid="true"` and the error as its accessible description; no invitation row is added and no email is queued. The old email stays in the field. A team with 2 members can still invite one more.
  - US3.5: A `Free` team has 3 members and a pending invitation that was created while the team had fewer members. The matching verified user sends `POST /invitations/{invitation}/{token}/accept`. Result: HTTP 302 to `/invitations/{invitation}/{token}` with status `This team has reached its member limit.`; the invitation page shows that status in its `role="status"` alert; no membership is added; the team still has 3 members; `users.current_team_id` does not change; the invitation row stays. After the team moves to a plan that permits another member, the same invitation can be accepted and adds one member.
  - US3.6: A team is already above its plan's member limit after a downgrade (for example 4 members with the `Free` limit of 3). A pending invitation for a new member is accepted. Result: HTTP 302 to the invitation page with status `This team has reached its member limit.`; no membership is added; the invitation row stays and no member is removed.
  - US3.7: A `Free` team has 3 members and a pending invitation to a current member or to an address that already has a pending invitation. Submitting the same email again still gives the existing `This person is already a member of this team.` or `An invitation has already been sent to this email address.` field error. Neither case creates an extra invitation or email.
  - US3.9: A team has an active `Pro` subscription and 10 `team_user` rows. Ada submits `POST /teams/{team}/invitations` with a new email address. Result: HTTP 302 back to `/teams/{team}/settings` with the field error `This team has reached its member limit.` under `email`; no invitation row is added and no email is queued. A pending invitation in a `Pro` team with 10 members cannot be accepted either: HTTP 302 to `/invitations/{invitation}/{token}` with status `This team has reached its member limit.`; no membership is added and the invitation row stays.

### US4: As a developer, the plan member limit has one source

- Good cases:
  - US4.1: The plan catalog is the only source of the member limits. The `plan` shared prop for a team shows the limit from the catalog (`limits.members` is the number for `Free` and `Pro`, and `"unlimited"` for `Business`), and the invitation boundary uses the same `Team::limit(PlanLimit::Members)` value: a team with `L - 1` members can invite and a team with `L` members cannot. Result: changing the catalog member limit changes both the `plan` prop and the invitation boundary without editing another member limit. The test reads `L` from the plan catalog; it does not use a literal member limit for the boundary.
- Bad cases:
  - US4.2: The invitation handler, invitation response handler, middleware or shared-prop code contains a member limit value of its own instead of calling `Team::limit(PlanLimit::Members)` or `Plan::limit`. Result: the single-source test fails, because the prop and the invitation boundary must agree with the catalog. Do not add a second source of truth for a member limit.

## Packages

### Requirements and search

1. A typed plan catalog in `src/config/` with names, Creem product ids from the environment, features and explicit limits (including unlimited).
2. A subscription table/model that belongs to a team and records whether the subscription is active.
3. Helpers for the plan of a team, feature permission and limit lookup; a team without an active subscription uses the default plan; plan lookup uses the product id and falls back to the default plan with a warning on an unknown id.
4. A shared Inertia `plan` prop and a route middleware that refuses a missing feature with `403 E_PLAN_REQUIRED`.
5. Member-limit enforcement in invitation creation and acceptance (also after a downgrade, with no member removed) and no new screen part.

Looked in the installed Laravel for Rust 0.7.0 docs (`configuration.md`, `middleware.md`, `feature-flags.md`, `errors.md`, `inertia.md`, `logging.md`, `models.md`, `queries.md`, `database.md`, `migrations.md`), `Cargo.toml`, `package.json`, `packages/` (empty), `src/config/`, `src/models/`, `src/http/middleware/`, `resources/js/` and the existing team/invitation handlers. Searched crates.io with `cargo search 'laravel-rust subscription'`, `cargo search 'laravel subscription plan'`, `cargo search 'laravel-rust billing'`, `cargo search 'laravel-rust plans'`, `cargo search 'entitlement quota plan'` and `cargo search creem`; read the candidates with `cargo info --verbose`. Searched npm with `npm search 'plan catalog subscription'`; there is no new screen part or screen library in this issue, so no npm package or shadcn/ui part was needed.

| Candidate | Requirements 1–5 | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Partly as building blocks: typed `Section` config, `Enum` columns, transactions and row locks, middleware, policies, Inertia shared props and the `Codes`/`envelope::fail` convention. `feature-flags` is a rollout system for `#[flag]` functions, not a plan catalog or subscription model. | Already installed. The application writes the catalog, model, helpers, middleware and invitation checks; about 100% of the issue-specific work remains. |
| Application code | Partly: `Team`, `team_user`, `team::member`, the shared team props, `Team` routes, invitation handlers and `TeamInvitation` exist. No plan, subscription or `E_PLAN_REQUIRED` exists. | Build on these parts; the existing parts save well over 80% of the work. |
| [`laravel-rust-subscriptions` 0.3.0](https://crates.io/crates/laravel-rust-subscriptions) | Partly: generic subscriptions, plans, features and quotas, but not this app's team model, config catalog, Creem product ids, shared prop or invitation rules. | MIT, but its manifest requires `laravel-rust` 0.4.0, not 0.7. Ineligible; more than 20% remains. |
| [`rupirate-cashier` 0.7.0](https://crates.io/crates/rupirate-cashier) | Partly: billing over Stripe/Paddle, not Creem; no plan catalog, feature checks, team plan resolution or invitation limit. | MIT, supports `laravel-rust` 0.7, but not Creem and more than 20% of this issue remains. Ineligible. |
| [`purchases-for-rust-laravel` 0.2.0](https://crates.io/crates/purchases-for-rust-laravel) | Not met: Apple/Google/Stripe purchase pipeline, not a plan catalog or team plan checks. | MIT, but its manifest requires `laravel-rust` 0.4, not 0.7. Ineligible. |
| [`sofie-billing` 0.4.0](https://crates.io/crates/sofie-billing) | Partly: plans, entitlements and quotas, but its own client/database stack, not this app's teams, Creem product ids or Laravel integration. | MIT OR Apache-2.0, but no `laravel-rust` dependency and more than 20% of this issue remains. Ineligible. |

**Decision:** Build the catalog, subscription model, helpers, middleware and invitation checks on the installed framework and existing application models. Add no Cargo or npm package and no new shadcn/ui part. Framework version check: `node .agents/skills/checking-framework-version/scripts/check.mjs` gives `RESULT: up-to-date` for installed `laravel-rust` 0.7.0.

## Backend tasks

- [ ] Add `src/config/plans.rs` and `pub mod plans;` in `src/config/mod.rs`. Define `Plan`, `PlanLimits`, `Limit`, `PlanLimit` and `Plans` exactly as in the contract. `Plans` derives `laravel::config::Section` and reads the four optional Creem product id variables from the environment (`CREEM_PRODUCT_ID_PRO_MONTHLY`, `CREEM_PRODUCT_ID_PRO_YEARLY`, `CREEM_PRODUCT_ID_BUSINESS_MONTHLY`, `CREEM_PRODUCT_ID_BUSINESS_YEARLY`), skipping unset or blank values. The catalog values and default plan are in this file only. Expose `Plans::default_plan()`, `Plans::plan_for_product_id(&str) -> Option<Plan>` and `Plan::permits(&str) -> bool`/`Plan::limit(PlanLimit) -> Limit`. `Plan` serializes as `{ "name", "features", "limits" }` and omits `product_ids`; `Limit` serializes as a number for `Limited(n)` and as the string `"unlimited"` for `Unlimited`. Do not add a new `src/app.rs` provider or an application service for this.
- [ ] Add forward-only migration `database/migrations/2026_12_30_000005_create_subscriptions_table.rs` with the `subscriptions` table in the contract. Do not edit shipped migrations. Add `src/models/subscription.rs` with `Subscription`, `SubscriptionStatus` (including `is_active`), re-export them from `src/models/mod.rs`, and keep `Team`'s existing fields and policy unchanged. Put `Subscription::active_for_team(team_id)` or equivalent in the model: the newest row of the team by `id` descending whose status is active; return `None` when there is none.
- [ ] In `src/models/team.rs`, add the helpers `Team::plan(&self) -> laravel::Result<Plan>`, `Team::permits(&self, feature: &str) -> laravel::Result<bool>` and `Team::limit(&self, limit: PlanLimit) -> laravel::Result<Limit>` using `Subscription::active_for_team` and `Plans`. `Team::plan` returns the active subscription's plan from its product id, or the default `Free` plan when there is no subscription. For an active subscription with an unknown product id, return the default plan and log `tracing::warn!(product_id = subscription.product_id.as_str(), team_id = self.id, "Unknown Creem product id; using the default plan")`. Do not log for a team with no active subscription or for an inactive subscription. `Team::permits` and `Team::limit` delegate to the resolved `Plan`.
- [ ] Add `src/http/codes.rs` entry `E_PLAN_REQUIRED => "Your plan does not include this feature."` so it is in `codes::ALL` and `code_texts()`. Add `src/http/middleware/plan.rs` and `pub mod plan;` in `src/http/middleware/mod.rs` with `#[middleware] pub async fn feature(request: Request, next: Next, feature: &'static str) -> laravel::Result<Response>`: read the bound `Team` from the request (`request.bound().await?`), call `team.permits(feature).await?`, return `Err(envelope::fail(403, codes::E_PLAN_REQUIRED))` when false, otherwise `Ok(next.run(request).await)`. Document by usage that it must follow `team::member`; do not change existing route middleware or add a production route that uses it.
- [ ] In `src/http/middleware/handle_inertia_requests.rs`, add the shared `plan` prop from the current team, alongside `current_team`: `plan` is `null` when `current_team` is `None`, otherwise the `Plan` JSON of that team. Use the same current-team resolution as `current_team` (route team first, then `User::current_team`). Keep `current_team`, `teams`, `team_permissions`, `auth`, `status`, `unread_count`, `locale`, `dir`, `translations` and `codes` unchanged in shape. `teams/Members` and `teams/Settings` get no new own page prop.
- [ ] In `src/http/handlers/invitations.rs::store`, after the existing current-member and duplicate-invitation field errors and before `limits::email_to`, read `team.limit(PlanLimit::Members)`. When it is `Limit::Limited(max)`, count all `team_user` rows of the team (owners and members) and, when the count is `>= max`, return `invalid!(email => lang::get!("This team has reached its member limit."))` without creating an invitation or queueing an email. With `Limit::Unlimited`, do nothing. Keep the existing member/duplicate checks before the limit check and leave `resend` and `destroy` unchanged. Do not put a literal member count in the handler; read it from `Team::limit`.
- [ ] In `src/http/handlers/invitation_responses.rs::accept`, keep the existing invitation/team lock and `check_access` flow. After the team lock, if the user is not already a member, read `team.limit(PlanLimit::Members)` and count the team's `team_user` rows under the team lock. When the count is `>= max`, do not attach a membership, do not change `users.current_team_id` and do not delete the invitation; after the transaction, return a redirect to the invitation show page (`/invitations/{invitation}/{token}`) with `status` `lang::get!("This team has reached its member limit.")`. When the count is below `max`, or the limit is `Unlimited`, or the user is already a member, keep the existing accept behavior and status `You joined :team.`. Do not rely on a count read before the team lock.
- [ ] Add `CREEM_PRODUCT_ID_PRO_MONTHLY`, `CREEM_PRODUCT_ID_PRO_YEARLY`, `CREEM_PRODUCT_ID_BUSINESS_MONTHLY` and `CREEM_PRODUCT_ID_BUSINESS_YEARLY` to `.env.example` with placeholder values (`prod_pro_monthly`, `prod_pro_yearly`, `prod_business_monthly`, `prod_business_yearly`) and to `.env.production.example` as blank values with a comment. `src/testing.rs` must not set these; tests that need product ids use `with_envs`.
- [ ] Add the functional tests and the translation checks in the test plan. Update `tests/personal_teams.rs` and `e2e/personal-teams.spec.ts` for the new migration: the pre-teams fixtures must drop `subscriptions` before `teams`, delete migration record `2026_12_30_000005_create_subscriptions_table`, and assert that `subscriptions` is not present. Extend `tests/layout.rs` and `tests/translations.rs` as in the test plan. Do not add an API route, a new `M_*` code, a language file, a subscription factory or seeder, a webhook, a Creem client, a billing page, a new rate limit, or a screen.

## Frontend tasks

- [ ] In `resources/js/types/index.ts`, add the `Plan` interface `{ name: string; features: string[]; limits: { members: number | 'unlimited' } }` and add `plan: Plan | null` to `SharedProps`. Do not add a page, component, shadcn/ui part, route, or visible text. No page reads `plan` in this issue. Run `npm run types:check`, `npm run check` and `npm run build`.

## Contract

### Routes, middleware and request fields

No production route is added or changed. The existing `/teams/{team}/...` routes keep their `Authenticate` → `limits::signed_in()` (120/minute/user) → `RequireVerifiedEmail` → `team::member` stack, and no existing route gains `plan::feature`. The existing `POST /teams/{team}/invitations` route keeps its handler and limit middleware, and `POST /invitations/{invitation}/{token}/accept` keeps its route and middleware.

| Item | Contract |
| --- | --- |
| `plan::feature(feature: &'static str)` | Middleware in `src/http/middleware/plan.rs`, attached after `team::member`: `.middleware(plan::feature("api_keys"))`. Reads the bound `Team` from the request; if `team.permits(feature).await?` is `false`, returns `envelope::fail(403, codes::E_PLAN_REQUIRED)`; otherwise calls `next.run(request)`. A non-member gets 404 from `team::member` before this check. |
| API error body | On an `/api/...` route: HTTP 403 `{ "success": false, "message": "E_PLAN_REQUIRED", "status": 403 }`. On a web route: HTTP 403 Inertia `Error` page `Forbidden`. |
| Test routes for the functional test | The test app adds `GET /api/test/plan-feature/{team}` and `GET /api/test/webhooks-feature/{team}` (inside `routing.api`, so their paths are `/api/test/...`), with `Authenticate`, `team::member` and `plan::feature("api_keys")` or `plan::feature("webhooks")` in that order. It also adds `GET /test/plan-feature/{team}` in `routing.web` with `Authenticate`, `team::member` and `plan::feature("api_keys")` for US2.6. No production handler calls these routes. |
| `POST /teams/{team}/invitations` request fields | No change. `Invite` keeps `email: String` with `#[transform(lowercase)]`, `required`, `email`, `max_length(254)`; extra fields are ignored. The member limit is checked after the current-member and duplicate-invitation checks and before `limits::email_to`; a refused invitation returns 302 to `/teams/{team}/settings` with `errors.email` `This team has reached its member limit.` and creates no row or email. |
| `POST /invitations/{invitation}/{token}/accept` request fields | No change. The route reads no body. When the team is at its member limit and the user is not already a member, it returns 302 to `/invitations/{invitation}/{token}` with `status` `This team has reached its member limit.` and keeps the invitation; otherwise it keeps the existing behavior. |
| `HandleInertiaRequests` | Adds shared prop `plan`; no page gets a new own prop. |

There is no API route for plans or subscriptions and no new `Envelope` response.

### Plan catalog and subscription model

| Item | Contract |
| --- | --- |
| Config module | `src/config/plans.rs`, re-exported as `app::config::plans`. `Plans` derives `laravel::config::Section`. Its four optional env fields are `CREEM_PRODUCT_ID_PRO_MONTHLY`, `CREEM_PRODUCT_ID_PRO_YEARLY`, `CREEM_PRODUCT_ID_BUSINESS_MONTHLY` and `CREEM_PRODUCT_ID_BUSINESS_YEARLY`; an unset or blank variable contributes no product id. |
| Plans | `Free`: name `"Free"`, no product ids, features `[]`, `limits.members = Limited(3)`. `Pro`: name `"Pro"`, product ids from `CREEM_PRODUCT_ID_PRO_MONTHLY` and `CREEM_PRODUCT_ID_PRO_YEARLY` (in that order, omitting unset values), features `["api_keys"]`, `limits.members = Limited(10)`. `Business`: name `"Business"`, product ids from `CREEM_PRODUCT_ID_BUSINESS_MONTHLY` and `CREEM_PRODUCT_ID_BUSINESS_YEARLY` (in that order, omitting unset values), features `["api_keys", "webhooks"]`, `limits.members = Unlimited`. |
| Default and lookup | `Plans::default_plan()` returns `Free`. `Plans::plan_for_product_id(id)` compares `id` with each plan's `product_ids` in catalog order and returns `Some(plan)` or `None`; it never compares against a plan/product name. `Plan::permits(feature)` is true only when `features` contains the string. `PlanLimit::Members` is the only limit. |
| `Limit` | `enum Limit { Limited(u64), Unlimited }`. Serializes as the number for `Limited(n)` and as the string `"unlimited"` for `Unlimited`. Unlimited is an explicit variant, not `Option` or a sentinel number. |
| `Plan` serialization | `{ "name": "Free" \| "Pro" \| "Business", "features": [..], "limits": { "members": <number> \| "unlimited" } }`; `product_ids` is not part of the JSON. |
| `subscriptions` table | `id` generated primary key; `team_id` non-null foreign key to `teams.id` with `ON DELETE CASCADE`; `creem_subscription_id` non-null string, unique; `product_id` non-null string; `status` non-null enumeration `active`, `trialing`, `paid`, `paused`, `expired`, `canceled`, `scheduled_cancel`; `created_at` and `updated_at`; index on `team_id`. |
| `Subscription` model | `src/models/subscription.rs`, `#[model]`, re-exported from `src/models/mod.rs`: `id: u64`, `team_id: u64`, `creem_subscription_id: String`, `product_id: String`, `status: SubscriptionStatus`, `created_at`, `updated_at`. `SubscriptionStatus::is_active()` is true for `active`, `trialing`, `paid` and `scheduled_cancel`, and false for `paused`, `expired` and `canceled`. `Subscription::active_for_team(team_id)` returns the newest row by `id` descending whose status is active, or `None`. |
| Plan helpers | `Team::plan(&self) -> laravel::Result<Plan>`: use `Subscription::active_for_team(self.id)`; no active row → `Plans::default_plan()`; active row → `Plans::plan_for_product_id(&row.product_id)`, and when that is `None` log the warning of US1.5 and return the default plan. `Team::permits(&self, feature: &str) -> laravel::Result<bool>` returns `self.plan().await?.permits(feature)`. `Team::limit(&self, limit: PlanLimit) -> laravel::Result<Limit>` returns `self.plan().await?.limit(limit)`. |
| Member counting | Count all `team_user` rows of the team (both `owner` and `member`). A plan with `Limited(max)` permits an operation only while the count is less than `max`; `Unlimited` never refuses. A downgrade never deletes `team_user` rows or changes `users.current_team_id`. |

### Invitation limit contract

| Operation | Contract |
| --- | --- |
| `POST /teams/{team}/invitations` | After validation, authorization and the existing current-member and duplicate-invitation checks, if `team.limit(PlanLimit::Members)` is `Limited(max)` and the team has `>= max` members, redirect back to `/teams/{team}/settings` with `errors.email` = `This team has reached its member limit.` (exact text from `lang::get!`). No invitation row, no queued email, and the old email stays in the field. Otherwise keep the existing behavior. |
| `POST /invitations/{invitation}/{token}/accept` | In the existing transaction, with the team row locked, if the user is not already a member and the team limit is `Limited(max)` and the team has `>= max` members, do not attach a membership, do not update `users.current_team_id`, do not delete the invitation, and return 302 to `/invitations/{invitation}/{token}` with `status` = `This team has reached its member limit.`. If the user is already a member, or there is room, keep the existing accept behavior (`You joined :team.`) and delete the invitation. |
| Resend, cancel and decline | Unchanged; they do not check the member limit and create no member. |
| Concurrency | `accept` counts under the locked team row, so two concurrent accepts can create at most `max` members; no count read before the lock may authorize acceptance. `store` check is read-only; acceptance re-checks the limit. |

### Page props

| Page | Prop | Shape | Value |
| --- | --- | --- | --- |
| Any Inertia page | `plan` (shared) | `{ "name": string, "features": string[], "limits": { "members": number \| "unlimited" } } \| null` | The plan of the current team (route team first, else the user's current team), resolved by US1; `null` when there is no current team or for a guest. No `product_ids`. |
| `teams/Members`, `teams/Settings` | no new own prop | — | Keep existing own props (`members`, `invitations`). |

`teams/Settings` and `teams/Members` still receive the existing shared props; `plan` is added to the shared props of every page.

### Message codes

| Code | English text | Use |
| --- | --- | --- |
| `E_PLAN_REQUIRED` | Your plan does not include this feature. | New `src/http/codes.rs` entry; returned by `plan::feature` as `envelope::fail(403, codes::E_PLAN_REQUIRED)` on API routes; included in `codes` and translated by `code_texts()`. |

No new `M_*` code, no envelope shape change.

### Text keys

Each key is its English text. Page texts use `t()` in `resources/js/` and must be in `PAGE_TEXTS` in `src/lang.rs`; server/validation texts use `lang::get!` and must not be in `PAGE_TEXTS`.

#### Page texts (`PAGE_TEXTS` and `t()`)

None. This issue adds no visible page text and no new page.

#### Server, validation and code texts (`lang::get!`, framework messages and `codes.rs`; not in `PAGE_TEXTS`)

| Key | English text | Use |
| --- | --- | --- |
| `This team has reached its member limit.` | This team has reached its member limit. | new; `errors.email` in `invitations::store` and `status` in `invitation_responses::accept` |
| `Your plan does not include this feature.` | Your plan does not include this feature. | new; `E_PLAN_REQUIRED` in `src/http/codes.rs` (translated in `codes`/`code_texts()`) |
| `Unknown Creem product id; using the default plan` | Unknown Creem product id; using the default plan | new; warning log message (not shown to a user; structured fields `product_id` and `team_id`) |

No language file is added.

### Roles and names that the frontend and the tester share

| Element | Role and name |
| --- | --- |
| Shared plan prop | `plan` object with keys `name`, `features`, `limits`; `limits.members` is a number or `"unlimited"`; `plan` is `null` without a current team |
| Protected API route in tests | 403 JSON with `success: false`, `message: "E_PLAN_REQUIRED"`, `status: 403`; success is 200 |
| Invitation field error at the member limit | `errors.email` text `This team has reached its member limit.`; control has `aria-invalid="true"` and the error as its accessible description; no invitation row or email |
| Invitation accept refusal at the member limit | Redirect to `/invitations/{invitation}/{token}`; `AuthLayout` `role="status"` alert shows `This team has reached its member limit.`; invitation row and membership count stay |
| Success messages | Existing `The invitation has been sent.` and `You joined :team.` toasts/status unchanged |

## Test plan

Add `tests/plans.rs` for the plan, middleware and invitation-limit functional tests, `tests/plan_logs.rs` (one test with `app.init_logging()`, because the logger belongs to the process) for the unknown-product warning, and `e2e/plans.spec.ts` for the visible invitation-limit browser test. Extend `tests/layout.rs` for `plan: null` on a guest page and `tests/translations.rs` for the new server text and code text. Update `tests/personal_teams.rs` and `e2e/personal-teams.spec.ts` for the new `subscriptions` table in their pre-teams fixtures. Use factory users and teams (`User::factory().create()`, `Team::factory().named(..).owner(..).member(..)`), real database writes and HTTP requests, and never assume ID 1. For subscriptions, insert with `create!(Subscription { team_id, creem_subscription_id, product_id, status })` and a distinct `creem_subscription_id` per row. Use a custom app builder in `tests/plans.rs` that calls `app::testing::configure().with_envs([...])` with the four product ids set to `prod_pro_monthly`, `prod_pro_yearly`, `prod_business_monthly`, `prod_business_yearly` and adds the test routes with `with_routing`; `src/testing.rs` is not changed. For the warning test use the `tests/logs.rs` JSON daily-log pattern with `LOG_LEVEL=info` and assert the warn line has `fields.product_id = "prod_unknown"`, `fields.team_id = <team id>` and the exact message; do not call `init_logging()` in `tests/plans.rs`. The browser test file uses its own isolated database and app server (`createDatabase`, `uniqueDatabaseName`, `databaseUrlFor`, `dropDatabase`, `migrate --force`, `startAppServer` with `QUEUE_CONNECTION=sync`, `createAccount`, SQL fixtures, and `dropDatabase` in `finally`), as `e2e/invitations.spec.ts` does. There are no production page changes and no new unit test: every case is reachable through HTTP, the test route or the invitation handlers.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | `tests/plans.rs`: create Ada and a team `Acme` with no subscription; `GET /teams/{acme}/dashboard` as Ada → 200 Inertia, `plan` equals `{"name":"Free","features":[],"limits":{"members":3}}`; `GET /login` as guest → `plan` is `null`; extend `tests/layout.rs` `a_guest_page_has_no_team` with `plan: null`. | None: no page shows the plan in this issue. | None |
| US1.2 | `tests/plans.rs`: insert subscriptions with each of `prod_pro_monthly`, `prod_pro_yearly`, `prod_business_monthly`, `prod_business_yearly` on separate teams with Ada as owner; keep Ada's current team personal; `GET /teams/{team}/dashboard` as Ada for each team → `plan` is `Pro` or `Business` exactly as in the contract, and the route team (not Ada's current team) decides `plan`. | None: no page shows the plan. | None |
| US1.3 / US1.4 | `tests/plans.rs`: with an active `Pro` subscription, update its `status` through `active`, `trialing`, `paid`, `scheduled_cancel` (expect `Pro`) and `paused`, `expired`, `canceled` (expect `Free`); add an older active `Pro` and a newer `canceled` `Business` (expect `Pro`), then a newer active `Business` (expect `Business`). | None: no page shows the plan. | None |
| US1.5 | `tests/plan_logs.rs`: one test with the JSON daily logger and the same four product env vars; create a team and an active subscription with product id `prod_unknown`; `GET /teams/{team}/dashboard` → shared `plan` is `Free`, and the log has a `warn` line with `fields.product_id = "prod_unknown"`, `fields.team_id = <team id>` and message `Unknown Creem product id; using the default plan`. Also check a team without a subscription and a team with an inactive subscription log no such warning in the same test. | None: warning is a server log. | None |
| US1.6 / US1.7 | `tests/plans.rs`: outsider `GET /teams/{team}/dashboard` → 404 Inertia `Error`/`error.status` 404 and no plan/team data; a subscription with an empty or unknown product id maps to `Free` and never errors; `Plans::plan_for_product_id` never matches a plan name. | None: no page shows the plan. | None |
| US2.1 / US2.2 | `tests/plans.rs`: with the test app routes, an active `Pro` team requests `/api/test/plan-feature/{team}` → 200; a `Business` team requests `/api/test/webhooks-feature/{team}` → 200. | None: test-only routes have no page. | None |
| US2.3 / US2.4 | `tests/plans.rs`: `Free`, `paused`, `expired`, `canceled` and unknown-product teams request `/api/test/plan-feature/{team}` → 403 JSON `{ "success": false, "message": "E_PLAN_REQUIRED", "status": 403 }`; a `Pro` team requests `/api/test/webhooks-feature/{team}` → the same 403 JSON; assert the handler did not run. | None: test-only routes have no page. | None |
| US2.5 / US2.6 | `tests/plans.rs`: an outsider requests the protected API route → 404, not 403; a guest gets 401 JSON `{ "success": false, "message": "E_UNAUTHENTICATED", "status": 401 }`; a test web route with `plan::feature("api_keys")` returns 403 Inertia `Error` with `error.status` 403 for a Free team. | None: no production route is gated. | None |
| US3.1 | `tests/plans.rs`: `Free` team with Ada owner and one member; `POST /teams/{team}/invitations` → 302 to `team_settings::edit` with status `The invitation has been sent.`, one row and one queued email; accept → 302 to `team_dashboards::show` with status `You joined Acme.`, 3 `team_user` rows and member's `current_team_id = team.id`. | `e2e/plans.spec.ts` US3: an isolated Free team at its member limit shows the email field error on `/teams/{team}/settings`; a second Free team with room invites a new person, then the person is refused on the invitation page after the team is full (status alert `This team has reached its member limit.`), with no extra membership and the invitation row still present. | None |
| US3.2 | `tests/plans.rs`: `Business` team with 4 members and a subscription product id `prod_business_monthly`; invite and accept one new person → 5 members and `You joined Acme.`. | Covered by US3.1 browser test setup for the Free team; no separate browser step for unlimited. | None |
| US3.3 / US3.6 | `tests/plans.rs`: `Business` team with 4 members and a pending invitation; set the subscription to `canceled`; `GET /teams/{team}/dashboard` has `plan` `Free` and all 4 memberships and `current_team_id` values unchanged; `POST /teams/{team}/invitations` for a new address gives `errors.email` `This team has reached its member limit.`; accept the pending invitation → 302 to the invitation page with status `This team has reached its member limit.`, 4 members, invitation row still present and no `current_team_id` change. | None: the downgrade is a database fixture step; the visible limit error is covered in US3.1. | None |
| US3.4 | `tests/plans.rs`: `Free` team with 3 members; `POST /teams/{team}/invitations` for a new email → 302 back to `/teams/{team}/settings` with `assert_invalid(&["email"])`, exact message `This team has reached its member limit.`, old input present, no invitation row and no queued email; a 2-member Free team can still invite. | `e2e/plans.spec.ts`: as in US3.1, fill the Email field on the team settings page, assert the field error `This team has reached its member limit.`, `aria-invalid`, accessible description, URL `/teams/{team}/settings`, and no invitation row. | None |
| US3.5 | `tests/plans.rs`: `Free` team with 2 members and an invitation (created by the handler or inserted with a matching token); add a third member; accept → 302 to `/invitations/{invitation}/{token}`, session `status` `This team has reached its member limit.`, no new membership, `current_team_id` unchanged, invitation row still present; then move the team to a plan with room (active `Business` subscription) and accept again → 302 to `team_dashboards::show`, `You joined Acme.`, 4 members, invitation gone. | `e2e/plans.spec.ts`: after the invitation is created for a 2-member Free team, add a third member with SQL, open the invitation link as the invited verified user, click `Accept invitation`, assert the `AuthLayout` status `This team has reached its member limit.`, no extra membership and the invitation row still present. | None |
| US3.7 | `tests/plans.rs`: `Free` team with 3 members and a pending invitation; submitting the pending address or a member address → the exact existing `An invitation has already been sent to this email address.` or `This person is already a member of this team.` field error, no extra row/email. | None: existing invitation tests cover the member/duplicate UI and the functional test covers the precedence. | None |
| US3.8 / US3.9 | `tests/plans.rs`: `Pro` team (active `prod_pro_monthly`) with 9 members invites a new address → 302 to `team_settings::edit` with status `The invitation has been sent.`, one row and one email; accept → 302 to `team_dashboards::show` with status `You joined Acme.` and 10 `team_user` rows. With 10 members, invite a new address → 302 back to `team_settings::edit` with `errors.email` `This team has reached its member limit.`, no row and no email; accept a pending invitation → 302 to the invitation page with the same status, no new membership and the invitation row still present. | None: the `Free` limit browser flow covers the visible field error and status; the `Pro` boundary is functionally covered. | None |
| US4.1 / US4.2 | `tests/plans.rs`: `the_plan_member_limit_is_a_single_source`: read the plan catalog through `app.config().section::<Plans>()`; assert the `plan` shared prop `limits.members` for `Free`, `Pro` and `Business` equals the catalog's `Plan::limit(PlanLimit::Members)` serialization (`3`, `10`, `"unlimited"`); for each finite catalog limit `L`, build a team with `L - 1` members and assert an invitation is allowed, then build a team with `L` members and assert it is refused. Derive `L` from the catalog, not from literals, so the test fails if the shared prop or invitation boundary uses a different member limit. | None: the single-source check is backend-only. | None |
| Migration fixtures | `tests/personal_teams.rs` and `e2e/personal-teams.spec.ts`: dropping the pre-teams schema drops `subscriptions` first, removes the `2026_12_30_000005_create_subscriptions_table` migration record, and asserts `subscriptions` is absent. | The same e2e fixture asserts the `subscriptions` table is absent before teams migrations run. | None |
| Translation | Extend `tests/translations.rs` with a German test: the `codes` shared prop has `E_PLAN_REQUIRED` translating to `[de] Your plan does not include this feature.`; a Free team at its member limit gets `errors.email` `[de] This team has reached its member limit.`; accepting a pending invitation at the limit gets session `status` `[de] This team has reached its member limit.`. | None: browser runs in English. | None |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm run types:check`, `npm run check`, `npm run build` and `npm run test:e2e` with PostgreSQL and Mailpit. The new browser test file must not use the shared Playwright database.

## Out of scope

- The Creem API client and checkout (#20), webhooks and subscription state updates (#21), the billing page (#22), usage counts and `E_PLAN_LIMIT_REACHED` (#23), limit warnings (#24) and billing closure/seed states (#25).
- A real app route that requires a plan feature; the middleware is tested with test-only routes. No new API route, `M_*` code, envelope shape or rate limit.
- A new plan management page, plan cards, a screen part, shadcn/ui components, a new page, or any visible plan display.
- Removing members on downgrade, proration, changing `users.current_team_id` on downgrade, changing member roles, or changing team/account deletion.
- A subscription factory, a seeder, a language file, an admin plan editor, or a plan change endpoint.

## Decisions

The owner accepted all recommended answers.

1. **Example catalog values and environment variable names.** `Free` has 3 members and no features; `Pro` has 10 members and feature `api_keys`; `Business` has unlimited members and features `api_keys` and `webhooks`. The environment variables are `CREEM_PRODUCT_ID_PRO_MONTHLY`, `CREEM_PRODUCT_ID_PRO_YEARLY`, `CREEM_PRODUCT_ID_BUSINESS_MONTHLY` and `CREEM_PRODUCT_ID_BUSINESS_YEARLY`; unset or blank values are skipped.
2. **Subscription record fields and active statuses.** The table stores `team_id`, `creem_subscription_id` (unique), `product_id` and `status` in `active`, `trialing`, `paid`, `paused`, `expired`, `canceled`, `scheduled_cancel`. `active`, `trialing`, `paid` and `scheduled_cancel` give access; `paused`, `expired` and `canceled` fall back to the default plan.
3. **Shared `plan` prop shape.** `{ name, features, limits }`, `limits.members` is a number or `"unlimited"`, and `null` with no current team.
4. **Invitation limit refusal.** Count current `team_user` rows only; pending invitations do not count. `store` refuses with `errors.email` `This team has reached its member limit.`. `accept` refuses with a redirect to the invitation page and the same text as `status`, keeping the invitation and making no membership or current-team change. Resend and decline stay unchanged.
5. **Plan middleware behavior.** Returns `envelope::fail(403, E_PLAN_REQUIRED)`. API routes show the code in JSON; web pages use the existing 403 Inertia `Forbidden` error page.

## Open questions

None.
