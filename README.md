# SloRAY Blog

[![SloRAY Blog: Material 3 desktop and dark mobile reading views, a live Markdown editor, an S3-compatible media library, themes, threaded comments, and search](docs/assets/readme-hero.png)](https://blog.sloray.com/)

[![GitHub repository](https://ziadoua.github.io/m3-Markdown-Badges/badges/Github/github2.svg)](https://github.com/HelixCopex/sloray-blog)
[![Site owner's live blog](https://ziadoua.github.io/m3-Markdown-Badges/badges/MyPortfolio/myportfolio2.svg)](https://blog.sloray.com/)
[![Rust](https://ziadoua.github.io/m3-Markdown-Badges/badges/Rust/rust2.svg)](https://www.rust-lang.org/)
[![Astro](https://ziadoua.github.io/m3-Markdown-Badges/badges/Astro/astro2.svg)](https://astro.build/)
[![PostgreSQL](https://ziadoua.github.io/m3-Markdown-Badges/badges/PostgreSQL/postgresql2.svg)](https://www.postgresql.org/)
[![MIT License](https://ziadoua.github.io/m3-Markdown-Badges/badges/LicenceMIT/licencemit2.svg)](LICENSE)

[Main CI results](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[Live blog](https://blog.sloray.com/)

SloRAY is a **dynamic blog framework** with a focused, strongly separated backend and a
bundled Material Design front end that works out of the box.

The goal is to let more people write without being constrained by a platform. The
deployment flow is designed so that writers, with help from a large language model, can get
started as quickly as possible while keeping performance and maintenance manageable.

**It suits** writers and photographers who want to self-host for the first time and are
comfortable with light theme customization.

**It does not suit** CMS administrators who need deep customization, or system
administrators who want to add a blog to an existing production environment.

Much of the integration layer between the front end and the back end was built in
collaboration with LLMs, so some paths may not be covered by tests. Reviews and bug reports
are welcome.

## Features

- Lighthouse scores that pass out of the box
- Markdown editor with a live, scroll-synchronized preview
- Image manager for S3-compatible buckets
- Extended rendering such as gallery lightboxes and notice bars
- Built-in threaded comments with invisible CAPTCHA and GitHub email verification
- Dock-based interaction design that works across screen sizes
- Search for quick filtering

### Planned

Listed in intended order:

- [ ] **A deployment wizard fetched by script and configured in a TUI**
- [ ] Cards for external pages and GitHub projects
- [ ] On-demand author information card
- [ ] Music player
- [ ] A better way to inject CSS
- [ ] Built-in image hosting
- [ ] More home and page widgets (to be decided)
- [ ] Compatibility checks for MySQL and built-in SQLite

## Deploy, update, and uninstall

Start with the [deployment guide](docs/deployment.md).

## Security

Security problems in dynamic web services are getting worse as LLMs advance. Read the
[security policy](SECURITY.md) to learn how this project checks for vulnerabilities, and
harden your deployment.

## Development

Given the maintainer's limited time, features are developed and tested against these
targets:

- Database: PostgreSQL
- Reverse proxy: Nginx
- Static assets: S3-compatible bucket

The long-term goal is a TUI that guides you through all configuration before deployment and
enables modules on demand.

See the [development guide](docs/development.md) to develop locally and contribute. Thank
you for your support.

## License

Released under the [MIT License](LICENSE).
