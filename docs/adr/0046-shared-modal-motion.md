# ADR-0046: Shared modal motion for the comment box and media picker

- **Status:** Accepted
- **Date:** 2026-11-23
- This ADR supersedes the comment box entry morph and the expand and retract curves in ADR-0039.

The comment box and media picker both use the native `dialog`. Both share the translation, focus, and scrim motion from ADR-0043 so readers and editors see consistent modal transitions. On open, the dialog box moves up from 16px below, fades in, and shifts from blurred to sharp focus while the scrim fades in. The translation is driven by Material 3 `default.spatial`. The dialog box's opacity and focus, along with the scrim, are driven by `default.effects`. On close, the motion plays in reverse and can continue from an unfinished open state.

The dialog box remains in the native modal state until the close motion ends; after it ends, focus returns to the actual entry point. If the system has reduced motion enabled, the dialog box switches immediately. The comment box retains its own scrim blur strength, draft protection, and close restriction during submission.
