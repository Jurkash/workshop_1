# LeoHR C# → Rust migration blueprint

Status: **all 112 C# endpoints ported** (five slice crates + core/app), 345 tests green against PostgreSQL, release
binary built with fat LTO. Conventions: `server/ARCHITECTURE.md`. Goal: replace `LeoHR.Server/` without the Angular client or the database noticing.

## 1. Audit of the C# server

Shape: ASP.NET Core 10, 14 feature folders / 16 controllers / 112 actions, FluentResults, EF Core + Npgsql (snake_case, string
enums, one idempotent baseline), JwtBearer + 8 policies, Employee API over client credentials with an in-memory cache,
SMTP via `System.Net.Mail`, 3 hosted services, SPA served from `wwwroot`. HTTP behaviour was probed against the
running C# server (integration-test host) before porting; the Rust core reproduces the observed shapes (error bodies,
`ValidationProblemDetails` keys/messages, 401/403/404/405/415, CORS preflight, JSON escaping, date formats).

Latent bugs / smells found (C# left as is; Rust behaviour noted):

| Where | Issue | Rust |
|---|---|---|
| `LeoHR.Server/Program.cs:136` | `MapFallbackToFile` also catches unknown `/api/*` paths: with a built `wwwroot` they return `index.html` 200 instead of 404 | `/api/*` misses are 404 |
| `Program.cs:81-82` | `JsonStringEnumConverter` allows integers: an undefined number (`"category": 77`) is accepted and stored as `"77"` | rejected (400) |
| `Program.cs:30-33` | `secrets.{Env}.json` is added after env vars, so it overrides them (surprising for ops) | kept for compatibility |
| `Program.cs:63-64` | `IAppSettingsFeatureService` forwarded with `GetRequiredService` (violates CLAUDE.md rule 5) | gone (plain service fns) |
| `Shared/Employees/EmployeeLookup.cs:34,48` | `ToDictionary` throws on a duplicate employee id from the API → 500 on every page that resolves names | last wins |
| `Shared/Employees/EmployeeApiClient.cs:24-29` | per-request memoised fetch keeps the first caller's `CancellationToken`; a cancelled first caller fails later ones | memo is independent of callers |
| `EmployeeApiClient.cs:182-184` | `DateOnly.FromDateTime` on an offset timestamp converts to server-local time first (day can shift) | UTC date |
| `Shared/Extensions/Authentication/Policies.cs:31` | `Default` checks `sub != null`; an empty `sub` passes | kept |
| request DTOs with `DateTime` | a timestamp without `Z`/offset reaches Npgsql as `Kind=Unspecified` → exception → 500 | treated as UTC |
| MVC routing | `HEAD` on GET endpoints is 404; anonymous `DELETE /api/features` is 401 instead of 405 | HEAD answered; 401 kept |
| `knowledge.md` §7 | validation 400s are `ValidationProblemDetails` but the SPA reads only `ErrorResponse` | unchanged (contract) |
| `Shared/Email/SmtpHttpClient.cs:50-60,101` | logs recipient addresses and subjects (personal data) | counts and reply code only |
| `EmployeeActivities/Internal/EmployeeActivityData.cs:35` | adopted records (`AdoptOrphanedAsync` sets `CarriedFromPromotionId`) are hidden from their owner like carry-over clones | kept, pinned by a test |
| `PromotionCriteriaService.cs:61,89,135` | create / hard edit / reactivate check-then-write: a level clash can hit the unique index → 500 | kept |
| `OnboardingTypesService.cs:95,132,162`, `OnboardingTemplatesService.cs:76,114` | name/title unique-index races → 500 | 409 `DUPLICATE_RESOURCE` |
| `OnboardingSettingsService.cs:67`, `:189-205` | a null position, or the same new role key twice in one request → 500 | kept |
| `OnboardingFlows/OnboardingFlowData.cs:86`, `EmployeeActivitiesService.cs:251` | `ToDictionary` on Employee API ids → 500 on a duplicate id | last wins |
| `EmployeesService.cs:188`, `EmployeeLevelStartService.cs:12`, `AppSettingsService.cs:32` | get-or-create insert race | upsert |
| `EmployeesService.cs:69` | `(PageNumber-1)*PageSize` overflows `int` | computed in i64 |
| `Notifications/NotificationsService.cs:33` | `_ => NotifyHr` is unreachable (`EnumDataType` rejects other values); `employee_event` mail is never sent | not ported |

## 2. Crate graph and mapping

```
leohr-app (bin leohr-server) ──► leohr-promotions ─┐
          │                  ──► leohr-activities ─┤
          │                  ──► leohr-onboarding-flows ─┼──► leohr-core
          │                  ──► leohr-onboarding-setup ─┤
          │                  ──► leohr-people ─┘
leohr-testkit (dev-dependency of every crate) ──► leohr-core
```

| C# | Rust |
|---|---|
| `Program.cs` (DI, middleware, migrate, `MapFallbackToFile`) | `leohr-app::main`, `leohr_app::{api_router, ports, jobs}`, `leohr_core::http::{app, serve, spa}` |
| `appsettings*.json`, `secrets.{Env}.json`, `IOptions<…>` | `leohr_core::config::{Configuration, Settings}` (same files in `server/`) |
| `Shared/Data/LeoHrDbContext` (+ query filters, audit `SaveChangesAsync`) | `sqlx::PgPool` in `AppState`, `leohr_core::{db, audit::AuditStamp}`, explicit filters |
| `Shared/Data/DbUpdateExceptionExtensions::IsUniqueViolation` | `leohr_core::db::is_unique_violation` |
| `Migrations/*` | `server/migrations/0001_ef_baseline.sql` (sqlx migrator, no-op on existing DBs) |
| `Models/Entities/LeoHr/*` | `leohr_core::entities::*` (row structs + `string_enum!` enums) |
| `Shared/Results/Errors/*`, `ResultExtensions::ToActionResult` | `leohr_core::error::{AppError, NoContent}` |
| DataAnnotations / model binding | `leohr_core::{validation::Validate, json::JsonBody, extract::QueryParams}` |
| `AddLeoHRAuthentication`, `Policies`, `ClaimsPrincipalExtensions`, `OwnerOrManagerAttribute` | `leohr_core::auth::{jwt::JwtAuthenticator, policy::*, CurrentUser}` |
| `Shared/Employees/*` (`EmployeeApiClient`, `EmployeeLookup`, `EmployeeCacheRefresher`) | `leohr_core::employees::{HttpEmployeeApiClient, EmployeeLookup}`, `jobs::EmployeeCacheRefresher` |
| `Shared/Email/*` | `leohr_core::email::{EmailService, SmtpEmailTransport, catalog, html_encode}` |
| `Shared/{EmployeeActivities,Promotions,Onboarding}/I*`, `Shared/Employees/IEmployeeLevelStart` | `leohr_core::ports::*` traits; impls in each owning crate's `ports.rs` |
| `Shared/Onboarding/*`, `Shared/Promotions/*`, `Shared/PromotionCriteria/*` | `leohr_core::{onboarding, promotions}` |
| `Shared/Models/Filter/*` | `leohr_core::paging::{BaseFilter, PagedResult}` |
| `FeatureManagement`, `[FeatureGate]`, `FeatureFlagsController` | `leohr_core::features`, `leohr_app` `/api/features` |
| `BackgroundService` + `PeriodicTimer` | `leohr_core::jobs::{BackgroundJob, spawn}` |
| `Features/<Slice>/` | `leohr-<crate>::<slice>::{handlers, service, dto, internal}` (§1 of ARCHITECTURE.md) |
| `IntegrationTests/Infrastructure/*` | `leohr-testkit` (`TestApp`, `FakeEmployeeApi`, `RecordingEmailTransport`, `TestUser`) |

## 3. Call sites, before and after

```csharp
[HttpPost] [Authorize(Policy = nameof(Policies.ManageAdmin))]
public async Task<ActionResult<ActivityDto>> Create([FromBody] CreateActivityRequest request)
{
    Result<ActivityDto> result = await service.Create(request);
    return result.IsSuccess ? CreatedAtAction(nameof(GetById), new { id = result.Value.Id }, result.Value)
                            : result.ToActionResult();
}
```

```rust
pub async fn create(
    _: Authorized<(policy::Default, policy::ManageAdmin)>,
    State(state): State<AppState>,
    base: BaseUrl,
    JsonBody(request): JsonBody<CreateActivityRequest>,
) -> AppResult<Response> {
    let dto = service::create(&state, request).await?;
    Ok(json::created(&base, &format!("/api/activities/{}", dto.id), dto))
}
```

Cross-slice write inside the caller's transaction (C# shared the request's `DbContext`):

```csharp
await promotionActivities.AddPlannedAsync(promotion, activities, note);   // saves via the shared DbContext
```

```rust
let stamp = AuditStamp::for_user(&user);
let mut tx = state.db.begin().await?;
state.ports.promotion_activities.add_planned(&mut *tx, &stamp, &promotion, &activities, note).await?;
tx.commit().await?;
```

## 4. Test strategy

* **Integration tests are the gate**, as in C#: real router + middleware in-process (`leohr-testkit::TestApp`),
  real PostgreSQL (`LEOHR_TEST_CONNECTION_STRING` in CI, reusable `postgres:16-alpine` container locally),
  `FakeEmployeeApi`, `RecordingEmailTransport`, `X-Test-User` personas identical to `TestAuthHandler`. Test auth
  exists only in the testkit; the production binary always uses `JwtAuthenticator`.
* Ported now (`server/crates/leohr-app/tests/`): `AnonymousAccessTests` (minus the OpenAPI case), `CorsTests`,
  `EmailWhitelistSettingTests`, the `DuplicateHandlingTests` contract (409 `DUPLICATE_RESOURCE` from a real unique
  index; business rule stays 400), plus `core_contract.rs` pinning the probed ASP.NET behaviours every slice inherits
  (policy 401/403, validation/binding messages, 400/404/405/415). Unit tests cover JSON escaping/dates, enum parsing,
  query binding, HTML encoding, connection strings, SPA asset names.
* Each slice crate ports its C# integration tests into `crates/<crate>/tests/` (101 of the 117 C# cases as
  same-named tests, every `[Theory]` case) and adds tests so every route is hit with its 401/403/404/400/409 cases;
  other slices' ports are faked. The cross-cutting C# cases are in `crates/leohr-app/tests/` above;
  `DuplicateHandlingTests`' three cases are covered by the unique-index contract test plus the activities and
  onboarding-setup suites. Only the OpenAPI anonymous-access case is dropped (no OpenAPI).
* Cross-slice flows run against the full app in `crates/leohr-app/tests/*_full_app.rs`, `*_with_*.rs`: approval
  flips a promotion to Ready, send moves the level start and creates the next promotion, onboarding flows are created
  from types built through the setup API.
* Result: `cargo test --workspace` → 345 passed, 0 failed (5 ignored are `ignore` doc examples), all crates sharing
  one database as in CI. Two independent reviews (security; behaviour vs C# on send, jobs, rules, versioning,
  task generation, 17+ DTOs) found no material contract differences; their fixes are in (JWT `aud`/`iss` required,
  last-good JWKS on refresh failure, `null` → `[Required]` message).
* **HTTP A/B parity against the running C# server is not part of this PR.**

## 5. Release profile

`[profile.release]`: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true`, `panic = "unwind"` (a
panicking handler becomes a 500 via `CatchPanicLayer` instead of aborting the process). `[profile.release.build-override]
strip = false`: stripped proc-macro dylibs fail to load on current macOS toolchains. Result: a 12.7 MB binary, healthy
0.5 s after start, ~15 MB RSS idle. Measured benchmarks and PGO are out of scope for this PR.

## 6. Status, deviations and open questions

1. **Done in this PR:** foundation; the five slices ported in parallel (one agent per crate); integration tests across
   slices; security and behaviour reviews with their fixes.
2. **Not in this PR:** CI for `server/` (cargo fmt/clippy/test with the Postgres service, `SQLX_OFFLINE=true` build),
   deploy packaging (the EC2 systemd unit runs `dotnet LeoHR.Server.dll` today; it must run `leohr-server` with
   `ASPNETCORE_URLS`/`ASPNETCORE_ENVIRONMENT` and the same `appsettings*.json`/`secrets.{Env}.json` next to it), the
   SPA against a Rust Test deployment + the Playwright E2E suite, HTTP A/B replay against the C# server, benchmarks.
3. **Cut-over** (separate PR): the above, then keep the C# server one release as a fallback, then remove it.

Deliberate deviations (accepted unless the client objects): no OpenAPI/Swagger; JSON type-error messages keep the
`$.path` key but omit `LineNumber/BytePositionInLine`; undefined numeric enums rejected (in JSON/query input; enum text
read from the DB accepts names or in-range ordinals); path matching is case-sensitive (client uses lowercase); an
anonymous request to a constrained route with a bad value gets 401 (C#: 404), and a signed-in user without the route's
policy gets 403 for a bad `{id:int}` (C#: 404); query and body binding errors are reported per source, not merged;
responses may be compressed; `HEAD` is answered, 405 `Allow` lists `GET,HEAD`; unknown `/api/*` is 404 even with a
SPA build; no HTTPS listener/redirect and no Kestrel-style header/body read timeouts (Nginx in front handles both);
JSON comments in appsettings and command-line config are not supported; an SMTP `450` at RCPT is reported as 503
(lettre cannot tell RCPT from relay errors); a missing `DateOnly` property defaults to 1970-01-01 (C#: 0001-01-01);
an `id` tie-break is added wherever the C# order was undefined; case-insensitive matching uses Unicode simple case
mapping (differs from .NET `OrdinalIgnoreCase`/culture order only for letters like `ß` or Turkish `İ`); one audit
timestamp per request (C#: per `SaveChanges`); Employee API paths percent-encode `.`.

Open questions: is case-insensitive URL matching needed by any external integration client? Should
`api/integrations/*` clients get the same CORS policy? Who owns adding CI for `server/` before cut-over?
