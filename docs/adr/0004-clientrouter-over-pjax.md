# ADR-0004: Use Astro's built-in ClientRouter for partial navigation instead of hand-writing pjax

**Status:** Accepted

## Context

The requirement says "Astro (pjax/ajax)" and asks for page-to-page navigation without a full-page refresh. Options:

1. Write pjax by hand: intercept `<a>` clicks → `fetch` → replace container HTML → `pushState`.
2. Adopt a third-party pjax library (Swup, Turbo, barba.js).
3. Use Astro's built-in `<ClientRouter />` (based on the browser View Transitions API).

## Decision

Adopt option 3. Mount it once in the `<head>` of `web/src/layouts/BaseLayout.astro`:

```astro
import { ClientRouter } from 'astro:transitions';
<ClientRouter />
```

**Do not** use option 1 or 2 at the same time.

## Rationale

The "simple version" of hand-written pjax does indeed require only a few dozen lines. A production-ready version must handle:

| Problem | Description |
|---|---|
| Script re-execution | Scripts in new content do not run automatically after navigation, so you must handle them manually |
| Duplicate listener binding | If you rebind after navigation without cleanup, events fire multiple times |
| `<head>` synchronization | `<title>`, meta, and canonical must update too; otherwise SEO and share cards become incorrect |
| Scroll position | Forward/back navigation must restore position, and new pages must scroll to the top |
| Focus and accessibility | After navigation, focus must move and be announced; otherwise keyboard and screen reader users get lost |
| Abort races | When multiple links are clicked quickly, a later response can overwrite an earlier one |
| Forms and history | Behavior must be correct when you navigate back on pages with state |

`ClientRouter` already covers all of the above and is a first-class feature of the framework. Third-party pjax libraries **will compete with it for history and scrolling**. The two are mutually exclusive, not additive.

## Consequences

* **You must listen for `astro:page-load`**, not only `DOMContentLoaded`. This is the most important practical consequence of this decision. See the comment in `web/src/components/NavStatus.astro`: binding code must run on `astro:page-load`.
* Components that need to preserve state across pages use `transition:persist`. `#nav-status` is an example; its timer keeps running across navigations.
* Shared element animations use `transition:name`.
* Prefetching is enabled by default (`prefetchAll`). **You must exclude `/admin/*`**. Prefetching makes real requests and can trigger authentication checks or cause side effects. Add `data-astro-prefetch="false"` to links in the admin area.
* Astro's CSP feature is incompatible with `<ClientRouter />` (see the official configuration documentation). When you enable strict CSP in the future, you will need to make a tradeoff between them.
