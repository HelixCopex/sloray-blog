//! Cross-release renderer children.
//!
//! `render_enqueue` creates jobs for the active, candidate **and previous**
//! renderer versions. A release must therefore keep publishing artifacts for
//! the version it replaced, otherwise the previous release stops being covered
//! and rolling back to it is blocked.
//!
//! A native binary cannot reproduce an older fingerprint, so it drives the
//! retained release instead: the previous release's own `bin/sloray
//! render-worker --worker` when it is native, or its `render-worker.mjs` when
//! the retained release predates the native renderer. Neither is a runtime
//! dependency of this package; a missing child only means that version is not
//! claimed here.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, ensure};
use serde_json::{Value, json};
use sloray_content::render_queue::{Artifact, Job};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};

const FRAME_LIMIT: usize = 32 * 1024 * 1024;
const RENDER_TIMEOUT: Duration = Duration::from_secs(45);
const START_TIMEOUT: Duration = Duration::from_secs(20);

/// Where a retained release can render its own version.
#[derive(Clone)]
enum Entry {
    /// A release from before ADR-0076: `node render-worker.mjs --worker`.
    Legacy(PathBuf),
    /// A native release: `<bin>/sloray render-worker --worker`.
    Native(PathBuf),
}

pub(crate) struct Children {
    own: String,
    entries: BTreeMap<String, Entry>,
    children: BTreeMap<String, Renderer>,
}

struct Renderer {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Children {
    /// Discover retained releases next to the running binary or next to the
    /// deprecated `--entry` hint. Both are best-effort: a development checkout
    /// simply has no other versions to drive.
    pub(crate) fn discover(own: &str, hint: &Path) -> Self {
        let mut entries = BTreeMap::new();
        for releases in roots(hint) {
            let Ok(dir) = std::fs::read_dir(&releases) else {
                continue;
            };
            for release in dir.flatten() {
                if !release.file_type().is_ok_and(|kind| kind.is_dir()) {
                    continue;
                }
                let dist = release.path().join("web/dist/server");
                let Ok(stamp) = std::fs::read_to_string(dist.join("render-worker.version")) else {
                    continue;
                };
                let version = stamp.trim();
                if version == own || version.len() != 64 || entries.contains_key(version) {
                    continue;
                }
                let legacy = dist.join("render-worker.mjs");
                let native = release.path().join("bin/sloray");
                let entry = if legacy.is_file() {
                    Entry::Legacy(legacy)
                } else if native.is_file() {
                    Entry::Native(native)
                } else {
                    continue;
                };
                entries.insert(version.to_owned(), entry);
            }
        }
        Self {
            own: own.to_owned(),
            entries,
            children: BTreeMap::new(),
        }
    }

    /// Versions this worker may claim, most preferred first.
    pub(crate) fn versions(&self) -> Vec<String> {
        let mut versions = vec![self.own.clone()];
        versions.extend(self.entries.keys().cloned());
        versions
    }

    /// Render a job for another retained version through that release.
    pub(crate) async fn render(&mut self, job: &Job) -> Result<Artifact> {
        ensure!(
            job.renderer_version != self.own,
            "own renderer must use the in-process path"
        );
        if !self.children.contains_key(&job.renderer_version) {
            let entry = self
                .entries
                .get(&job.renderer_version)
                .cloned()
                .context("找不到该版本的渲染发布包")?;
            let renderer = start(&entry, &job.renderer_version).await?;
            self.children.insert(job.renderer_version.clone(), renderer);
        }
        let renderer = self
            .children
            .get_mut(&job.renderer_version)
            .context("缺少渲染子进程")?;
        let result = renderer.render(job).await;
        if result.is_err() {
            // A timeout can leave a late frame on stdout. Discard this child
            // before retrying, exactly like the previous implementation.
            self.children.remove(&job.renderer_version);
        }
        result
    }

    /// Stop claiming a version whose retained release cannot start.
    pub(crate) fn abandon(&mut self, version: &str) {
        self.entries.remove(version);
        self.children.remove(version);
    }
}

/// Release directories to scan: the running binary's layout and, if it points
/// into one, the deprecated entry path's layout.
fn roots(hint: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(executable) = std::env::current_exe() {
        // <releases>/vX/bin/sloray
        if let Some(releases) = executable
            .parent()
            .and_then(Path::parent)
            .and_then(Path::parent)
            && releases.file_name().is_some_and(|name| name == "releases")
        {
            roots.push(releases.to_owned());
        }
    }
    if let Ok(entry) = hint.canonicalize()
        && let Some(releases) = entry
            .ancestors()
            .find(|ancestor| ancestor.file_name().is_some_and(|name| name == "releases"))
        && !roots.iter().any(|root| root == releases)
    {
        roots.push(releases.to_owned());
    }
    roots
}

async fn start(entry: &Entry, version: &str) -> Result<Renderer> {
    let mut command = match entry {
        Entry::Legacy(worker) => {
            let node = std::env::var_os("NODE_BIN").unwrap_or_else(|| "node".into());
            let mut command = Command::new(node);
            command.arg(worker).arg("--worker");
            command
        }
        Entry::Native(binary) => {
            let mut command = Command::new(binary);
            command.args(["render-worker", "--worker"]);
            command
        }
    };
    let mut child = command
        .env_clear()
        .env("NODE_ENV", "production")
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .context("无法启动保留版本的渲染器")?;
    let input = child.stdin.take().context("渲染器输入管道不可用")?;
    let mut output = BufReader::new(child.stdout.take().context("渲染器输出管道不可用")?);
    let ready = timeout(START_TIMEOUT, read_frame(&mut output))
        .await
        .context("渲染器握手超时")??;
    ensure!(
        ready["ready"] == true && ready["renderer_version"].as_str() == Some(version),
        "保留版本的渲染器指纹不匹配"
    );
    Ok(Renderer {
        _child: child,
        input,
        output,
    })
}

impl Renderer {
    async fn render(&mut self, job: &Job) -> Result<Artifact> {
        let frame = serde_json::to_vec(&json!({
            "kind": job.kind,
            "document_id": job.document_id,
            "source_version": job.source_version,
            "source": job.source,
            "previous": job.previous,
        }))?;
        ensure!(frame.len() < FRAME_LIMIT, "渲染请求超出限制");
        timeout(RENDER_TIMEOUT, async {
            self.input.write_all(&frame).await?;
            self.input.write_all(b"\n").await?;
            self.input.flush().await?;
            let mut result = read_frame(&mut self.output).await?;
            ensure!(result.get("error").is_none(), "保留版本的渲染器报告失败");
            let manifest = result["manifest"].take();
            ensure!(
                manifest.is_object()
                    && manifest["kind"] == job.kind
                    && manifest["format"] == 1
                    && manifest["renderer_version"] == job.renderer_version,
                "保留版本的渲染器返回了不匹配的成品"
            );
            let media_ids = serde_json::from_value(result["media_ids"].take())
                .map_err(|_| anyhow!("保留版本的渲染器媒体引用无效"))?;
            Ok(Artifact {
                manifest,
                media_ids,
            })
        })
        .await
        .context("渲染任务超时")?
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn release(root: &Path, name: &str, version: &str, layout: &str) {
        let dir = root.join("releases").join(name);
        let server = dir.join("web/dist/server");
        std::fs::create_dir_all(&server).expect("server dir");
        std::fs::write(server.join("render-worker.version"), format!("{version}\n"))
            .expect("stamp");
        match layout {
            "legacy" => {
                std::fs::write(server.join("render-worker.mjs"), "export {};\n").expect("worker");
            }
            "native" => {
                std::fs::create_dir_all(dir.join("bin")).expect("bin");
                std::fs::write(dir.join("bin/sloray"), "").expect("binary");
            }
            _ => {}
        }
    }

    #[test]
    fn discovery_keeps_only_versions_this_process_can_drive() {
        let root = std::env::temp_dir().join(format!(
            "sloray-render-versions-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let own = "a".repeat(64);
        let legacy = "b".repeat(64);
        let native = "c".repeat(64);
        let unknown = "d".repeat(64);
        release(&root, "v1.1.0", &legacy, "legacy");
        release(&root, "v1.2.0", &native, "native");
        release(&root, "v1.3.0", &unknown, "none");
        release(&root, "v1.4.0", &own, "native");
        std::fs::write(
            root.join("releases/v1.4.0/web/dist/server/render-worker.mjs"),
            "export {};\n",
        )
        .expect("hint");

        let hint = root.join("releases/v1.4.0/web/dist/server/render-worker.mjs");
        let children = Children::discover(&own, &hint);
        let versions = children.versions();
        assert_eq!(versions, vec![own.clone(), legacy.clone(), native.clone()]);
        assert!(matches!(
            children.entries.get(&legacy),
            Some(Entry::Legacy(_))
        ));
        assert!(matches!(
            children.entries.get(&native),
            Some(Entry::Native(_))
        ));
        assert!(!children.entries.contains_key(&unknown));
        let _ = std::fs::remove_dir_all(&root);
    }
}
