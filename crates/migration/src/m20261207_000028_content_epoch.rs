//! Expand：公开内容纪元（epoch）与失效触发器。
//!
//! 进程内页面缓存必须能在**任何**实例写入后失效。Postgres 是唯一权威源，
//! 所以纪元也放在这里：任何影响公开 HTML 的写入都把 `content_epoch.epoch`
//! 加一，读取端每个请求读一次这个单行值即可精确判断缓存是否仍然有效。
//!
//! 触发器是语句级的（`FOR EACH STATEMENT`），一次写入只加一，不会按行放大。
//! 刻意排除 `post_stats`、`post_view_daily`、`likes`：浏览和点赞是高频写入，
//! 而它们不改变公开 HTML 的字节（计数由浏览器另行读取），把它们算进来会让
//! 缓存永远失效。
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

/// Tables whose writes change the bytes of a public HTML response.
const WATCHED: &[&str] = &[
    "posts",
    "post_tags",
    "post_revisions",
    "tags",
    "tag_links",
    "pages",
    "page_revisions",
    "friend_requests",
    "comments",
    "comment_quotes",
    "guestbook_messages",
    "themes",
    "theme_settings",
    "site_identity",
    "site_account",
    "users",
    "media",
    "render_heads",
    "render_artifacts",
    "render_control",
];

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let connection = manager.get_connection();
        connection
            .execute_unprepared(
                "CREATE TABLE content_epoch (
                    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
                    epoch bigint NOT NULL DEFAULT 1 CHECK (epoch > 0),
                    changed_at timestamptz NOT NULL DEFAULT now()
                );
                INSERT INTO content_epoch (singleton) VALUES (true);
                -- 语句级触发器：任何写入把纪元加一，并通知其它实例（可选优化）。
                CREATE FUNCTION sloray_content_epoch_bump() RETURNS trigger LANGUAGE plpgsql AS $$
                DECLARE current bigint;
                BEGIN
                    UPDATE content_epoch SET epoch = epoch + 1, changed_at = now()
                        WHERE singleton RETURNING epoch INTO current;
                    -- NOTIFY 在事务提交时投递，因此读者不会看到未提交的纪元。
                    PERFORM pg_notify('sloray_content', current::text);
                    RETURN NULL;
                END $$",
            )
            .await?;
        for table in WATCHED {
            // A missing table would abort the migration; every watched table ships
            // in an earlier migration, so a hard failure here is the honest outcome.
            connection
                .execute_unprepared(&format!(
                    "CREATE TRIGGER content_epoch_bump AFTER INSERT OR UPDATE OR DELETE OR TRUNCATE ON {table}
                     FOR EACH STATEMENT EXECUTE FUNCTION sloray_content_epoch_bump()"
                ))
                .await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let connection = manager.get_connection();
        for table in WATCHED {
            connection
                .execute_unprepared(&format!(
                    "DROP TRIGGER IF EXISTS content_epoch_bump ON {table}"
                ))
                .await?;
        }
        connection
            .execute_unprepared(
                "DROP FUNCTION IF EXISTS sloray_content_epoch_bump();
                 DROP TABLE IF EXISTS content_epoch;",
            )
            .await?;
        Ok(())
    }
}
