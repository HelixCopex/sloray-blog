//! Private, unsaved standalone page preview. No public snapshot is written.
use std::{collections::BTreeMap, error::Error as _, path::Path, time::Duration};

use axum::{
    body::{Body, to_bytes},
    extract::{FromRequest, Multipart, Request},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor,
    page_dto::{PageBlock, PreviewPageDesign},
    pages,
};

use super::{
    embed::{Compiler, PageMarkdown},
    public_shell::{PageView, PublicChrome, PublicShell},
    standalone_body::{Contents, StandaloneBody, compile_embeds},
};
use crate::{AppError, html::escape, routes::session, state::AppState};

pub(crate) const MAX_PREVIEW_BYTES: usize = 2_100_000;
const CACHE: &str = "private, no-store";
const PATH: &str = "/admin/pages/preview";
const BODY_SLOT: &str = "<!--sl:slot:page-preview-body-->";
const UNAVAILABLE: &str = "预览暂时不可用，请返回编辑器后重试。";
const FIELDS: [&str; 7] = [
    "csrf_token",
    "title",
    "summary",
    "slug",
    "body_md",
    "design",
    "dock_icon",
];

pub(crate) struct PagePreviewShell {
    layout: PublicShell,
    unavailable: PublicShell,
    body: StandaloneBody,
    compiler: Option<std::sync::Arc<Compiler>>,
}

impl PagePreviewShell {
    pub(crate) fn load(
        dir: &Path,
        compiler: Option<std::sync::Arc<Compiler>>,
    ) -> anyhow::Result<Self> {
        Ok(Self {
            layout: PublicShell::load(dir, "page-preview.html", BODY_SLOT)?,
            unavailable: PublicShell::load(dir, "page-preview-unavailable.html", BODY_SLOT)?,
            body: StandaloneBody::load(dir, true)?,
            compiler,
        })
    }

    pub(crate) async fn respond(&self, state: &AppState, request: Request) -> Response {
        if request.method() != Method::POST {
            return private(
                (
                    StatusCode::METHOD_NOT_ALLOWED,
                    [(header::ALLOW, "POST")],
                    "预览需从页面编辑器打开。",
                )
                    .into_response(),
            );
        }
        let (parts, body) = request.into_parts();
        let user = match session::optional_user(state, &parts.headers).await {
            Ok(Some(user)) if user.is_admin() => user,
            Ok(Some(_)) => {
                return private(
                    (StatusCode::FORBIDDEN, "只有管理员可以预览页面草稿。").into_response(),
                );
            }
            Ok(None) => {
                return private(
                    (StatusCode::FOUND, [(header::LOCATION, "/login")]).into_response(),
                );
            }
            Err(cause) => {
                tracing::warn!(%cause, "page preview session unavailable");
                let chrome = PublicChrome::load(state, &parts.headers).await;
                return self.problem(
                    &chrome,
                    &parts.headers,
                    StatusCode::SERVICE_UNAVAILABLE,
                    UNAVAILABLE,
                );
            }
        };
        let headers = parts.headers.clone();
        let body = match to_bytes(body, MAX_PREVIEW_BYTES).await {
            Ok(body) => body,
            Err(cause)
                if cause
                    .source()
                    .is_some_and(|source| source.is::<http_body_util::LengthLimitError>()) =>
            {
                return private((StatusCode::PAYLOAD_TOO_LARGE, "预览内容过长。").into_response());
            }
            Err(_) => {
                return private((StatusCode::BAD_REQUEST, "无法读取预览表单。").into_response());
            }
        };
        let fields = match read_form(state, Request::from_parts(parts, Body::from(body))).await {
            Ok(fields) => fields,
            Err(code) => return private((code, "预览表单格式无效。").into_response()),
        };
        let field = |name| fields.get(name).map_or("", String::as_str);
        if session::verify_form_csrf(&headers, field("csrf_token")).is_err() {
            return private((StatusCode::FORBIDDEN, "请刷新编辑器后重试。").into_response());
        }
        let chrome = PublicChrome::load_authenticated(state, user.id, user.is_admin()).await;
        let input = match serde_json::from_str(field("design")) {
            Ok(design) => PreviewPageDesign {
                design,
                body_md: field("body_md").into(),
            },
            Err(_) => {
                return self.problem(
                    &chrome,
                    &headers,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    UNAVAILABLE,
                );
            }
        };
        let body_md = input.body_md.clone();
        let design = match pages::preview_design(
            Actor {
                id: user.id,
                admin: true,
            },
            input,
        ) {
            Ok(design) => design,
            Err(error) => {
                return match AppError::from(error) {
                    AppError::Validation(message) => self.problem(
                        &chrome,
                        &headers,
                        StatusCode::UNPROCESSABLE_ENTITY,
                        &message,
                    ),
                    cause => {
                        tracing::warn!(%cause, "page preview design unavailable");
                        self.problem(
                            &chrome,
                            &headers,
                            StatusCode::SERVICE_UNAVAILABLE,
                            UNAVAILABLE,
                        )
                    }
                };
            }
        };
        let Some(compiler) = &self.compiler else {
            return self.problem(
                &chrome,
                &headers,
                StatusCode::SERVICE_UNAVAILABLE,
                UNAVAILABLE,
            );
        };
        let markdown = design
            .blocks
            .iter()
            .enumerate()
            .filter_map(|(index, block)| {
                let (text, anchor_prefix) = match block {
                    PageBlock::Body => (body_md.as_str(), None),
                    PageBlock::Markdown { text } => {
                        (text.as_str(), Some(format!("page:{}:", index + 1)))
                    }
                    _ => return None,
                };
                (!text.trim().is_empty()).then_some(PageMarkdown {
                    index: index as i32,
                    markdown: text,
                    anchor_prefix,
                })
            })
            .collect();
        let rendered = tokio::time::timeout(Duration::from_secs(15), async {
            let rendered = compiler.page_preview(markdown).await?;
            let embeds = compile_embeds(Some(compiler), &design).await?;
            Ok::<_, anyhow::Error>((rendered, embeds))
        })
        .await;
        let (rendered, embeds) = match rendered {
            Ok(Ok(output)) => output,
            _ => {
                return self.problem(
                    &chrome,
                    &headers,
                    StatusCode::SERVICE_UNAVAILABLE,
                    UNAVAILABLE,
                );
            }
        };
        let title = field("title").trim();
        let title = if title.is_empty() {
            "未命名页面"
        } else {
            title
        };
        let contents = Contents {
            title,
            summary: field("summary"),
            slug: field("slug"),
            dock_icon: pages::preview_icon(field("dock_icon")),
            design: &design,
            rendered: &rendered,
        };
        let Some(body) = self.body.render(&contents, &embeds) else {
            return self.problem(
                &chrome,
                &headers,
                StatusCode::SERVICE_UNAVAILABLE,
                UNAVAILABLE,
            );
        };
        let page = view(format!("预览 · {title}"), body, StatusCode::OK);
        private(chrome.response(
            page.status,
            self.layout.render(&page, &chrome, None),
            CACHE,
            &headers,
        ))
    }

    fn problem(
        &self,
        chrome: &PublicChrome,
        headers: &HeaderMap,
        status: StatusCode,
        message: &str,
    ) -> Response {
        let body = format!(
            r#"<p class="notice err" role="alert">{}</p>"#,
            escape(message)
        );
        let page = view("预览 · 页面".into(), body, status);
        private(chrome.response(
            status,
            self.unavailable.render(&page, chrome, None),
            CACHE,
            headers,
        ))
    }
}

async fn read_form(
    state: &AppState,
    request: Request,
) -> Result<BTreeMap<String, String>, StatusCode> {
    let mut fields = BTreeMap::new();
    if request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.split(';').next() == Some("application/x-www-form-urlencoded"))
    {
        let body = to_bytes(request.into_body(), MAX_PREVIEW_BYTES)
            .await
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        for (key, value) in url::form_urlencoded::parse(&body) {
            if FIELDS.contains(&key.as_ref()) {
                fields
                    .entry(key.into_owned())
                    .or_insert_with(|| value.into_owned());
            }
        }
        return Ok(fields);
    }
    let mut form = Multipart::from_request(request, state)
        .await
        .map_err(|error| error.status())?;
    while let Some(field) = form.next_field().await.map_err(|error| error.status())? {
        if let Some(name) = field
            .name()
            .filter(|name| FIELDS.contains(name))
            .map(str::to_string)
        {
            if field.file_name().is_some() {
                return Err(StatusCode::BAD_REQUEST);
            }
            let value = field.text().await.map_err(|error| error.status())?;
            fields.entry(name).or_insert(value);
        }
    }
    Ok(fields)
}

fn private(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(CACHE));
    response
        .headers_mut()
        .insert("x-robots-tag", HeaderValue::from_static("noindex"));
    response
        .headers_mut()
        .insert(header::VARY, HeaderValue::from_static("Cookie"));
    response
}

fn view(title: String, body: String, status: StatusCode) -> PageView {
    PageView {
        title,
        description: None,
        canonical_path: PATH.into(),
        body,
        status,
        dock_kind: "other",
    }
}
