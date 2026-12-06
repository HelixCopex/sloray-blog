//! 公开内容纪元：Postgres 是唯一权威，进程内缓存靠它判断是否仍然有效。
//!
//! 为什么不用 TTL：博客的写极少、读极多。用一个精确的版本号取代"等一会儿就好了"，
//! 可以在写入提交后的**下一次请求**就失效，不需要向读者解释为什么刚发的文章要等一分钟。
//! 为什么不用 Redis：纪元是单行、单次读取、可重建的派生数据，见 ADR-0008 的触发条件。
//!
//! 纪元由迁移里的语句级触发器维护（任何影响公开 HTML 的写入 +1）。
//! 本模块只读；写入方无需记得手动 bump —— 那正是它容易出错的地方。
use sea_orm::DatabaseConnection;

use crate::{Error, Result, query};

/// Read the current public content epoch.
///
/// A database that has not run the epoch migration yet (older release during a
/// rolling upgrade) reports `None`; callers must then bypass the cache rather
/// than treat "unknown" as "unchanged".
pub async fn read(db: &DatabaseConnection) -> Result<Option<i64>> {
    let row = query::one::<Epoch, _>(db, "SELECT epoch FROM content_epoch", vec![]).await;
    match row {
        Ok(row) => Ok(row.map(|row| row.epoch)),
        // 42P01 undefined_table: 旧库尚未迁移。降级为"不使用缓存"。
        Err(Error::Database(error)) if is_missing_table(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_missing_table(error: &sea_orm::DbErr) -> bool {
    match error {
        sea_orm::DbErr::Query(sea_orm::RuntimeErr::SqlxError(error)) => error
            .as_database_error()
            .and_then(|error| error.code())
            .is_some_and(|code| code == "42P01"),
        _ => false,
    }
}

#[derive(sea_orm::FromQueryResult)]
struct Epoch {
    epoch: i64,
}
