//! The same-origin live Markdown preview. Authenticate before reading or rendering drafts.
use std::error::Error;

use axum::{
    Json,
    body::to_bytes,
    extract::Request,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{Value, json};

use super::PostEditorShell;
use crate::{routes::session, state::AppState};

const MAX_REQUEST_BYTES: usize = 2_100_000;
const MAX_MARKDOWN_BYTES: usize = 512_000;
const UNAVAILABLE: &str = "预览暂时不可用，请重试。";

#[derive(Serialize)]
struct PreviewResponse {
    html: String,
    images: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    character_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    diagrams: Option<Vec<Value>>,
}

impl PostEditorShell {
    pub(crate) async fn markdown_preview(&self, state: &AppState, request: Request) -> Response {
        let headers = request.headers();
        match session::optional_user(state, headers).await {
            Ok(Some(_)) => {}
            Ok(None) => return error(StatusCode::UNAUTHORIZED, "请先登录。"),
            Err(cause) => {
                tracing::warn!(%cause, "Markdown preview session unavailable");
                return error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE);
            }
        }
        if session::verify_csrf(headers).is_err() {
            return error(StatusCode::FORBIDDEN, "请刷新页面后重试。");
        }
        if !headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| {
                value
                    .split(';')
                    .next()
                    .is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
            })
        {
            return error(StatusCode::UNSUPPORTED_MEDIA_TYPE, "需要 JSON 正文。");
        }
        let body = match to_bytes(request.into_body(), MAX_REQUEST_BYTES).await {
            Ok(bytes) => bytes,
            Err(cause)
                if cause
                    .source()
                    .is_some_and(|source| source.is::<http_body_util::LengthLimitError>()) =>
            {
                return error(StatusCode::PAYLOAD_TOO_LARGE, "正文过长。");
            }
            Err(_) => return error(StatusCode::BAD_REQUEST, "无法读取正文。"),
        };
        let Ok(payload) = serde_json::from_slice::<Value>(&body) else {
            return error(StatusCode::BAD_REQUEST, "无效的 JSON。");
        };
        let Some(markdown) = payload
            .get("body_md")
            .and_then(Value::as_str)
            .filter(|markdown| markdown.len() <= MAX_MARKDOWN_BYTES)
        else {
            return error(StatusCode::UNPROCESSABLE_ENTITY, "正文无效或过长。");
        };
        let source_positions =
            payload.get("source_positions").and_then(Value::as_bool) == Some(true);
        let measure_diagrams =
            payload.get("measure_diagrams").and_then(Value::as_bool) == Some(true);
        let Some(compiler) = &self.compiler else {
            return error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE);
        };
        match compiler
            .render_preview(markdown, source_positions, measure_diagrams, true)
            .await
        {
            Ok(preview) => (
                StatusCode::OK,
                private_headers(),
                Json(PreviewResponse {
                    html: preview.html,
                    images: preview.images,
                    character_count: source_positions.then_some(preview.character_count),
                    diagrams: preview.diagrams,
                }),
            )
                .into_response(),
            Err(cause) => {
                tracing::warn!(%cause, "Markdown preview renderer unavailable");
                error(StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE)
            }
        }
    }
}

fn error(status: StatusCode, message: &'static str) -> Response {
    (
        status,
        private_headers(),
        Json(json!({"error": {"message": message}})),
    )
        .into_response()
}

fn private_headers() -> [(header::HeaderName, &'static str); 2] {
    [
        (header::CACHE_CONTROL, "no-store"),
        (header::VARY, "Cookie"),
    ]
}
