//! 主题库与启用快照；Postgres 是唯一权威源，编辑不会隐式发布。
use crate::{Actor, Error, Result, query, theme_dto::*};
use chrono::{DateTime, Utc};
use sea_orm::{DatabaseConnection, FromQueryResult, TransactionTrait};
use uuid::Uuid;

pub fn administrator(actor: Actor) -> Result<()> {
    if actor.admin {
        Ok(())
    } else {
        Err(Error::Forbidden)
    }
}

pub fn validate(package: &ThemePackage) -> Result<()> {
    let layout = &package.layout;
    let blocks = &layout.home_blocks;
    if package.schema_version != 1
        || package.name.trim().is_empty()
        || package.name.chars().count() > 100
        || package.description.chars().count() > 1000
        || package.css.len() > 65_536
        || !["violet", "teal", "blue", "rose"].contains(&package.palette.as_str())
        || !["sans", "serif", "mono"].contains(&package.font.as_str())
        || !(640..=1600).contains(&layout.width)
        || !(1..=3).contains(&layout.columns)
        || !["top", "side"].contains(&layout.navigation.as_str())
        || !["cards", "list"].contains(&layout.posts.as_str())
        || blocks.is_empty()
        || blocks.len() > 4
        || !blocks.iter().any(|b| b == "posts")
        || blocks
            .iter()
            .any(|b| !["hero", "posts", "pages", "widgets"].contains(&b.as_str()))
        || blocks
            .iter()
            .enumerate()
            .any(|(i, b)| blocks[..i].contains(b))
        || layout.hero_title.chars().count() > 200
        || layout.hero_description.chars().count() > 1000
        || layout.footer.chars().count() > 300
    {
        return Err(Error::Validation(
            "主题包版本、颜色、字体、布局或长度不合法".into(),
        ));
    }
    if let Some(links) = &package.footer_links
        && (links.len() > 16
            || links.iter().any(|link| {
                link.label.trim().is_empty()
                    || link.label.chars().count() > 80
                    || link.label.chars().any(char::is_control)
                    || !crate::public_url::valid_site_link(&link.url)
            }))
    {
        return Err(Error::Validation(
            "页脚最多 16 个链接，名称限 1–80 字，地址须为本站路径或完整 HTTP(S) 地址".into(),
        ));
    }
    validate_rows(&layout.home_rows)?;
    for (page, buttons) in &package.mobile_dock {
        let available: &[&str] = match page.as_str() {
            "home" | "search" | "admin" | "other" => {
                &["home", "search", "appearance", "up", "admin"]
            }
            "post" => &[
                "home",
                "search",
                "appearance",
                "up",
                "admin",
                "like",
                "comment",
                "edit-resource",
            ],
            "page" => &[
                "home",
                "search",
                "appearance",
                "up",
                "admin",
                "edit-resource",
            ],
            "post-editor" | "page-editor" => &[
                "home",
                "search",
                "appearance",
                "up",
                "admin",
                "editor-media",
                "editor-preview",
                "editor-delete",
                "editor-save",
                "editor-publish",
            ],
            _ => return Err(Error::Validation("Dock 页面类型不合法".into())),
        };
        let mut unique = std::collections::HashSet::new();
        if buttons.iter().any(|key| {
            let page_link = key
                .strip_prefix("page:")
                .is_some_and(crate::posts::valid_slug);
            let article_thumbnails = page == "post-editor" && key == "editor-thumbnails";
            !(available.contains(&key.as_str()) || page_link || article_thumbnails)
                || !unique.insert(key)
        }) {
            return Err(Error::Validation("Dock 按钮重复或与页面类型不匹配".into()));
        }
    }
    if let Some(background) = &package.background {
        let url = &background.image_url;
        if background.blur > 40 || background.panel_blur > 40 || background.overlay > 100 {
            return Err(Error::Validation(
                "背景/面板模糊须为 0–40px，遮罩须为 0–100%".into(),
            ));
        }
        if !url.is_empty() {
            crate::site::validate("背景", Some(url)).map_err(|_| {
                Error::Validation(
                    "背景图片请使用 / 开头的同源路径或 HTTPS 地址（最多 2048 字节）".into(),
                )
            })?;
        }
    }
    Ok(())
}

fn validate_rows(rows: &[HomeRow]) -> Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    if rows.len() > 12
        || rows.iter().filter(|r| r.kind == "posts").count() != 1
        || rows.iter().filter(|r| r.kind == "hero").count() > 1
        || rows.iter().any(|r| {
            !["hero", "posts", "widgets"].contains(&r.kind.as_str())
                || r.title.chars().count() > 100
                || r.widgets.len() > 4
                || (r.kind != "widgets" && !r.widgets.is_empty())
                || (r.kind == "widgets" && r.widgets.is_empty())
                || r.widgets.iter().any(|w| {
                    !["note", "pages", "tags", "subscribe"].contains(&w.kind.as_str())
                        || w.title.chars().count() > 100
                        || w.text.chars().count() > 1000
                })
        })
    {
        return Err(Error::Validation(
            "首页须含一个文章区块，最多 12 行；组件域须含 1–4 个受支持的小组件".into(),
        ));
    }
    Ok(())
}

#[derive(FromQueryResult)]
struct Record {
    id: Uuid,
    package: serde_json::Value,
    version: i32,
    mobile_dock: serde_json::Value,
    footer_links: Option<serde_json::Value>,
    updated_at: DateTime<Utc>,
}
fn read_footer_links(value: Option<serde_json::Value>) -> Result<Option<Vec<FooterLink>>> {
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
        "SELECT active_theme_id,package,mobile_dock,footer_links,footer_links_version,version FROM theme_settings WHERE id=1",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?
    .dto()
}

pub async fn list(db: &DatabaseConnection, actor: Actor) -> Result<Vec<Theme>> {
    administrator(actor)?;
    query::all::<Record, _>(db, "SELECT id,package,mobile_dock,footer_links,version,updated_at FROM themes WHERE deleted_at IS NULL ORDER BY updated_at DESC,id", vec![])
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
    let package = serde_json::to_value(package).map_err(|e| Error::Validation(e.to_string()))?;
    let record: Option<Record> = if let Some(id) = id {
        let version = input
            .version
            .ok_or_else(|| Error::Validation("更新必须提供 version".into()))?;
        let exists: Option<Record> = query::one(
            db,
            "SELECT id,package,mobile_dock,footer_links,version,updated_at FROM themes WHERE id=$1 AND deleted_at IS NULL",
            vec![id.into()],
        )
        .await?;
        exists.ok_or(Error::NotFound)?;
        query::one(db, "UPDATE themes SET package=$1,mobile_dock=$4,footer_links=coalesce($5,footer_links),version=version+1,updated_at=now() WHERE id=$2 AND version=$3 AND deleted_at IS NULL RETURNING id,package,mobile_dock,footer_links,version,updated_at", vec![package.into(),id.into(),version.into(),mobile_dock.into(),footer_links.into()]).await?
    } else {
        query::one(
            db,
            "INSERT INTO themes(id,package,mobile_dock,footer_links) VALUES($1,$2,$3,$4) RETURNING id,package,mobile_dock,footer_links,version,updated_at",
            vec![Uuid::now_v7().into(), package.into(), mobile_dock.into(), footer_links.into()],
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
        "SELECT active_theme_id,package,mobile_dock,footer_links,footer_links_version,version FROM theme_settings WHERE id=1 FOR UPDATE",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?;
    let (package, mobile_dock, footer_links) = if let Some(id) = input.theme_id {
        let theme: Record = query::one(&txn, "SELECT id,package,mobile_dock,footer_links,version,updated_at FROM themes WHERE id=$1 AND deleted_at IS NULL FOR SHARE", vec![id.into()]).await?.ok_or(Error::NotFound)?;
        let version = input
            .theme_version
            .ok_or_else(|| Error::Validation("启用必须提供 theme_version".into()))?;
        if theme.version != version {
            return Err(Error::Conflict);
        }
        (Some(theme.package), theme.mobile_dock, theme.footer_links)
    } else {
        (None, serde_json::json!({}), None)
    };
    let result: StateRecord = query::one(&txn, "UPDATE theme_settings SET active_theme_id=$1,package=$2,mobile_dock=jsonb_build_object('version',version+1,'rules',$4::jsonb),footer_links=$5,footer_links_version=version+1,version=version+1 WHERE id=1 AND version=$3 RETURNING active_theme_id,package,mobile_dock,footer_links,footer_links_version,version", vec![input.theme_id.into(),package.into(),input.version.into(),mobile_dock.into(),footer_links.into()]).await?.ok_or(Error::Conflict)?;
    txn.commit().await?;
    result.dto()
}

pub async fn delete(db: &DatabaseConnection, actor: Actor, id: Uuid, version: i32) -> Result<()> {
    administrator(actor)?;
    let txn = db.begin().await?;
    let state: StateRecord = query::one(
        &txn,
        "SELECT active_theme_id,package,mobile_dock,footer_links,footer_links_version,version FROM theme_settings WHERE id=1 FOR UPDATE",
        vec![],
    )
    .await?
    .ok_or(Error::NotFound)?;
    if state.active_theme_id == Some(id) {
        return Err(Error::Validation("请先切换或恢复默认主题，再删除".into()));
    }
    let exists: Record = query::one(
        &txn,
        "SELECT id,package,mobile_dock,footer_links,version,updated_at FROM themes WHERE id=$1 AND deleted_at IS NULL",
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
    fn default_and_all_presets_are_valid() {
        let mut package = ThemePackage::default();
        for palette in ["violet", "teal", "blue", "rose"] {
            package.palette = palette.into();
            assert!(validate(&package).is_ok());
        }
    }
    #[test]
    fn invalid_layouts_and_versions_are_rejected() {
        let base = ThemePackage::default();
        for blocks in [
            vec![],
            vec!["hero"],
            vec!["posts", "posts"],
            vec!["posts", "script"],
        ] {
            let mut p = base.clone();
            p.layout.home_blocks = blocks.into_iter().map(String::from).collect();
            assert!(validate(&p).is_err());
        }
        for width in [0, 639, 1601, u32::MAX] {
            let mut p = base.clone();
            p.layout.width = width;
            assert!(validate(&p).is_err());
        }
        let mut p = base.clone();
        p.schema_version = 2;
        assert!(validate(&p).is_err());
        p = base.clone();
        p.css = "a".repeat(65_537);
        assert!(validate(&p).is_err());
        p = base;
        p.name = " ".into();
        assert!(validate(&p).is_err());
    }
    #[test]
    fn thumbnail_action_can_only_be_pinned_in_the_article_editor() {
        let mut package = ThemePackage::default();
        let key = vec!["editor-thumbnails".into()];
        package
            .mobile_dock
            .insert("post-editor".into(), key.clone());
        assert!(validate(&package).is_ok());
        package.mobile_dock.insert("page-editor".into(), key);
        assert!(validate(&package).is_err());
    }
    #[test]
    fn packages_cannot_contain_executable_fields() {
        let mut json = serde_json::to_value(ThemePackage::default()).unwrap();
        json["javascript"] = "alert(1)".into();
        assert!(serde_json::from_value::<ThemePackage>(json).is_err());
    }
    #[test]
    fn backgrounds_are_optional_passive_and_bounded() {
        let mut p = ThemePackage::default();
        for url in ["", "/wallpaper.webp", "https://cdn.example/wallpaper.webp"] {
            p.background = Some(ThemeBackground {
                image_url: url.into(),
                blur: 12,
                overlay: 60,
                panel_blur: 24,
            });
            assert!(validate(&p).is_ok());
        }
        for url in [
            "javascript:alert(1)",
            "data:image/svg+xml,x",
            "//evil.test/a",
            "/\\evil",
            "https://a\n.test",
        ] {
            p.background.as_mut().unwrap().image_url = url.into();
            assert!(validate(&p).is_err());
        }
        p.background.as_mut().unwrap().image_url.clear();
        p.background.as_mut().unwrap().blur = 41;
        assert!(validate(&p).is_err());
        p.background.as_mut().unwrap().blur = 0;
        p.background.as_mut().unwrap().overlay = 101;
        assert!(validate(&p).is_err());
        p.background.as_mut().unwrap().overlay = 70;
        p.background.as_mut().unwrap().panel_blur = 41;
        assert!(validate(&p).is_err());
        assert!(
            serde_json::from_value::<ThemePackage>(
                serde_json::to_value(ThemePackage::default()).unwrap()
            )
            .unwrap()
            .background
            .is_none()
        );
    }
    #[test]
    fn home_rows_require_one_post_list_and_bounded_passive_widgets() {
        let mut package = ThemePackage::default();
        package.layout.home_rows = vec![
            HomeRow {
                kind: "posts".into(),
                title: String::new(),
                widgets: vec![],
            },
            HomeRow {
                kind: "widgets".into(),
                title: "探索".into(),
                widgets: vec![HomeWidget {
                    kind: "note".into(),
                    title: "便笺".into(),
                    text: "纯文字".into(),
                }],
            },
        ];
        assert!(validate(&package).is_ok());
        package.layout.home_rows[1].widgets[0].kind = "script".into();
        assert!(validate(&package).is_err());
        package.layout.home_rows[1].widgets[0].kind = "tags".into();
        package.layout.home_rows[0].kind = "hero".into();
        assert!(validate(&package).is_err());
    }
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
