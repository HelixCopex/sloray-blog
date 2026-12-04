//! Owner avatar preferences. Provider handles remain private.
use sea_orm::{
    ActiveEnum, ConnectionTrait, DatabaseConnection, DbBackend, DbErr, DeriveActiveEnum, EnumIter,
    FromQueryResult, Statement, TransactionTrait,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema, EnumIter, DeriveActiveEnum)]
#[serde(rename_all = "lowercase")]
#[sea_orm(rs_type = "String", db_type = "Text", rename_all = "lowercase")]
pub enum AvatarSource {
    Auto,
    Initials,
    Github,
    Cravatar,
    Qq,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AvatarChoice {
    pub source: AvatarSource,
    pub identifier: String,
}

#[derive(Serialize, FromQueryResult, ToSchema)]
pub struct AccountAvatar {
    pub source: AvatarSource,
    pub identifier: String,
    pub has_avatar: bool,
}

#[derive(Debug, Clone, Serialize, FromQueryResult, ToSchema)]
pub struct PublicOwner {
    pub display_name: String,
    pub has_avatar: bool,
}

impl AvatarChoice {
    /// Normalize the handle and resolve only the explicitly supported provider hosts.
    pub fn provider_url(&mut self) -> Result<Option<String>, String> {
        self.identifier = self.identifier.trim().to_owned();
        let value = &self.identifier;
        let url = match self.source {
            AvatarSource::Auto | AvatarSource::Initials => {
                self.identifier.clear();
                return Ok(None);
            }
            AvatarSource::Github => {
                if value.is_empty()
                    || value.len() > 39
                    || value.starts_with('-')
                    || value.ends_with('-')
                    || value.contains("--")
                    || !value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'-')
                {
                    return Err("请输入有效的 GitHub 用户名".into());
                }
                format!("https://github.com/{value}.png?size=96")
            }
            AvatarSource::Cravatar => {
                let mailbox = crate::readers::Mailbox::guest(value)
                    .ok_or_else(|| "请输入有效的 Cravatar 邮箱".to_owned())?;
                self.identifier = value.to_lowercase();
                let hash: String = mailbox
                    .cravatar_hash
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect();
                format!("https://cn.cravatar.com/avatar/{hash}?s=96&d=404")
            }
            AvatarSource::Qq => {
                if value.is_empty()
                    || value.len() > 20
                    || !value.bytes().all(|c| c.is_ascii_digit())
                {
                    return Err("QQ 号须为最多 20 位的数字".into());
                }
                format!("https://q1.qlogo.cn/g?b=qq&nk={value}&s=100")
            }
        };
        Ok(Some(url))
    }
}

// Auto uses the owner's most recently cached comment avatar. It needs no external request.
const OWNER_AVATAR_JOIN: &str = " LEFT JOIN LATERAL (
    SELECT c.avatar_bytes FROM comments c WHERE a.avatar_source='auto'
      AND c.user_id=a.user_id AND c.site_role IS NOT NULL AND c.status='approved'
      AND c.avatar_bytes IS NOT NULL ORDER BY c.created_at DESC,c.id DESC LIMIT 1
    ) cached ON true";
const PROFILE: &str = " FROM site_account a LEFT JOIN LATERAL (
    SELECT c.avatar_bytes FROM comments c WHERE a.avatar_source='auto'
      AND c.user_id=a.user_id AND c.site_role IS NOT NULL AND c.status='approved'
      AND c.avatar_bytes IS NOT NULL ORDER BY c.created_at DESC,c.id DESC LIMIT 1
    ) cached ON true WHERE a.user_id=$1";

pub async fn public_owner(db: &DatabaseConnection) -> Result<Option<PublicOwner>, DbErr> {
    let sql = format!(
        "SELECT u.display_name, COALESCE(a.avatar_webp,cached.avatar_bytes) IS NOT NULL AS has_avatar
         FROM site_account a JOIN users u ON u.id=a.user_id{OWNER_AVATAR_JOIN} WHERE a.singleton=true"
    );
    PublicOwner::find_by_statement(Statement::from_sql_and_values(DbBackend::Postgres, sql, []))
        .one(db)
        .await
}

pub async fn public_image(db: &DatabaseConnection) -> Result<Option<Vec<u8>>, DbErr> {
    let sql = format!(
        "SELECT COALESCE(a.avatar_webp,cached.avatar_bytes) AS image
         FROM site_account a{OWNER_AVATAR_JOIN} WHERE a.singleton=true"
    );
    let row = db
        .query_one_raw(Statement::from_sql_and_values(DbBackend::Postgres, sql, []))
        .await?;
    row.map(|r| r.try_get::<Option<Vec<u8>>>("", "image"))
        .transpose()
        .map(Option::flatten)
}

pub async fn read(db: &impl ConnectionTrait, id: Uuid) -> Result<AccountAvatar, DbErr> {
    let sql = format!("SELECT a.avatar_source AS source, a.avatar_identifier AS identifier,
                       COALESCE(a.avatar_webp,cached.avatar_bytes) IS NOT NULL AS has_avatar{PROFILE}");
    AccountAvatar::find_by_statement(Statement::from_sql_and_values(
        DbBackend::Postgres,
        sql,
        [id.into()],
    ))
    .one(db)
    .await?
    .ok_or_else(|| DbErr::RecordNotFound("site account".into()))
}

pub async fn image(db: &DatabaseConnection, id: Uuid) -> Result<Option<Vec<u8>>, DbErr> {
    let sql = format!("SELECT COALESCE(a.avatar_webp,cached.avatar_bytes) AS image{PROFILE}");
    let row = db
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [id.into()],
        ))
        .await?;
    row.map(|r| r.try_get::<Option<Vec<u8>>>("", "image"))
        .transpose()
        .map(Option::flatten)
}

pub async fn save(
    db: &DatabaseConnection,
    id: Uuid,
    choice: AvatarChoice,
    image: Option<Vec<u8>>,
) -> Result<AccountAvatar, DbErr> {
    let txn = db.begin().await?;
    txn.execute_raw(Statement::from_sql_and_values(DbBackend::Postgres,
        "UPDATE site_account SET avatar_source=$2,avatar_identifier=$3,avatar_webp=$4 WHERE user_id=$1",
        [id.into(), choice.source.to_value().into(), choice.identifier.into(), image.into()],
    )).await?;
    let avatar = read(&txn, id).await?;
    txn.commit().await?;
    Ok(avatar)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(source: AvatarSource, input: &str) -> Result<Option<String>, String> {
        AvatarChoice {
            source,
            identifier: input.to_owned(),
        }
        .provider_url()
    }

    #[test]
    fn validates_provider_handles_before_resolving_urls() {
        assert!(source(AvatarSource::Github, "../other").is_err());
        assert!(source(AvatarSource::Github, "x?q=1").is_err());
        assert!(source(AvatarSource::Qq, "123&nk=x").is_err());
        assert!(source(AvatarSource::Cravatar, "@bad").is_err());
        assert_eq!(
            source(AvatarSource::Github, " octocat ").unwrap().unwrap(),
            "https://github.com/octocat.png?size=96"
        );
        assert_eq!(
            source(AvatarSource::Cravatar, " USER@example.com ")
                .unwrap()
                .unwrap(),
            "https://cn.cravatar.com/avatar/b58996c504c5638798eb6b511e6f49af?s=96&d=404"
        );
        assert_eq!(
            source(AvatarSource::Qq, "10000").unwrap().unwrap(),
            "https://q1.qlogo.cn/g?b=qq&nk=10000&s=100"
        );
        assert!(source(AvatarSource::Initials, "").unwrap().is_none());
    }
}
