//! Opt-in HTML editors. Existing JSON routes remain the only write interface.
use axum::{
    Router,
    extract::{DefaultBodyLimit, Path, Request, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::{any, get, post},
};

use crate::{AppError, state::AppState};

pub(super) fn router(state: &AppState) -> Router<AppState> {
    let mut router = Router::new();
    if state.native_post_editor.is_some() {
        router = router
            .route("/admin/posts/{id}", get(post_editor))
            .route("/admin/preview", post(markdown_preview));
    }
    if state.native_page_editor.is_some() {
        router = router.route("/admin/pages/{id}", get(page_editor));
    }
    if state.native_page_preview.is_some() {
        router = router.route(
            "/admin/pages/preview",
            any(page_preview).layer(DefaultBodyLimit::max(
                crate::native_pages::MAX_PREVIEW_BYTES,
            )),
        );
    }
    if state.native_image_source {
        router = router.route("/admin/image-source", post(super::image_source::read));
    }
    router
}

async fn page_preview(State(state): State<AppState>, request: Request) -> Response {
    match &state.native_page_preview {
        Some(preview) => preview.respond(&state, request).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn page_editor(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    match &state.native_page_editor {
        Some(editor) => editor.respond(&state, &id, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn markdown_preview(State(state): State<AppState>, request: Request) -> Response {
    match &state.native_post_editor {
        Some(editor) => editor.markdown_preview(&state, request).await,
        None => AppError::NotFound.into_response(),
    }
}

async fn post_editor(
    State(state): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    match &state.native_post_editor {
        Some(editor) => editor.respond(&state, &id, &headers).await,
        None => AppError::NotFound.into_response(),
    }
}
