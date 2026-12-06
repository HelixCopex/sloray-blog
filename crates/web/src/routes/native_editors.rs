//! Axum HTML editors. Existing JSON routes remain the only write interface.
use axum::{
    Router,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::{any, get, post},
};

use crate::{AppError, state::AppState};

pub(super) fn router() -> Router<AppState> {
    Router::new()
        .route("/admin/posts/{id}", get(post_editor))
        .route("/admin/preview", post(markdown_preview))
        .route("/admin/pages/{id}", get(page_editor))
        .route(
            "/admin/pages/preview",
            any(page_preview).layer(DefaultBodyLimit::max(
                crate::native_pages::MAX_PREVIEW_BYTES,
            )),
        )
        .route("/admin/image-source", post(super::image_source::read))
}

async fn page_preview(State(state): State<AppState>, request: Request) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.page_preview.respond(&state, request).await
}

async fn page_editor(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.page_editor.respond(&state, &id, &headers).await
}

async fn markdown_preview(State(state): State<AppState>, request: Request) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.post_editor.markdown_preview(&state, request).await
}

async fn post_editor(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let Some(web) = &state.web else {
        return AppError::NotFound.into_response();
    };
    web.post_editor.respond(&state, &id, &headers).await
}
