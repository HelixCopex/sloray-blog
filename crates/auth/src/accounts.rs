//! Site account credentials and the legacy, read-only users contract.
use chrono::{DateTime, Utc};
use sea_orm::{ColumnTrait, DatabaseConnection, EntityTrait, QueryFilter, TransactionTrait};
use serde::{Deserialize, Serialize};
use sloray_store::entity::{sessions, users};
use utoipa::ToSchema;
use uuid::Uuid;
#[derive(Serialize, ToSchema)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub created_at: DateTime<Utc>,
}
impl From<sloray_store::entity::users::Model> for User {
    fn from(user: sloray_store::entity::users::Model) -> Self {
        Self {
            id: user.id,
            email: user.email,
            display_name: user.display_name,
            role: user.role,
            created_at: user.created_at.into(),
        }
    }
}
#[derive(Deserialize, ToSchema)]
pub struct CreateUser {
    pub email: String,
    pub display_name: String,
    pub password: String,
    pub role: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePassword {
    pub current_password: String,
    pub new_password: String,
}

impl ChangePassword {
    pub fn validate(&self) -> Result<(), String> {
        if self.current_password.is_empty() || self.current_password.len() > 1024 {
            return Err("请输入当前密码（最多 1024 字节）".into());
        }
        crate::validate_password(&self.new_password)?;
        if self.new_password == self.current_password {
            return Err("新密码须与当前密码不同".into());
        }
        Ok(())
    }
}

/// Compare-and-swap the verified hash, then revoke all sessions before committing.
pub async fn change_password(
    db: &DatabaseConnection,
    user: users::Model,
    input: ChangePassword,
) -> anyhow::Result<bool> {
    let hash = user.password_hash.clone();
    let replacement = tokio::task::spawn_blocking(move || {
        if !crate::verify_password(&input.current_password, &hash) {
            return Ok(None);
        }
        crate::hash_password(&input.new_password).map(Some)
    })
    .await??;
    let Some(replacement) = replacement else {
        return Ok(false);
    };
    let txn = db.begin().await?;
    let updated = users::Entity::update_many()
        .col_expr(
            users::Column::PasswordHash,
            sea_orm::sea_query::Expr::value(replacement),
        )
        .col_expr(
            users::Column::UpdatedAt,
            sea_orm::sea_query::Expr::value(Utc::now().fixed_offset()),
        )
        .filter(users::Column::Id.eq(user.id))
        .filter(users::Column::PasswordHash.eq(user.password_hash))
        .exec(&txn)
        .await?;
    if updated.rows_affected == 0 {
        return Ok(false);
    }
    sessions::Entity::delete_many()
        .filter(sessions::Column::UserId.eq(user.id))
        .exec(&txn)
        .await?;
    txn.commit().await?;
    Ok(true)
}
