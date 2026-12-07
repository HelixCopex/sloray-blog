# Settings page and setup wizard integration

Admin settings are located at `/admin/settings`; Axum loads the built Admin page shell. It shares the session, persistent Dock/Tab, ClientRouter, appearance preferences, and Toast with the Admin for posts, pages, media, and other sections. `/setup` does not depend on the page shell and is used for first-time installation and database connection recovery. See [ADR-0033](adr/0033-shared-settings-frontend-and-dock-preference.md) and [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md).

## Fields and save boundaries

| Group | Frontend fields | Present in setup wizard | Save and impact |
|---|---|---|---|
| Site identity | `site_name`, `favicon_url`, hidden `version` | No | Saved independently to Postgres. An expired version returns 409. Clears page cache through the outbox |
| Public address | `site_url` | Yes | Saves `public_site_url`. Subsequent SSR canonical, RSS, sitemap, and JSON-LD read the runtime value |
| GitHub comment authentication | `github_client_id`, `github_client_secret`, `clear_github_oauth` | No | Shows the callback URL generated from the saved public address; after saving the OAuth App, you can test authenticated comments |
| Object storage | `s3_endpoint`, `s3_region`, `s3_access_key_id`, `s3_secret_access_key` | Yes | Used to sign and verify artifact uploads to the public bucket |
| Public media | `media_public_base_url`, `media_public_bucket` | Yes | Public media domain and bucket for uploaded artifacts |
| CDN purge | `cloudflare_zone_id`, `cloudflare_api_token`, `clear_cdn` | No | Saves the purge configuration. Selecting Remove also clears zone/token |
| Database | `db_url` | Yes | Leave blank to keep the current value. A new value is first validated, probed, and migrated. After it passes, it is atomically persisted to disk and the connection is switched |

Except for site identity, the other groups use the same runtime configuration save button. The source of truth remains the deployment-time `config.json`. Saving site identity does not touch the connection string or storage credentials. The setup wizard also has `token`, `admin_email`, `admin_name`, `password`, and `password2`, used for deployment authorization and to create the single site owner account. After setup is complete, go to Admin **Accounts** (账号) to change your password or avatar.

The GitHub Client Secret, S3 keys, CDN Token, and database connection string input fields are always empty. Leaving them empty keeps the original value. When you change the GitHub Client ID, you must also enter the secret for the new App. Selecting Remove and saving clears the GitHub credentials saved in Admin.
Reads show only the masked connection string and whether keys are configured. Form error responses retain only public fields. Private inputs must be re-entered.
During first-time installation or database recovery, if the wizard reports a submission failure, re-enter the setup token, database connection string, password, and the object storage keys you need to configure this time.
Environment variables continue to take precedence over the configuration file. Operational overrides should match the settings on the page. The worker rereads the configuration on its next run. After storage configuration changes, restart the resident local development worker according to the development guide.

## Unified model and lifecycle

The backend JSON contract is registered in [OpenAPI](api/openapi.json), and `schema.ts` is generated through `api:generate`:

| Endpoint | Response or input | Relationship |
|---|---|---|
| `GET /api/v1/admin/settings` | `SettingsState`: `RuntimeSettings` and `SiteIdentity` when available | Reads safe settings and site identity |
| `PUT /api/v1/admin/settings` | `SettingsUpdate` → `SettingsState` | Saves runtime configuration |
| `PUT /api/v1/admin/settings/site` | `SiteIdentity` → `SiteIdentity` | Saves site identity independently |

All three endpoints require an administrator. JSON writes validate the existing double-submit CSRF. The read DTO does not include the full connection string, GitHub Client Secret, S3 keys, or CDN Token. The GitHub group returns the Client ID saved in Admin, the secret configuration status, the environment variable override status, and the actual callback address.
`sloray-setup::settings` is responsible for merging, validation, and database preparation. The HTTP handler is responsible for authentication and for calling the existing atomic configuration switch.
The native HTML form and the JSON API share save logic. When two instances save runtime configuration, they lock the shared configuration directory and verify the disk contents. If a write is already in progress, or the current instance has not yet loaded the new configuration from another instance, the save returns 409. Refresh and submit again later.

The frontend `settings-model.ts` derives the model from generated types, and `settingsInput` parses forms uniformly.
When JavaScript is enabled, `astro:page-load` attaches once per form instance and reuses `clientWrite` and the unified Toast. On a successful save, it refreshes the model through ClientRouter, clears private inputs, and preserves the Dock and Admin navigation nodes.
On failure, it preserves the inputs on the current page. Without JavaScript, the same form POSTs to `/admin/settings`. Axum validates the session and the submitted CSRF value and, on success, returns the settings page with 303. The proxy does not replay write requests that have already been sent.
`/admin/settings/site` retains the legacy site identity POST path; GET returns to the settings page.
Public settings GET/POST requests are both forwarded by Nginx to Axum. Axum identifies HTTPS from the trusted protocol provided by the loopback proxy. Nginx clears the client-forwarded Host/Port and preserves the actual Host port. For deployment steps, see [Deployment guide](deployment.md#5-nginx-and-tls).

## Mobile Dock preferences

The expanded state shares the `sloray-dock-expanded` Boolean preference with other pages and is stored in the current browser's `localStorage`.
Page changes, refreshes, zooming within the same mobile width range, and moving back and forth across the desktop/mobile breakpoint all restore the selection. Changes across windows are synchronized.
Explicitly expanding, collapsing, pressing Escape, or clicking an external area that is not a link updates the preference. Navigation links preserve the selection.
When the browser blocks storage, the current persistent Dock instance still remembers the state during partial page navigation. Without scripts, navigation remains fully available.
Settings and secrets are not written to this storage.

## Verification

Settings regression tests use an isolated database and the release page shell to verify permissions, CSRF, masking, empty key preservation, prevention of invalid configuration persistence, site identity version conflicts, scriptless native saves, and legacy paths.
When `nginx` or `NGINX_BIN` is provided, it also verifies Secure Cookie, public origins with ports, and malicious forwarding headers through a real TLS reverse proxy. CI runs this item after installing Nginx. `smoke-dev.py` verifies the same integration in development mode. Browser regression tests cover light and dark themes, accessibility at 320/390/1280px, preservation of partial navigation nodes, mobile state restoration, and both submission paths.
