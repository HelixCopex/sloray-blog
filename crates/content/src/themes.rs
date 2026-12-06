//! 主题库与启用快照；Postgres 是唯一权威源，编辑不会隐式发布。
use crate::{Actor, Error, Result, query, theme_dto::*};
use chrono::{DateTime, Utc};
use sea_orm::{DatabaseConnection, FromQueryResult, TransactionTrait};
use uuid::Uuid;

pub use crate::theme_validate::validate;

pub fn administrator(actor: Actor) -> Result<()> {
    if actor.admin {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

#[derive(FromQueryResult)]
struct Record {
    id: Uuid,
    package: serde_json::Value,
    version: i32,
    mobile_dock: serde_json::Value,
    footer_links: Option<serde_json::Value>,
    social_links: Option<serde_json::Value>,
    updated_at: DateTime<Utc>,
}
fn read_footer_links(value: Option<serde_json::Value>) -> Result<Option<Vec<FooterLink>>> {
    value
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| Error::Validation(e.to_string()))
}
fn read_social_links(value: Option<serde_json::Value>) -> Result<Option<Vec<SocialLink>>> {
    value
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| Error::Validation(e.to_string()))
}

impl Record {
    fn dto(self) -> Result<Theme> {
        let mut package: ThemePackage =
            serde_json::from_value(self.package).map_err(|e| Error::Validation(e.to_string()))?;
        package.mobile_dock = serde_json::from_value(self.mobile_dock)
            .map_err(|e| Error::Validation(e.to_string()))?;
        package.footer_links = read_footer_links(self.footer_links)?;
        package.social_links = read_social_links(self.social_links)?;
        Ok(Theme {
            id: self.id,
            package,
            version: self.version,
            updated_at: self.updated_at,
        })
    }
}
#[derive(FromQueryResult)]
struct StateRecord {
    active_theme_id: Option<Uuid>,
    package: Option<serde_json::Value>,
    mobile_dock: serde_json::Value,
    footer_links: Option<serde_json::Value>,
    footer_links_version: Option<i32>,
    social_links: Option<serde_json::Value>,
    social_links_version: Option<i32>,
    version: i32,
}
impl StateRecord {
    fn dto(self) -> Result<ThemeState> {
        let mut package: ThemePackage = self
            .package
            .map(serde_json::from_value)
            .transpose()
            .map_err(|e| Error::Validation(e.to_string()))?
            .unwrap_or_default();
        if self.active_theme_id.is_some()
            && self
                .mobile_dock
                .get("version")
                .and_then(serde_json::Value::as_i64)
                == Some(i64::from(self.version))
            && let Some(rules) = self.mobile_dock.get("rules")
        {
            package.mobile_dock = serde_json::from_value(rules.clone())
                .map_err(|e| Error::Validation(e.to_string()))?;
        }
        // An older binary can activate another theme without updating the footer snapshot.
        if self.active_theme_id.is_some() && self.footer_links_version == Some(self.version) {
            package.footer_links = read_footer_links(self.footer_links)?;
        }
        if self.active_theme_id.is_some() && self.social_links_version == Some(self.version) {
            package.social_links = read_social_links(self.social_links)?;
        }
        Ok(ThemeState {
            active_theme_id: self.active_theme_id,
            package,
            version: self.version,
        })
    }
}

pub async fn state(db: &DatabaseConnection) -> Result<ThemeState> {
    query::one::<StateRecord, _>(
        db,
        "SELECT active_theme_id,package,mobile_dock,footer_links,footer_links_version,social_links,social_links_version,version FROM theme_settings WHERE id=1",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?
    .dto()
}

pub async fn list(db: &DatabaseConnection, actor: Actor) -> Result<Vec<Theme>> {
    administrator(actor)?;
    query::all::<Record, _>(db, "SELECT id,package,mobile_dock,footer_links,social_links,version,updated_at FROM themes WHERE deleted_at IS NULL ORDER BY updated_at DESC,id", vec![])
        .await?.into_iter().map(Record::dto).collect()
}

pub async fn save(
    db: &DatabaseConnection,
    actor: Actor,
    id: Option<Uuid>,
    input: WriteTheme,
) -> Result<Theme> {
    administrator(actor)?;
    validate(&input.package)?;
    // Keep the original JSON shape readable by the previous binary after a rollback.
    let mut package = input.package;
    let mobile_dock = serde_json::to_value(std::mem::take(&mut package.mobile_dock))
        .map_err(|e| Error::Validation(e.to_string()))?;
    let footer_links = package
        .footer_links
        .take()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| Error::Validation(e.to_string()))?;
    let social_links = package
        .social_links
        .take()
        .map(serde_json::to_value)
        .transpose()
        .map_err(|e| Error::Validation(e.to_string()))?;
    let package = serde_json::to_value(package).map_err(|e| Error::Validation(e.to_string()))?;
    let record: Option<Record> = if let Some(id) = id {
        let version = input
            .version
            .ok_or_else(|| Error::Validation("更新必须提供 version".into()))?;
        let exists: Option<Record> = query::one(
            db,
            "SELECT id,package,mobile_dock,footer_links,social_links,version,updated_at FROM themes WHERE id=$1 AND deleted_at IS NULL",
            vec![id.into()],
        )
        .await?;
        exists.ok_or(Error::NotFound)?;
        query::one(db, "UPDATE themes SET package=$1,mobile_dock=$4,footer_links=coalesce($5,footer_links),social_links=coalesce($6,social_links),version=version+1,updated_at=now() WHERE id=$2 AND version=$3 AND deleted_at IS NULL RETURNING id,package,mobile_dock,footer_links,social_links,version,updated_at", vec![package.into(),id.into(),version.into(),mobile_dock.into(),footer_links.into(),social_links.into()]).await?
    } else {
        query::one(
            db,
            "INSERT INTO themes(id,package,mobile_dock,footer_links,social_links) VALUES($1,$2,$3,$4,$5) RETURNING id,package,mobile_dock,footer_links,social_links,version,updated_at",
            vec![Uuid::now_v7().into(), package.into(), mobile_dock.into(), footer_links.into(), social_links.into()],
        )
        .await?
    };
    record.ok_or(Error::Conflict)?.dto()
}

pub async fn activate(
    db: &DatabaseConnection,
    actor: Actor,
    input: ActivateTheme,
) -> Result<ThemeState> {
    administrator(actor)?;
    let txn = db.begin().await?;
    // 启用和删除采用同一锁顺序，防止启用已删除的主题或丢失并发修改。
    query::one::<StateRecord, _>(
        &txn,
        "SELECT active_theme_id,package,mobile_dock,footer_links,footer_links_version,social_links,social_links_version,version FROM theme_settings WHERE id=1 FOR UPDATE",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?;
    let (package, mobile_dock, footer_links, social_links) = if let Some(id) = input.theme_id {
        let theme: Record = query::one(&txn, "SELECT id,package,mobile_dock,footer_links,social_links,version,updated_at FROM themes WHERE id=$1 AND deleted_at IS NULL FOR SHARE", vec![id.into()]).await?.ok_or(Error::NotFound)?;
        let version = input
            .theme_version
            .ok_or_else(|| Error::Validation("启用必须提供 theme_version".into()))?;
        if theme.version != version {
            return Err(Error::Conflict);
        }
        (
            Some(theme.package),
            theme.mobile_dock,
            theme.footer_links,
            theme.social_links,
        )
    } else {
        (None, serde_json::json!({}), None, None)
    };
    let result: StateRecord = query::one(&txn, "UPDATE theme_settings SET active_theme_id=$1,package=$2,mobile_dock=jsonb_build_object('version',version+1,'rules',$4::jsonb),footer_links=$5,footer_links_version=version+1,social_links=$6,social_links_version=version+1,version=version+1 WHERE id=1 AND version=$3 RETURNING active_theme_id,package,mobile_dock,footer_links,footer_links_version,social_links,social_links_version,version", vec![input.theme_id.into(),package.into(),input.version.into(),mobile_dock.into(),footer_links.into(),social_links.into()]).await?.ok_or(Error::Conflict)?;
    txn.commit().await?;
    result.dto()
}

pub async fn delete(db: &DatabaseConnection, actor: Actor, id: Uuid, version: i32) -> Result<()> {
    administrator(actor)?;
    let txn = db.begin().await?;
    let state: StateRecord = query::one(
        &txn,
        "SELECT active_theme_id,package,mobile_dock,footer_links,footer_links_version,social_links,social_links_version,version FROM theme_settings WHERE id=1 FOR UPDATE",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?;
    if state.active_theme_id == Some(id) {
        return Err(Error::Validation("请先切换或恢复默认主题，再删除".into()));
    }
    let exists: Record = query::one(
        &txn,
        "SELECT id,package,mobile_dock,footer_links,social_links,version,updated_at FROM themes WHERE id=$1 AND deleted_at IS NULL",
        vec![id.into()],
    )
    .await?
    .ok_or(Error::NotFound)?;
    if exists.version != version {
        return Err(Error::Conflict);
    }
    if query::exec(&txn, "UPDATE themes SET deleted_at=now(),version=version+1,updated_at=now() WHERE id=$1 AND version=$2 AND deleted_at IS NULL", vec![id.into(),version.into()]).await? != 1 { return Err(Error::Conflict); }
    txn.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn author_cannot_manage_themes() {
        assert!(matches!(
            administrator(Actor {
                id: Uuid::nil(),
                admin: false
            }),
            Err(Error::Forbidden)
        ));
    }
}
