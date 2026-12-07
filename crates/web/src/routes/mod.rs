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
/// 路径布局（生产代理可直接读取签名包中的公开资源）：
///
/// * `/healthz`、`/readyz` —— 基础设施探针，**对公网开放**（响应体已脱敏）。
/// * `/setup` —— 首次配置向导。由 **Rust 自己渲染 HTML**，不依赖 Astro/Nginx/域名：
///   它必须在"什么都还没配好"的时刻可用。仅在未配置或数据库不可达时响应。
/// * `/login`、`/logout` —— Rust 自包含登录/登出。
/// * `/admin/settings` —— Axum 设置页，无构建产物时使用自包含救急表单。
/// * `/api/v1/*` —— 对外 JSON API。
pub fn build(state: AppState) -> Router {
    let header_state = state.clone();
    let router = if state.web.is_some() {
        native_routes()
    } else {
        // A bare binary retains its self-contained setup/recovery forms and API.
        Router::new()
            .route(
                "/admin/settings",
                get(pages::settings_form).post(pages::settings_submit),
            )
            .route(
                "/admin/settings/site",
                axum::routing::post(pages::identity::submit),
            )
    };
    let router = router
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
        .layer(middleware::from_fn_with_state(
            header_state,
            response_headers,
        ))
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
    browser_path::compatible(router)
}

fn native_routes() -> Router<AppState> {
    Router::new()
        .route("/tags", get(native_tags))
        .route("/tags/{slug}", get(native_tag_detail))
        .route("/search", get(native_search))
        .route("/posts/{slug}", get(native_article))
        .route("/{slug}", get(native_standalone))
        .route("/admin/themes/workbench", get(native_theme_workbench))
        .route("/", get(native_home))
        .route("/fragments/widgets", get(native_widget))
        .route("/admin/posts", get(native_admin_posts))
        .route("/admin/themes", get(native_admin_themes))
        .route("/admin/media", get(native_admin_media))
        .route("/admin/pages", get(native_admin_pages))
        .route("/admin/messages", get(native_admin_messages))
        .route("/admin/comments", get(native_admin_comments))
        .route(
            "/admin/tags",
            get(native_admin_tags).post(native_admin_tags),
        )
        .route(
            "/admin/friend-requests",
            get(native_admin_friend_requests).post(native_admin_friend_requests),
        )
        .route(
            "/admin/users",
            get(native_admin_users).post(native_admin_users),
        )
        .route(
            "/admin/settings",
            get(native_admin_settings).post(native_admin_settings),
        )
        .route(
            "/admin/settings/site",
            get(native_admin_settings).post(native_admin_settings),
        )
        .merge(native_editors::router())
        .merge(crate::static_assets::router())
}

async fn response_headers(State(state): State<AppState>, request: Request, next: Next) -> Response {
    use axum::http::{HeaderValue, header};
    let path = request.uri().path();
    let api = path.starts_with("/api/");
    let method = request.method().clone();
    let write = matches!(
        method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    ) && (path.starts_with("/api/v1/admin/")
        || path == "/api/v1/messages"
        || path.ends_with("/comments"));
    let mut response = next.run(request).await;
    if write && response.status().is_success() {
        // The handler's transaction is committed by now. Refresh the local
        // epoch before the response leaves so the client's immediate follow-up
        // read cannot reuse HTML rendered before this write.
        state.sync_content_epoch().await;
    }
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

/// API 错误继续遵守统一信封，完整站点的浏览页面使用品牌 404。
async fn not_found(State(state): State<AppState>, method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if (method == Method::GET || method == Method::HEAD)
        && path != "/api"
        && !path.starts_with("/api/")
        && !path.starts_with("/_")
        && let Some(web) = &state.web
    {
        return web
            .not_found
            .respond(&state, &uri, method == Method::HEAD)
            .await;
    }
    AppError::NotFound.into_response()
}

async fn native_tags(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.tags.respond(&state, &uri, &headers).await
}

async fn native_tag_detail(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.tag_detail.respond(&state, &slug, &uri, &headers).await
}

async fn native_search(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.search.respond(&state, &uri, &headers).await
}

async fn native_article(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.article.respond(&state, &slug, &uri, &headers).await
}

async fn native_standalone(
    State(state): State<AppState>,
    Path(slug): Path<String>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    if sloray_content::pages::valid_public_slug(&slug)
        && let Some(web) = &state.web
    {
        return web.standalone.respond(&state, &slug, &uri, &headers).await;
    }
    AppError::NotFound.into_response()
}

async fn native_theme_workbench(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.theme_workbench.respond(&state, &headers).await
}

async fn native_home(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.home.respond(&state, &uri, &headers).await
}

async fn native_widget(State(state): State<AppState>, uri: Uri, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.home.fragment(&state, &uri, &headers).await
}

async fn native_admin_posts(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_posts.respond(&state, &uri, &headers).await
}

async fn native_admin_themes(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_themes.respond(&state, &headers).await
}

async fn native_admin_media(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_media.respond(&state, &headers).await
}

async fn native_admin_pages(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_pages.respond(&state, &uri, &headers).await
}

async fn native_admin_messages(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_messages.respond(&state, &uri, &headers).await
}

async fn native_admin_comments(
    State(state): State<AppState>,
    uri: Uri,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_comments.respond(&state, &uri, &headers).await
}

async fn native_admin_tags(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.admin_tags
        .respond(&state, &uri, &headers, &method, body)
        .await
}

async fn native_admin_friend_requests(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    {
        web.admin_friend_requests
            .respond(&state, &uri, &headers, &method, body)
            .await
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
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    {
        web.admin_users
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
}

async fn native_admin_settings(
    State(state): State<AppState>,
    uri: Uri,
    method: axum::http::Method,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    {
        web.admin_settings
            .respond(&state, &uri, &headers, &method, body)
            .await
    }
}
