---
paths:
  - "leohr.client/src/app/**/*"
---

# Frontend: how we usually solve it

- **Reuse from `src/app/shared/` first:** `confirm-dialog`, `date-picker`, `search-select`, `multi-select-filter`,
  `avatar`, `badge`, `progress-bar`, `tooltip`, `email-template-editor`, the label pipes (category, period,
  technology).
- **Page state:** a root-provided `*.store.ts` holding a private `signal`, exposing `asReadonly()` and `computed()`,
  loading through the feature's HTTP service with `catchError` → toast. Copy
  `promotions/services/pending-approvals.store.ts`.
- **HTTP services:** one per backend controller, `private readonly endpoint = '/api/...'`, typed models in `models/`.
  Copy `onboarding/services/onboarding-types.service.ts`.
- **Errors:** `firstApiErrorMessage(err, fallback)` (`shared/utils/api-error.ts`) + `ToastService` (`ngx-toastr`).
  It reads only the API's `{ errors: [...] }` body, so a `DataAnnotations` validation failure shows the fallback text.
- **Growing lists:** `InfiniteScrollPaginator<T>` (`shared/utils/infinite-scroll-paginator.ts`) over a CDK
  virtual-scroll viewport, fed by a paged endpoint (`PagedFetchResult` = `{ items, totalCount }`).
- **Dialogs:** a plain component with the `appDialog` directive (`shared/directives/dialog.directive.ts`): focus on
  open, Esc closes only the top-most dialog, backdrop click closes. No CDK Dialog or MatDialog.
- **Routes** (`app-routing-module.ts`): lazy modules `employees` (default), `promotions`, `birthdays`
  (`canWriteManage`), `onboarding` (`hasOnboardingAccess`), `admin` (`canManageAdmin`), all behind
  `AuthGuardService`. A new area is a new lazy module plus a guard that mirrors its backend policy.
- **Access in the UI:** `core/guards/permission.guard.ts`, `feature.guard.ts` (feature flags),
  `promotion-auth.guard.ts`; the user's profile and permissions come from `core/services/auth.service.ts`.
- **Unsaved changes:** a `CanDeactivateFn` calling the page's `canLeave()` plus a `window:beforeunload` listener
  (`onboarding/onboarding-routing.module.ts`, `onboarding-type-page.component.ts`).
- **Detail page that may 404 or 403:** a `ResolveFn` returning `{ data, state: LoadState }`
  (`'loading' | 'ready' | 'notFound' | 'forbidden' | 'error'`), so the page renders a proper state
  (`onboarding/onboarding-task.resolver.ts`).
- **Calendar days:** shown with `| date: 'dd MMM yyyy'`; compare them as `"yyyy-MM-dd"` text, not through
  `new Date()` (`knowledge-evaluations-page.component.ts`).
- **Route reuse:** only the employees list is kept alive between navigations, to keep its scroll and filters
  (`core/strategies/reuse-strategy.ts`).
- **Onboarding task editing autosaves** (`onboarding/onboarding-task-autosave.ts`).
