//! `/admin/settings`：登录后修改数据库 / 对象存储 / 站点地址。

use crate::routes::settings::{SettingsUpdate as SettingsForm, save_runtime};
use axum::{
    Form,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::Response,
};

use super::{html_response, require_admin};
use crate::{html, state::AppState};

// ---------------------------------------------------------------- 设置

fn render_settings(
    user: &sloray_store::entity::users::Model,
    config: &sloray_config::Config,
    notice: Option<(&str, &str)>,
    identity_form: &str,
) -> String {
    let notice_html = notice.map(|(k, m)| html::notice(k, m)).unwrap_or_default();
    let masked = config
        .database_url
        .as_deref()
        .map(sloray_config::mask_database_url)
        .unwrap_or_else(|| "（未配置）".to_owned());

    let opt = |v: &Option<String>| html::escape(v.as_deref().unwrap_or(""));

    let github_callback =
        sloray_auth::readers::Github::callback_url(config.public_site_url.as_deref());
    let github_override = if sloray_config::GithubOAuthConfig::environment_override().is_some() {
        "<p class=\"notice warn\">当前认证使用部署环境变量中的凭据。要启用后台保存的凭据，请移除两项 GitHub 环境变量并重启 API。</p>"
    } else {
        ""
    };
    let body = format!(
        r#"{notice_html}
<header class="page-heading">
<h1><svg class="icon" aria-hidden="true"><use href='#mi-settings'/></svg> 设置</h1>
<p>管理站点标识、公开地址、评论认证与媒体服务。</p>
<p class="account-label">已登录：{who}（{role}）</p>
</header>
<details class="settings-dock" open><summary aria-label="展开或收起后台导航" title="展开或收起后台导航"><svg class="icon" aria-hidden="true"><use href='#mi-menu'/></svg></summary><nav class="settings-nav" aria-label="后台导航">
<a href="/admin/posts" aria-label="文章" title="文章"><svg class="icon" aria-hidden="true"><use href='#mi-edit'/></svg></a><a href="/admin/pages" aria-label="页面" title="页面"><svg class="icon" aria-hidden="true"><use href='#mi-article'/></svg></a><a href="/admin/media" aria-label="媒体" title="媒体"><svg class="icon" aria-hidden="true"><use href='#mi-image'/></svg></a><a href="/admin/comments" aria-label="评论" title="评论"><svg class="icon" aria-hidden="true"><use href='#mi-comment'/></svg></a><a href="/admin/themes" aria-label="主题" title="主题"><svg class="icon" aria-hidden="true"><use href='#mi-palette'/></svg></a><a href="/admin/users" aria-label="账号" title="账号"><svg class="icon" aria-hidden="true"><use href='#mi-person'/></svg></a><a href="/admin/settings" aria-current="page" aria-label="设置" title="设置"><svg class="icon" aria-hidden="true"><use href='#mi-settings'/></svg></a></nav></details>
{identity_form}
<aside class="settings-help"><svg class="icon" aria-hidden="true"><use href='#mi-palette'/></svg><p>背景、颜色与页面布局在<a href="/admin/themes">主题工作台</a>设置，保存后启用。</p></aside>

<form class="settings-form" method="post" action="/admin/settings">
  <section class="form-card" aria-labelledby="site-address-heading">
    <h2 id="site-address-heading">站点地址</h2>
    <p class="hint" id="site-address-help">用于文章、RSS、站点地图和 GitHub 评论认证。保存后会更新下方回调地址。</p>
    <label for="site_url">对外地址</label>
    <input id="site_url" name="site_url" type="text"
           placeholder="https://blog.example.com" value="{site_url}" aria-describedby="site-address-help">
  </section>

  <section class="form-card" aria-labelledby="github-heading">
    <h2 id="github-heading">GitHub 评论认证</h2>
    <p class="hint"><a href="https://github.com/settings/applications/new" target="_blank" rel="noreferrer">创建 GitHub OAuth App</a> 时，Homepage URL 填本站对外地址，Authorization callback URL 填下方地址。</p>
    <label for="github_callback_url">Authorization callback URL（回调地址）</label>
    <input id="github_callback_url" readonly value="{github_callback}" placeholder="请先保存上方的站点对外地址">
    {github_override}
    <div class="form-grid"><div><label for="github_client_id">Client ID</label>
    <input id="github_client_id" name="github_client_id" value="{github_id}" spellcheck="false"></div>
    <div><label for="github_client_secret">Client Secret</label>
    <input id="github_client_secret" name="github_client_secret" type="password" autocomplete="new-password" aria-describedby="github-secret-help">
    <p id="github-secret-help" class="hint">{github_secret_help}</p></div></div>
    {github_clear}
  </section>

  <section class="form-card" aria-labelledby="storage-heading">
    <h2 id="storage-heading">对象存储</h2>
    <p class="hint" id="storage-help">填写公开媒体桶的 S3 凭据。升级期间可填写旧私有原图桶。</p>
    <div class="form-grid">
    <div class="field-full">
    <label for="s3_endpoint">Endpoint</label>
    <input id="s3_endpoint" name="s3_endpoint" type="text" value="{s3_endpoint}" aria-describedby="storage-help">
    </div><div>
    <label for="s3_region">Region</label>
    <input id="s3_region" name="s3_region" type="text" value="{s3_region}">
    </div><div>
    <label for="s3_bucket">旧私有原图桶（可选）</label>
    <input id="s3_bucket" name="s3_bucket" type="text" value="{s3_bucket}" aria-describedby="storage-help">
    </div><div>
    <label for="s3_access_key_id">Access Key ID</label>
    <input id="s3_access_key_id" name="s3_access_key_id" type="text" value="{s3_access_key_id}">
    </div><div>
    <label for="s3_secret_access_key">Secret Access Key</label>
    <input id="s3_secret_access_key" name="s3_secret_access_key" type="password"
           autocomplete="off" placeholder="留空保持当前值" aria-describedby="storage-secret-help">
    <p class="hint" id="storage-secret-help">已保存的密钥不回显，留空保持当前值。</p>
    </div></div>
  </section>

  <section class="form-card" aria-labelledby="media-settings-heading">
    <h2 id="media-settings-heading">图片与缓存</h2>
    <p class="hint" id="media-settings-help">浏览器将 WebP 成品直传公开媒体桶。</p>
    <div class="form-grid">
    <div>
    <label for="media_bucket">公开媒体桶</label>
    <input id="media_bucket" name="media_public_bucket" value="{media_bucket}" aria-describedby="media-settings-help">
    </div><div>
    <label for="media_url">媒体公开地址</label>
    <input id="media_url" name="media_public_base_url" type="url" value="{media_url}">
    </div><div>
    <label for="cdn_zone">Cloudflare Zone ID</label>
    <input id="cdn_zone" name="cloudflare_zone_id" value="{cdn_zone}">
    </div><div>
    <label for="cdn_token">CDN 清理 API Token</label>
    <input id="cdn_token" name="cloudflare_api_token" type="password" autocomplete="off" aria-describedby="cdn-token-help">
    <p class="hint" id="cdn-token-help">留空保持已保存的 Token。</p>
    </div></div>
    <label class="checkbox-field"><input type="checkbox" name="clear_cdn" value="true">移除 CDN 清理配置</label>
  </section>

  <section class="form-card" aria-labelledby="database-heading">
    <h2 id="database-heading">数据库</h2>
    <p class="hint" id="database-current">当前：<code>{masked}</code></p>
    <label for="db_url">新的连接串</label>
    <input id="db_url" name="db_url" type="password" autocomplete="off"
           placeholder="留空保持当前连接" aria-describedby="database-current database-help">
    <p class="hint" id="database-help">留空保持当前连接。修改时需完整填写连接串；提交后先验证连接和迁移，成功才切换。</p>
  </section>
  <div class="form-actions"><button type="submit" class="filled"><svg class="icon" aria-hidden="true"><use href='#mi-save'/></svg> 保存</button><p class="hint">保存站点地址、评论认证、存储与缓存配置。</p></div>
</form>

<div class="settings-footer"><p>站点标识使用上方的独立保存按钮。</p><form method="post" action="/logout">
  <button class="text" type="submit"><svg class="icon" aria-hidden="true"><use href='#mi-logout'/></svg> 退出登录</button>
</form></div>"#,
        notice_html = notice_html,
        who = html::escape(&user.display_name),
        role = if user.role == "admin" {
            "管理员"
        } else {
            "作者"
        },
        site_url = opt(&config.public_site_url),
        github_callback = opt(&github_callback),
        github_id = html::escape(
            config
                .github_oauth
                .as_ref()
                .map(|app| app.client_id.as_str())
                .unwrap_or_default()
        ),
        github_secret_help = if config.github_oauth.is_some() {
            "已保存密钥，留空保留。更换 Client ID 时请同时填写新密钥。"
        } else {
            "填写该 OAuth App 生成的 Client Secret。"
        },
        github_clear = if config.github_oauth.is_some() {
            r#"<label class="checkbox-field"><input type="checkbox" name="clear_github_oauth" value="true">移除后台保存的 GitHub OAuth 凭据</label>"#
        } else {
            ""
        },
        media_url = opt(&config.media_public_base_url),
        media_bucket = opt(&config.media_public_bucket),
        cdn_zone = opt(&config.cloudflare_zone_id),
        masked = html::escape(&masked),
        s3_endpoint = opt(&config.s3.endpoint),
        s3_region = opt(&config.s3.region),
        s3_bucket = opt(&config.s3.bucket),
        s3_access_key_id = opt(&config.s3.access_key_id),
    );

    html::page("设置", &body)
}

/// `GET /admin/settings`
pub async fn settings_form(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let user = match require_admin(&state, &headers).await {
        Ok(user) => user,
        Err(resp) => return *resp,
    };
    let config = state.config().await;
    let identity_form = super::identity::form(&state).await;
    let notice = if !config.is_configured() {
        Some(("warn", "实例还未完成配置，请先访问 /setup。"))
    } else {
        None
    };
    html_response(
        render_settings(&user, &config, notice, &identity_form),
        StatusCode::OK,
    )
}

/// `POST /admin/settings`
///
/// 数据库连接串的变更走"先验证、后切换"：新连接连不上就**不动现有配置**，
/// 避免把一台本来能跑的实例改成完全起不来。
pub async fn settings_submit(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<SettingsForm>,
) -> Response {
    let user = match require_admin(&state, &headers).await {
        Ok(user) => user,
        Err(resp) => return *resp,
    };

    if let Err(error) = save_runtime(&state, form).await {
        let (status, message) = match error {
            crate::AppError::Conflict => (
                StatusCode::CONFLICT,
                "设置正在更新，请稍后刷新页面再保存。".to_owned(),
            ),
            crate::AppError::BadRequest(message) | crate::AppError::Validation(message) => {
                (StatusCode::BAD_REQUEST, message)
            }
            error => {
                tracing::error!(%error, "settings：写入配置失败");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "配置无法写入磁盘，请检查目录权限。".to_owned(),
                )
            }
        };
        let config = state.config().await;
        let identity_form = super::identity::form(&state).await;
        return html_response(
            render_settings(&user, &config, Some(("err", &message)), &identity_form),
            status,
        );
    }
    tracing::info!(actor = %user.email, "设置已更新");
    let config = state.config().await;
    let identity_form = super::identity::form(&state).await;
    html_response(
        render_settings(&user, &config, Some(("ok", "已保存。")), &identity_form),
        StatusCode::OK,
    )
}
