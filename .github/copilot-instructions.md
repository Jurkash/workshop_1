# LeoHR — Project context for AI

The enforced rules are in [`CLAUDE.md`](../CLAUDE.md) (every change) and [`.claude/rules/`](../.claude/rules/) (one
file per area: backend and frontend rules and recipes, promotions, onboarding, employee data, CI and tests). Read `CLAUDE.md` and the rule
file for the area you are changing before writing code. Where this file disagrees with them, they win. How the system works: [`README.md`](../README.md) (domain model) and
[`LeoHR.Server/README.md`](../LeoHR.Server/README.md) (backend guide).

## What is this project

LeoHR is an internal web application that replaces HR spreadsheets and manual workflows: employee records,
promotions and promotion activities, onboarding, and HR emails triggered by other internal apps. People data comes
read-only from the company's Employee API; LeoHR stores only its own process data.

## Target audience

The app is used exclusively by HR staff within a single company — not by a large number of concurrent users. There is no need to design for high-load scenarios, complex caching strategies, or massive scalability. The priority is that the app is **easy and pleasant to use**.

## Tech stack

- **Frontend:** Angular 21, module-based (NgModule, not standalone), Tailwind CSS v4, RxJS 7, signals
- **Backend:** ASP.NET Core Web API, .NET 10, C# 14, Vertical Slice Architecture, FluentResults
- **Dev setup:** Angular dev server proxies API calls to the .NET backend. Both are started together via Visual Studio (F5) using `LeoHR.slnx`

## Code style and conventions

- Angular components use `ChangeDetectionStrategy.OnPush`, `inject()`, signals (`signal()`/`computed()`,
  `input()`/`output()`) and built-in control flow (`@if`/`@for`). End a subscription in a component with
  `takeUntilDestroyed`; avoid `ChangeDetectorRef`
- Prefer RxJS streams over imperative code in components
- Use Tailwind utility classes directly in templates — no separate CSS unless strictly necessary
- Keep components small and focused; extract logic into services as the app grows
- Backend: one folder per feature under `Features/` with a thin controller and one service; services return
  `Result`/`Result<T>`; cross-feature code goes in `Shared/` (see `.claude/rules/backend.md`)
- Code should explain itself. Add a comment only for a non-obvious *why*, in one line
- Always define colors in CSS variables in `:root` (styles.css). Avoid hardcoding hex colors in inline styles or templates. Use CSS classes instead of inline styles where possible.
- CSS classes should be added at the level of the files where they are used. If a class is used in multiple components, extract it to a higher level (shared file). The global `styles.css` should only contain truly global styles.

## What to keep in mind

- **Don't over-engineer.** The user base is small. Simple, readable, maintainable code is more valuable than micro-optimized code.
- **Personal data.** Employee records are personal data: identify people in logs by id, never by name or email.
