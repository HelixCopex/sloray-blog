<img src="web/public/still-ray.svg" align="right" width="88" height="88" alt="">

# 静缐博客

[English](README.md)

[![main 分支推送的 CI 状态](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/HelixCopex/sloray-blog/actions/workflows/ci.yml?query=branch%3Amain+event%3Apush)
[![站长博客首页的在线状态](https://img.shields.io/website?url=https%3A%2F%2Fblog.sloray.com%2F&label=blog.sloray.com&up_message=online&down_message=offline)](https://blog.sloray.com/)

静缐博客是一个可以自己架设的单人博客框架。写一段 Markdown，旁边就能看到读者将来读到的样子。照片可以排成相册，没讲清楚的地方可以补一条脚注，也可以画张图。写到一半先存成草稿，改天回来接着写。想先看看成品，可以逛逛[站长的博客](https://blog.sloray.com/)。

读者可以用中文搜索翻出一篇旧文，通过 RSS 订阅新作，也可以在评论区回复某个人。你可以在后台查看旧稿、约好下一篇的发布时间，也可以决定哪些留言公开。

**想上手试写或改代码？** 先[在本机跑起来](#在本机跑起来)。**已经有自己的服务器？** 可以直接看[部署到自己的域名](#部署到自己的域名)。

## 在本机跑起来

在 Linux 上准备 Git、Rust 1.94.1 或更新版本、Node.js 22.23.4 或更新版本、pnpm 12.9.1，以及 PostgreSQL 16 或更新版本的服务端和客户端。启动脚本还会用到 Bash、Python 3、curl、util-linux、C 工具链、pkg-config 和 CMake。本地写第一篇文章用不到反向代理和对象存储。各发行版的安装命令见[开发环境准备](docs/development.md#1-安装并确认工具)。

**第一步，启动数据库和应用。** 在终端以普通用户身份运行下面四行。第一次编译需要一点时间，看到本地地址后，保持这个终端开着。

```bash
git clone --branch dev https://github.com/HelixCopex/sloray-blog.git
cd sloray-blog
./scripts/dev-db.sh start
./scripts/dev-start.sh
```

**第二步，取出安装凭据。** 在同一个仓库目录另开一个终端。第一行会显示安装令牌，第二行会显示包含密码的本地数据库连接串。这两个值只需填入自己的安装向导。

```bash
SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json" cargo run --locked --bin sloray -- setup-token
./scripts/dev-db.sh url
```

**第三步，试写一篇草稿。** 打开[本机安装向导](http://127.0.0.1:4321/setup)，填入令牌和数据库连接串，把站点地址设为 `http://127.0.0.1:4321`，再为自己建一个站长账号。对象存储可以先留空。进入[文章管理](http://127.0.0.1:4321/admin/posts)，点「新建文章」。可以先写几句，也可以把 [Markdown 样稿](docs/markdown-sample.md)粘进编辑器，看看脚注、公式和 Mermaid 图是怎么排版的。

收工时，在第一个终端按 Ctrl+C，再运行 `./scripts/dev-db.sh stop`。草稿会留在项目自己的数据库里。下次再运行两个启动脚本，就能[登录](http://127.0.0.1:4321/login)继续写。想用现有的 PostgreSQL，或遇到端口占用，可以查[开发指南](docs/development.md)。

## 部署到自己的域名

手工安装适用于一台 Debian 12 或 13 的 VPS。Nginx 接收 HTTPS 请求，Astro 提供页面，Rust API 把文章存入 PostgreSQL。以后想从编辑器上传照片，再接入兼容 S3 的公开存储桶即可。[媒体配置](docs/media.md#配置公开桶)

1. **准备主机。** 在一台已安装 Git 的新 VPS 上，把域名指向这台服务器，再运行下面的命令。初始化脚本会安装工具链、准备 PostgreSQL，并启用防火墙，放行 22、80 和 443 端口。如果机器上还有别的站点，或 SSH 使用其他端口，先核对手册中的主机配置。若在 2 GB 内存的机器上编译，请预留至少 2 GB 交换空间。[初始化主机](docs/deployment.md#1-初始化主机)

   ```bash
   sudo git clone --branch main https://github.com/HelixCopex/sloray-blog.git /srv/sloray/src
   sudo /srv/sloray/src/deploy/scripts/provision-debian.sh
   ```

2. **编译发行版，取出安装令牌。** 下面的命令选取 `main` 当前提交对应的发行标签。编译完成后，部署脚本会启动应用服务。

   ```bash
   release=$(sudo git -C /srv/sloray/src describe --exact-match --match 'v[0-9]*' HEAD) &&
     sudo CARGO_JOBS=1 /srv/sloray/src/deploy/scripts/deploy-on-vps.sh "$release"
   sudo -u sloray /srv/sloray/current/bin/sloray setup-token
   ```

3. **建好自己的站。** 给 Nginx 配上域名和证书，通过 HTTPS 打开 `/setup`。如果证书还没签发，也可以先通过手册里的 SSH 隧道访问向导。填入令牌、`/etc/sloray/api.env` 中的数据库连接串、对外的 HTTPS 地址和站长账号信息。初始化完成后，`/readyz` 应返回 HTTP 200。再打开公开首页，看一眼读者实际会看到的页面。[Nginx 配置模板](deploy/nginx/sloray.conf)、[TLS 配置](docs/deployment.md#5-nginx-与-tls)和[安装向导](docs/deployment.md#4-安装向导)

发第一篇文章前，可以按手册生成并启用 Markdown 成品。以后修改已发布的文章，新版还在渲染时，读者依然能读到上一版。备份时除了 PostgreSQL，也要保存共享配置。如果已经上传照片，还要备份媒体桶。[启用 Markdown 成品](docs/deployment.md#markdown-成品切换)和[备份与恢复](docs/backup.md)

## 从哪里开始改

想改页面、编辑器或主题，从 `web/` 里的 Astro 代码看起。API、文章与评论、媒体和数据存储在 `crates/` 下按职责分开。日常开发使用 `dev`，维护者确认发布后才会把通过 CI 的提交推进到 `main`。[架构说明](docs/architecture.md)和[贡献指南](CONTRIBUTING.md)

如果只是想把博客布置成自己的样子，进后台的「设置」就能换站名和图标。独立页面可以调整区块顺序，主题也可以先预览，喜欢再启用。[后台手册](docs/admin.md)和[主题指南](docs/themes.md)

框架采用 [MIT 许可证](LICENSE)。
