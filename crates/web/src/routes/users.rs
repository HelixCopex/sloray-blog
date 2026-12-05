use crate::{AppError, error::Result, state::AppState};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use sloray_auth::{
    accounts::{ChangePassword, CreateUser, User},
    profile::{self, AccountAvatar, AvatarChoice},
};
use sloray_store::entity::users;
use uuid::Uuid;

async fn owner(state: &AppState, headers: &HeaderMap, writing: bool) -> Result<users::Model> {
    let user = super::session::optional_user(state, headers)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if writing {
        super::session::verify_csrf(headers)?;
    }
    Ok(user)
}

/// Compatibility endpoint for clients which expect the owner in a users array.
#[utoipa::path(operation_id="users_list", get,path="/api/v1/admin/users",responses((status=200,body=Vec<User>),(status=401)))]
pub async fn list(State(state): State<AppState>, headers: HeaderMap) -> Result<Json<Vec<User>>> {
    Ok(Json(vec![owner(&state, &headers, false).await?.into()]))
}

/// A configured site already has its sole owner. Additional accounts cannot be created.
#[utoipa::path(operation_id="users_create", post,path="/api/v1/admin/users",request_body=CreateUser,responses((status=201,body=User,description="Historical multi-account response. A configured single-account site always returns 409."),(status=409),(status=401),(status=403)))]
pub async fn create(State(state): State<AppState>, headers: HeaderMap) -> Result<StatusCode> {
    owner(&state, &headers, true).await?;
    Err(AppError::Conflict)
}

#[utoipa::path(operation_id="account_avatar",get,path="/api/v1/admin/account/avatar",responses((status=200,body=AccountAvatar)))]
pub async fn avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AccountAvatar>> {
    let user = owner(&state, &headers, false).await?;
    Ok(Json(profile::read(&state.db().await?, user.id).await?))
}

#[utoipa::path(operation_id="account_avatar_image",get,path="/api/v1/admin/account/avatar/image",responses((status=200,content_type="image/webp"),(status=404)))]
pub async fn image(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let user = owner(&state, &headers, false).await?;
    let bytes = profile::image(&state.db().await?, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(([(header::CONTENT_TYPE, "image/webp")], bytes).into_response())
}

#[utoipa::path(operation_id="account_save_avatar",put,path="/api/v1/admin/account/avatar",request_body=AvatarChoice,responses((status=200,body=AccountAvatar),(status=422)))]
pub async fn save_avatar(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(choice): Json<AvatarChoice>,
) -> Result<Json<AccountAvatar>> {
    let user = owner(&state, &headers, true).await?;
    Ok(Json(persist_avatar(&state, user.id, choice).await?))
}

pub(crate) async fn persist_avatar(
    state: &AppState,
    user_id: Uuid,
    mut choice: AvatarChoice,
) -> Result<AccountAvatar> {
    let image = match choice.provider_url().map_err(AppError::Validation)? {
        Some(url) => Some(sloray_media::avatars::owner_thumbnail(&url).await?),
        None => None,
    };
    Ok(profile::save(&state.db().await?, user_id, choice, image).await?)
}

#[utoipa::path(operation_id="account_change_password",put,path="/api/v1/admin/account/password",request_body=ChangePassword,responses((status=204),(status=422)))]
pub async fn password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(input): Json<ChangePassword>,
) -> Result<Response> {
    let user = owner(&state, &headers, true).await?;
    input.validate().map_err(AppError::Validation)?;
    if !sloray_auth::accounts::change_password(&state.db().await?, user, input).await? {
        return Err(AppError::Validation("当前密码不正确，请重新输入".into()));
    }
    let secure = sloray_auth::cookie_is_secure(state.config().await.public_site_url.as_deref());
    Ok((
        StatusCode::NO_CONTENT,
        [(
            header::SET_COOKIE,
            sloray_auth::clear_session_cookie(secure),
        )],
    )
        .into_response())
}
