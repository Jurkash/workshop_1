---
paths:
  - ".gitlab-ci.yml"
  - "LeoHR.Server.IntegrationTests/**/*"
  - "leohr.client/src/**/*.spec.ts"
  - "e2e/**/*"
---

# Tests, CI and deployment

## Integration tests (`LeoHR.Server.IntegrationTests/`)

- xUnit against a real PostgreSQL: a Testcontainer locally, or the database in `LEOHR_TEST_CONNECTION_STRING` when
  that variable is set (`LeoHrApiFactory`). The Employee API and SMTP are faked (`FakeEmployeeApi`,
  `RecordingSmtpClient`).
- All tests share one API and one database (`ApiCollection`), and nothing resets it between tests: create data with
  unique names and ids.
- Sign in as a test user with the `X-Test-User` header (`TestAuthHandler`: `TestUser.HrAdmin(...)`,
  `OnboardingAdmin(...)`…).
- When adding a test, copy the nearest existing test class and its scenario helpers (`PromotionScenario.cs`,
  `OnboardingSetup.cs`).

## Frontend specs

Vitest specs live next to the code in `src/app/promotions/` (a store, dialog and layout components). Copy their
style, e.g. `send-promotion-dialog.component.spec.ts`.

## CI (`.gitlab-ci.yml`)

- Stages: `ai-review` (a shared Claude review template) → Build → Test → Deploy → E2E.
- `integration-test` runs on merge requests, `develop` and `master`, with `postgres:16` as a job service. The
  runners can't run Docker inside a job, so Testcontainers can't start there. Docker-in-Docker and mounting the
  Docker socket were rejected: both need a runner admin change and give every job control of the host.
- It runs `dotnet test` with `-p:ShouldRunNpmInstall=false`, because the SDK image has no Node and the client
  `.esproj` would try `npm install`.
- Don't add `retry:` to it; a flaky test should show.
- It gates the Production deploy (`needs`), not the Test deploy. On `develop` the merge request is the gate.
- The build fails on `dotnet format --verify-no-changes`.

## Deployment

`develop` → build and deploy to Test automatically. `master` → build and deploy to Production behind a manual
gate. `dotnet publish` builds the Angular client itself (the `.esproj` project reference) into `wwwroot/`, so one
ASP.NET process serves the SPA and `/api`, behind Nginx. A deploy waits for `/api/health/db`.

## End-to-end tests (`e2e/`)

Playwright against the deployed Test environment, a manual job in CI. Setup and authentication: `e2e/README.md`.
