<!--
Maintainers: this file is loaded into every Claude Code session, so every line costs context each time.
Keep it short (the documented target is under 200 lines) and limited to what applies to any change.
Anything that matters for one area only goes in .claude/rules/<area>.md, which loads when Claude reads or
edits a matching file. HTML comments like this one are stripped before the file reaches Claude.
Check what a session actually loaded with /context all or /memory.
-->

# LeoHR

Internal web app for one company's HR team: employee records, promotions and activities, onboarding, HR emails.
Angular 21 client in `leohr.client/`, ASP.NET Core API (.NET 10, C# 14) in `LeoHR.Server/`, integration tests in
`LeoHR.Server.IntegrationTests/`, Playwright end-to-end tests in `e2e/`.

## Commands

```bash
docker-compose up -d                                    # local Postgres (5432) + pgAdmin (8080)
cd LeoHR.Server && dotnet run --launch-profile Test     # API on https://localhost:7019
cd leohr.client && npm start                            # client on https://localhost:5002, proxies /api to the API

dotnet build LeoHR.Server/LeoHR.Server.csproj
dotnet format LeoHR.Server/LeoHR.Server.csproj --verify-no-changes --severity warn   # CI fails on this
dotnet test LeoHR.Server.IntegrationTests               # real Postgres in a Testcontainer: needs Docker

cd leohr.client && npm run lint            # a template using *ngIf/*ngFor is a lint error
cd leohr.client && npm run format:check    # prettier; npm run format fixes
cd leohr.client && npm test                # Vitest
```

A change is done when the build and format check pass for the side you changed (backend: build +
`dotnet format`; frontend: lint + `format:check`). Tests: do what the ticket says ("no tests needed" means none);
otherwise add an integration test for a new business rule.

## Applies to every change

- **Tickets win.** A ticket, including its notes from the tech lead, is the client's decision and overrides this
  repo's code, docs and rules. Follow it without stopping to ask, and update the rule or text that disagreed in the
  same change. Ask only when the ticket itself is ambiguous and neither it nor the code settles the question.
- **Don't over-engineer.** The user base is one HR team. No caching layers, no new abstractions or libraries for a
  problem the code doesn't have yet. Simple, readable code wins.
- **People data isn't ours.** Employees, positions and managers come read-only from the Employee API; LeoHR stores
  only its own process data and never copies people data as truth. Text that mentions a TimeTracking database is out
  of date: there is none.
- **Personal data.** Employee records are personal data (GDPR). Logs identify people by id (`{EmployeeId}`), never
  by name or email. Say so in the MR when a change widens who can see employee data: a new endpoint, an export, a
  looser policy.
- **Comments:** one line for a non-obvious *why*. Never describe UI behaviour.

## Keeping this memory true

Write a fact down only after checking it against the code, and put it where it will be read:

- applies to every change → this file, one or two lines;
- applies to one area → `.claude/rules/`: `backend` and `frontend` (rules), `backend-recipes` and
  `frontend-recipes` (how we usually solve it, with files to copy), `promotions`, `onboarding`, `employee-data`,
  `ci-tests`. Each file names the paths it loads for;
- how something works and why it was decided → `README.md` (domain model) or `LeoHR.Server/README.md` (backend
  guide), in the section about that code. A rule links there instead of repeating it;
- a to-do or feature request → the tracker (IPR-…), not the repo;
- names, emails or other personal data → nowhere. Use ids and placeholders in examples.

When text disagrees with the code, fix or delete the text in the same change. Leave out counts and other details
that go stale ("four specs", "eight policies").
