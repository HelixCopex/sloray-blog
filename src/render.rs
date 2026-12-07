//! Native render worker: claim persisted jobs, compile artifacts in-process.
//!
//! ADR-0076 removes the private Node child process. The queue, leases and
//! cutover semantics are unchanged; only the way an artifact is produced
//! changed. This module also exposes the one-shot stdin/stdout protocol the
//! build-time parity gate and release tooling use.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use sea_orm::{DatabaseConnection, sqlx::postgres::PgListener};
use serde::Deserialize;
use serde_json::{Value, json};
use sloray_config::Config;
use sloray_content::{render as native, render_queue as queue};
use tokio::time::{sleep, timeout};

use crate::cli::RenderAction;
use crate::render_versions::Children;

const FRAME_LIMIT: usize = 32 * 1024 * 1024;
const RENDER_TIMEOUT: Duration = Duration::from_secs(45);
/// One render at a time. A timed-out `spawn_blocking` task cannot be cancelled;
/// holding this permit until the closure exits keeps timed-out work from
/// accumulating unbounded OS threads.
static RENDER_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

async fn connect(config: &Config) -> Result<DatabaseConnection> {
    let url = config.database_url.as_deref().context("请先配置数据库")?;
    Ok(sloray_store::connect_database(url, config).await?)
}

/// Retained for CLI compatibility. The value is accepted but ignored: the
/// native renderer is part of this binary and has no external entry point.
pub(crate) fn default_entry() -> PathBuf {
    PathBuf::from("web/dist/server/render-worker.mjs")
}

pub(crate) const fn fingerprint() -> &'static str {
    native::fingerprint()
}

pub(crate) const READER_FORMAT: &str = "1";

/// One-shot, database-free `render-worker --worker` mode. It speaks exactly the
/// same newline-delimited protocol as the old Node bundle so the differential
/// gate can run both implementations over one job stream.
pub fn worker_mode() -> Result<()> {
    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    let version = fingerprint();
    writeln!(
        output,
        "{}",
        serde_json::to_string(&json!({"ready": true, "renderer_version": version}))?
    )?;
    output.flush()?;

    let mut input = BufReader::new(std::io::stdin().lock());
    let mut frame = Vec::new();
    loop {
        let Some(fits) = read_frame(&mut input, &mut frame)? else {
            return Ok(());
        };
        let reply = if !fits {
            error_frame()
        } else {
            let parsed = std::str::from_utf8(&frame)
                .ok()
                .and_then(|line| serde_json::from_str::<WireRequest>(line).ok());
            match parsed {
                Some(request) => match native::compile_document(
                    &request.kind,
                    &request.source,
                    request.previous.as_ref(),
                    version,
                ) {
                    Ok(artifact) => {
                        let frame = json!({
                            "manifest": artifact.manifest,
                            "media_ids": artifact.media_ids,
                        });
                        serde_json::to_string(&frame)
                            .ok()
                            .filter(|frame| frame.len() < FRAME_LIMIT)
                            .unwrap_or_else(error_frame)
                    }
                    Err(_) => error_frame(),
                },
                None => error_frame(),
            }
        };
        output.write_all(reply.as_bytes())?;
        output.write_all(b"\n")?;
        output.flush()?;
    }
}

/// Read one newline-delimited frame with a hard allocation bound. Returns
/// `None` on EOF and `Some(false)` for an oversized frame (its tail is drained
/// so the next frame stays aligned).
fn read_frame(input: &mut impl BufRead, frame: &mut Vec<u8>) -> std::io::Result<Option<bool>> {
    frame.clear();
    {
        let mut limited = input.by_ref().take(FRAME_LIMIT as u64 + 1);
        limited.read_until(b'\n', frame)?;
    }
    if frame.last() == Some(&b'\n') {
        // The Node worker rejects a line whose byte length reaches the limit;
        // the newline itself is not part of the line.
        return Ok(Some(frame.len() - 1 < FRAME_LIMIT));
    }
    if frame.len() > FRAME_LIMIT {
        drain_line(input)?;
        return Ok(Some(false));
    }
    if frame.is_empty() {
        return Ok(None);
    }
    Ok(Some(true))
}

fn drain_line(input: &mut impl BufRead) -> std::io::Result<()> {
    let mut chunk = [0u8; 8192];
    loop {
        let read = input.read(&mut chunk)?;
        if read == 0 || chunk[..read].contains(&b'\n') {
            return Ok(());
        }
    }
}

fn error_frame() -> String {
    "{\"error\":\"render_failed\"}".to_owned()
}

#[derive(Deserialize)]
struct WireRequest {
    kind: String,
    source: Value,
    #[serde(default)]
    previous: Option<Value>,
}

pub async fn control(config: &Config, _entry: &Path, action: RenderAction) -> Result<()> {
    if config.database_url.is_none()
        && matches!(
            action,
            RenderAction::Retained | RenderAction::Disable | RenderAction::CheckReader { .. }
        )
    {
        return Ok(());
    }
    let db = connect(config).await?;
    if let RenderAction::CheckReader { format } = action {
        ensure!(
            queue::compatible_reader(&db, format).await?,
            "目标读端不能读取当前公开快照，已阻止切换"
        );
        return Ok(());
    }
    if matches!(action, RenderAction::Retained) {
        for version in queue::retained(&db).await? {
            println!("{version}");
        }
        return Ok(());
    }
    if matches!(action, RenderAction::Disable) {
        queue::disable(&db).await?;
        println!("已停用活动渲染版本，保留渲染成品");
        return Ok(());
    }
    let version = fingerprint();
    match action {
        RenderAction::Prepare => {
            let count = queue::prepare(&db, version).await?;
            println!("已为 {version} 登记 {count} 项渲染任务");
        }
        RenderAction::Status => {
            let state = queue::status(&db, version).await?;
            println!(
                "renderer={version} active={} candidate={} previous={} ready={} remaining={} retrying={}",
                state.active_version.as_deref().unwrap_or("-"),
                state.candidate_version.as_deref().unwrap_or("-"),
                state.previous_version.as_deref().unwrap_or("-"),
                state.ready,
                state.remaining,
                state.retrying
            );
        }
        RenderAction::Activate => {
            ensure!(
                queue::activate(&db, version).await?,
                "候选版本尚未完整就绪；请检查 render status"
            );
            println!("已启用渲染版本 {version}");
        }
        RenderAction::CheckCoverage => {
            ensure!(
                queue::active_coverage(&db, version).await?,
                "活动渲染器的公开成品尚未完整就绪"
            );
            println!("活动渲染器的公开成品已就绪：{version}");
        }
        RenderAction::Disable | RenderAction::Retained | RenderAction::CheckReader { .. } => {
            unreachable!()
        }
    }
    Ok(())
}

pub async fn serve(
    config: Config,
    config_path: Option<PathBuf>,
    entry: &Path,
    once: bool,
    bootstrap: bool,
) -> Result<()> {
    let work = serve_until_stopped(config, config_path, entry, once, bootstrap);
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut stop = signal(SignalKind::terminate())?;
        tokio::select! {
            result = work => result,
            _ = stop.recv() => Ok(()),
            _ = tokio::signal::ctrl_c() => Ok(()),
        }
    }
    #[cfg(not(unix))]
    tokio::select! {
        result = work => result,
        _ = tokio::signal::ctrl_c() => Ok(()),
    }
}

async fn serve_until_stopped(
    mut config: Config,
    config_path: Option<PathBuf>,
    entry: &Path,
    once: bool,
    bootstrap: bool,
) -> Result<()> {
    let path = config_path.unwrap_or_else(|| sloray_config::DEFAULT_CONFIG_FILE.into());
    while config.database_url.is_none() && !once {
        sleep(Duration::from_secs(2)).await;
        config = Config::load(path.clone())?;
    }
    let db = connect(&config).await?;
    let version = fingerprint();
    let mut first = bootstrap && queue::prepare_first(&db, version).await?;
    // `render_enqueue` also creates jobs for the previous renderer version, so
    // this worker drives retained releases to keep rollback covered.
    let mut children = Children::discover(version, entry);
    // A dedicated listener connection avoids starving configurations with a
    // one-connection query pool.
    let mut listener = if once {
        None
    } else {
        let mut listener =
            PgListener::connect(config.database_url.as_deref().context("请先配置数据库")?).await?;
        listener.listen("sloray_render").await?;
        Some(listener)
    };
    loop {
        let versions = children.versions();
        if let Some(job) = queue::claim(&db, &versions, Some(version)).await? {
            match compile(&job, version, &mut children).await {
                Ok(artifact) => {
                    let published = queue::finish(&db, &job, artifact).await?;
                    tracing::info!(kind = job.kind, id = %job.document_id, published, "渲染任务完成");
                }
                Err(error) => {
                    queue::failed(&db, &job).await?;
                    tracing::warn!(kind = job.kind, id = %job.document_id, %error, "渲染任务将重试");
                    if once {
                        bail!("渲染任务失败，已记录重试");
                    }
                }
            }
            continue;
        }
        if first {
            first = !queue::activate_first(&db, version).await?;
        }
        let Some(listener) = &mut listener else {
            return Ok(());
        };
        // Also poll for missed notifications, expired leases and scheduled retries.
        if let Ok(Err(error)) = timeout(Duration::from_secs(2), listener.recv()).await {
            tracing::warn!(%error, "数据库通知暂时不可用，轮询队列");
            sleep(Duration::from_millis(250)).await;
        }
    }
}

async fn compile(
    job: &queue::Job,
    version: &str,
    children: &mut Children,
) -> Result<queue::Artifact> {
    if job.renderer_version != version {
        match children.render(job).await {
            Ok(artifact) => return Ok(artifact),
            Err(error) => {
                tracing::warn!(
                    version = %job.renderer_version,
                    %error,
                    "无法使用保留版本渲染；该版本不再由本进程领取"
                );
                children.abandon(&job.renderer_version);
                return Err(error);
            }
        }
    }
    let kind = job.kind.clone();
    let source = job.source.clone();
    let previous = job.previous.clone();
    let version = version.to_owned();
    let permit = timeout(RENDER_TIMEOUT, RENDER_SLOTS.acquire())
        .await
        .context("等待渲染线程超时")?
        .context("渲染信号量已关闭")?;
    let rendered = timeout(
        RENDER_TIMEOUT,
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            native::compile_document(&kind, &source, previous.as_ref(), &version)
        }),
    )
    .await
    .context("渲染任务超时")?
    .context("渲染线程异常退出")?
    .map_err(|error| anyhow::anyhow!("{error}"))?;
    Ok(rendered)
}
