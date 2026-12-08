# Material CI badge

The [renderer](ci.mjs) returns an independent, self-contained Material SVG for
`HelixCopex/sloray-blog`, workflow `ci.yml`, branch `main`, event `push`. It queries
the [GitHub Actions API](https://docs.github.com/en/rest/actions/workflow-runs#list-workflow-runs-for-a-workflow)
on request and validates the returned scope. Request parameters cannot change it.
The public [HTTPS endpoint](https://sloray-readme-ci-badge.hasta-site-admin.workers.dev/ci.svg)
is hosted on Cloudflare Workers and is used by the root README.

The capsules use the README's blue-grey palette. [Google Sans](https://fonts.google.com/specimen/Google+Sans)
labels are outlined in [glyphs.mjs](glyphs.mjs), so the SVG requires no installed
font, JavaScript, external image or network font. The glyphs were generated from
Google Sans Medium; its [SIL Open Font License](OFL.GoogleSans.txt) is retained.
No m3-Markdown-Badges source or artwork is copied into this renderer.

## Behavior

`GET /ci.svg` and `GET /` serve the badge; `HEAD` returns the same headers without
a body. Other routes return 404 and other methods return 405. The latest run is
shown even while queued or running when the API is available. Completed runs retain their actual conclusion:
passing, failing, cancelled, timed out, action required, neutral, skipped or stale.
No runs and unknown states have separate labels.

If the API fails or is rate limited, the renderer reads GitHub's own
[workflow badge](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml/badge.svg?branch=main&event=push)
with the same `main` and `push` filters. It matches the complete `CI - …` title
against known states and redraws the result. It does not copy or embed the
upstream artwork. This fallback has GitHub's badge granularity and caching, so
it may not expose the API's detailed run state. Unknown labels remain unknown;
they are never treated as passing or failing by default. If both live sources
fail, the result is **unavailable**, never a retained passing result.
`X-CI-Source` identifies `actions-api`, `github-badge` or `unavailable`.

Successful reads have a 120-second response and Workers edge cache. Error badges
use `no-store`. GitHub's Camo image proxy and browser caches may add further delay;
this is a dynamic badge, not a promise of second-by-second updates.

The deployed Worker uses public sources and has no GitHub credential. An optional
`GITHUB_TOKEN` server secret can raise the GitHub API rate limit. It needs only
access to public Actions metadata. The renderer does not log it, send it to the
fallback source, or include it in responses. No token belongs in a README URL or
in the [Workers configuration](wrangler.jsonc).

## Test and deploy

Run from the repository root with Node 22.23.4 or later:

```bash
node --test .github/badges/ci.test.mjs
```

The module uses only the standard Fetch API and has a Cloudflare Workers entry
point. To deploy it, authenticate Wrangler to the intended account, then run:

```bash
wrangler deploy --config .github/badges/wrangler.jsonc
# Optional; enter the token through Wrangler's secret prompt, not in this file:
wrangler secret put GITHUB_TOKEN --config .github/badges/wrangler.jsonc
```

Deployment is separate from SloRAY releases. It does not advance `main` or deploy
the blog. When moving the endpoint, verify the real HTTPS `/ci.svg` response before
replacing the CI image's `src` in the root README; retain its current Actions link
and 30-pixel height. Do not publish a placeholder hostname or a static status
snapshot as a live badge. The GitHub workflow here only tests the renderer; it has
no write or deployment permissions. Renderer changes require redeploying the Worker
with Wrangler; pushing `dev` alone does not update the hosted module.

To regenerate the fixed glyphs with `fontTools` installed:

```bash
python3 .github/badges/generate-glyphs.py /path/to/GoogleSans-Medium.ttf
```
