---
paths:
  - "leohr.client/**/*"
---

# Frontend rules (`leohr.client/`)

Where the `angular21-best-practices` skill disagrees with this file, this file wins.

- **NgModule-based, not standalone.** `angular.json` schematics set `standalone: false` and feature components
  declare it; a few shared components, directives and pipes are standalone. Feature areas are lazy-loaded NgModules
  (`loadChildren` in `app-routing-module.ts`). Don't convert components or routes to standalone.
- **Not used here:** NgRx (page state is a root-provided `*.store.ts` built on signals), Angular Material (the UI is
  Tailwind + `ngx-leobit-components` + `@angular/cdk`), reactive forms (forms are template-driven, `ngModel`), Jest
  (tests run on Vitest).
- **Layout:** `src/app/<feature>/` with `components/`, `services/`, `models/`, `<feature>.module.ts` and
  `<feature>-routing.module.ts`. App-wide singletons in `src/app/core/` (auth, guards, strategies); reusable UI in
  `src/app/shared/`. Look in `shared/` before building a new dialog, picker or filter.
- **Idioms:** `inject()`, `signal()`/`computed()`, `ChangeDetectionStrategy.OnPush`, `takeUntilDestroyed`, RxJS
  streams over imperative component code, built-in control flow (`@if`/`@for`/`@switch`/`@empty`). `*ngIf`/`*ngFor`
  are lint errors. Don't import `CommonModule` in new code; some older modules still do.
- **Component APIs:** `input()`, `output()`, `model()` instead of `@Input()`/`@Output()`; `computed()` for derived
  state; `effect()` only when a side effect is unavoidable.
- **Feature boundaries:** another feature module's service is called only to read; changes go through the owning
  feature.
- **Styling:** Tailwind v4 utilities in templates; colours as CSS variables in `:root` (`styles.css`); component CSS
  only when unavoidable, scoped to the file that uses it.
- **Dates from the API:** a calendar day arrives as a `"yyyy-MM-dd"` string, a moment as a UTC timestamp to show in
  local time. A request filtered relative to today sends the browser's local date as `today=yyyy-MM-dd` (see
  `my-tasks-page.component.ts`).
- **Tooling:** the dev server proxies `/api` to the backend and the OIDC token, userinfo, revocation and JWKS calls to
  the test identity server (`src/proxy.conf.js`); `/connect/authorize` is a browser redirect and isn't proxied. Run
  without the backend, it proxies `/api` to the deployed Test API. A husky `pre-commit` hook runs prettier and
  `eslint --fix` on staged files. CI installs with `npm ci --legacy-peer-deps`.
