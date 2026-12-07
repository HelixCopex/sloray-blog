# ADR-0060: On-demand step-up verification for guest invisible verification

- **Status:** Accepted, extends the guest verification flow in ADR-0057
- **Date:** 2026-11-29

On the fixed corpus, the base scores from FCaptcha 1.53.0 match those of the Rust port item by item. All 21 invisible automation records fall below the original rejection threshold, and some score the same as human records. Adjusting only the rejection threshold cannot separate these tied records. Autofill, password managers, and keyboard navigation also show some features similar to automation.

This site retains the upstream base score and applies tiered verification to guest comments. The combined evidence from form input, selection, and scrolling uses observation items that upstream rechecked in two paired capture sets. When the full combination matches, the server consumes the current invisible challenge and requires a new checkbox verification. Users can keep their draft and continue commenting anonymously. When capture fields are missing or only partial evidence is present, the base score still applies. Explicit rejection and rate limiting take precedence over step-up verification. Readers who have an account on this site and a verified email address use the existing identity flow.

Upstream uses this observation for research only. This site uses it to trigger recoverable step-up verification and tracks three outcomes separately: invisible verification not issued, additional verification, and hard rejection. The checkbox is verified independently under the original protocol. Successful tickets remain subject to origin binding, validity period, and single-use redemption constraints. The database continues to record only the existing scores and short-term verification state.

The fixed corpus covers some assistive input scenarios but still lacks invisible verification samples from real screen readers, voice input, and switch control. Before expanding the scope of step-up verification or rejection, retest on independently collected human and automation samples. [Upstream paired capture](https://github.com/WebDecoy/FCaptcha/blob/a6f4ac33c4eb7f0b149810344d8cafa0455e3dd3/bench/capture/EXTERNAL_CDP.md) · [Assistive input coverage](https://github.com/WebDecoy/FCaptcha/blob/a6f4ac33c4eb7f0b149810344d8cafa0455e3dd3/bench/capture/ACCESSIBILITY_OBSERVATION.md)
