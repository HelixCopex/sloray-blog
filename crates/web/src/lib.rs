//! HTTP 层 crate：路由、HTML 渲染、服务启动与日志。
//!
//! 这一层是**唯一**依赖全部业务 crate 的地方，也是唯一知道 HTTP 的地方。
//! 反过来不成立：config / store / auth / setup 都不依赖它 ——
//! 依赖方向单向，才谈得上"功能分立"。

#![forbid(unsafe_code)]
pub mod openapi;

pub mod article_artifact;
mod epoch_tracker;
pub mod error;
pub mod html;
mod native_pages;
mod native_start;
mod page_cache;
mod page_response;
pub mod preview_worker;
pub mod routes;
pub mod server;
pub mod state;
mod static_assets;
pub mod telemetry;

pub use error::{AppError, Result};
pub use state::AppState;
