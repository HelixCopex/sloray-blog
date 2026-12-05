pub mod activity;
mod browser_path;
pub mod captcha;
pub mod comment_auth;
pub mod content;
pub(crate) mod feeds;
pub mod friend_requests;
pub mod guestbook;
pub mod health;
mod image_source;
pub mod media;
mod native_editors;
pub mod pages;
pub(crate) mod protection;
pub mod rendering;
pub mod search;
pub mod session;
pub mod settings;
pub mod site;
pub mod site_pages;
pub mod tag_links;
pub mod themes;
pub mod users;

use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::{HeaderMap, Method, Uri},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use tower::ServiceBuilder;
use tower_http::{
    catch_panic::CatchPanicLayer,
    compression::CompressionLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::TraceLayer,
};

use crate::{AppError, state::AppState};

/// 组装完整的路由与中间件栈。
///
/// 路径布局（与 `deploy/nginx/sloray.conf` 的分流规则必须保持一致）：
///
/// * `/healthz`、`/readyz` —— 基础设施探针，**对公网开放**（响应体已脱敏）。
/// * `/setup` —— 首次配置向导。由 **Rust 自己渲染 HTML**，不依赖 Astro/Nginx/域名：
///   它必须在"什么都还没配好"的时刻可用。仅在未配置或数据库不可达时响应。
/// * `/login`、`/logout` —— Rust 自包含登录/登出。
/// * `/admin/settings` —— 仅保留直接访问 API 时的救急表单；公网由 Astro 绑定。
/// * `/api/v1/*` —— 对外 JSON API。
pub fn build(state: AppState) -> Router {
    let mut router = Router::new();
    if state.native_tags.is_some() {
        router = router.route("/tags", get(native_tags));
    }
    if state.native_tag_detail.is_some() {
        router = router.route("/tags/{slug}", get(native_tag_detail));
    }
    if state.native_search.is_some() {
        router = router.route("/search", get(native_search));
    }
    if state.native_article.is_some() {
        router = router.route("/posts/{slug}", get(native_article));
    }
    if state.native_standalone.is_some() {
        router = router.route("/{slug}", get(native_standalone));
    }
    if state.native_theme_workbench.is_some() {
        router = router.route("/admin/themes/workbench", get(native_theme_workbench));
    }
    if state.native_home.is_some() {
        router = router
            .route("/", get(native_home))
            .route("/fragments/widgets", get(native_widget));
    }
    if state.native_admin_posts.is_some() {
        router = router.route("/admin/posts", get(native_admin_posts));
    }
    if state.native_admin_themes.is_some() {
        router = router.route("/admin/themes", get(native_admin_themes));
    }
    if state.native_admin_media.is_some() {
        router = router.route("/admin/media", get(native_admin_media));
    }
    if state.native_admin_pages.is_some() {
        router = router.route("/admin/pages", get(native_admin_pages));
    }
    if state.native_admin_messages.is_some() {
        router = router.route("/admin/messages", get(native_admin_messages));
    }
    if state.native_admin_comments.is_some() {
        router = router.route("/admin/comments", get(native_admin_comments));
    }
    if state.native_admin_tags.is_some() {
        router = router.route(
            "/admin/tags",
            get(native_admin_tags).post(native_admin_tags),
        );
    }
    if state.native_admin_friend_requests.is_some() {
        router = router.route(
            "/admin/friend-requests",
            get(native_admin_friend_requests).post(native_admin_friend_requests),
        );
    }
    if state.native_admin_users.is_some() {
        router = router.route(
            "/admin/users",
            get(native_admin_users).post(native_admin_users),
        );
    }
    if state.native_admin_settings.is_some() {
        router = router
            .route(
                "/admin/settings",
                get(native_admin_settings).post(native_admin_settings),
            )
            .route(
                "/admin/settings/site",
                get(native_admin_settings).post(native_admin_settings),
            );
    } else {
        router = router
            .route(
                "/admin/settings",
                get(pages::settings_form).post(pages::settings_submit),
            )
            .route(
                "/admin/settings/site",
                axum::routing::post(pages::identity::submit),
            );
    }
    let complete_profile = state.complete_native_profile;
    let router = router
        .merge(native_editors::router(&state))
        .merge(content::router())
        .merge(feeds::router())
        .merge(rendering::router())
        .merge(friend_requests::router())
        .merge(guestbook::router())
        .merge(tag_links::router())
        .merge(site_pages::router())
        .merge(themes::router())
        .merge(activity::router())
        .merge(captcha::router())
        .merge(comment_auth::router())
        .merge(media::router())
        .merge(settings::router())
        .route("/api/v1/site", get(site::site))
        .route("/api/v1/site/avatar", get(site::avatar))
        .route("/api/v1/admin/users", get(users::list).post(users::create))
        .route("/api/v1/admin/account/avatar", get(users::avatar).put(users::save_avatar))
        .route("/api/v1/admin/account/avatar/image", get(users::image))
        .route("/api/v1/admin/account/password", axum::routing::put(users::password))
        .route("/api/v1/search", get(search::search))
        .route("/api/v1/auth/session", get(session::session))
        .route(
            "/api/v1/openapi.json",
            get(|| async { Json(crate::openapi::document()) }),
        )
        .route("/healthz", get(health::livez))
        .route("/readyz", get(health::readyz))
        .route("/api/v1/ping", get(ping))
        .route("/api/v1/status", get(status))
        .route("/setup", get(pages::setup_form).post(pages::setup_submit))
        .route("/login", get(pages::login_form).post(pages::login_submit))
        .route("/logout", axum::routing::post(pages::logout))
        .fallback(not_found)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            protection::protect,
        ))
        .with_state(state)
        .layer(middleware::from_fn(response_headers))
        .layer(
            ServiceBuilder::new()
                // 请求 ID 必须在 TraceLayer 之前注入，否则日志里没有它。
                .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
                .layer(TraceLayer::new_for_http().make_span_with(|request: &Request| {
                    tracing::debug_span!("request", method=%request.method(), path=request.uri().path())
                }))
                // 回写 X-Request-Id，方便把浏览器报错和日志对上。
                .layer(PropagateRequestIdLayer::x_request_id())
                .layer(CompressionLayer::new())
                // 单个 handler panic 不应该带走整个进程。
                .layer(CatchPanicLayer::new()),
        );
    if complete_profile {
        browser_path::compatible(router)
    } else {
        router
    }
}

async fn response_headers(request: Request, next: Next) -> Response {
    use axum::http::{HeaderValue, header};
    let api = request.uri().path().starts_with("/api/");
    let mut response = next.run(request).await;
    // Json / Query / Path 等 extractor 与方法拒绝也遵守统一信封；不回显解析内部细节。
    if api
        && response.status().is_client_error()
        && !response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|v| v.as_bytes().starts_with(b"application/json"))
    {
        use axum::response::IntoResponse;
        let status = response.status();
        response = (
            status,
            Json(serde_json::json!({"error":{"code":"bad_request","message":"invalid request"}})),
        )
            .into_response();
    }
    response
        .headers_mut()
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response
}

#[derive(Debug, Serialize)]
struct Pong {
    pong: bool,
    version: &'static str,
}

/// 最小连通性探针：用于验证「Nginx 同源分流 → Rust API」这条链路是通的。
async fn ping() -> Json<Pong> {
    Json(Pong {
        pong: true,
        version: env!("CARGO_PKG_VERSION"),
    })
}

#[derive(Debug, Serialize)]
struct Status {
    version: &'static str,
    /// 是否已完成初始配置。
    configured: bool,
    /// `required` / `recoverable` / `disabled`
    setup_mode: &'static str,
    /// 数据库当前是否可用。
    database_reachable: bool,
}

/// 给前端与运维用的状态汇总。
///
/// 刻意**不含**任何连接串、主机名或凭据 —— 它是公开端点。
async fn status(State(state): State<AppState>) -> Json<Status> {
    let config = state.config().await;
    let reachable = match state.db_optional().await {
        Some(db) => db.ping().await.is_ok(),
        None => false,
    };
    let mode = sloray_setup::database_mode(&config, state.db_optional().await.as_ref()).await;

    Json(Status {
        version: env!("CARGO_PKG_VERSION"),
        configured: config.is_configured(),
        setup_mode: mode.as_str(),
        database_reachable: reachable,
    })
}

/// API 错误继续遵守统一信封，只有已启用迁移的浏览页面使用品牌 404。
async fn not_found(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if (method == Method::GET || method == Method::HEAD)
        && path != "/api"
        && !path.starts_with("/api/")
        && !path.starts_with("/_")
        && let Some(shell) = &state.native_404
    {
        return shell.respond(&state, &uri, method == Method::HEAD).await;
    }
    AppError::NotFound.into_response()
}

async fn native_tags(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    match &state.native_tags {
        Some(shell) => shell.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_tag_detail(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match &state.native_tag_detail {
        Some(shell) => shell.respond(&state, &slug, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_search(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    match &state.native_search {
        Some(shell) => shell.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_article(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match &state.native_article {
        Some(shell) => shell.respond(&state, &slug, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_standalone(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if sloray_content::pages::valid_public_slug(&slug)
        && let Some(shell) = &state.native_standalone
    {
        return shell.respond(&state, &slug, &uri, &headers).await;
    }
    AppError::NotFound.into_response()
}

async fn native_theme_workbench(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match &state.native_theme_workbench {
        Some(workbench) => workbench.respond(&state, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_home(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    match &state.native_home {
        Some(home) => home.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_widget(State(state): State<AppState>, uri: Uri) -> Response {
    match &state.native_home {
        Some(home) => home.fragment(&state, &uri).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_posts(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match &state.native_admin_posts {
        Some(posts) => posts.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_themes(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match &state.native_admin_themes {
        Some(themes) => themes.respond(&state, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_media(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match &state.native_admin_media {
        Some(media) => media.respond(&state, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_pages(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match &state.native_admin_pages {
        Some(pages) => pages.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_messages(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match &state.native_admin_messages {
        Some(messages) => messages.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_comments(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    match &state.native_admin_comments {
        Some(comments) => comments.respond(&state, &uri, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_tags(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    match &state.native_admin_tags {
        Some(tags) => tags.respond(&state, &uri, &headers, &method, body).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_friend_requests(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    match &state.native_admin_friend_requests {
        Some(requests) => {
            requests
                .respond(&state, &uri, &headers, &method, body)
                .await
        }
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_users(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>,
    body: axum::body::Bytes,
) -> Response {
    match &state.native_admin_users {
        Some(users) => {
            users
                .respond(
                    &state,
                    &uri,
                    &headers,
                    &method,
                    body,
                    peer.map(|peer| peer.0.0.ip()),
                )
                .await
        }
        None => AppError::NotFound.into_response(),
    }
}

async fn native_admin_settings(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    match &state.native_admin_settings {
        Some(settings) => {
            settings
                .respond(&state, &uri, &headers, &method, body)
                .await
        }
        None => AppError::NotFound.into_response(),
    }
}
