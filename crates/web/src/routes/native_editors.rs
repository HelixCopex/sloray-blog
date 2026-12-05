//! Opt-in HTML editors. Existing JSON routes remain the only write interface.
use axum::{
    Router,
    extract::{Path, Request, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::{get, post},
};

use crate::{AppError, state::AppState};

pub(super) fn router(state: &AppState) -> Router<AppState> {
    let router = Router::new();
    if state.native_post_editor.is_some() {
        router
            .route("/admin/posts/{id}", get(post_editor))
            .route("/admin/preview", post(markdown_preview))
    } else {
        router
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
