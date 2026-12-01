//! One bounded request at a time across a private pipe to the release's renderer.
use std::{path::Path, process::Stdio, time::Duration};

use anyhow::{Context, Result, anyhow, ensure};
use serde_json::{Value, json};
use sloray_content::render_queue::{Artifact, Job};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const FRAME_LIMIT: usize = 32 * 1024 * 1024;

pub(crate) struct Renderer {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    pub version: String,
}

impl Renderer {
    pub async fn start(entry: &Path) -> Result<Self> {
        let node = std::env::var_os("NODE_BIN").unwrap_or_else(|| "node".into());
        let mut child = Command::new(node)
            .arg(entry)
            .arg("--worker")
            .env_clear()
            .env("NODE_ENV", "production")
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .context("无法启动 Markdown 渲染子进程")?;
        let input = child.stdin.take().context("渲染器输入管道不可用")?;
        let mut output = BufReader::new(child.stdout.take().context("渲染器输出管道不可用")?);
        let ready = timeout(Duration::from_secs(20), read_frame(&mut output))
            .await
            .context("渲染器握手超时")??;
        let version = ready["renderer_version"].as_str().unwrap_or_default();
        ensure!(
            ready["ready"] == true && valid_version(version),
            "渲染器版本握手无效"
        );
        Ok(Self {
            _child: child,
            input,
            output,
            version: version.to_owned(),
        })
    }

    pub async fn render(&mut self, job: &Job) -> Result<Artifact> {
        let mut message = json!({
            "kind": job.kind,
            "document_id": job.document_id,
            "source_version": job.source_version,
            "source": job.source,
            "previous": job.previous,
        });
        let mut frame = serde_json::to_vec(&message)?;
        if frame.len() >= FRAME_LIMIT && !message["previous"].is_null() {
            message["previous"] = Value::Null;
            frame = serde_json::to_vec(&message)?;
        }
        ensure!(frame.len() < FRAME_LIMIT, "渲染请求超出限制");
        frame.push(b'\n');
        timeout(Duration::from_secs(45), async {
            self.input.write_all(&frame).await?;
            self.input.flush().await?;
            let mut result = read_frame(&mut self.output).await?;
            ensure!(result.get("error").is_none(), "渲染器报告任务失败");
            let manifest = result["manifest"].take();
            ensure!(
                manifest.is_object() && manifest["kind"] == job.kind && manifest["format"] == 1,
                "渲染器返回的成品格式不匹配"
            );
            let media_ids = serde_json::from_value(result["media_ids"].take())
                .map_err(|_| anyhow!("渲染器媒体引用无效"))?;
            Ok(Artifact {
                manifest,
                media_ids,
            })
        })
        .await
        .context("渲染任务超时")?
    }
}

pub(crate) fn valid_version(version: &str) -> bool {
    version.len() == 64 && version.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn read_frame(output: &mut BufReader<ChildStdout>) -> Result<Value> {
    let mut frame = Vec::new();
    output
        .take(FRAME_LIMIT as u64)
        .read_until(b'\n', &mut frame)
        .await?;
    ensure!(frame.last() == Some(&b'\n'), "渲染子进程退出或响应超出限制");
    serde_json::from_slice(&frame).map_err(|_| anyhow!("渲染子进程协议无效"))
}
