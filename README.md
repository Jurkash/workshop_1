# LeoHR

Internal web app for a single company's HR team: employee records, promotions, onboarding, and
promotion activities. **Angular 21** frontend (`leohr.client/`) + **.NET 10** ASP.NET Core API
(`LeoHR.Server/`). The user base is tiny — favour simple, readable code over abstraction and caching.

## Architecture

The backend follows **Vertical Slice Architecture**: one folder per feature under `Features/`, one
service per feature, thin controllers, DTO validation via `DataAnnotations`, cross-cutting code
behind interfaces in `Shared/`. Services return `Result`/`Result<T>` (FluentResults); controllers
call `.ToActionResult()`. Slices never reference each other: a slice reads other slices' tables straight
from `LeoHrDbContext` and writes to them only through the owning slice. Full guide and rationale:
[`LeoHR.Server/README.md`](LeoHR.Server/README.md); the enforced rules are in
[`CLAUDE.md`](CLAUDE.md) (every change) and [`.claude/rules/`](.claude/rules/) (per area).

### Data: one database plus the Employee API

| Source | What | Access |
|---|---|---|
| `LeoHrDbContext` | PostgreSQL (local Docker in dev); LeoHR's own process data | read/write, snake_case, EF migrations applied on startup |
| Employee API (`Shared/Employees/`) | HTTP, client credentials; employees, positions, managers, history | **read-only**, cached; see `LeoHR.Server/README.md` → "Employee data" |

`LeoHrDbContext.SaveChangesAsync` fills audit fields (`CreatedAt`/`CreatedById`/`UpdatedAt`/`UpdatedBy`)
for `BaseAuditableEntity` — never set them by hand. Enum columns use `HasConversion<string>()`, so a
new enum value needs no migration.

### Config, secrets, auth

`appsettings.{Environment}.json` is committed; `secrets.{Environment}.json` is gitignored and holds
the LeoHr connection string, the Employee API client secret and SMTP credentials (see "Set up secrets" below). Environments are **Test** (local dev
and the test server) and **Production**. Auth is OIDC against Leobit IdentityServer. There are eight
policies in `Shared/Extensions/Authentication/Policies.cs` (`Default` is also the fallback; `ManageRead`/`Manage`/
`ManageAdmin`, `OnboardingTasks`/`OnboardingWrite`/`OnboardingAdmin`, `Integrations`); see `.claude/rules/backend.md` → Auth.

## Domain model

### Activities and promotions

- **Activity** (`ActivityEntity`) — a catalogue entry an employee can complete for points toward a
  promotion. Has an `ActivityCategory`, a point value, and an `ActivityPeriod` (`WithinPeriod`) that
  decides which time window the completion must fall in: `SixMonths`, `TwelveMonths`, `OverallActive`
  (any time while active), or `OverallInLevel` (since the employee entered the current level).
- **EmployeeActivity** (`EmployeeActivityEntity`) — one activity attached to one employee. Status
  goes `Planned → SelfReported → Approved`. `PointsSnapshot` freezes the catalogue points at
  approval. May be linked to a `Promotion`. An activity edit with "Preserve history" on adds a new version of
  the activity: `Planned` and `SelfReported` records outside `Sent` promotions move to it,
  the rest keep the old version.
- **Promotion** (`PromotionEntity`) — an employee's move from one role/level to the next: a checklist
  of steps, a `Status` (`InProgress ⇄ Ready → Sent`),
  a `ReferenceDate` (set when it is sent), `IsDeleted` (a soft delete, see below), and `LevelStartDate` — a **snapshot** of when the employee
  entered the level, taken when the promotion is created and never moved afterwards. It reads its level's active
  promotion criteria, unless `PromotionCriteriaId` links it to an older version: a criteria edit with "Preserve
  history" on links the promotions using the old version to it before the new version replaces it.

### Automatic promotions

Every active employee keeps one open promotion toward the next level their technology has. A technology's
levels are its active promotion criteria (seniority + sub-level), so they differ per technology and HR changes
them in the admin UI; an employee with no configured level above their own gets no promotion until HR adds one.
`MissingPromotionsJob` creates missing promotions at startup and then daily; sending a promotion creates the
next one straight away. New promotions start `InProgress`. Employees whose `Profile` doesn't map to a
`Technology`, or whose seniority can't be read, are skipped. On the same run the job soft-deletes (`IsDeleted`)
the open promotion of every employee who is no longer active and deletes all its activities; a query filter
hides deleted promotions everywhere, and the promotion list and pending approvals show active employees only.
HR can still create a promotion by hand for an employee without an open one — one the job skipped, or after
deleting the automatic one.

### The activity window

An `OverallInLevel` activity counts toward a promotion only if its `AccomplishedOn` is on or after
that promotion's `LevelStartDate` and on or before its reference date
(`PromotionRules.GetValidApprovedActivities` / `PassesWindow`). `LevelStartDate` is snapshotted per
promotion precisely so a later promotion advancing the "level start" can't retroactively drop
activities out of an earlier one.

### Carry-over clones

When a promotion closes successfully with more approved points than required, the surplus is carried
onto the next promotion as **cloned** `EmployeeActivity` rows with `CarriedFromPromotionId` set.
These are per-promotion accounting artefacts, not activities the employee owns:

- They are excluded everywhere an employee's own activities are listed or edited — the filter is
  `CarriedFromPromotionId == null` (see `EmployeeActivitiesService`).
- When the daily job soft-deletes a leaver's open promotion, `PromotionActivitiesService.DeleteAllForPromotionsAsync`
  deletes all of its activities, clones included, so the `ON DELETE SET NULL` foreign key can't strip
  `CarriedFromPromotionId` and turn them back into standalone activities. There is no other promotion delete.

**`CarriedFromPromotionId` has a second meaning** that the code comments don't mention. When a promotion is
created, `PromotionActivitiesService.AdoptOrphanedAsync` moves the employee's pending (`SelfReported`) activities
from a finished promotion onto it and sets the flag to the old promotion's id. The promotion page then shows them as
carried (`PromotionMapper` maps `IsCarriedOver` from the flag). So a row with the flag is one of:

| | Carry-over clone | Adopted pending activity |
|---|---|---|
| Written by | `AddCarryOverAsync` | `AdoptOrphanedAsync` |
| Status | `Approved` from the start | `SelfReported`, later maybe `Approved` |
| The employee's own activity | no | yes |

What follows:

- Every `CarriedFromPromotionId == null` filter (the employee's list in `EmployeeActivitiesService.GetAll`,
  `EmployeeActivityData.FindUserActivity`) also hides adopted activities from their owner, and
  `RevertApprovalAsync` refuses an approved adopted activity as if it were a clone.
- To tell clones apart, also check the status: a clone is never `Planned` or `SelfReported`. Don't block a write
  path on the flag alone, because that blocks adopted activities too.
- A change that turns an adopted activity back into an editable one must clear the flag.

### Onboarding flow warnings

"This flow needs attention" is computed in one place: `FlowWarnings.Build(flow, isCompleted, context)`, with the
context from `OnboardingFlowData.LoadWarningContext()`. The flows list and flow detail (`warnings` on
`OnboardingFlowDto`, via `OnboardingFlowMapper`), the Flows page banner and row icons (client side, from the same
`warnings`), and the count in Settings → Flow Responsible Person (`IOnboardingFlowWarnings.CountFlowsWithWarningsAsync`,
implemented by `OnboardingFlowWarningsService`) all use it. Don't count warnings with a separate query: the Settings
count once did, skipped one warning kind, and disagreed with the banner (IPR-4047, IPR-4077).

## Prerequisites

- [.NET 10 SDK](https://dotnet.microsoft.com/download)
- [Node.js 20+](https://nodejs.org/)
- [Docker Desktop](https://www.docker.com/products/docker-desktop/)

## Getting started

### 1. Start the database

    docker-compose up -d

This starts a local PostgreSQL instance (port 5432) and pgAdmin (port 8080) for the LeoHR database. Data is persisted in a Docker volume so it survives restarts.

### 2. Install frontend dependencies

    cd leohr.client
    npm install

### 3. Set up secrets

Non-sensitive settings (`Logging`, `IdentityServer.Authority`, the LeoHR DB connection string) are stored in `appsettings.{Environment}.json` and committed to git.  
Sensitive values (the Employee API client secret, SMTP credentials, and the LeoHr connection string outside local dev) are stored in **`secrets.{Environment}.json`** files — these are **gitignored** and must be created manually.

#### Where to get credentials

The Employee API client secret and SMTP credentials are stored in the team password manager (TeamPass).  
If you don't have access, ask a teammate or the project lead.

#### Create the files

Copy the template and fill in the real values:

```powershell
Copy-Item LeoHR.Server\secrets.template.json LeoHR.Server\secrets.Test.json
Copy-Item LeoHR.Server\secrets.template.json LeoHR.Server\secrets.Production.json
```

Then open each file and fill in the values from `secrets.template.json`: `ConnectionStrings:LeoHr`,
`EmployeeApi:Auth:ClientSecret` and `Email:Credentials`. `secrets.Test.json` is for local dev and the Test server,
`secrets.Production.json` for Production.

For local dev, the template's `LeoHr` connection string already points to the Docker container from step 1; keep it in `secrets.Test.json`.

#### Verify the files are ignored by git

After creating the files, confirm they are not tracked:

```powershell
git status
```

`secrets.Test.json` and `secrets.Production.json` must **not** appear in the output.

### 4. Run (recommended — Visual Studio)

Open `LeoHR.slnx` in Visual Studio and press **F5**.

Visual Studio will:
1. Start the .NET backend on `https://localhost:7019`
2. Automatically start the Angular dev server on `https://localhost:5002`
3. Open the browser

### Run (manual — two terminals)

**Terminal 1 — backend:**

    cd LeoHR.Server
    dotnet run --launch-profile Test

**Terminal 2 — frontend:**

    cd leohr.client
    npm start

Then open `https://localhost:5002` in the browser.

## Environment summary

| Environment | `ASPNETCORE_ENVIRONMENT` | Identity Server | Database |
|---|---|---|---|
| Local dev / Test server | `Test` | test.identity.leobit.co | LeobitTimetrackingTest |
| Production | `Production` | identity.leobit.co | LeobitTimetracking |

## Angular builds

| Command | Description |
|---|---|
| `ng serve` | Local dev (uses `environment.ts`) |
| `ng build` | Production build (uses `environment.prod.ts`) |
| `ng build --configuration=test` | Test build (uses `environment.test.ts`) |

