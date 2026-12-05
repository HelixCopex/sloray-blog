//! Private, bounded IPC with the bundled TypeScript and comment renderers.
//! Neither operation executes user-authored code.
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use crate::article_artifact::{RenderedBlock, TocHeading};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::Mutex,
    time::timeout,
};

const PROTOCOL: u8 = 1;
const INPUT_LIMIT: usize = 512_000;
const FRAME_LIMIT: usize = 8 * 1024 * 1024;
const START_TIMEOUT: Duration = Duration::from_secs(10);
const CALL_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) struct Compiler {
    entry: PathBuf,
    worker: Mutex<Option<Worker>>,
}

pub(super) enum Document {
    Ready(String),
    Invalid(Option<String>),
}

/// Startup-only registry. Shells using the same release entrypoint share one
/// lazy child process instead of each starting a separate Node runtime.
#[derive(Default)]
pub(crate) struct Compilers(BTreeMap<PathBuf, Arc<Compiler>>);

impl Compilers {
    pub(crate) fn for_shell(&mut self, dir: &Path) -> Option<Arc<Compiler>> {
        let entry = if std::env::var_os("SLORAY_NATIVE_WEB_DIR").is_some() {
            // The complete profile only uses artifacts from this release.
            dir.join("../embed-worker.mjs")
        } else {
            std::env::var_os("SLORAY_EMBED_ENTRY")
                .map_or_else(|| dir.join("../embed-worker.mjs"), PathBuf::from)
        };
        self.for_entry(&entry)
    }

    fn for_entry(&mut self, entry: &Path) -> Option<Arc<Compiler>> {
        let entry = entry.canonicalize().ok()?;
        entry.is_file().then(|| {
            Arc::clone(self.0.entry(entry.clone()).or_insert_with(|| {
                Arc::new(Compiler {
                    entry,
                    worker: Mutex::new(None),
                })
            }))
        })
    }
}

impl Compiler {
    pub(super) async fn document(&self, html: &str, css: &str, ts: &str) -> Result<Document> {
        ensure!(
            html.len()
                .saturating_add(css.len())
                .saturating_add(ts.len())
                <= INPUT_LIMIT,
            "embed input too large"
        );
        match self.request::<Reply>(Input { html, css, ts }).await? {
            Reply::Rendered { srcdoc } => Ok(Document::Ready(srcdoc)),
            Reply::Rejected {
                error: WorkerError::Compile,
                message,
            } => Ok(Document::Invalid(message)),
            Reply::Rejected { .. } => anyhow::bail!("embed compiler rejected the request"),
        }
    }

    pub(super) async fn comments(&self, sources: &[&str]) -> Result<Vec<String>> {
        ensure!(
            sources.len() <= 20
                && sources.iter().map(|source| source.len()).sum::<usize>() <= INPUT_LIMIT,
            "comment preview batch too large"
        );
        if sources.is_empty() {
            return Ok(Vec::new());
        }
        let reply: Comments = self
            .request(CommentInput {
                kind: "comment_preview",
                sources,
            })
            .await?;
        ensure!(
            reply.comments.len() == sources.len(),
            "comment preview result count mismatch"
        );
        Ok(reply.comments)
    }

    pub(super) async fn editor_preview(&self, markdown: &str) -> Result<EditorPreview> {
        self.render_preview(markdown, true, false, false).await
    }

    pub(super) async fn render_preview(
        &self,
        markdown: &str,
        source_positions: bool,
        measure_diagrams: bool,
        all_images: bool,
    ) -> Result<EditorPreview> {
        ensure!(
            markdown.len() <= 2_100_000,
            "editor preview source too large"
        );
        let response: EditorPreviewReply = self
            .request(serde_json::json!({
                "kind": "editor_preview", "markdown": markdown,
                "source_positions": source_positions,
                "measure_diagrams": measure_diagrams,
                "all_images": all_images,
            }))
            .await?;
        ensure!(
            response.preview.images.is_array(),
            "invalid editor preview image list"
        );
        Ok(response.preview)
    }

    async fn request<R: DeserializeOwned>(&self, input: impl Serialize) -> Result<R> {
        let mut guard = timeout(START_TIMEOUT + CALL_TIMEOUT, self.worker.lock())
            .await
            .context("embed compiler is busy")?;
        // Own the child until a complete reply arrives. On cancellation or a
        // broken frame the child is killed and cannot answer the next request.
        let mut worker = match guard.take() {
            Some(worker) => worker,
            None => timeout(START_TIMEOUT, Worker::start(&self.entry))
                .await
                .context("embed compiler startup timeout")??,
        };
        let reply = timeout(CALL_TIMEOUT, worker.request(input))
            .await
            .context("embed compiler response timeout")??;
        *guard = Some(worker);
        Ok(reply)
    }

    pub(super) async fn page_preview(
        &self,
        blocks: Vec<PageMarkdown<'_>>,
    ) -> Result<BTreeMap<i32, RenderedBlock>> {
        if blocks.is_empty() {
            return Ok(BTreeMap::new());
        }
        let expected: Vec<_> = blocks.iter().map(|block| block.index).collect();
        let response: PagePreviewReply = self
            .request(PagePreviewInput {
                kind: "page_preview",
                blocks,
            })
            .await?;
        ensure!(
            response.blocks.iter().map(|block| block.index).eq(expected),
            "page preview block indexes do not match the request"
        );
        Ok(response
            .blocks
            .into_iter()
            .map(|block| {
                (
                    block.index,
                    RenderedBlock {
                        code: block.code,
                        headings: block.headings,
                    },
                )
            })
            .collect())
    }
}

#[derive(Serialize)]
pub(super) struct PageMarkdown<'a> {
    pub index: i32,
    pub markdown: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_prefix: Option<String>,
}

#[derive(Serialize)]
struct PagePreviewInput<'a> {
    kind: &'static str,
    blocks: Vec<PageMarkdown<'a>>,
}

#[derive(Deserialize)]
struct PagePreviewReply {
    blocks: Vec<PagePreviewBlock>,
}

#[derive(Deserialize)]
struct PagePreviewBlock {
    index: i32,
    code: String,
    headings: Vec<TocHeading>,
}

#[derive(Serialize)]
struct Input<'a> {
    html: &'a str,
    css: &'a str,
    ts: &'a str,
}

#[derive(Serialize)]
struct CommentInput<'a> {
    kind: &'static str,
    sources: &'a [&'a str],
}

#[derive(Deserialize)]
struct Comments {
    comments: Vec<String>,
}

#[derive(Deserialize)]
struct EditorPreviewReply {
    preview: EditorPreview,
}

#[derive(Deserialize)]
pub(super) struct EditorPreview {
    pub html: String,
    pub images: serde_json::Value,
    pub character_count: usize,
    #[serde(default)]
    pub diagrams: Option<Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
struct Ready {
    ready: bool,
    protocol: u8,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Reply {
    Rendered {
        srcdoc: String,
    },
    Rejected {
        error: WorkerError,
        message: Option<String>,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum WorkerError {
    Compile,
    Invalid,
    RenderFailed,
}

struct Worker {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Worker {
    async fn start(entry: &Path) -> Result<Self> {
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
            .context("cannot start embed compiler")?;
        let input = child
            .stdin
            .take()
            .context("embed compiler input unavailable")?;
        let mut output = BufReader::new(
            child
                .stdout
                .take()
                .context("embed compiler output unavailable")?,
        );
        let ready: Ready = frame(&mut output).await?;
        ensure!(
            ready.ready && ready.protocol == PROTOCOL,
            "embed compiler protocol mismatch"
        );
        Ok(Self {
            _child: child,
            input,
            output,
        })
    }

    async fn request<R: DeserializeOwned>(&mut self, input: impl Serialize) -> Result<R> {
        let mut message = serde_json::to_vec(&input)?;
        ensure!(message.len() < FRAME_LIMIT, "embed request frame too large");
        message.push(b'\n');
        self.input.write_all(&message).await?;
        self.input.flush().await?;
        frame(&mut self.output).await
    }
}

async fn frame<T: DeserializeOwned>(output: &mut (impl AsyncBufReadExt + Unpin)) -> Result<T> {
    let mut message = Vec::new();
    output
        .take(FRAME_LIMIT as u64)
        .read_until(b'\n', &mut message)
        .await?;
    ensure!(
        message.last() == Some(&b'\n'),
        "incomplete embed compiler frame"
    );
    serde_json::from_slice(&message).context("invalid embed compiler reply")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_lazy_worker_per_entry_in_the_same_profile() {
        let entry = std::env::current_exe().unwrap();
        let alias = entry
            .parent()
            .unwrap()
            .join(".")
            .join(entry.file_name().unwrap());
        let mut compilers = Compilers::default();
        let a = compilers.for_entry(&entry).unwrap();
        let b = compilers.for_entry(&alias).unwrap();
        assert!(Arc::ptr_eq(&a, &b));
        assert!(a.worker.try_lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn framed_replies_require_a_newline() {
        let mut input =
            BufReader::new(&b"{\"ready\":true,\"protocol\":1}\n{\"srcdoc\":\"doc\"}"[..]);
        let ready: Ready = frame(&mut input).await.unwrap();
        assert!(ready.ready && ready.protocol == PROTOCOL);
        assert!(frame::<Reply>(&mut input).await.is_err());
    }
}
