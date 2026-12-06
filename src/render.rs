use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use sea_orm::{DatabaseConnection, sqlx::postgres::PgListener};
use sloray_config::Config;
use sloray_content::render_queue as queue;
use tokio::time::{sleep, timeout};

use crate::{
    cli::RenderAction,
    render_process::{Renderer, valid_version},
};

async fn connect(config: &Config) -> Result<DatabaseConnection> {
    let url = config.database_url.as_deref().context("请先配置数据库")?;
    Ok(sloray_store::connect_database(url, config).await?)
}

pub(crate) fn default_entry() -> PathBuf {
    let local = PathBuf::from("web/dist/server/render-worker.mjs");
    if local.is_file() {
        local
    } else {
        Path::new(sloray_setup::systemd::DEFAULT_WEB_DIR).join("server/render-worker.mjs")
    }
}

pub async fn control(config: &Config, entry: &Path, action: RenderAction) -> Result<()> {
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
    let version = Renderer::start(entry).await?.version;
    match action {
        RenderAction::Prepare => {
            let count = queue::prepare(&db, &version).await?;
            println!("已为 {version} 登记 {count} 项渲染任务");
        }
        RenderAction::Status => {
            let state = queue::status(&db, &version).await?;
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
                queue::activate(&db, &version).await?,
                "候选版本尚未完整就绪；请检查 render status"
            );
            println!("已启用渲染版本 {version}");
        }
        RenderAction::CheckCoverage => {
            ensure!(
                queue::active_coverage(&db, &version).await?,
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

/// In a release layout the active public renderer can differ from the newly
/// staged bundle. Only trust entrypoints under the read-only release directory.
fn available_entries(entry: &Path, version: &str) -> Result<BTreeMap<String, PathBuf>> {
    let current = entry.canonicalize().context("渲染器入口不存在")?;
    let mut entries = BTreeMap::new();
    if let Some(releases) = current.ancestors().nth(5)
        && releases.file_name().is_some_and(|name| name == "releases")
    {
        for release in std::fs::read_dir(releases)? {
            let release = release?;
            if !release.file_type()?.is_dir() {
                continue;
            }
            let dir = release.path().join("web/dist/server");
            let worker = dir.join("render-worker.mjs");
            if let Ok(hash) = std::fs::read_to_string(dir.join("render-worker.version"))
                && valid_version(hash.trim())
                && worker.is_file()
            {
                entries.insert(hash.trim().to_owned(), worker);
            }
        }
    }
    entries.insert(version.to_owned(), current);
    Ok(entries)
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
    let initial = Renderer::start(entry).await?;
    let initial_version = initial.version.clone();
    let mut first = bootstrap && queue::prepare_first(&db, &initial_version).await?;
    let mut entries = available_entries(entry, &initial_version)?;
    let mut renderer = Some(initial);
    let versions = entries.keys().cloned().collect::<Vec<_>>();
    // A dedicated listener connection avoids starving configurations with a one-connection query pool.
    let mut listener = if once {
        None
    } else {
        let mut listener =
            PgListener::connect(config.database_url.as_deref().context("请先配置数据库")?).await?;
        listener.listen("sloray_render").await?;
        Some(listener)
    };
    let mut burst = 0;
    loop {
        // Share the CPU fairly across an upgrade while keeping Shiki and the
        // renderer warm for a short batch. Only one Node process handles work.
        let preferred = if burst < 16 {
            renderer.as_ref().map(|child| child.version.as_str())
        } else {
            burst = 0;
            None
        };
        if let Some(job) = queue::claim(&db, &versions, preferred).await? {
            burst += 1;
            let complete = async {
                if renderer
                    .as_ref()
                    .is_none_or(|child| child.version != job.renderer_version)
                {
                    renderer.take();
                    if entries
                        .get(&job.renderer_version)
                        .is_none_or(|path| !path.is_file())
                    {
                        entries = available_entries(entry, &initial_version)?;
                    }
                    let bundle = entries
                        .get(&job.renderer_version)
                        .context("找不到该版本的渲染发布包")?;
                    let next = Renderer::start(bundle).await?;
                    ensure!(
                        next.version == job.renderer_version,
                        "渲染器指纹与发布包不匹配"
                    );
                    renderer = Some(next);
                }
                renderer
                    .as_mut()
                    .context("缺少渲染子进程")?
                    .render(&job)
                    .await
            }
            .await;
            match complete {
                Ok(artifact) => {
                    let published = queue::finish(&db, &job, artifact).await?;
                    tracing::info!(kind=job.kind, id=%job.document_id, published, "渲染任务完成");
                }
                Err(error) => {
                    // A timeout can leave a late frame on stdout. Discard this process before retry.
                    renderer.take();
                    queue::failed(&db, &job).await?;
                    tracing::warn!(kind=job.kind, id=%job.document_id, %error, "渲染任务将重试");
                    if once {
                        bail!("渲染任务失败，已记录重试");
                    }
                }
            }
            continue;
        }
        if first {
            first = !queue::activate_first(&db, &initial_version).await?;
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
