# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project

LeoHR is an internal web app for HR staff (employee records, promotions, onboarding, activities).
**Frontend:** Angular 21 (`leohr.client/`). **Backend:** ASP.NET Core Web API, .NET 10 / C# 14 (`LeoHR.Server/`).
The user base is tiny — a single company's HR team. **Don't over-engineer:** no high-load caching, no
premature abstraction. Simple, readable code wins.

**Tickets win:** a ticket (and its tech-lead notes) overrides this repo's code, docs and conventions, these
rules included. Follow it without asking, and update the rule that disagreed in the same change
(`knowledge.md` §0, decision log §9).

**Project knowledge:** read [`knowledge.md`](knowledge.md) before designing a feature. It covers the business domains,
the access model, "how we usually solve X" with files to copy, the exceptions to rules 10/11, and known doc drift.
@knowledge.md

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

The Angular dev server proxies `/api` to the backend and the OIDC token/userinfo/JWKS calls to the test identity
server (`src/proxy.conf.js`). Run alone (no backend env vars) it proxies `/api` to the deployed test API.

### Backend (`LeoHR.Server/`)

```bash
dotnet build LeoHR.Server/LeoHR.Server.csproj
dotnet format LeoHR.Server/LeoHR.Server.csproj --verify-no-changes --severity warn   # CI enforces this
dotnet ef migrations add <Name> --project LeoHR.Server                               # EF is design-time via LeoHrDbContextFactory
dotnet test LeoHR.Server.IntegrationTests                                            # xUnit + real Postgres (Testcontainers: needs Docker)
```

The projects target .NET 10. If `dotnet --list-runtimes` shows only a newer runtime, `dotnet test`/`dotnet run`
abort with "You must install or update .NET"; prefix them with `DOTNET_ROLL_FORWARD=Major` (build works as is).

Migrations are applied automatically on startup (`db.Database.MigrateAsync()` in `Program.cs`); seed data is raw
SQL inside migrations (rule 9), there is no seeder class. `CodeAnalysisTreatWarningsAsErrors` + `EnforceCodeStyleInBuild`
make analyzer and code-style warnings (CA/IDE) fail the build. Compiler warnings (e.g. nullable `CS8629`) don't, and
one pre-existing one is expected (`EmployeeActivitiesService.cs`); don't add new ones.

### Frontend (`leohr.client/`)

```bash
npm install                       # CI uses: npm ci --legacy-peer-deps
npm run lint                      # angular-eslint; template prefer-control-flow is an ERROR
npm run format:check              # prettier (npm run format to fix)
npm run build                     # prod build; add -- --configuration=test for the Test build
npm test                          # Vitest via @angular/build:unit-test; 4 specs, all in src/app/promotions/
```

A husky `pre-commit` hook runs `lint-staged` (prettier + `eslint --fix` on staged files). CI doesn't run frontend
lint/format, only the Angular build (inside `dotnet publish`). Lint has warnings but no errors; only errors block.

Tests: backend integration tests in `LeoHR.Server.IntegrationTests/` gate the Production deploy (`knowledge.md` §6);
four frontend specs. E2E (Playwright) in `e2e/` runs against the deployed Test environment.

## Big-picture architecture

### Data: one database plus the Employee API

| Source | What | Access |
|---|---|---|
| `LeoHrDbContext` | PostgreSQL (local Docker in dev); LeoHR's own process data | read/write, `UseSnakeCaseNamingConvention`, EF migrations |
| Employee API | HTTP, client credentials; employees, positions, managers, history | **read-only**, cached; use `IEmployeeLookup` / `IEmployeeApiClient` (`Shared/Employees/`); never store it as truth |

There is no TimeTracking database any more (older READMEs still describe it).

Enum columns use `HasConversion<string>()`, so adding a new enum value (e.g. a Technology track) needs no
migration — see `LeoHR.Server/README.md`.

`LeoHrDbContext.SaveChangesAsync` auto-populates audit fields for entities inheriting `BaseAuditableEntity`
(`CreatedAt/CreatedById/UpdatedAt/UpdatedBy`) — never set these by hand.

### Config & secrets

`appsettings.{Environment}.json` is committed (logging, identity authority, the local LeoHR connection string).
`secrets.{Environment}.json` is **gitignored** and holds the LeoHr connection string, the Employee API client secret
and SMTP credentials; it is loaded by
`Program.cs` and, at design time, by `LeoHrDbContextFactory`. Copy `secrets.template.json` to
`secrets.Test.json` / `secrets.Production.json`. Environments: **Test** (local dev and the test server) and
**Production**.

### Auth

OIDC against Leobit IdentityServer (`test.identity.leobit.co` / `identity.leobit.co`). Client uses
`angular-oauth2-oidc`; server uses JwtBearer (`AddLeoHRAuthentication`). Policies live in
`Shared/Extensions/Authentication/Policies.cs` (`Default` is also the fallback; `ManageRead`/`Manage`/`ManageAdmin`,
`OnboardingTasks`/`OnboardingWrite`/`OnboardingAdmin`, `Integrations`) — see `knowledge.md` §3. The controller
sets the area's policy; an admin-only action adds the admin policy on the action (both apply), e.g.
`OnboardingTypesController.GetFlows`.

### Backend — Vertical Slice Architecture

One folder per feature under `Features/`, one service per feature (methods, not handler classes), thin
controllers, DTO validation via `DataAnnotations`. Slices never reference each other — see rule 3 below
and `LeoHR.Server/README.md`.

> The server README's section 11 ("throw domain-meaningful exceptions") is outdated. The codebase uses the
> **FluentResults** Results pattern (rule 6 below): services return `Result`/`Result<T>`, controllers call
> `.ToActionResult()` from `Shared/Extensions/ResultExtensions.cs`.

### Frontend structure

- **NgModule-based**, not standalone (`angular.json` schematics set `standalone: false`; components declare
  `standalone: false` explicitly). This overrides the "standalone always" guidance in the
  `angular21-best-practices` skill — do **not** convert this project to standalone components.
- Feature folders under `src/app/<feature>/` with `components/`, `services/`, `models/`, and a
  `<feature>.module.ts` + `<feature>-routing.module.ts`. App-wide singletons in `src/app/core/`
  (auth, guards, strategies). Reusable UI in `src/app/shared/`.
- Modern Angular idioms still apply: `inject()`, `signal()`/`computed()`, `ChangeDetectionStrategy.OnPush`,
  `takeUntilDestroyed`, RxJS streams over imperative component code, and built-in control flow
  (`@if`/`@for`/`@switch`/`@empty`) — `*ngIf`/`*ngFor` are lint errors and `CommonModule` should not be imported.
- Signal-based component APIs: `input()`, `output()`, `model()` instead of `@Input()`/`@Output()`/`@Input() set`;
  `computed()` for derived state, `effect()` only when a side effect is unavoidable.
- Another feature module's service is called only to read; changes go through the owning feature.
- Styling: Tailwind v4 utilities directly in templates; colors as CSS variables in `:root` (`styles.css`);
  component CSS only when unavoidable, scoped to the file that uses it.

### Deployment (GitLab CI, `.gitlab-ci.yml`)

`develop` → build + deploy to Test (automatic). `master` → build + deploy to Production (manual gate).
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
  Shared/                         ← everything cross-feature: shared services (DbContexts, auth, email, toggles) AND passive types (DTOs, enums, constants)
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
4. **`Shared/`** holds cross-cutting infra (DbContexts, email, auth, Employee API) and types used by 2+ slices. Entities live in `Models/Entities/`.
5. **Register in `Program.cs`** as `AddScoped<IXxx, XxxService>()`. Never forward a `Shared/` interface with `GetRequiredService<…Service>()`.
6. **Results, not exceptions:** services return `Result`/`Result<T>`; controllers call `.ToActionResult()`.
7. **Audited entities inherit `BaseAuditableEntity`**; never set its fields by hand.
8. **Comments:** one line for a non-obvious *why*. Never describe UI behaviour.
9. **HR-editable seed data** goes in raw SQL in a migration's `Up()`, not `HasData` (a later seed change overwrites HR's edits). `HasData` is only for read-only lists.
10. **API moments are UTC `DateTime`:** a moment in a response (`CompletedAt`, `UpdatedAt`) is a `DateTime` in UTC (ISO 8601 with `Z`); the client converts it to local time for display. **Exception:** a calendar day (flow `StartDate`, task `DueDate`, `ProbationReviewDate`, activity `AccomplishedOn`/`PlannedAt`) stays `DateOnly` (`"2026-11-19"`), because as a UTC timestamp it can show up as the day before.
11. **Growing lists are paged:** a list that keeps growing (promotions, employees) takes a filter model derived from `BaseFilterModel` (`PageNumber`, `PageSize`) `[FromQuery]` and returns `PagedResult<T>` (`Shared/Models/Filter/`). **Exception:** a bounded list (a type's flows, onboarding types, the template library) returns a plain array.
