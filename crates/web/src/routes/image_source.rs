//! Same-origin image reads for the editor. No user cookies or headers are
//! forwarded to the remote origin, and all replies are private.
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;
use sloray_media::remote_image::{self, Error};
use tokio::sync::Semaphore;

use crate::state::AppState;

static READS: Semaphore = Semaphore::const_new(4);

pub(super) async fn read(State(state): State<AppState>, headers: HeaderMap) -> Response {
    match super::session::optional_user(&state, &headers).await {
        Ok(Some(_)) => {}
        Ok(None) => return reject(StatusCode::UNAUTHORIZED, "请先登录。"),
        Err(_) => return reject(StatusCode::BAD_GATEWAY, "暂时无法从图片源站读取原图。"),
    }
    if super::session::verify_csrf(&headers).is_err() {
        return reject(StatusCode::FORBIDDEN, "请刷新页面后重试。");
    }
    let Some(source) = headers
        .get("x-image-url")
        .and_then(|value| value.to_str().ok())
    else {
        return reject(StatusCode::UNPROCESSABLE_ENTITY, "图片地址无效。");
    };
    let Ok(_permit) = READS.try_acquire() else {
        return reject(StatusCode::TOO_MANY_REQUESTS, "图片读取繁忙，请稍后重试。");
    };
    match remote_image::fetch(source).await {
        Ok(image) => (
            [
                (header::CONTENT_TYPE, image.content_type),
                (header::CACHE_CONTROL, "no-store"),
                (header::VARY, "Cookie"),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            ],
            image.bytes,
        )
            .into_response(),
        Err(error) => reject(
            match error {
                Error::InvalidUrl | Error::NonPublicUrl | Error::NonPublicDns => {
                    StatusCode::UNPROCESSABLE_ENTITY
                }
                Error::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
                Error::Unsupported => StatusCode::UNSUPPORTED_MEDIA_TYPE,
                Error::UpstreamStatus | Error::Unavailable | Error::TooManyRedirects => {
                    StatusCode::BAD_GATEWAY
                }
            },
            &error.to_string(),
        ),
    }
}

fn reject(status: StatusCode, message: &str) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::VARY, "Cookie"),
        ],
        Json(json!({"error": {"message": message}})),
    )
        .into_response()
}
