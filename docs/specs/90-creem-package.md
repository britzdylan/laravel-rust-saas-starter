# #90 Creem package: add the crate, the configuration and the profiles

## Goal

An application can add the `laravel-creem` package, start without Creem settings, configure one or more Creem accounts as profiles, and select a profile or pass inline profile settings to the `Creem` service. This issue adds the package crate, the configuration section, the `Creem` service and the configuration errors. It adds no HTTP client, route, webhook, database table, page or translation text.

Depends on nothing. Part of #89. Framework version check: installed `laravel-rust` 0.7.0, newest release 0.7.0 (`RESULT: up-to-date`).

## User stories

There is no screen in this issue. The result of each case is a Rust value, an error or a command result that a test reads. A "package app" is an application built with `Application::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_providers(|providers| providers.add(CreemServiceProvider))`. The "root app" is the application in this repository (`app::testing::configure()`), which registers `CreemServiceProvider` in `src/app.rs`.

### US1: As an application developer, I can install the package and start my application without Creem settings

- Good cases:
  - US1.1: The root app starts with `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET` and `CREEM_TEST_MODE` unset or blank. Result: the application boots and resolves the `Creem` singleton; `creem.is_configured()` is `false`. The `CreemConfig` section has a `default` profile with `api_key = None`, `webhook_secret = None` and `test_mode = true`.
  - US1.2: The package app reads `CREEM_API_KEY=creem_key_123`, `CREEM_WEBHOOK_SECRET=creem_secret_456` and `CREEM_TEST_MODE=false`. Result: the `default` profile has `api_key = Some("creem_key_123")`, `webhook_secret = Some("creem_secret_456")` and `test_mode = false`; `creem.is_configured()` is `true`. With only `CREEM_API_KEY` set, `test_mode` is `true`.
  - US1.3: The package app reads `CREEM_API_URL=https://api.example.test/v1`, `CREEM_TEST_API_URL=https://test-api.example.test/v1` and `CREEM_WEBHOOK_PATH=/hooks/creem`. Result: `CreemConfig` has those three strings. With those variables unset or blank, the values are `https://api.creem.io/v1`, `https://test-api.creem.io/v1` and `/creem/webhook`. In both cases `timeout` is 30 seconds, `retry_times` is 3 and `retry_sleep` is 100 milliseconds.
- Bad cases:
  - US1.4: The package app starts with `CREEM_API_KEY` equal to `""`. Result: the application starts; the default profile has `api_key = None`; `creem.is_configured()` is `false`. It is the same as an unset key.
  - US1.5: The package app starts with `CREEM_API_KEY` equal to `"   "` (spaces only). Result: the application starts; the default profile has `api_key = None`; `creem.is_configured()` is `false`. A whitespace-only key is not a configured key.

### US2: As an application developer, I can add named profiles and select one for a Creem call

- Good cases:
  - US2.1: The root app uses `with_config` to insert a `product_a` profile with `api_key = Some("product_a_key")`, `test_mode = false` and `webhook_secret = Some("product_a_secret")`, through `config.section_mut::<CreemConfig>().profiles.insert("product_a".to_owned(), profile)`. Result: `app.config().section::<CreemConfig>().profiles` has the keys `default` and `product_a`; `creem.profile("product_a")` returns `Ok` and the returned value has `is_configured() == true`; the root service's `is_configured()` and the `default` profile do not change.
  - US2.2: The package app has a `default` profile with `api_key = Some("default_key")` and a `product_a` profile with `api_key = Some("product_a_key")`. Result: `creem.profile("default")` returns `Ok` with `is_configured() == true`; `creem.profile("product_a")` returns `Ok` with `is_configured() == true`. Each call returns a new value and does not change the service.
  - US2.3: `creem.with_config(CreemProfile { api_key: Some("inline_key"), test_mode: false, webhook_secret: None })` runs. Result: `Ok(Creem)` with `is_configured() == true`. A valid API key is enough; the webhook secret may be `None`.
- Bad cases:
  - US2.4: `creem.profile("missing")` runs for a profile that is not in `CreemConfig.profiles`. Result: `Err(CreemError::ProfileNotFound("missing".to_owned()))`. Its `to_string()` is `Creem profile 'missing' not found in configuration.`.
  - US2.5: The `default` profile has a valid key, but `product_a` has `api_key = Some("   ")` (or `Some("")` or `None`). `creem.profile("product_a")` runs. Result: `Err(CreemError::MissingApiKey)`. It does not fall back to the default key. Its `to_string()` is `Creem API key is required but not configured.`.
  - US2.6: The `default` profile has `api_key = Some("default_key")`. `creem.with_config(CreemProfile { api_key: None, test_mode: true, webhook_secret: None })`, then the same with `Some("")`, then `Some("   ")` run. Result: each returns `Err(CreemError::MissingApiKey)`; the `default` profile in `CreemConfig` still has `api_key = Some("default_key")`; `creem.is_configured()` is still `true`.

### US3: As an application developer, no Debug output contains an API key or a webhook secret

- Good cases:
  - US3.1: A `CreemProfile` has `api_key = Some("key_sentinel_xyz")`, `webhook_secret = Some("secret_sentinel_xyz")`; a `CreemConfig` has this profile as `default` and a `product_a` profile with `key_product_sentinel` and `secret_product_sentinel`; the service, `creem.profile("product_a")` and `creem.with_config(..)` have these values. Result: `format!("{:?}", profile)`, `format!("{:?}", config)`, `format!("{:?}", service)`, `format!("{:?}", named)` and `format!("{:?}", inline)` each contain the type name (`CreemProfile`, `CreemConfig` or `Creem`) and contain none of the four sentinel strings. Debug output with `None` keys and secrets also contains no panic and no sentinel.
- Bad cases:
  - US3.2: A key or secret string appears in the `Debug` output of `CreemConfig`, `CreemProfile` or `Creem` (for example because one type derives `Debug` instead of redacting). Result: the case fails; every one of the three types must use a manual `Debug` that hides `api_key` and `webhook_secret`.

### US4: As a developer, the package tests run as part of the repository test suite

- Good cases:
  - US4.1: `cargo test` runs at the repository root (no `--workspace` flag). Result: Cargo runs the test targets under `packages/laravel-creem/tests/` and they pass. `cargo test -p laravel-creem` also passes with `laravel-rust` default features off. `cargo metadata --no-deps` lists package `laravel-creem` version `0.1.0` in the workspace and in the default members; `packages/laravel-creem/Cargo.toml` has `publish = false`.
- Bad cases:
  - US4.2: A package test target is not compiled by root `cargo test` because `packages/laravel-creem` is missing from the workspace or from `default-members`. Result: the case fails; the package must be a workspace member and a default member, with its tests under `packages/laravel-creem/tests/`.

## Packages

### Requirements

1. A new Rust crate `laravel-creem` in `packages/laravel-creem`, version `0.1.0`, `publish = false`, in the existing workspace, with a `ServiceProvider` that the root application registers through `with_providers`.
2. A configuration section with an unbounded set of named profiles and settings for API URLs, timeout, retries and webhook path; read the listed environment variables with the listed defaults.
3. A profile type with API key, test mode and webhook secret; empty and whitespace-only keys are the same as no key; no `Debug` output contains a key or secret.
4. A `Creem` singleton with `profile(name)`, `with_config(profile)` and `is_configured()`, plus `CreemError` with `ProfileNotFound` and `MissingApiKey`.
5. Root `cargo test` runs the package tests.

### Search and candidates

Looked in the installed framework's `packages.md`, `configuration.md`, `container.md` and source (`laravel-rust` 0.7.0, `laravel-rust-core` 0.7.0), `Cargo.toml`, `package.json`, `packages/` (only `.gitkeep`), `src/app.rs`, `src/config/`, and the package source of `laravel-cashier` 0.8.0 for a package pattern. Searched crates.io with `cargo search creem`, `cargo search laravel-creem`, `cargo search 'laravel-rust creem'`, `cargo search 'creem billing'`, `cargo search 'billing creem'` and `cargo search 'payment provider'`; `cargo info laravel-creem` finds no crate. The installed registry has no Creem crate. Searched npm with `npm search creem`; only the TypeScript Creem SDK and webhook helper packages exist, and this issue has no frontend.

| Candidate | Meets | Eligibility and work left |
| --- | --- | --- |
| Installed `laravel-rust` 0.7.0 | Partly: `ServiceProvider`, `Config::set` and `section_mut`, `Env`, `ExactDuration`, `Registrar::singleton` and the `Debug` redaction pattern. Not met: the Creem crate, types, configuration and service. | Already installed. The framework supplies the provider, config and container machinery; the package code is still ours. |
| Application `src/config/` and `src/app.rs` | Partly: the app has a workspace section for packages, `with_providers` and existing config sections. Not met: no Creem package crate exists. PR #88 is closed and not merged; master has no application `Creem` section. | Build the crate and register its provider in `src/app.rs`. |
| `thiserror` 2 (existing dependency in `Cargo.toml`) | Met for `CreemError`'s `Display` and `Error` implementations. | Use the existing dependency; this is not a feature package. |
| crates.io candidates | Not met: no crate named `laravel-creem` or Creem Rust crate exists; general payment crates do not provide the Creem package, configuration profiles or service. | No candidate is eligible; more than 20% remains. |

Share of work that we must write: about 100% of the issue-specific code (the crate, configuration, profiles, service, errors and tests). **Decision: build `packages/laravel-creem` on the installed framework and `thiserror`. Add no external package, no frontend package and no shadcn/ui part.** Framework version check: `node .agents/skills/checking-framework-version/scripts/check.mjs` gives `RESULT: up-to-date` for `laravel-rust` 0.7.0.

## Backend tasks

- [ ] Create `packages/laravel-creem/Cargo.toml` with package name `laravel-creem`, version `0.1.0`, `edition = "2024"`, `rust-version = "1.99"`, `publish = false`; dependencies `laravel-rust = { version = "0.7", default-features = false }` and `thiserror = "2"`. Do not enable `database`, `inertia`, `minijinja` or any other framework feature in the package. The package has no database tables, no `build.rs`, no README and no LICENSE in this issue (#98 adds those).
- [ ] Add the package library in `packages/laravel-creem/src/lib.rs` (you may split it into modules) and export exactly these public items at the crate root: `Creem`, `CreemConfig`, `CreemProfile`, `CreemError`, `CreemServiceProvider`. Define the fields, types, `Clone` derives, manual `Debug` implementations, error variants and methods exactly as in the contract. Do not add a `Section` derive to `CreemConfig`; the number of profiles is not fixed.
- [ ] Implement `CreemServiceProvider as ServiceProvider`:
  - `config(&self, config: &mut Config, env: &Env)`: build `CreemConfig` with `config.set(..)`. Insert exactly one `"default"` profile from `CREEM_API_KEY`, `CREEM_TEST_MODE` (default `true`) and `CREEM_WEBHOOK_SECRET`. Read `CREEM_API_URL`, `CREEM_TEST_API_URL` and `CREEM_WEBHOOK_PATH` with the contract defaults. Set `timeout` to 30 seconds, `retry_times` to 3 and `retry_sleep` to 100 milliseconds. Trim `api_key` and `webhook_secret`; an empty or whitespace-only value becomes `None`.
  - `register(&self, app: &mut Registrar)`: register one `Creem` singleton whose factory clones `app.config().section::<CreemConfig>()` and constructs `Creem` for the `default` profile. Construction must not fail when the default profile has no key; the service must resolve with `is_configured() == false`. Do not register routes, middleware, commands, migrations, views, events, listeners or checks at boot. Do not call `config.discover`.
- [ ] Implement `Creem` with private fields and the three public methods of the contract. `profile(name)` looks up `self.config.profiles`, returns `ProfileNotFound(name)` when absent, returns `MissingApiKey` when the profile key is absent or only spaces, and otherwise returns a new `Creem` with that profile and the same config. `with_config(profile)` returns `MissingApiKey` for an absent or whitespace-only key and otherwise returns a new `Creem` with the normalized inline profile and the same config. Neither method mutates the receiver or the config. `is_configured()` is true when the active profile has a non-empty trimmed key. The default service uses the `default` profile when present; if the section has no `default` profile, it uses an empty profile and `is_configured()` is false.
- [ ] Implement `CreemError` with `ProfileNotFound(String)` and `MissingApiKey`, the derives and exact `Display` texts of the contract. Do not add HTTP, API, connection or decode error variants in this issue (#91 adds them).
- [ ] Add `laravel-creem = { path = "packages/laravel-creem" }` to `[dependencies]` in the root `Cargo.toml`. Update `Cargo.lock` by building; do not edit the lock by hand. The workspace `members` and `default-members` already use `packages/*`, so do not change the workspace tables.
- [ ] In `src/app.rs::configure`, import `laravel_creem::CreemServiceProvider` and add `.with_providers(|providers| { providers.add(CreemServiceProvider); })` to the builder chain. Keep all existing providers, services, middleware, routing, logging and error setup unchanged. Do not add an application `src/config` section for Creem and do not change `src/config/plans.rs`.
- [ ] Do not add `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET`, `CREEM_TEST_MODE`, `CREEM_API_URL`, `CREEM_TEST_API_URL` or `CREEM_WEBHOOK_PATH` to `.env.example`, `.env.production.example` or `README.md` in this issue (#99 adds the example environment entries). Do not add a route, middleware, limit, message code, language file, translation text, page, migration, mail view, command, webhook handling or HTTP client.

## Frontend tasks

None. This issue adds no page, component, style, type, shadcn/ui part or npm package, and changes no file under `resources/`.

## Contract

### Package and application wiring

| Item | Contract |
| --- | --- |
| Package | `packages/laravel-creem/Cargo.toml`: `name = "laravel-creem"`, `version = "0.1.0"`, `publish = false`, `edition = "2024"`, `rust-version = "1.99"`. Dependencies: `laravel-rust = { version = "0.7", default-features = false }`, `thiserror = "2"`. No framework features, no database tables, no `build.rs`. |
| Root dependency | Root `Cargo.toml` has `laravel-creem = { path = "packages/laravel-creem" }` under `[dependencies]`. The existing `[workspace] members = ["packages/*"]` and `default-members = [".", "packages/*"]` stay unchanged. |
| Provider registration | `src/app.rs::configure()` calls `.with_providers(|providers| { providers.add(CreemServiceProvider); })`. The application still starts with no Creem environment variables. |
| Public exports | `laravel_creem::{Creem, CreemConfig, CreemProfile, CreemError, CreemServiceProvider}`. |

### Configuration and profile types

| Type or field | Type | Source and default | Rules |
| --- | --- | --- | --- |
| `CreemProfile.api_key` | `Option<String>` | `CREEM_API_KEY`, default `None` | The provider trims the environment value; empty or whitespace-only becomes `None`. The service also trims a profile's key when it reads it in `profile`, `with_config` or `is_configured`. |
| `CreemProfile.test_mode` | `bool` | `CREEM_TEST_MODE`, default `true` | Read with `Env::get::<bool>()`; unset or blank uses `true`. |
| `CreemProfile.webhook_secret` | `Option<String>` | `CREEM_WEBHOOK_SECRET`, default `None` | The provider trims the environment value; empty or whitespace-only becomes `None`. A profile read by `profile`/`with_config` also gets its secret trimmed. |
| `CreemConfig.profiles` | `BTreeMap<String, CreemProfile>` | Built by the provider | Always contains the key `"default"` after the provider's `config` hook. Applications add more names with `config.section_mut::<CreemConfig>().profiles.insert(name, profile)`. |
| `CreemConfig.api_url` | `String` | `CREEM_API_URL`, default `https://api.creem.io/v1` | Blank or unset uses the default. |
| `CreemConfig.test_api_url` | `String` | `CREEM_TEST_API_URL`, default `https://test-api.creem.io/v1` | Blank or unset uses the default. |
| `CreemConfig.webhook_path` | `String` | `CREEM_WEBHOOK_PATH`, default `/creem/webhook` | Blank or unset uses the default. |
| `CreemConfig.timeout` | `laravel::time::ExactDuration` | No environment variable; default 30 seconds | Applications change it with `config.section_mut::<CreemConfig>()` in `with_config`. |
| `CreemConfig.retry_times` | `u32` | No environment variable; default 3 | Same. |
| `CreemConfig.retry_sleep` | `laravel::time::ExactDuration` | No environment variable; default 100 milliseconds | Same. |
| `CreemConfig.webhook_path` use | — | — | This issue only stores the value. No route uses it until #96. |

`CreemProfile` and `CreemConfig` derive `Clone`; `CreemProfile` also derives `PartialEq, Eq`. Their fields are public. `CreemConfig` does not derive `Section`. `CreemProfile` and `CreemConfig` use manual `fmt::Debug` implementations. For a present key or secret, Debug shows `Some("[redacted]")`; for an absent one it shows `None`. Profile names, `test_mode`, URLs, timeout, retry values and webhook path are not secrets and may appear. No raw API key or webhook secret appears in `Debug` of `CreemConfig`, `CreemProfile` or `Creem`, including when nested in another of these types.

### Service API

`Creem` has private fields, derives `Clone` and uses a manual `fmt::Debug` that hides all keys and secrets.

| Item | Contract |
| --- | --- |
| Singleton | One `Creem` per application, registered in `CreemServiceProvider::register` with `app.singleton(..)`. It resolves when the application has no Creem settings. |
| `profile(&self, name: &str) -> Result<Creem, CreemError>` | Looks up `name` in the config's `profiles`. Missing name → `Err(CreemError::ProfileNotFound(name.to_owned()))`. Profile present but `api_key` absent, empty or whitespace-only → `Err(CreemError::MissingApiKey)`. Otherwise → `Ok` with a new `Creem` whose active profile is the named profile (with its trimmed key and secret) and the same config. Does not mutate `self` or the config. |
| `with_config(&self, profile: CreemProfile) -> Result<Creem, CreemError>` | `profile.api_key` absent, empty or whitespace-only → `Err(CreemError::MissingApiKey)`. Otherwise → `Ok` with a new `Creem` whose active profile is the normalized inline profile and the same config. Does not mutate `self`, the service singleton or the config's `default` profile. |
| `is_configured(&self) -> bool` | `true` when the active profile's `api_key`, after trimming, is a non-empty string; otherwise `false`. For the singleton this is the `default` profile. |
| Default service profile | The singleton starts with the `default` profile from `CreemConfig.profiles`. If the section has no `default` profile (an application replaced it), the service still resolves with an empty profile and `is_configured() == false`; `profile("default")` then returns `ProfileNotFound("default")`. |

### Errors

| Variant | Fields | `Display` text, exact | When |
| --- | --- | --- | --- |
| `CreemError::ProfileNotFound` | one `String` (the requested name) | `Creem profile '{0}' not found in configuration.` | `profile(name)` for a name not in `profiles`. |
| `CreemError::MissingApiKey` | none | `Creem API key is required but not configured.` | `profile(name)` for a known profile with no usable key; `with_config(profile)` with an empty or whitespace-only key. |

`CreemError` derives `Debug, Clone, PartialEq, Eq` and implements `std::error::Error` (through `thiserror::Error`). Do not add other variants in this issue.

### Routes, request fields, page props, message codes and text keys

None. This issue adds no route, request field, validation rule, page prop, Inertia shared prop, message code, text key, language file, email, notification or frontend change.

## Test plan

Add package integration tests under `packages/laravel-creem/tests/` (`tests/common/mod.rs` for `configure()` and `create()`, `tests/config.rs` for configuration and profiles, and `tests/service.rs` for the service, errors and Debug output) and a root functional test in `tests/creem_package.rs` for the provider registration and application-level `with_config`. Package tests use `Application::configure().for_testing(env!("CARGO_MANIFEST_DIR")).with_providers(|providers| providers.add(CreemServiceProvider))` as in `packages.md`. Each package test sets every `CREEM_*` variable it depends on with `with_envs([..])`, using an empty string for an unset value, so tests do not depend on the developer's environment or a `.env` file. Package tests need no database, network or fakes. The root test uses `app::testing::configure()` with explicit blank `CREEM_*` values, so it needs the test database like other root functional tests. Read `Creem` with `app.resolve::<laravel_creem::Creem>().await` and call its methods through `Inject<Creem>` dereference. Compare `ExactDuration` values with `std::time::Duration` (`Duration::from_secs(30)`, `Duration::from_millis(100)`) or with `30.seconds()`/`100.milliseconds()` using `laravel::time::ToSpan`. There are no browser tests because this issue has no page, route or HTTP response. There are no unit tests because the package's public integration tests reach every case.

| Case | Functional test | Browser test | Unit test (only for a gap, with the reason) |
| --- | --- | --- | --- |
| US1.1 | Root `tests/creem_package.rs`: `the_root_app_starts_without_creem_settings` builds `app::testing::configure().with_envs([("CREEM_API_KEY", ""), ("CREEM_WEBHOOK_SECRET", ""), ("CREEM_TEST_MODE", "")]).create()`; resolves `Creem`; asserts `is_configured()` is `false`; reads `app.config().section::<CreemConfig>()` and asserts the `default` profile has `api_key == None`, `webhook_secret == None`, `test_mode == true`. | None: no screen or route in this issue. | None |
| US1.2 | Package `tests/config.rs`: `environment_values_fill_the_default_profile` builds the app with `CREEM_API_KEY=creem_key_123`, `CREEM_WEBHOOK_SECRET=creem_secret_456`, `CREEM_TEST_MODE=false`; asserts the `default` profile fields and `creem.is_configured() == true`. A second app with only `CREEM_API_KEY` set has `test_mode == true`. | None | None |
| US1.3 | Package `tests/config.rs`: `urls_and_http_defaults_are_read_from_the_environment` checks an app with the three variables set and an app with them blank/unset: `api_url`, `test_api_url`, `webhook_path` equal the values in the contract; `timeout == Duration::from_secs(30)`, `retry_times == 3`, `retry_sleep == Duration::from_millis(100)`. | None | None |
| US1.4 | Package `tests/config.rs`: `an_empty_key_is_the_same_as_no_key` builds the app with `CREEM_API_KEY=""`; asserts the `default` profile has `api_key == None` and `is_configured() == false`; the application starts. | None | None |
| US1.5 | Package `tests/config.rs`: `a_spaces_only_key_is_the_same_as_no_key` builds the app with `CREEM_API_KEY="   "`; asserts `api_key == None` and `is_configured() == false`. A second app with `CREEM_API_KEY="  key_trimmed  "` has the `default` profile `api_key == Some("key_trimmed".to_owned())` and `is_configured() == true`. | None | None |
| US2.1 | Root `tests/creem_package.rs`: `a_profile_added_in_with_config_is_selected` uses `with_config` and `config.section_mut::<CreemConfig>().profiles.insert("product_a".to_owned(), CreemProfile { api_key: Some("product_a_key"), test_mode: false, webhook_secret: Some("product_a_secret") })`; asserts both profile keys exist in the config section, `creem.profile("product_a")` is `Ok` with `is_configured() == true`, the service's `is_configured()` stays `false`, and the `default` profile values did not change. Package `tests/config.rs` covers the same mutation on the package app. | None | None |
| US2.2 | Package `tests/service.rs`: `profile_selects_the_named_profile` builds an app with the default key, adds `product_a` with a key in `with_config`; asserts `profile("default")` and `profile("product_a")` are both `Ok` and configured, and that the service is unchanged after each call. | None | None |
| US2.3 | Package `tests/service.rs`: `with_config_accepts_a_valid_profile` calls `creem.with_config(CreemProfile { api_key: Some("inline_key"), test_mode: false, webhook_secret: None })`; asserts `Ok` and `is_configured() == true`. | None | None |
| US2.4 | Package `tests/service.rs`: `unknown_profile_returns_profile_not_found` calls `creem.profile("missing")`; asserts `Err(CreemError::ProfileNotFound("missing".to_owned()))` and `to_string() == "Creem profile 'missing' not found in configuration."`. | None | None |
| US2.5 | Package `tests/service.rs`: `a_named_profile_without_a_key_returns_missing_api_key` builds a default key and adds profiles whose `api_key` is `None`, `Some("")` and `Some("   ")`; asserts `profile("product_a")` gives `Err(CreemError::MissingApiKey)` for each, with the exact `Display` text, and does not use the default key. Also covers `profile("default")` with a blank default key. | None | None |
| US2.6 | Package `tests/service.rs`: `with_config_with_an_empty_key_returns_missing_api_key_and_keeps_the_default` builds a default key; calls `with_config` with `api_key` equal to `None`, `Some("")` and `Some("   ")`; asserts each gives `Err(CreemError::MissingApiKey)`, the config's `default` profile still has `api_key == Some("default_key")`, and `creem.is_configured()` is still `true`. | None | None |
| US3.1 / US3.2 | Package `tests/service.rs`: `debug_output_redacts_keys_and_secrets` builds a config with the sentinels `key_sentinel_xyz`, `secret_sentinel_xyz`, `key_product_sentinel` and `secret_product_sentinel` in the default and `product_a` profiles, resolves the service, and creates a named profile and an inline profile; asserts each `format!("{:?}")` starts with the type name and contains none of the sentinels. Also formats a profile with `None` key and secret and asserts no panic. | None | None |
| US4.1 / US4.2 | Command check (not a Rust test): run `cargo test` at the repository root and `cargo test -p laravel-creem`; assert both pass and the root output includes the `laravel-creem` package test targets under `packages/laravel-creem/tests/`. Run `cargo metadata --no-deps` and assert package `laravel-creem` version `0.1.0` is a workspace member and a default member; assert `publish = false` in `packages/laravel-creem/Cargo.toml`. | None | None |

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `cargo test -p laravel-creem` before the pull request. No frontend commands are needed because no frontend file changes.

## Out of scope

- The Creem HTTP client, base URL selection, `x-api-key` header, retries of live requests, API error variants and `#[derive(Status)]` (#91).
- Product, customer, checkout, subscription, transaction, discount and license resource types and methods (#92 to #94).
- Webhook signature verification, webhook route registration, webhook events, `GrantAccess` and `RevokeAccess` (#95, #96, #21).
- The `creem:test-webhook` command (#97), package README, LICENSE and PHP test comparison (#98), the `BillingProvider` trait, fake, `E_BILLING` and `billing_enabled` (#99) and local webhook CLI work (#100, #101).
- Adding `CREEM_API_KEY`, `CREEM_WEBHOOK_SECRET`, `CREEM_TEST_MODE`, `CREEM_API_URL`, `CREEM_TEST_API_URL` or `CREEM_WEBHOOK_PATH` to `.env.example`, `.env.production.example` or `README.md` (#99).
- Any database table, model, migration, route, middleware, rate limit, message code, page, page text, language file, email, notification, browser test or frontend change.
- Removing or changing an application `Creem` config section. PR #88 is closed and not merged; if it is merged later, the package type `CreemConfig` and an application section named `Creem` can be active together.
- An application-level `Creem` config section in `src/config/`; the package reads the environment variables in its own provider.
