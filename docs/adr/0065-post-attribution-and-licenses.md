# ADR-0065: Store work provenance, attribution, and CC license version per post

- **Status:** Accepted
- **Date:** 2026-12-01

The site simultaneously hosts original works, reposts, and translations. A backend account only identifies the publisher on this site; different works by the same author may carry different versions of the original work's license. Readers need to find, from the attribution at the end of a post, a citable permalink, the original work, and the applicable license terms.

Provenance and license are stored with the post in Postgres. Editors update the body and attribution in the same version-checked save. The existing revision rules still apply: an actual change to the attribution creates a new version, and the revision snapshot retains the title and body.

By maintainer decision, existing posts are displayed uniformly as original under CC BY-NC-SA 4.0, with revision allowed on a per-post basis. New original posts use the same defaults. Reposts and translations are marked respectively with the reposter or translator on this site. They store the original author, source URL, and optional original work title. When switching from original to either of these source types, the original work's license is initially "not declared"; editors can select the license terms and version according to the original work.

Storing the CC license code and version can generate the official explanation link for that version and keep the license cited by older posts stable. The expansion migration provides default values for inserts by old binaries. The update API allows the new fields to be omitted; existing attribution is preserved when an old client edits the body.
