---
paths:
  - "LeoHR.Server/**/*"
---

# Backend rules (`LeoHR.Server/`)

Vertical Slice Architecture with plain controllers and one service per feature. No MediatR, no FluentValidation, no
CQRS, no per-use-case handler classes, no repository pattern. Guide and rationale: `LeoHR.Server/README.md`.

1. **One feature = one folder** under `Features/`: controller, `I<Feature>Service`, `<Feature>Service`, `Dto/`. A new use case is a new method on that service, not a new class.
2. **Thin controllers:** one action = one service call, no business logic. Validate DTOs with `DataAnnotations`.
3. **Slices never reference each other** — not directly, and not through a `Shared/` interface resolved to another slice's main service.
   - Read another slice's tables straight from `LeoHrDbContext` (`.AsNoTracking()` unless attached to an entity you save).
   - Write only your own entities. A write to another slice goes through a `Shared/` interface on a dedicated `<Purpose>Service` in the owning slice (e.g. `IPromotionActivities` → `PromotionActivitiesService`); wrap both saves in a transaction when they must land together.
   - Fix a violation in the MR that meets it.
4. **`Shared/`** holds cross-cutting infra (the DbContext, email, auth, Employee API) and types used by 2+ slices. Entities live in `Models/Entities/`.
5. **Register in `Program.cs`** as `AddScoped<IXxx, XxxService>()`. Never forward a `Shared/` interface with `GetRequiredService<…Service>()`.
6. **Results, not exceptions:** services return `Result`/`Result<T>`; controllers call `.ToActionResult()` (`Shared/Extensions/ResultExtensions.cs`). 409 means "duplicate" on every endpoint: return `DuplicateResourceError` for any duplicate and `BusinessRuleError` (400) for every other broken rule. Don't add another error class that maps to 409 (why: `LeoHR.Server/README.md` §11).
7. **Audited entities inherit `BaseAuditableEntity`**; `LeoHrDbContext.SaveChangesAsync` fills its fields, so never set them by hand.
8. **HR-editable seed data** goes in raw SQL in a migration's `Up()`, not `HasData` (a later seed change overwrites HR's edits). `HasData` is only for read-only lists. There is no seeder class.
9. **API moments are UTC `DateTime`:** a moment in a response (`ApprovedAt`, `UpdatedAt`, `CompletedAt`) is a `DateTime` in UTC (ISO 8601 with `Z`); the client converts it to local time. A calendar day (activity `AccomplishedOn`, flow `StartDate`/`ProbationReviewDate`, task `DueDate`) is a `DateOnly` (`"2026-11-19"`), because as a UTC timestamp it can show as the day before.
10. **Growing lists are paged:** a list that keeps growing (promotions, employees, onboarding tasks) takes a filter model derived from `BaseFilterModel` (`PageNumber`, `PageSize`) `[FromQuery]` and returns `PagedResult<T>` (`Shared/Models/Filter/`). A bounded list (catalogues, criteria, pick lists) returns a plain array.
11. **"Today" in a filter comes from the browser:** a filter or count relative to today (Overdue, Due today) takes the client's local date as `today=yyyy-MM-dd`. Row statuses are computed in the browser, and the server's UTC date disagrees with them between about 00:00 and 03:00 Kyiv time. First used in `OnboardingTaskFilterModel.Today`, which falls back to the UTC date when the parameter is missing.

## Build, data, config

- `CodeAnalysisTreatWarningsAsErrors` makes analyzer (CA) warnings fail the build; CI's `dotnet format --severity warn` catches style (IDE) warnings. Plain compiler warnings (e.g. nullable) don't fail the build; don't add new ones.
- Migrations: `dotnet ef migrations add <Name> --project LeoHR.Server` (design-time context from `LeoHrDbContextFactory`). They are applied on startup by `MigrateAsync()` in `Program.cs`.
- Enum columns are stored as strings (`HasConversion<string>()`), so a new enum value (e.g. a Technology track) needs no migration.
- `appsettings.{Environment}.json` is committed. `secrets.{Environment}.json` is gitignored and holds the LeoHr connection string, the Employee API client secret and SMTP credentials; `secrets.template.json` shows the shape. Environments: **Test** (local dev and the test server) and **Production**.
- A .NET major upgrade moves the EF Core packages to the matching major in the same change: C# ahead of EF Core breaks queries at run time, not at build (`LeoHR.Server/README.md` → "Upgrading .NET").

## Auth

OIDC against Leobit IdentityServer; the API uses JwtBearer (`AddLeoHRAuthentication`). Policies are in
`Shared/Extensions/Authentication/Policies.cs`. `Default` is also the fallback policy, so an endpoint without
`[Authorize]` still requires sign-in. The controller sets its area's policy (`Manage*` for promotions and
activities, `Onboarding*` for onboarding, `Integrations` for machine clients); an admin-only action adds the admin
policy on the action, and both apply. What each policy means: `LeoHR.Server/README.md` → "Access model".
