# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

LeoHR is an internal web app for HR staff (employee records, promotions, onboarding, activities).
**Frontend:** Angular 21 (`leohr.client/`). **Backend:** ASP.NET Core Web API, .NET 10 / C# 14 (`LeoHR.Server/`).
The user base is tiny — a single company's HR team. **Don't over-engineer:** no high-load caching, no
premature abstraction. Simple, readable code wins.

## Where project knowledge goes

There is no `memory/` folder of notes. Before writing something down, check it against the code, then put it where
the next reader will look:

- a rule every change must follow → **Rules** below, in one line with a short why;
- how part of the system works, a gotcha, or a decision and its reason → `README.md` (domain model) or
  `LeoHR.Server/README.md` (backend guide), in the section about that code;
- a to-do or a feature request → the tracker (IPR-…), not the repo;
- names, emails or other personal data → nowhere. Use ids and placeholders in examples.

When text here disagrees with the code, fix or delete the text in the same change.

## Commands

### Full stack (local dev)

```bash
docker-compose up -d          # Postgres (5432) + pgAdmin (8080) for the LeoHR DB
```

Then either open `LeoHR.slnx` in Visual Studio and press F5 (starts backend + Angular dev server + browser),
or run the two sides manually:

```bash
cd LeoHR.Server && dotnet run --launch-profile Test    # backend on https://localhost:7019
cd leohr.client && npm start                            # frontend on https://localhost:5002
```

The Angular dev server proxies `/api` to the backend and the OIDC token/userinfo/revocation/JWKS calls to the test
identity server (`src/proxy.conf.js`; `/connect/authorize` is a browser redirect, not proxied). Run alone (no backend
env vars) it proxies `/api` to the deployed test API.

### Backend (`LeoHR.Server/`)

```bash
dotnet build LeoHR.Server/LeoHR.Server.csproj
dotnet format LeoHR.Server/LeoHR.Server.csproj --verify-no-changes --severity warn   # CI enforces this
dotnet ef migrations add <Name> --project LeoHR.Server                               # EF is design-time via LeoHrDbContextFactory
dotnet test LeoHR.Server.IntegrationTests                                            # xUnit + real Postgres (Testcontainers: needs Docker)
```

A .NET major upgrade moves the EF Core packages to the matching major in the same change: C# ahead of EF Core breaks
queries at run time, not at build (`LeoHR.Server/README.md` → "Upgrading .NET").

Migrations are applied automatically on startup (`db.Database.MigrateAsync()` in `Program.cs`); seed data is raw
SQL inside migrations (rule 9), there is no seeder class. `CodeAnalysisTreatWarningsAsErrors` makes analyzer (CA)
warnings fail the build and CI's `dotnet format --severity warn` catches style (IDE) warnings; plain compiler
warnings (e.g. nullable) don't fail the server build, but don't add new ones.

### Frontend (`leohr.client/`)

```bash
npm install                       # CI uses: npm ci --legacy-peer-deps
npm run lint                      # angular-eslint; template prefer-control-flow is an ERROR
npm run format:check              # prettier (npm run format to fix)
npm run build                     # prod build; add -- --configuration=test for the Test build
npm test                          # Vitest via @angular/build:unit-test; four specs, all in src/app/promotions/
```

A husky `pre-commit` hook runs `lint-staged` (prettier + `eslint --fix` on staged files).

Integration tests (`LeoHR.Server.IntegrationTests/`, xUnit) run against a real PostgreSQL: locally a Testcontainer,
in CI the `postgres:16` service of the `integration-test` job via `LEOHR_TEST_CONNECTION_STRING` (the runners can't
run Docker in a job; Docker-in-Docker was rejected because it needs a runner admin change and gives every job the
host). The job runs `dotnet test` with `-p:ShouldRunNpmInstall=false` (no Node in the SDK image), on MRs, `develop`
and `master`, with no `retry:` so a flaky test isn't hidden. It gates the Production deploy, not the Test deploy.

## Big-picture architecture

### Data: one database plus the Employee API

| Source | What | Access |
|---|---|---|
| `LeoHrDbContext` | PostgreSQL (local Docker in dev); LeoHR's own process data | read/write, `UseSnakeCaseNamingConvention`, EF migrations |
| Employee API | HTTP, client credentials; employees, positions, managers, history | **read-only**, cached; use `IEmployeeLookup` (`Shared/Employees/`); never store it as truth — `LeoHR.Server/README.md` → "Employee data" |

There is no TimeTracking database any more.

Enum columns use `HasConversion<string>()`, so adding a new enum value (e.g. a Technology track) needs no
migration — see `LeoHR.Server/README.md`.

`LeoHrDbContext.SaveChangesAsync` auto-populates audit fields for entities inheriting `BaseAuditableEntity`
(`CreatedAt/CreatedById/UpdatedAt/UpdatedBy`) — never set these by hand.

### Config & secrets

`appsettings.{Environment}.json` is committed (logging, identity authority, feature flags).
`secrets.{Environment}.json` is **gitignored** and holds the LeoHr connection string, the Employee API client secret
and SMTP credentials; it is loaded by `Program.cs` and, at design time, by `LeoHrDbContextFactory`. Copy
`secrets.template.json` to `secrets.Test.json` / `secrets.Production.json`. Environments: **Test** (local dev and the
test server) and **Production**; a `Development` profile and `appsettings.Development.json` also exist.

### Auth

OIDC against Leobit IdentityServer (`test.identity.leobit.co` / `identity.leobit.co`). Client uses
`angular-oauth2-oidc`; server uses JwtBearer (`AddLeoHRAuthentication`). Policies live in
`Shared/Extensions/Authentication/Policies.cs`: `Default` (also the fallback, so an endpoint without `[Authorize]` still
needs sign-in), `ManageRead`/`Manage`/`ManageAdmin` (promotions & activities), `OnboardingTasks`/`OnboardingWrite`/
`OnboardingAdmin`, and `Integrations` (machine clients). The controller sets the area's policy; an admin-only action
adds the admin policy on the action, and both apply.

### Backend — Vertical Slice Architecture

One folder per feature under `Features/`, one service per feature (methods, not handler classes), thin
controllers, DTO validation via `DataAnnotations`. Slices never reference each other — see rule 3 below
and `LeoHR.Server/README.md`.

Services use the **FluentResults** Results pattern (rule 6 below): they return `Result`/`Result<T>`, controllers
call `.ToActionResult()` from `Shared/Extensions/ResultExtensions.cs` (status mapping: `LeoHR.Server/README.md` §11).

### Frontend structure

- **NgModule-based**, not standalone (`angular.json` schematics set `standalone: false`; feature components declare
  `standalone: false`; a few shared components, directives and pipes are standalone). Feature areas are lazy-loaded
  NgModules (`loadChildren` in `app-routing-module.ts`). Do **not** convert to standalone components or routes.
- Where the `angular21-best-practices` skill disagrees, this file wins: NgModules and NgModule lazy routes, no NgRx
  (page state is a root-provided `*.store.ts` with signals), no Angular Material (Tailwind + `ngx-leobit-components`
  + `@angular/cdk`), template-driven forms (`ngModel`), Vitest instead of Jest.
- Feature folders under `src/app/<feature>/` with `components/`, `services/`, `models/`, and a
  `<feature>.module.ts` + `<feature>-routing.module.ts`. App-wide singletons in `src/app/core/`
  (auth, guards, strategies). Reusable UI in `src/app/shared/`.
- Modern Angular idioms still apply: `inject()`, `signal()`/`computed()`, `ChangeDetectionStrategy.OnPush`,
  `takeUntilDestroyed`, RxJS streams over imperative component code, and built-in control flow
  (`@if`/`@for`/`@switch`/`@empty`) — `*ngIf`/`*ngFor` are lint errors. Don't import `CommonModule` in new code
  (five older modules still do).
- Signal-based component APIs: `input()`, `output()`, `model()` instead of `@Input()`/`@Output()`/`@Input() set`;
  `computed()` for derived state, `effect()` only when a side effect is unavoidable.
- Another feature module's service is called only to read; changes go through the owning feature.
- Styling: Tailwind v4 utilities directly in templates; colors as CSS variables in `:root` (`styles.css`);
  component CSS only when unavoidable, scoped to the file that uses it.

### Deployment (GitLab CI, `.gitlab-ci.yml`)

`develop` → build + deploy to Test (automatic). `master` → build + deploy to Production (manual gate, and it waits
for the `integration-test` job).
`dotnet publish` runs the Angular build itself (via the `.esproj` project reference) and emits the SPA into
`wwwroot/`, so a single ASP.NET process serves both the SPA and `/api`, reverse-proxied by Nginx on EC2.
CI fails the build on `dotnet format --verify-no-changes`.

---

# LeoHR — Architecture Rules

Backend follows **Vertical Slice Architecture (VSA)** with plain controllers and **one service per feature**. No MediatR, no FluentValidation (use `DataAnnotations`), no CQRS, no per-use-case handler classes, no repository pattern.

See `LeoHR.Server/README.md` for the full guide and rationale.

## Folder layout

```
LeoHR.Server/
  Features/<FeatureName>/        ← one folder per business feature
    <FeatureName>Controller.cs    ← thin controller, one action per use case
    I<FeatureName>Service.cs      ← service interface
    <FeatureName>Service.cs       ← service impl, many methods
    Dto/                          ← feature-specific DTOs
  Shared/                         ← everything cross-feature: shared services (DbContext, auth, email, toggles) AND passive types (DTOs, enums, constants)
  Models/Entities/                ← EF Core entities (shared across slices)
  Program.cs
```

## Rules

1. **One feature = one folder** under `Features/`: controller, `I<Feature>Service`, `<Feature>Service`, `Dto/`. A new use case is a new method on that service, not a new class.
2. **Thin controllers:** one action = one service call, no business logic. Validate DTOs with `DataAnnotations`.
3. **Slices never reference each other** — not directly, and not through a `Shared/` interface resolved to another slice's main service.
   - Read another slice's tables straight from `LeoHrDbContext` (`.AsNoTracking()` unless attached to an entity you save).
   - Write only your own entities. A write to another slice goes through a `Shared/` interface on a dedicated `<Purpose>Service` in the owning slice (e.g. `IPromotionActivities` → `PromotionActivitiesService`); wrap both saves in a transaction when they must land together.
   - Fix a violation in the MR that meets it.
4. **`Shared/`** holds cross-cutting infra (the DbContext, email, auth, Employee API) and types used by 2+ slices. Entities live in `Models/Entities/`.
5. **Register in `Program.cs`** as `AddScoped<IXxx, XxxService>()`. Never forward a `Shared/` interface with `GetRequiredService<…Service>()`.
6. **Results, not exceptions:** services return `Result`/`Result<T>`; controllers call `.ToActionResult()`. 409 means "duplicate" on every endpoint: use `DuplicateResourceError` for any duplicate and `BusinessRuleError` (400) for every other broken rule. Don't add another 409 error class (`LeoHR.Server/README.md` §11).
7. **Audited entities inherit `BaseAuditableEntity`**; never set its fields by hand.
8. **Comments:** one line for a non-obvious *why*. Never describe UI behaviour.
9. **HR-editable seed data** goes in raw SQL in a migration's `Up()`, not `HasData` (a later seed change overwrites HR's edits). `HasData` is only for read-only lists.
10. **API moments are UTC `DateTime`:** a moment in a response (`ApprovedAt`, `UpdatedAt`) is a `DateTime` in UTC (ISO 8601 with `Z`); the client converts it to local time. **Exception:** a calendar day (activity `AccomplishedOn`, flow `StartDate`/`ProbationReviewDate`, task `DueDate`, `CareerStart`) is a `DateOnly` (`"2026-11-19"`), because as a UTC timestamp it can show as the day before.
11. **Growing lists are paged:** a list that keeps growing (promotions, employees, onboarding tasks) takes a filter model derived from `BaseFilterModel` (`PageNumber`, `PageSize`) `[FromQuery]` and returns `PagedResult<T>` (`Shared/Models/Filter/`). **Exception:** a bounded list (catalogues, criteria, pick lists, a type's flows) returns a plain array.
12. **Personal data:** employee records are personal data (GDPR). Logs identify people by id (`{EmployeeId}`), never by name or email; the one known exception, `SmtpHttpClient` logging recipient addresses on a failed send, is to be fixed, not copied. Flag in the MR any change that widens who can see employee data (a new endpoint, an export, a looser policy).
13. **"Today" in a filter comes from the browser:** a filter or count relative to today (Overdue, Due today) takes the client's local date as `today=yyyy-MM-dd`. Row statuses are computed in the browser, and the server's UTC date disagrees with them between about 00:00 and 03:00 Kyiv time. First used in `OnboardingTaskFilterModel.Today`, which falls back to the UTC date when the parameter is missing.
