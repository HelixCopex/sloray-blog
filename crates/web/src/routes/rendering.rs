//! Read immutable fragments only while their owning snapshot is publicly visible.
use crate::{AppError, error::Result, state::AppState};
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use sea_orm::DatabaseConnection;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::Duration};
use utoipa::ToSchema;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/render-artifacts/read", post(read))
}

#[derive(Deserialize, ToSchema)]
pub struct ReadArtifacts {
    /// Immutable render keys returned by a current public article, page or comment.
    pub keys: Vec<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct ArtifactBatch {
    /// Withdrawn, unknown, and superseded keys are omitted.
    #[schema(value_type = BTreeMap<String, Object>)]
    pub items: BTreeMap<String, serde_json::Value>,
}

#[utoipa::path(operation_id="render_read_artifacts", post, path="/api/v1/render-artifacts/read",
    request_body=ReadArtifacts, responses((status=200, body=ArtifactBatch),(status=422)))]
pub async fn read(
    State(state): State<AppState>,
    Json(input): Json<ReadArtifacts>,
) -> Result<Response> {
    if input.keys.len() > 100 {
        return Err(AppError::Validation("一次最多读取 100 个渲染片段".into()));
    }
    let items = sloray_content::render_public::artifacts(&state.db().await?, &input.keys)
        .await?
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(ArtifactBatch { items }),
    )
        .into_response())
}

pub(super) const MANIFEST_HEADER: &str = "x-sloray-render-manifest";

pub(super) fn wants_manifest(headers: &HeaderMap) -> bool {
    headers
        .get(MANIFEST_HEADER)
        .is_some_and(|value| value == "1")
}

pub(crate) enum RenderState {
    Ready,
    Pending,
}

impl RenderState {
    pub fn is_pending(&self) -> bool {
        matches!(self, Self::Pending)
    }

    pub fn response(self, status: StatusCode, body: impl IntoResponse) -> Response {
        let mut response = (status, body).into_response();
        let value = if self.is_pending() {
            "pending"
        } else {
            "ready"
        };
        response
            .headers_mut()
            .insert("x-sloray-render-state", HeaderValue::from_static(value));
        response
    }
}

/// The source transaction has already committed. A lost status query must not
/// turn a successful write into an error that invites the caller to resubmit.
pub(crate) async fn after_save(
    state: &AppState,
    db: &DatabaseConnection,
    kind: &str,
    id: Uuid,
    version: Option<i32>,
) -> RenderState {
    let budget = Duration::from_millis(state.config().await.render_wait_ms);
    match sloray_content::render_queue::wait_for(db, kind, id, version, budget).await {
        Ok(true) => RenderState::Ready,
        Ok(false) => RenderState::Pending,
        Err(error) => {
            tracing::warn!(%error, %kind, %id, "保存后读取渲染状态失败");
            RenderState::Pending
        }
    }
}
