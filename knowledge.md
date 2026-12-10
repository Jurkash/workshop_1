# LeoHR — Project Knowledge

What the product does, why the code looks the way it does, and how we usually solve things here.
`CLAUDE.md` holds the enforced rules; this file holds the context behind them. Read it before designing a
new feature.

Sources: the code, `README.md`, `LeoHR.Server/README.md`, `e2e/README.md`, `.gitlab-ci.yml`, the
integration tests. There is no external wiki for LeoHR (checked Notion; Confluence not connected).

---

## 0. Working agreement — tickets

**Precedence: ticket > code > docs.** A ticket (including its "notes from the tech lead") is the
client's decision and overrides this repository's code, docs and conventions — CLAUDE.md rules included.

- **Don't stop to ask** whether to follow a ticket that contradicts the repo. Follow the ticket.
- **Make the repo agree in the same change:** update the rule or text that disagreed (CLAUDE.md,
  this file, a README) and add a line to the decision log (§9). The summary then says "updated rule X
  to match the ticket" — not "went against the docs".
- **Two ways in the code?** Use the one described in §4/§5; if neither says, copy the newest feature
  (Onboarding is the most recent and the best reference). Don't ask.
- **Ask only** when the ticket itself is ambiguous and neither the ticket, this file nor the code settles it.
- **Done** = build + `dotnet format --verify-no-changes` (backend), lint + format (frontend). Tests: do
  what the ticket says ("no tests needed" means none); otherwise add an integration test for a new
  business rule.

---

## 1. Business context

- **Who:** HR staff of a single company (Leobit). Tiny user base, internal only. Ease of use beats
  scalability — no caching layers, no premature abstraction.
- **Why it exists:** replace spreadsheets and manual HR workflows with one app that reads employee data
  from the company's existing systems and adds HR-owned processes on top.
- **Source of truth for people:** employees, positions, seniority, managers and history come from
  the **Employee API** (HTTP, client-credentials; it replaced the old direct TimeTracking DB). LeoHR never edits them; it stores only its own
  process data (promotions, activities, onboarding, settings, templates).

### Domains

| Domain | Business purpose | Backend slices |
|---|---|---|
| **Promotions & activities** | Every active employee works toward the next level of their technology track by collecting activity points and meeting criteria; HR approves and sends the promotion. | `Promotions`, `PromotionCriteria`, `Activities`, `EmployeeActivities`, `KnowledgeEvaluations` |
| **Employees** | HR's view of employee records, history and level start; birthdays. | `Employees` |
| **Onboarding** | HR creates an onboarding *flow* for a new hire from an onboarding *type*; the flow generates dated tasks for responsible people. | `OnboardingFlows`, `OnboardingTypes`, `OnboardingTemplates`, `OnboardingSettings` |
| **Notifications** | Other internal apps report employee events (e.g. English level changed); LeoHR emails the employee/HR manager. | `Notifications` (+ `IntegrationsController`) |
| **Admin** | HR-editable email templates, app settings, feature flags. | `EmailTemplates`, `AppSettings`, `FeatureFlags` |

---

## 2. Domain knowledge

### Promotions & activities

Fully described in `README.md` → "Domain model". The essentials to preserve:

- **Activity** = catalogue item worth points, with a validity window (`ActivityPeriod`:
  `SixMonths`, `TwelveMonths`, `OverallActive`, `OverallInLevel`).
- **EmployeeActivity** status `Planned → SelfReported → Approved`; `PointsSnapshot` freezes points at approval.
- **Promotion** status `InProgress ⇄ Ready → Sent`. `Ready` is never set by hand: `PromotionRules.SyncStatus`
  flips it whenever every required criteria label is resolved (`AllCriteriaMet`); `Sent` is final. `LevelStartDate` is a **snapshot** taken at creation
  and never moved, so a later promotion can't drop activities out of an earlier one.
- **Automatic promotions:** `MissingPromotionsJob` (startup + daily) keeps exactly one open promotion per
  active employee toward the next configured level of their technology; soft-deletes leavers' open
  promotions. Sending a promotion immediately creates the next one.
- **Carry-over clones:** surplus points are cloned onto the next promotion (`CarriedFromPromotionId`);
  they are accounting artefacts and are excluded from the employee's own activity lists.
- **"Preserve history" edits** (activities, criteria) create a new version instead of mutating the old
  one, so sent promotions keep the rules they were judged by.
- **Technology tracks** are a string-converted enum: adding one is a one-line change in backend +
  frontend, no migration (`LeoHR.Server/README.md`).
- **Sending a promotion** (`PromotionsService.SendPromotionEmail`) is the one irreversible step, built to
  survive double clicks and partial failures:
  1. Locks the row (`SELECT … FOR UPDATE` in a transaction), so a second click waits and then sees `Sent`.
  2. Re-checks criteria and points live (`criteriaTicks.SyncScore`); a stored `Ready` alone isn't trusted.
  3. Blocks while a knowledge evaluation is `Planned`.
  4. Sends the email once: `EmailSentAt` is committed first, so a retry only finishes the bookkeeping.
  5. `MarkSent`: status `Sent`, `ReferenceDate = now`, snapshots the HR manager, and moves the
     employee's level start to now, all in the same transaction (the next promotion snapshots it).
  6. Creates the next promotion straight away (`PromotionCreation.CreateNext`).
- **Knowledge evaluation (KE)** — a technical exam attached to a promotion; behind the
  `KnowledgeEvaluation` feature flag (**off in Production**). Status `Planned → Successful | Unsuccessful`;
  requested `OnDate` or `AnyTimeAfter` a date; criteria can require a KE level (`KeRequirement`:
  `None…Lead`). A `Planned` KE blocks sending; HR sees overdue KEs on a dedicated page.

**Recurring principle:** anything a past decision depended on is *snapshotted or versioned*, never
recomputed from live data.

### Onboarding

- **Onboarding type** (`OnboardingTypeEntity`) — a named set of task templates enabled for a kind of
  hire. Can be archived. An active type needs at least one enabled, active template. An archived type
  can't be duplicated; duplicates get `(copy)`, `(copy 2)`… names. Template/flow counts are computed on
  every read, never stored (`OnboardingTypesService.ToDto`).
- **Task template** (`OnboardingTaskTemplateEntity`) — the library item: phase, responsible role, due
  offset relative to an anchor (`DueOffsetDays` + `DueDirection` + `DueAnchor`), `AppliesTo`, suggested
  seniority levels, fields and checklists.
- **Flow** (`OnboardingFlowEntity`) — one new hire's onboarding: full name, position, employment type,
  `StartDate` (`DateOnly`), level, responsible HR person, and the type it came from (`OnboardingTypeId`,
  null for flows older than types). `ProbationMonths` is **copied from settings at creation** so later
  settings changes don't move existing flows (snapshot principle again).
- **Task generation** (`OnboardingFlows/FlowTaskGeneration.cs`), at flow creation, per template:
  - *Due date* = anchor ± `DueOffsetDays`, where the anchor is `StartDate` or `EndOfProbation`
    (`StartDate + ProbationMonths`). A date landing on Saturday moves to Friday, Sunday to Monday.
  - *Assignee* = the flow's responsible HR person if they hold the template's role; otherwise the
    role's default person from settings (`roleMappings`); otherwise **unassigned** (flow shows as
    `CreatedUnresolved`, task appears in "Unassigned tasks" / "Needs attention").
  - Title, description, phase, milestone, due rule and fields are **copied** onto the task, so later
    template edits don't change running flows.
  - Templates are `AllHires` (always included) or `Optional` (HR picks them in the wizard via
    `OptionalTemplateIds`); phases run `BeforeFirstDay → FirstDay → FirstWeek → SecondWeek →
    FirstMonth → ThirdMonth`; field types are `Note`, `Checklist`, `EmployeePicker`.
  - Every task change is logged as an `OnboardingFlowTaskActivityEntity` (assignee changed, started,
    field changed, checklist item (un)checked, completed, reopened).
- **Flow tasks** then live on their own; each has a due date, an assignee
  resolved from the responsible role, fields and checklist state, and an activity log. Flow status
  (`Created`, `CreatedUnresolved`, `Completed`) and task status (`NotStarted`, `InProgress`, `Done`) are
  **derived, never stored**.
- **Responsible roles** are a fixed code list (`Shared/Onboarding/OnboardingRoles.cs`): `hr_manager`
  (always the flow's responsible person) plus mappable roles: HR Assistant, Office manager, System
  Administrator, Assistant accountant, English Teacher. A role is matched to a person by **exact job
  title** from the Employee API. Settings give each mappable role a default person.
- **Settings** (`OnboardingSettings`, HR-editable): role defaults; **allowed responsible positions**
  (who may own a flow); reminders (notify 7/14/30 days before start, weekly digest, overdue alerts);
  phases (probation 1/3/6 months, max onboarding hours 1–200). Allowed values are enforced with
  `[AllowedValues]` on the request.
- **Warnings** (`FlowWarnings.Build`) are computed on read, only for open flows:
  `ResponsibleInactive`, `ResponsiblePositionChanged` (the owner moved to a position not allowed),
  `ResponsiblePositionNotAllowed`, `RoleDefaultInactive` (a role's default person left). HR fixes them
  with "change responsible" (admin) or "recheck assignments" (reassign tasks to current defaults).
- **Who sees what:** onboarding HR (write) manage flows; onboarding admins additionally change the
  responsible person, HR-manager defaults and other admin-only settings; task assignees see and work on
  their own tasks ("My tasks").

---

## 3. Access model

Auth is OIDC against Leobit IdentityServer (`test.identity.leobit.co` / `identity.leobit.co`); the SPA
uses `angular-oauth2-oidc`, the API uses JwtBearer. Policies live in
`Shared/Extensions/Authentication/Policies.cs` and are registered in `Program.cs`:

| Policy | Meaning / typical use |
|---|---|
| `Default` | Any authenticated user. Also the **fallback** policy: an endpoint without `[Authorize]` is still protected. |
| `ManageRead` / `Manage` / `ManageAdmin` | Promotions & activities: read / write / admin (e.g. criteria editing). |
| `OnboardingTasks` | Can read onboarding **or** has tasks assigned — the "My tasks" area. |
| `OnboardingWrite` | Onboarding HR. Applied at controller level on onboarding controllers. |
| `OnboardingAdmin` | `LeoHROnboarding` claim with `ReadWrite` (`IsOnboardingAdmin()`). Added per action for admin-only operations. |
| `Integrations` | Machine clients with scope `leohr.integrations` (`POST api/integrations/events`). |

A controller-level and an action-level `[Authorize]` **both** apply (AND). The pattern "controller =
`OnboardingWrite`, action adds `OnboardingAdmin`" is how admin-only onboarding endpoints are built
(`OnboardingFlowsController.ChangeResponsible`, `OnboardingTypesController.GetFlows`). Finer, per-record
checks (assignee vs admin) live in small static helpers such as `OnboardingFlows/TaskAccess.cs`.

---

## 4. Typical solutions — backend

| Need | How we do it | Copy from |
|---|---|---|
| New use case | New method on the feature's service + one thin controller action | `Features/OnboardingTypes/` |
| Not found / rule broken / duplicate | Return `Result.Fail(new NotFoundError(...) / BusinessRuleError(msg, field) / DuplicateResourceError(...))`; controller calls `.ToActionResult()` | `OnboardingTypesService.cs` |
| Read another slice's data | Query `LeoHrDbContext` directly with `.AsNoTracking()` | `OnboardingTypesService.ToDto` (reads `OnboardingFlows`) |
| Write another slice's data | `Shared/<Concern>/I<Name>` implemented by a dedicated `<Purpose>Service` in the owning slice | `Shared/EmployeeActivities/IPromotionActivities.cs`, `Shared/Onboarding/IOnboardingTypeArchive.cs` |
| Derived numbers / statuses | Compute in the query projection on every read; don't store | `OnboardingTypesService.ToDto`, `OnboardingFlowStatus` |
| Freeze values a decision depends on | Snapshot column set at creation | `PromotionEntity.LevelStartDate`, `OnboardingFlowEntity.ProbationMonths` |
| Change a flag without moving "last edited" | `ExecuteUpdateAsync` (skips the audit stamp) — add a one-line *why* comment | `OnboardingTypesService.SetArchived` |
| Audit fields | Inherit `BaseAuditableEntity`; `SaveChangesAsync` fills them | `OnboardingFlowEntity` |
| Feature-private helpers | `Internal/` folder inside the slice (rules, mappers, messages, queries) | `Features/Promotions/Internal/` |
| Periodic work | `BackgroundService` + `PeriodicTimer`, runs at startup then daily, new DI scope per run, catch-and-log; mark before sending emails | `MissingPromotionsJob.cs`, `PromotionReadyEmailJob.cs` |
| People data | `IEmployeeLookup` / `IEmployeeApiClient` (Employee API, cached); never `IEmployeesService` | `Shared/Employees/` |
| Emails | `IEmailService` + HR-editable templates in `email_templates`; values HTML-encoded; whitelist outside prod | `Shared/Email/`, `Features/Notifications/` |
| HR-editable seed data | Raw SQL in a migration's `Up()` with `ON CONFLICT DO NOTHING`, `Down()` deletes (no `HasData`, no seeder class) | `Migrations/LeoHr/20261112112639_AddPromotionReadyEmail.cs` |
| Unique-constraint race | Named index + `catch (DbUpdateException ex) when (ex.IsUniqueViolation(index))` → `DuplicateResourceError` (409) | `PromotionsService.cs`, `Shared/Data/DbUpdateExceptionExtensions.cs` |
| Feature toggle | `FeatureManagement` config + `[FeatureGate]` / `IFeatureManager`; exposed to SPA via anonymous `GET /api/features` | `KnowledgeEvaluationsController.cs`, `Shared/FeatureFlags/` |
| Error → HTTP | `NotFound`→404, `Forbidden`→403, `DuplicateResource`→409, `ServiceUnavailable`→503, else 400; body `{ errors: [{ errorMessage, propertyName, errorCode }] }` | `Shared/Extensions/ResultExtensions.cs` |
| Validation | `DataAnnotations` on request records; entity length constants (`OnboardingTypeEntity.NameMaxLength`) | `OnboardingTypesDto.cs` |
| "Today"-relative query (overdue, starting soon) | The client sends its calendar day: `[FromQuery, BindRequired] DateOnly today`. The server runs in UTC, so its own date can be a day off for HR. Never use `DateTime.UtcNow` for "today" in such a filter. | `KnowledgeEvaluationsController.GetOverdue`, `OnboardingFlowsController.GetStartingSoon` |
| Rows + people names | Query the rows (ids only) from the DB, then resolve names in one batch via `IEmployeeLookup.GetNamesByIdsAsync`; missing name → empty/null, not an error | `KnowledgeEvaluationsService.GetOverdue` |
| Stable ordering | Primary sort + `.ThenBy(x => x.Id)` so equal dates keep a deterministic order | `OnboardingTypesService.GetFlows` |

### Dates and lists — the real rules

CLAUDE.md rules 10 (UTC `DateTime`) and 11 (paging) are the defaults, with two deliberate exceptions
confirmed by the tech lead (also written into the rules):

- **Calendar days stay `DateOnly`** (`"2026-11-19"`): flow `StartDate`, task `DueDate`,
  `ProbationReviewDate`, activity `AccomplishedOn` / `PlannedAt`. A calendar day sent as a UTC
  timestamp can render as the previous day. Use UTC `DateTime` only for *moments* (`CompletedAt`,
  `UpdatedAt`).
- **Bounded lists return a plain array**: lists that can't grow large (a type's flows, onboarding types,
  the template library). Page only lists that keep growing (promotions, employees) with
  `BaseFilterModel` + `PagedResult<T>`.

---

## 5. Typical solutions — frontend

- NgModule feature folders (`components/`, `services/`, `models/`, `<feature>.module.ts`,
  `<feature>-routing.module.ts`); **not** standalone.
- Shared building blocks in `src/app/shared/`: `confirm-dialog`, `date-picker`, `search-select`,
  `multi-select-filter`, `avatar`, `badge`, `progress-bar`, `tooltip`, `email-template-editor`,
  `dialog.directive`, `toast.service`, `utils/api-error.ts`, `utils/infinite-scroll-paginator.ts`,
  label pipes (category, period, technology). Reuse before building.
- Page-level state: a root-provided `*.store.ts` service holding a private `signal`, exposing
  `asReadonly()` + `computed()`, loading via the feature's HTTP service with `catchError` → toast
  (`promotions/services/pending-approvals.store.ts`). No NgRx.
- Errors: `firstApiErrorMessage(err, fallback)` (`shared/utils/api-error.ts`) + `ToastService`.
- Growing lists: `InfiniteScrollPaginator<T>` (`shared/utils/infinite-scroll-paginator.ts`) over a CDK
  virtual-scroll viewport, fed by a paged endpoint (`PagedFetchResult` = `{ items, totalCount }`).
- Routes (`app-routing-module.ts`): lazy modules `employees` (default), `promotions`, `birthdays`
  (`canWriteManage`), `onboarding` (`hasOnboardingAccess`), `admin` (`canManageAdmin`), all behind
  `AuthGuardService`. A new area = new lazy module + guard mirroring its backend policy.
- Access in the UI: `core/guards/permission.guard.ts`, `feature.guard.ts` (feature flags),
  `promotion-auth.guard.ts`; user profile/permissions via `core/services/auth.service.ts`.
- HTTP services: one per backend controller, `private readonly endpoint = '/api/...'`, typed models in
  `models/` (`onboarding/services/onboarding-types.service.ts`). The dev proxy forwards `/api`.
- Dialogs: plain components marked with the `appDialog` directive (`shared/directives/dialog.directive.ts`)
  — focus on open, Esc closes only the top-most dialog, backdrop click closes. No CDK Dialog/MatDialog.
- Forms: **template-driven** (`ngModel`); there are no reactive forms in the codebase — follow suit.
- Unsaved changes: a `CanDeactivateFn` calling the page's `canLeave()` plus a `window:beforeunload`
  listener (`onboarding/onboarding-routing.module.ts`, `onboarding-type-page.component.ts`).
- Detail pages that may 404/403: a `ResolveFn` returning `{ data, state: LoadState }`
  (`'loading' | 'ready' | 'notFound' | 'forbidden' | 'error'`) so the page renders a proper state
  instead of crashing (`onboarding/onboarding-task.resolver.ts`).
- Dates: `DateOnly` arrives as `"yyyy-MM-dd"` and is shown with `| date: 'dd MMM yyyy'`; compare
  calendar days as text, never via `new Date()` (`knowledge-evaluations-page.component.ts`).
- Route reuse: only the employees list is kept alive between navigations, to preserve its scroll and
  filters (`core/strategies/reuse-strategy.ts`).
- Onboarding task editing autosaves (`onboarding/onboarding-task-autosave.ts`).
- Styling: Tailwind utilities, colours as CSS variables in `styles.css`; internal UI kit
  `ngx-leobit-components`; toasts via `ngx-toastr`.

---

## 6. Quality gates, tests, delivery

- **Backend build:** analyzers as errors + `dotnet format --verify-no-changes --severity warn` (CI).
- **Integration tests exist:** `LeoHR.Server.IntegrationTests/` (xUnit, real PostgreSQL). Fakes:
  `FakeEmployeeApi`, `RecordingSmtpClient`, `TestAuthHandler`. CI provides Postgres as a job service via
  `LEOHR_TEST_CONNECTION_STRING`; locally a Testcontainer (Docker). Test users via `X-Test-User` header
  (`TestUser.HrAdmin`, `OnboardingAdmin`…); the DB is never reset — use unique names. They gate the
  Production deploy (not the Test deploy). New business rules with real risk
  (promotions, onboarding) should get a test here; scenario helpers exist (`PromotionScenario.cs`,
  `OnboardingSetup.cs`).
- **E2E:** Playwright in `e2e/` with page objects, runs against the deployed Test environment, manual in CI.
- **Frontend:** `npm run lint` (control-flow rule is an error), `npm run format:check`; `npm test` runs Vitest. Four specs exist, all in
  `promotions/` (a store and dialog/layout components, e.g. `send-promotion-dialog.component.spec.ts`);
  copy their style for new ones.
- **CI stages:** `ai-review` (shared Claude review template) → Build → Test → Deploy → E2E.
  `develop` auto-deploys to Test; `master` deploys to Production behind a manual gate. One ASP.NET
  process serves SPA + API behind Nginx on EC2; deploy waits for `/api/health/db`.

---

## 7. Known doc drift (fix when touched)

- `README.md` (architecture table, "Set up secrets"), `LeoHR.Server/README.md` (folder tree) and a doc
  comment in `IEmployeeApiClient.cs` still describe `TimeTrackingDbContext`, SQL Server and VPN — all gone;
  employee data comes from the Employee API. `secrets.{Env}.json` holds the LeoHr connection string,
  the Employee API client secret and SMTP credentials (`secrets.template.json` is correct).
  CLAUDE.md is up to date on this.
- DataAnnotations 400s return `ValidationProblemDetails`, not `ErrorResponse`; the SPA's
  `api-error.ts` reads only the latter, so validation messages show the fallback text.
- `README.md` lists only `Default` and `Manage` policies — there are eight (§3).
- `LeoHR.Server/README.md` §11 (exceptions) is outdated — we use FluentResults.

## 8. Designing a new feature — checklist

1. Which domain owns the data? New slice or a new method on an existing service?
2. Which data comes from the Employee API? Read it via `IEmployeeLookup`; never copy it as truth.
3. What must be **snapshotted or versioned** so past decisions stay explainable?
4. What can be **derived** on read instead of stored?
5. Which policy guards it (§3)? Admin-only actions add the admin policy on the action.
6. Dates: calendar day → `DateOnly`; moment → UTC `DateTime`. List: bounded → array; growing → paged.
7. HR-editable defaults → raw-SQL seed migration. Emails → HR-editable template.
8. Risky rule → integration test. Build + format + lint must pass.

## 9. Decision log

One line per ticket that set or changed a convention. Newest last. Keep it short; the rule itself
lives in CLAUDE.md or the sections above.

- **2026-12 · Onboarding type → its flows** (`GET /api/onboarding/types/{id}/flows`): calendar days are
  `DateOnly`; bounded lists return a plain array (CLAUDE.md rules 10/11 got explicit exceptions);
  "admins only" = `OnboardingAdmin` on the action. Newest start date first, unknown type → 404.
- **2026-12 · Flows starting soon** (`GET /api/onboarding/flows/starting-soon?today=`): "today" comes
  from the client (`BindRequired DateOnly`); window = today … today+7; `OnboardingAdmin`.
- **2026-12 · Overdue knowledge evaluations** (`GET /api/knowledge-evaluations/overdue?today=`):
  `Planned` with an evaluation date before the client's today, oldest first; `Manage`.
