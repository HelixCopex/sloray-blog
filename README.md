<img src="web/public/still-ray.svg" align="right" width="88" height="88" alt="">

# 静缐博客

[简体中文](README.zh-CN.md)

[![CI for pushes to main](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![Availability of the maintainer's blog](https://img.shields.io/website?url=https%3A%2F%2Fblog.sloray.com%2F&label=blog.sloray.com&up_message=online&down_message=offline)](https://blog.sloray.com/)

静缐博客 is a self-hosted blogging framework for one author. Write a post in Markdown, preview it as you type, and keep a draft until it feels ready. The same editor has room for a photo essay, a footnote, or a diagram that explains something better than another paragraph. You can see how it reads on the [maintainer’s blog](https://blog.sloray.com/).

Readers can find an old post through Chinese full-text search, follow your writing over RSS, or reply to a particular comment. As the author, you can schedule a post, revisit an earlier revision, and choose which comments appear. The writing and administration screens are in Chinese.

**Where would you like to start?** [Run a local copy](#run-a-local-copy) to try the editor or work on the code. [Deploy your own blog](#deploy-your-own-blog) if you already have a server.

## Run a local copy

On Linux, install Git, Rust 1.94.1 or later, Node.js 22.23.4 or later, pnpm 12.9.1, and PostgreSQL 16 or later with both server and client tools. The startup scripts also use Bash, Python 3, curl, util-linux, a C toolchain, pkg-config, and CMake. You can write your first post without configuring a reverse proxy or a media bucket. [Tool installation guide (中文)](docs/development.md#1-安装并确认工具)

**1. Start the database and the app.** In a terminal, run these commands as your regular user. The first build takes a while. Leave this terminal open when it prints the local address.

```bash
git clone --branch dev https://github.com/HelixCopex/sloray-blog.git
cd sloray-blog
./scripts/dev-db.sh start
./scripts/dev-start.sh
```

**2. Get the two values for setup.** Open a second terminal in the same checkout and run these commands. The first prints your setup token. The second prints the local database URL, including its password. Keep both in your terminal and the setup form.

```bash
SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- setup-token
./scripts/dev-db.sh url
```

**3. Write a first draft.** Open the [local setup page](http://127.0.0.1:4321/setup), enter the token and database URL, set the site address to `http://127.0.0.1:4321`, and create your author account. Leave the storage fields blank for now. In [post management](http://127.0.0.1:4321/admin/posts), choose **新建文章** (New post). Try a paragraph of your own or paste the [sample Markdown](docs/markdown-sample.md) to see footnotes, formulas, and Mermaid diagrams in the preview.

When you’re done, press Ctrl+C in the first terminal, then run `./scripts/dev-db.sh stop`. Your drafts stay in the project’s local database. Next time, run the two startup scripts again and open [the login page](http://127.0.0.1:4321/login). If you already run PostgreSQL or need different ports, follow the [development guide (中文)](docs/development.md).

## Deploy your own blog

The manual installation is designed for one Debian 12 or 13 VPS. Nginx accepts HTTPS, Astro serves the pages, and the Rust API stores your writing in PostgreSQL. A public S3-compatible bucket is optional. Add one when you want to upload photos from the editor. [Media setup (中文)](docs/media.md#配置公开桶)

1. **Prepare the host.** On a fresh VPS with Git installed, point your domain at the server and run the commands below. The script installs the toolchains, prepares PostgreSQL, and enables a firewall that allows SSH on port 22, HTTP, and HTTPS. If the server already hosts another site or uses a different SSH port, review the host setup first. A build on a 2 GB machine needs at least 2 GB of swap. [Host setup (中文)](docs/deployment.md#1-初始化主机)

   ```bash
   sudo git clone --branch main https://github.com/HelixCopex/sloray-blog.git /srv/sloray/src
   sudo /srv/sloray/src/deploy/scripts/provision-debian.sh
   ```

2. **Build the release and get your setup token.** These commands select the release tagged at the tip of `main`. The build script starts the application services when it finishes.

   ```bash
   release=$(sudo git -C /srv/sloray/src describe --exact-match --match 'v[0-9]*' HEAD) &&
     sudo CARGO_JOBS=1 /srv/sloray/src/deploy/scripts/deploy-on-vps.sh "$release"
   sudo -u sloray /srv/sloray/current/bin/sloray setup-token
   ```

3. **Claim the site.** Configure Nginx with your domain and TLS certificate, then open `/setup` over HTTPS. If the certificate is still on its way, the setup guide includes an SSH tunnel you can use now. Enter the token, the database URL from `/etc/sloray/api.env`, your public HTTPS address, and your account details. After setup, `/readyz` should return HTTP 200. Open the homepage too, to check what your readers will see. [Nginx configuration template](deploy/nginx/sloray.conf), [TLS instructions](docs/deployment.md#5-nginx-与-tls), and [setup guide (中文)](docs/deployment.md#4-安装向导)

Before you publish, follow the renderer checklist to prepare and activate stored Markdown. It lets readers keep reading the last published version while an edit renders. Back up PostgreSQL and your shared configuration, plus the media bucket if you use one. [Renderer activation](docs/deployment.md#markdown-成品切换) and [backup and restore (中文)](docs/backup.md)

## Work on the project

The `web/` directory holds the Astro pages, editor, and themes. The Rust crates in `crates/` handle the API, content, media, and persistence. Day-to-day changes belong on `dev`. The maintainer promotes a tested commit to `main` for release. [Architecture](docs/architecture.md) and [contributing guide (中文)](CONTRIBUTING.md)

If you’re here to make the blog your own, you can change the site name and icon in **设置** (Settings), arrange a standalone page, or preview a theme before applying it. [Author’s guide](docs/admin.md) and [theme guide (中文)](docs/themes.md)

The framework is distributed under the [MIT License](LICENSE).
