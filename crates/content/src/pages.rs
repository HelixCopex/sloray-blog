//! 独立页面业务；只有管理员可维护，草稿与删除页面不对外提供。
use crate::{Actor, Error, Result, page_dto::*, query, search_index};
use sea_orm::{ConnectionTrait, DatabaseConnection, TransactionTrait};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const SUMMARY: &str = "id,slug,title,summary,status,show_in_nav,nav_order,COALESCE(display_dock_icon,dock_icon) AS dock_icon,version,updated_at";
const DETAIL: &str = "id,slug,title,summary,body_md,design,status,show_in_nav,nav_order,COALESCE(display_dock_icon,dock_icon) AS dock_icon,version,updated_at";

fn administrator(actor: Actor) -> Result<()> {
    if actor.admin {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

// Both columns are written together. The first is understood by pre-composer binaries.
fn stored_icon(icon: &str) -> Option<(&str, Option<&str>)> {
    let fallback = match icon {
        "article" | "home" | "person" | "image" | "reading" | "comment" | "tag" | "rss"
        | "preview" | "palette" | "settings" | "edit" => return Some((icon, None)),
        "groups" => "person",
        "info" | "link" | "language" | "mail" | "folder" | "star" | "code" | "calendar"
        | "explore" | "school" | "work" => "article",
        _ => return None,
    };
    Some((fallback, Some(icon)))
}

pub fn preview_icon(icon: &str) -> &str {
    if stored_icon(icon).is_some() {
        icon
    } else {
        "article"
    }
}

/// A public standalone page must not shadow application routes.
pub fn valid_public_slug(slug: &str) -> bool {
    // 独立页面位于根路径；预留应用路由和静态资源前缀，避免发布后无法访问。
    let reserved = [
        "admin",
        "api",
        "posts",
        "tags",
        "search",
        "login",
        "logout",
        "setup",
        "healthz",
        "readyz",
        "_astro",
        "_server-islands",
        "fragments",
        "404",
        "rss",
        "sitemap",
        "favicon.svg",
    ];
    crate::posts::valid_slug(slug)
        && !reserved
            .iter()
            .any(|reserved| slug.eq_ignore_ascii_case(reserved))
}

fn validate(input: &WritePage) -> Result<()> {
    if input
        .editor_note
        .as_ref()
        .is_some_and(|note| note.chars().count() > 4000)
    {
        return Err(Error::Validation("备注不能超过 4000 字".into()));
    }
    if !valid_public_slug(&input.slug)
        || input.title.trim().is_empty()
        || input.title.chars().count() > 200
        || input.summary.chars().count() > 1000
        || input.body_md.len() > 512_000
        || !["draft", "published"].contains(&input.status.as_str())
        || input
            .dock_icon
            .as_deref()
            .is_some_and(|icon| stored_icon(icon).is_none())
    {
        return Err(Error::Validation(
            "页面地址、标题、正文、图标或状态不合法（地址不能使用系统保留路径）".into(),
        ));
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Cursor {
    order: i32,
    id: Uuid,
    public: bool,
}

pub async fn list(
    db: &DatabaseConnection,
    public: bool,
    cursor: Option<&str>,
    limit: u32,
) -> Result<PageList> {
    let cursor = cursor
        .map(|value| {
            if value.len() > 1000 {
                return Err(Error::Validation("游标过长".into()));
            }
            let bytes = hex::decode(value).map_err(|_| Error::Validation("游标无效".into()))?;
            let cursor: Cursor =
                serde_json::from_slice(&bytes).map_err(|_| Error::Validation("游标无效".into()))?;
            if cursor.public != public {
                return Err(Error::Validation("游标与页面范围不匹配".into()));
            }
            Ok(cursor)
        })
        .transpose()?;
    let limit = limit.clamp(1, 50) as usize;
    let table = if public {
        "render_public_pages"
    } else {
        "pages"
    };
    let mut items: Vec<PageSummary> = query::all(db, &format!("SELECT {SUMMARY} FROM {table} WHERE deleted_at IS NULL AND (NOT $1 OR status='published') AND ($2::int IS NULL OR (nav_order,id)>($2,$3::uuid)) ORDER BY nav_order,id LIMIT $4"), vec![public.into(),cursor.as_ref().map(|c|c.order).into(),cursor.as_ref().map(|c|c.id).into(),((limit+1) as i64).into()]).await?;
    let next_cursor = if items.len() > limit {
        items.truncate(limit);
        let last = items.last().ok_or(Error::NotFound)?;
        Some(hex::encode(
            serde_json::to_vec(&Cursor {
                order: last.nav_order,
                id: last.id,
                public,
            })
            .map_err(|e| Error::Validation(e.to_string()))?,
        ))
    } else {
        None
    };
    Ok(PageList { items, next_cursor })
}

pub async fn admin_list(
    db: &DatabaseConnection,
    actor: Actor,
    cursor: Option<&str>,
    limit: u32,
) -> Result<PageList> {
    administrator(actor)?;
    list(db, false, cursor, limit).await
}

pub async fn by_slug(db: &DatabaseConnection, slug: &str) -> Result<Page> {
    query::one(
        db,
        &format!(
            "SELECT {DETAIL},render_key,NULL::text AS editor_note FROM render_public_pages WHERE slug=$1 AND status='published' AND deleted_at IS NULL"
        ),
        vec![slug.to_owned().into()],
    )
    .await?
    .ok_or(Error::NotFound)
}

pub async fn get(db: &DatabaseConnection, actor: Actor, id: Uuid) -> Result<Page> {
    administrator(actor)?;
    query::one(
        db,
        &format!("SELECT {DETAIL},NULL::uuid AS render_key,editor_note FROM pages WHERE id=$1 AND deleted_at IS NULL"),
        vec![id.into()],
    )
    .await?
    .ok_or(Error::NotFound)
}

pub fn preview_design(actor: Actor, mut input: PreviewPageDesign) -> Result<PageDesign> {
    administrator(actor)?;
    input.design.validate(&input.body_md)?;
    Ok(input.design)
}

pub async fn save(
    db: &DatabaseConnection,
    actor: Actor,
    id: Option<Uuid>,
    input: WritePage,
) -> Result<Page> {
    administrator(actor)?;
    validate(&input)?;
    let txn = db.begin().await?;
    let (mut design, icon) = if let Some(page_id) = id {
        let existing = locked(&txn, page_id, input.version).await?;
        // An older editor only knows the legacy choice. Its unchanged fallback
        // should not reset the icon while saving another field.
        let legacy_fallback = stored_icon(&existing.dock_icon)
            .and_then(|(fallback, display)| display.map(|_| fallback));
        let icon = input
            .dock_icon
            .filter(|icon| input.design.is_some() || Some(icon.as_str()) != legacy_fallback)
            .unwrap_or(existing.dock_icon);
        (input.design.unwrap_or(existing.design), icon)
    } else {
        (
            input.design.unwrap_or_default(),
            input.dock_icon.unwrap_or_else(|| "article".into()),
        )
    };
    design.validate(&input.body_md)?;
    let (fallback, display_icon) =
        stored_icon(&icon).ok_or_else(|| Error::Validation("页面图标不合法".into()))?;
    let mut values = vec![
        input.slug.into(),
        input.title.into(),
        input.summary.into(),
        input.body_md.into(),
        input.status.into(),
        input.show_in_nav.into(),
        input.nav_order.into(),
        fallback.into(),
        input.editor_note.into(),
        design.into(),
        display_icon.into(),
    ];
    let sql = if let Some(id) = id {
        values.push(id.into());
        format!(
            "UPDATE pages SET slug=$1,title=$2,summary=$3,body_md=$4,status=$5,show_in_nav=$6,nav_order=$7,dock_icon=$8,editor_note=COALESCE($9,editor_note),design=$10,display_dock_icon=$11,version=version+1,updated_at=now() WHERE id=$12 RETURNING {DETAIL},NULL::uuid AS render_key,editor_note"
        )
    } else {
        values.push(Uuid::now_v7().into());
        format!(
            "INSERT INTO pages(slug,title,summary,body_md,status,show_in_nav,nav_order,dock_icon,editor_note,design,display_dock_icon,id) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING {DETAIL},NULL::uuid AS render_key,editor_note"
        )
    };
    let page: Page = query::one(&txn, &sql, values)
        .await?
        .ok_or(Error::Conflict)?;
    search_index::index(&txn, search_index::Document::Page, page.id).await?;
    txn.commit().await?;
    Ok(page)
}

async fn locked<C: ConnectionTrait>(db: &C, id: Uuid, version: Option<i32>) -> Result<Page> {
    let page: Page = query::one(
        db,
        &format!(
            "SELECT {DETAIL},NULL::uuid AS render_key,editor_note FROM pages WHERE id=$1 AND deleted_at IS NULL FOR UPDATE"
        ),
        vec![id.into()],
    )
    .await?
    .ok_or(Error::NotFound)?;
    if version.ok_or_else(|| Error::Validation("更新必须提供 version".into()))? != page.version
    {
        return Err(Error::Conflict);
    }
    Ok(page)
}

/// Called within the moderation transaction. A stale index must never select a different group.
pub(crate) async fn append_friend<C: ConnectionTrait>(
    db: &C,
    page_id: Uuid,
    version: i32,
    block_index: usize,
    mut friend: FriendLink,
) -> Result<()> {
    let mut page = locked(db, page_id, Some(version)).await?;
    if page.status != "published"
        || !page
            .design
            .blocks
            .iter()
            .any(|block| matches!(block, PageBlock::Applications))
    {
        return Err(Error::Validation("此页面已停止接收友链申请".into()));
    }
    friend.normalize()?;
    if page.design.blocks.iter().any(|block| matches!(block, PageBlock::Links { items, .. } if items.iter().any(|item| item.url == friend.url))) {
        return Err(Error::Conflict);
    }
    let Some(PageBlock::Links { items, .. }) = page.design.blocks.get_mut(block_index) else {
        return Err(Error::Validation("请选择此页面上的友链分组".into()));
    };
    items.push(friend);
    page.design.validate(&page.body_md)?;
    query::exec(
        db,
        "UPDATE pages SET design=$1,version=version+1,updated_at=now() WHERE id=$2",
        vec![page.design.into(), page_id.into()],
    )
    .await?;
    search_index::index(db, search_index::Document::Page, page_id).await
}

pub async fn revisions(db: &DatabaseConnection, actor: Actor, id: Uuid) -> Result<PageRevisions> {
    get(db, actor, id).await?;
    let items = query::all(db, &format!(
        "SELECT {DETAIL},NULL::uuid AS render_key,editor_note FROM page_revisions r CROSS JOIN LATERAL jsonb_populate_record(NULL::pages,r.snapshot) AS p WHERE r.page_id=$1 ORDER BY r.saved_version DESC"
    ), vec![id.into()]).await?;
    Ok(PageRevisions { items })
}

pub async fn delete(db: &DatabaseConnection, actor: Actor, id: Uuid, version: i32) -> Result<()> {
    get(db, actor, id).await?;
    if query::exec(db, "UPDATE pages SET deleted_at=now(),updated_at=now(),version=version+1 WHERE id=$1 AND version=$2 AND deleted_at IS NULL", vec![id.into(),version.into()]).await? != 1 { return Err(Error::Conflict); }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_titles_and_markdown_byte_limits_are_enforced() {
        let input = WritePage {
            slug: "合法页面".into(),
            title: "文".repeat(200),
            summary: "摘".repeat(1000),
            body_md: "x".repeat(512_000),
            status: "published".into(),
            show_in_nav: true,
            nav_order: i32::MIN,
            dock_icon: Some("article".into()),
            editor_note: None,
            design: None,
            version: None,
        };
        assert!(validate(&input).is_ok());
        let mut invalid = input;
        invalid.title.push('文');
        assert!(validate(&invalid).is_err());
        invalid.title = " ".into();
        assert!(validate(&invalid).is_err());
        invalid.title = "合法".into();
        invalid.body_md.push('文');
        assert!(validate(&invalid).is_err());
        invalid.body_md.clear();
        invalid.status = "scheduled".into();
        assert!(validate(&invalid).is_err());
    }

    #[test]
    fn page_paths_cannot_shadow_system_routes() {
        let mut input = WritePage {
            slug: "about".into(),
            title: "关于".into(),
            summary: String::new(),
            body_md: String::new(),
            status: "draft".into(),
            show_in_nav: true,
            nav_order: 0,
            dock_icon: Some("article".into()),
            editor_note: None,
            design: None,
            version: None,
        };
        assert!(validate(&input).is_ok());
        for slug in ["admin", "LOGIN", "api", "_astro", "a/b", "rss.xml", ""] {
            input.slug = slug.into();
            assert!(validate(&input).is_err(), "{slug}");
        }
    }
    #[test]
    fn old_clients_default_to_article_and_icons_are_allowlisted() {
        let mut input: WritePage = serde_json::from_str(r#"{"slug":"about","title":"关于","body_md":"","status":"draft","show_in_nav":true,"nav_order":0}"#).unwrap();
        assert!(input.dock_icon.is_none());
        assert!(validate(&input).is_ok());
        for icon in ["palette", "person", "reading"] {
            input.dock_icon = Some(icon.into());
            assert!(validate(&input).is_ok());
        }
        for icon in ["", "unknown", "javascript:alert(1)", "<svg>"] {
            input.dock_icon = Some(icon.into());
            assert!(validate(&input).is_err());
        }
    }
}
