# ADR-0023: Page-context Dock, action dialogs, and persistent page switching

- **Status:** Accepted
- Motion component: superseded by ADR-0024. The page-context Dock and action dialog decisions continue to apply.
- Reply-target interaction component: superseded by [ADR-0055](0055-comment-threads-and-email-proof.md).
- **Date:** 2026-10-10
- This decision supersedes ADR-0021's standalone brand homepage entry and reading tools. It extends ADR-0022's icon navigation.

Maintainers require all primary article actions to be provided by the current page's Dock, including admin save/publish/delete. The decision confirms the use of built-in Material page icons, a comment list below the body, input and replies in dialogs, lightweight slide/scale page switching, and a prompt whether to discard when leaving unsubmitted comments. Postgres remains authoritative; authentication/CSRF, comment moderation, and the native islands boundary remain unchanged.

1. The home link in the Dock uses the current favicon. The standalone brand icon is removed. The eighth expand migration adds only `pages.dock_icon`; old pages default to `article`. Icons come from a controlled local Material set. The editor, DTO, and database constraint use the same names. The version lock and existing purge trigger continue to apply.
2. The SSR page context provides the Dock's action set, including regular page navigation, article likes, comments, authorized edit entries, standalone-page administrator edit entries, and admin edit-page save, publish, media, preview, and delete. Rust continues to check business permissions; hiding actions in the frontend cannot replace authorization.
3. Search opens a native dialog and a black overlay; after confirmation, Astro navigates to /search?q=…. The no-JS link still reaches the search page. Comment input, submission, and reply selection are placed in a dialog; approved comments remain SSR. The body has no like/reply/submit buttons. Dialogs retain focus containment, Escape handling, and focus return after close. Failed submissions preserve input. Before switching pages, it prompts about unsubmitted content. The history navigation guard registers before ClientRouter initialization, then dispatches a cancellable check to the current dialog. On cancellation, it restores the history entry so an AJAX page change that started earlier does not overwrite the draft.
4. The Dock uses `transition:persist` and, before swapping, synchronizes the current page link, permissions, and target by stable action keys. It preserves the DOM, appearance, and animation of unchanged buttons. Browsers that support DOM `moveBefore` preserve the move lifecycle. The previous implementation restores CSS timelines by target and animation name to avoid restarting. Async like results update only the corresponding article and become invalid on leave. The main area uses directional translation and scale, not opacity fades, and respects the reduced-motion preference.
5. The summary replaces the reading-time/font-size/focus-reading bar; this removes these three preferences and the body action buttons, while keeping the non-interactive reading progress and follow-along table of contents. Before Dock initialization, the admin form keeps its original action entry points. During normal interaction, primary actions appear only in the Dock.

The decision introduces no UI framework, animation dependency, or new storage. The migration only adds a column; the old binary's explicit SQL is unaffected. On rollback, the old UI does not display icon configuration, but the data remains. Release requires applying the eighth migration first.

References: [Astro transitions](https://docs.astro.build/en/guides/view-transitions/),
[Router lifecycle](https://docs.astro.build/en/reference/modules/astro-transitions/).
