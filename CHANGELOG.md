# Changelog

All notable changes to this project are recorded in this file.

## [0.33.0] - 2027-01-01

### Added

- **billing:** add the billing provider on the Creem package (#99) (86aa2b5)

## [0.32.0] - 2027-01-01

### Added

- **orchestrator:** update clean command handling and documentation (e7f8152)
- **ci:** add protected files check to CI and release workflows (2f1bc71)
- **orchestrator:** update instructions for upgrade checks and add follow-up issue process (58d04a1)

## [0.31.0] - 2027-01-01

### Added

- **billing:** keep subscriptions up to date from Creem webhooks (#21) (66e0763)

## [0.30.0] - 2027-01-01

### Added

- **creem:** receive webhooks and send events (#96) (8267882)

## [0.29.0] - 2027-01-01

### Added

- **api:** add /api/v1 with API key sign-in, scopes and limits (20c3db5)

## [0.28.0] - 2027-01-01

### Added

- **creem:** verify the webhook signature (#95) (0c1e8d4)

## [0.27.0] - 2027-01-01

### Added

- **creem:** add transactions, discounts and licenses (7908134)

## [0.26.0] - 2026-12-31

### Added

- **creem:** add checkouts and subscriptions (65c7195)

## [0.25.0] - 2026-12-31

### Added

- **creem:** add products and customers (3d1c1df)

## [0.24.0] - 2026-12-31

### Added

- **creem:** add the HTTP client and the API errors (90bc6c5)

## [0.23.0] - 2026-12-31

### Added

- **creem:** add the laravel-creem package with configuration and profiles (a5e4705)

## [0.22.1] - 2026-12-31

### Tests

- **auth:** add the bad cases to the browser auth test (7e22fb3)

## [0.22.0] - 2026-12-31

### Added

- **webhooks:** add signed webhook endpoints and delivery log (8a579a8)

## [0.21.0] - 2026-12-31

### Added

- **api-keys:** let teams create and revoke API keys (858e1d6)

## [0.20.0] - 2026-12-31

### Added

- **plans:** add plan catalog, subscription model and feature checks (9d62826)

## [0.19.0] - 2026-12-30

### Added

- **teams:** apply team rules when a user deletes the account (afa0d69)

### Tests

- freeze time in the signed-in rate limit test (48a5273)

## [0.18.0] - 2026-12-30

### Added

- **onboarding:** add the onboarding email sequence (b97f388)

## [0.17.0] - 2026-12-30

### Added

- add safe HTTP client for user-supplied URLs (0deb159)

## [0.16.0] - 2026-12-30

### Added

- **teams:** add team member management (b4e16a4)

## [0.15.0] - 2026-12-30

### Added

- **invitations:** add team email invitations (c90a82c)

## [0.14.0] - 2026-12-30

### Added

- **teams:** add the team switcher, create team and team settings (3c24094)

## [0.13.0] - 2026-12-30

### Added

- **teams:** add team routes and access rules (fba1409)

## [0.12.1] - 2026-12-30

### Fixed

- update orchestrator documentation for clarity and accuracy (cfdd54f)

## [0.12.0] - 2026-12-30

### Added

- **teams:** add personal teams for sign-up and existing users (330511e)

## [0.11.0] - 2026-12-29

### Added

- add the in-app notification inbox (69a4e54)

## [0.10.0] - 2026-12-29

### Added

- add notification preferences and obey them when sending email (12a113e)

## [0.9.0] - 2026-12-29

### Added

- add avatar upload to the profile (97d7957)

## [0.8.0] - 2026-12-29

### Added

- **mail:** add dark-mode email layout, APP_URL links, failure logging, and lifecycle_emails claim (3d0c7a7)

## [0.7.0] - 2026-12-29

### Added

- let a user change the email address in two steps (04b85e1)

## [0.6.0] - 2026-12-29

### Added

- let a user delete the account (b5aded5)

## [0.5.0] - 2026-12-29

### Added

- add the profile settings page (62c6b9a)

### Maintenance

- fix lint warnings in the guard and release script (87a527e)

## [0.4.1] - 2026-12-28

### Maintenance

- update rust toolchain channel to stable (c6a0ed9)

## [0.4.0] - 2026-12-28

### Added

- let a signed-in user change the password (ebf6f36)

### Maintenance

- upgrade laravel-rust to 0.7.0 (74606bb)

## [0.3.0] - 2026-12-28

### Added

- implement release command and CI checks (2d84155)

## [0.2.0] - 2026-12-28

### Added

- run the agent loop in Claude Code, Codex and OpenCode (9e8af60)
