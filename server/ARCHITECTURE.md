# LeoHR server (Rust) — architecture and conventions

The Rust port of `LeoHR.Server/`. The Angular client and the existing PostgreSQL database must keep working
**unchanged**: same routes, methods, status codes, JSON shapes, auth semantics, config keys and schema. When in
doubt, the C# code is the specification; `docs/rust-migration/BLUEPRINT.md` lists the deliberate deviations.
Project rules from `CLAUDE.md` / `knowledge.md` (vertical slices, results not exceptions, snapshot don't recompute,
UTC moments vs `DateOnly` days, paging only for growing lists) apply unchanged.

## 1. Crates

| Crate | Owns (C# `Features/…`) | Notes |
|---|---|---|
| `leohr-core` | all of `Shared/` + `Models/Entities/` | config, DB, errors, auth/policies, JSON, paging, Employee API, email, ports, jobs, HTTP stack |
| `leohr-promotions` | `Promotions`, `PromotionCriteria`, `KnowledgeEvaluations` | + `MissingPromotionsJob`, `PromotionReadyEmailJob` (`jobs.rs`) |
| `leohr-activities` | `Activities`, `EmployeeActivities` (incl. `IntegrationsController`) | |
| `leohr-onboarding-flows` | `OnboardingFlows` (flows + `OnboardingTasksController`) | |
| `leohr-onboarding-setup` | `OnboardingTypes`, `OnboardingTemplates`, `OnboardingSettings` | |
| `leohr-people` | `Employees`, `Notifications`, `EmailTemplates`, `AppSettings` | |
| `leohr-app` | `Program.cs`, `FeatureFlagsController`, `/api/health/db` | binary `leohr-server`; wires routers, ports, jobs |
| `leohr-testkit` | `LeoHR.Server.IntegrationTests/Infrastructure` | test-only; the only place test auth exists |

Slice crates depend on `leohr-core` only — never on each other. Each exposes `router()`, `ports::*` (its port
implementations) and, for promotions, `jobs()`. **Feature agents edit only their own crate.** Do not edit
`leohr-core`, `leohr-app`, `leohr-testkit`, the workspace `Cargo.toml`/`Cargo.lock` or `migrations/`; if you need
something there, implement it privately in your crate (`internal/`) and list it in your report as a core candidate.
Do not add dependencies (the workspace set covers the stack; ask the lead).

## 2. Build and test

```bash
cd server
export CARGO_TARGET_DIR=target/<your-crate>      # one target dir per agent, never share
cargo build  -p <your-crate>
cargo clippy -p <your-crate> --all-targets -- -D warnings
cargo test   -p <your-crate>                     # needs Docker (testcontainer) or LEOHR_TEST_CONNECTION_STRING
cargo fmt -p <your-crate>
cd crates/<your-crate> && cargo sqlx prepare -- --all-targets   # after any query change; commit .sqlx/
```

Never build other slice crates (`cargo build` without `-p`, or `-p leohr-app`, compiles everyone's work in progress).
The lead runs the workspace gates: `cargo build -p leohr-app`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo fmt --all --check`, `cargo test -p leohr-app`.

* sqlx macros check queries at compile time against `DATABASE_URL` from `server/.cargo/config.toml` (the dev DB,
  `postgres://leohr:leohr@127.0.0.1:55432/leohr_dev`). With `SQLX_OFFLINE=true` they read `crates/<crate>/.sqlx/`
  (crate dir first, then workspace root); keep yours current. A crate's `.sqlx` may also hold copies of
  `leohr-core` queries — harmless.
* `cargo-sqlx` is 0.8.6 (matches `sqlx = 0.8`).
* Tests: `LEOHR_TEST_CONNECTION_STRING` (Npgsql or URL form) or a reusable `postgres:16-alpine` container named
  `leohr-testkit-postgres` (kept between runs; `docker rm -f leohr-testkit-postgres` for a fresh DB). The database is
  never reset — use `leohr_testkit::unique("Test type")` names.

## 3. Slice layout

```
crates/leohr-onboarding-setup/src/
  lib.rs                      router() merging the slices, behind leohr_core::http::authenticated
  ports.rs                    this crate's port impls (re-export from the owning slice)
  onboarding_types/
    mod.rs                    //! doc + `pub fn router()` (route table) + `mod handlers; mod service; …`
    handlers.rs               thin axum handlers: extract → one service call → response
    service.rs                one `pub async fn` per use case (C# service method), returns AppResult<T>
    dto.rs                    request/response types (+ their Validate impls)
    internal/                 private helpers (rules, queries, mappers, messages) — C# Internal/
```

Each `mod.rs` currently holds the **complete C# route table** with placeholders
(`leohr_core::http::not_ported::<P>`: answers 401/403 exactly like the real endpoint, then 500). Port action by
action and replace the placeholder; keep path, method and policies as listed (they were generated from the C#
attributes — still check them against the controller).

Rules: files ≤ 400 lines (600 hard max); `//!` on every module, `///` on every `pub` item; comments only for a
non-obvious *why* (one line, CLAUDE.md rule 8); no `unsafe`, `unwrap`/`expect`/`panic!`/`todo!` outside tests,
no `println!` (use `tracing`). Services take what they need explicitly (`&AppState`, `&mut PgConnection`,
`&EmployeeLookup`, `&CurrentUser`) — no hidden globals.

## 4. Routes and policies

```rust
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/onboarding/types", get(handlers::get_all).post(handlers::create))
        .route("/api/onboarding/types/{id}", get(handlers::get_by_id).put(handlers::update))
}

// handlers.rs — the policy extractor is ALWAYS the first argument (ASP.NET authorizes before binding).
pub async fn get_by_id(
    _: RequireOnboardingWrite,                 // controller [Authorize(Policy = OnboardingWrite)]
    State(state): State<AppState>,
    IntRoute(id): IntRoute,                    // "{id:int}": non-number → 404 like a route constraint
) -> AppResult<Json<OnboardingTypeDetailDto>> {
    service::get_by_id(&state, id).await.map(Json)
}
```

* Paths: axum syntax `{id}`, exactly the casing the client uses (lowercase); `~/api/x` routes are absolute.
* Policy mapping: `[Authorize]`/nothing → `RequireDefault`; `[Authorize(Policy = X)]` → `RequireX`; controller +
  action policies AND → `Authorized<(policy::OnboardingWrite, policy::OnboardingAdmin)>`. Import the module
  (`use leohr_core::auth::policy;`) — `policy::Default` would shadow `std::default::Default`.
* The extractor derefs to `CurrentUser`: `user.user_id()`, `user.full_name()`, `user.can_write_manage()`,
  `user.is_onboarding_admin()`. `[OwnerOrManager(ReadOnly = …)]` → `user.owner_or_manager(&employee_id, read_only)?`
  right after extraction (403 empty body).
* `[FeatureGate(KnowledgeEvaluation)]` → `state.features.gate(Feature::KnowledgeEvaluation)?` after the policy (404
  `ProblemDetails`).
* Route values: `{x:int}` → `IntRoute` or `extract::int_constraint(&s)` (404); unconstrained `{id}` bound to `int` →
  `extract::bind_int("id", &s)` (400 "The value 'abc' is not valid."); strings → `Path(String)`.
* Only the app's `/api/features` and `/api/health/db` are anonymous; everything a slice registers is behind
  `leohr_core::http::authenticated` (the C# fallback policy). Unknown `/api/*` → 404; method mismatch → 401
  anonymous / 405 signed in (handled by core).

## 5. Responses and errors

| C# | Rust |
|---|---|
| `Ok(dto)` / `Result<T>.ToActionResult()` success | `AppResult<Json<T>>` (`leohr_core::json::Json`: relaxed escaping, `application/json; charset=utf-8`) |
| `Result.ToActionResult()` success, `NoContent()` | `AppResult<NoContent>` → 204 |
| `Ok(null)` | `json::ok_or_no_content(option)` → 204 |
| `CreatedAtAction(...)` | `json::created(&base_url, "/api/activities/47", dto)` with `BaseUrl` extractor → 201 + `Location: http://{Host}/…` |
| `NotFound()` (bare) | `Err(AppError::NotFoundProblem)` (404 `ProblemDetails`) |
| `Forbid()` | `Err(AppError::Forbid)` (403 empty) |
| `new NotFoundError("Onboarding type", id)` | `AppError::not_found("Onboarding type", id)` (`not_found_for(…, "EmployeeId")`) |
| `new BusinessRuleError(msg, prop?)` | `AppError::business_rule(msg)` / `business_rule_for(msg, "Name")` |
| `new DuplicateResourceError(...)` | `AppError::duplicate(msg)` / `duplicate_resource(type, id, Some("Name"))` → 409 `DUPLICATE_RESOURCE` |
| `new ForbiddenError(msg)` / `ServiceUnavailableError` / `new Error(msg)` | `forbidden` / `service_unavailable` / `generic` |
| unhandled exception | `?` on `sqlx::Error` etc. → `AppError::Internal` → empty 500, logged |

Property names are given as in C# (PascalCase); they are camel-cased in the body. Several failures:
`AppError::Failures(vec![…])` (status from the first). A C# action returning a bare `string` wrote `text/plain` —
use `(StatusCode::OK, text)` there, `Json` everywhere else.

## 6. Request DTOs, validation, query strings

```rust
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]          // default: a missing property gets C#'s default
pub struct SaveTypeRequest {
    pub name: String,                                // non-nullable string: "" fails required_str like null
    pub description: Option<String>,
    pub template_ids: Vec<i32>,
    pub status: Option<PromotionStatus>,             // string_enum: name (any case) or defined number
    #[serde(with = "leohr_core::json::datetime::option")]
    pub completed_at: Option<DateTime<Utc>>,         // moments: UTC DateTime; days: NaiveDate ("2026-11-19")
}

impl Validate for SaveTypeRequest {                  // DataAnnotations, keys = C# property names
    fn validate(&self, v: &mut Validator) {
        if v.required_str("Name", Some(&self.name)) {
            v.max_length("Name", Some(&self.name), NAME_MAX_LENGTH);   // C# entity length constant
        }
        v.max_length("Description", self.description.as_deref(), 500);
        v.each("Templates", Some(&self.templates));  // nested: "Templates[0].TemplateId"
    }
}

pub async fn create(_: RequireOnboardingWrite, State(s): State<AppState>, user: …,
                    JsonBody(request): JsonBody<SaveTypeRequest>) -> AppResult<…>
```

* `JsonBody<T>` = `[FromBody] request` with System.Text.Json web semantics (case-insensitive names, numbers in
  strings, unknown properties ignored) and ASP.NET's 400/415 shapes. Messages: see `validation::Validator` docs.
* Query strings: `QueryParams` (never `axum::extract::Query`):
  `q.required::<String>("employeeId")` (`[BindRequired]`), `q.optional`, `q.or_default("includeInactive", false)`,
  `q.list("ids")`, filter-model properties `q.property("Status")` (PascalCase key); then `q.finish()?`. Paging:
  `BaseFilter::bind(&mut q)` + `PagedResult { items, total_count }` (`{ items, totalCount }`).
* "Today"-relative filters take the client's `today` (`q.required::<NaiveDate>("today")`), never the server date.

## 7. Response DTOs, JSON, dates, enums

`#[derive(Serialize)] #[serde(rename_all = "camelCase")]`, fields in C# record order, `Option` → `null` (C# writes
nulls). Moments: `DateTime<Utc>` with `#[serde(with = "leohr_core::json::datetime")]` (`…T17:59:32.449385Z`);
calendar days: `NaiveDate` (`"2026-11-19"`). C# enums: `leohr_core::string_enum!` types (`entities::*`); response
DTOs that C# declared as `string` stay `String` (`x.status.as_str().to_owned()`).

## 8. Database (sqlx)

* Only compile-time macros: `query!`, `query_as!`, `query_scalar!`. snake_case columns.
* Enums: bind `status.as_str()`; read `status AS "status: PromotionStatus"`; `text[]` of roles:
  `to_recipients AS "to_recipients: Vec<RecipientRole>"`. Nullability overrides: `AS "x!"` / `AS "x?"`.
* Lists: `WHERE id = ANY($1)` with `&ids[..]`. Case-insensitive match (EF `ToLower()`): `lower(name) = lower($1)`.
* **Global filters are explicit**: every `promotions` read adds `AND NOT is_deleted` (joins too); every
  `knowledge_evaluations` read joins its promotion with `NOT p.is_deleted` — unless the C# code used
  `IgnoreQueryFilters()`.
* JSON text columns (`promotions.approved_criteria_labels`, `criteria_overrides`): `JsonText<Vec<…>>`, write with
  `JsonText::to_db(&v)?` (C#'s escaped, PascalCase form). `email_templates.checklist` is jsonb with PascalCase keys.
* Row types: `entities::*Entity` mirror every table (for `query_as!` of whole rows); prefer narrow row structs in
  `internal/`.
* Transactions: `let mut tx = state.db.begin().await?; …(&mut *tx)…; tx.commit().await?;`. Row locks:
  `SELECT … FOR UPDATE`. A C# `SaveChangesAsync` that wrote several rows is one transaction here only if the C#
  code made it one — otherwise keep the same partial-failure behaviour.
* **Audit** (CLAUDE.md rule 7, `leohr_core::audit`): every INSERT into an audited table sets `created_at`,
  `created_by_id`, `updated_at`, `updated_by` from one `AuditStamp::for_user(&user)` (`AuditStamp::system()` in
  jobs); every UPDATE that really changes a column sets `updated_at`/`updated_by`. C# `ExecuteUpdateAsync` paths
  skip the stamp on purpose — keep the one-line why. `activities`/`promotion_criteria` keep their own
  `created_at`/`updated_at` (not audited).
* Unique races: `Err(e) if db::is_unique_violation(&e, db::ONBOARDING_TYPE_NAME_INDEX) => AppError::duplicate…`.
* Clock: `leohr_core::time::utc_now()` (µs precision, equals what Postgres stores).
* Schema changes: none in this port. Never edit `migrations/0001_ef_baseline.sql`.

## 9. Employee data, email, cross-slice ports, jobs

* People: take `lookup: EmployeeLookup` as a handler argument (one Employee API fetch per request) and pass it down;
  in jobs `state.employee_lookup()`. Active-only lookups mirror C# `IEmployeeLookup`; `names_by_ids` and
  `active_flags_by_id` include leavers. Never store API data as truth.
* Email: `state.email_service(&lookup).send_for_employee(EmployeeEmail { template_id: catalog::PROMOTION,
  employee_id, parameters: vec![("firstName", …)], ..Default::default() }).await?`. HTML templates:
  `email::html_encode(value)`. Holder role: `promotions::promotion_holder_role(&lookup, holder_id)`.
* Ports (`leohr_core::ports`, table in its docs): call `state.ports.promotion_activities.add_planned(&mut *tx,
  &stamp, …)`; implement your crate's ports in the owning slice and keep the struct names in `ports.rs` (the app
  wires them). Signatures are fixed by core; ask the lead for changes.
* Jobs: implement `leohr_core::jobs::BackgroundJob` (`run_once`); the runner gives startup + daily runs and
  catch-and-log. Mark before sending emails, as C# does.

## 10. Tests (`leohr-testkit`)

Integration tests live in `crates/<crate>/tests/*.rs` and run the real middleware stack against PostgreSQL:

```rust
#[tokio::test]
async fn a_second_type_with_the_same_name_is_a_409() {
    let app = TestApp::start(leohr_onboarding_setup::router()).await;   // .builder().ports(..).config(..) to customise
    let admin = TestUser::onboarding_admin(app.employees.add().id);     // FakeEmployeeApi: add / add_with / deactivate
    let name = leohr_testkit::unique("Test type");
    let first = app.post("/api/onboarding/types").user(&admin).json(&json!({ "name": name })).send().await;
    assert_eq!(first.status(), 200);
    // app.email.sent() — RecordingEmailTransport; app.db() — the pool
}
```

Port the C# integration tests of your slices (same names, snake_case) plus a test for every new business rule.
Ports you call are `Ports::unwired()` by default (500); a test that needs another crate's port fakes it with a small
local impl via `.ports(…)`.

## 11. Configuration contract (unchanged from C#)

Content root = `ASPNETCORE_CONTENTROOT` or the working directory (run from `server/`, or point it at the publish
dir). Sources, later wins: `appsettings.json` → `appsettings.{ASPNETCORE_ENVIRONMENT}.json` → environment variables
(`Section__Key`) → `secrets.{Env}.json` (gitignored). Required: `ConnectionStrings:LeoHr` (Npgsql or URL form),
`IdentityServer:Authority`/`ApiName`, `Email:From`/`AppBaseUrl`. Listening: `ASPNETCORE_URLS` (http only; TLS stays
at Nginx), else `ASPNETCORE_HTTP_PORTS`, else `http://localhost:5000`. SPA: `{content root}/wwwroot`. Logging:
`RUST_LOG`, else `Logging:LogLevel:*`. Local run:

```bash
cd server && ASPNETCORE_ENVIRONMENT=Development ASPNETCORE_URLS=http://localhost:5082 \
  ConnectionStrings__LeoHr="Host=127.0.0.1;Port=55432;Database=leohr_dev;Username=leohr;Password=leohr" \
  cargo run -p leohr-app
# client: cd leohr.client && ASPNETCORE_URLS=http://localhost:5082 npm start   (proxy.conf.js picks it up)
```
