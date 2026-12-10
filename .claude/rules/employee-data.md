---
paths:
  - "LeoHR.Server/Shared/{Employees,Email}/**/*"
  - "LeoHR.Server/Features/{Employees,Notifications,EmailTemplates}/**/*"
---

# Employee data, email and notifications

- **Use `IEmployeeLookup`** for people data; `IEmployeeApiClient` is the raw client underneath it.
- **Lookups return active employees only** (`GetByIdAsync`, `GetByIdsAsync`, `GetAllActiveAsync`…). Two include
  former employees on purpose, so history still shows names: `GetNamesByIdsAsync` and `GetActiveFlagsByIdAsync`.
  `IEmployeeApiClient.GetByIdAsync` is a different method: it includes leavers and returns `null` when the API fails.
- **Managers are matched by id, never by name** (`EmployeeRef.ManagerId` / `HrManagerId`). The Employee API leaves the
  id empty when the name is ambiguous. In `EmailService`, a manager with no id or who has left is skipped with a
  warning; with no To recipient left, the send fails with a `BusinessRuleError` (400).
- **Repeated lookups are cheap.** The employee list is cached in Production (`EmployeeDataCache` flag) and fetched
  once per request elsewhere. Don't pass an already fetched list through services to save a call.
- **Emails use HR-editable templates** in `email_templates`, with recipients stored per template. A new email is a
  template seeded by a raw-SQL migration, not hard-coded text.
- **Events from other apps** (`POST api/integrations/events`): the English app sends no email itself. A new English
  email is a new `EmployeeEventType` value, a `NotificationsService` branch and a template here. Release LeoHR before
  the calling app, or the unknown event type is rejected with 400.
- **Logs:** `SmtpHttpClient` logs recipient addresses on a failed send. That is a known exception to the
  ids-only rule, to be fixed, not copied.

Details: `LeoHR.Server/README.md` → "Employee data" and "Employee events from other apps".
