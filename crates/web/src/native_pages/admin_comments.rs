//! Moderation reads are authenticated before loading raw pending comments.
use std::{collections::BTreeMap, path::Path};

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor,
    activity_dto::ReviewPage,
    comments,
    moderation::{self, ModerationPolicy},
};
use uuid::Uuid;

use super::{
    admin_comment_queue,
    article::content_not_ready,
    embed::Compiler,
    public_shell::{PageView, PublicChrome, PublicShell},
    template::Template,
};
use crate::{html::escape, routes::session, state::AppState};

pub(crate) struct AdminCommentsShell {
    allowed: PublicShell,
    unavailable: PublicShell,
    queue_header: Template,
    guest_header: Template,
    rules_header: Template,
    policy: Template,
    compiler: Option<std::sync::Arc<Compiler>>,
}

const BODY: &str = "<!--sl:slot:admin-comments-body-->";
const STATUS: &str = "__SLORAY_COMMENT_QUEUE_STATUS__";

impl AdminCommentsShell {
    pub(crate) fn load(
        dir: &Path,
        compiler: Option<std::sync::Arc<Compiler>>,
    ) -> anyhow::Result<Self> {
        let read = |name| std::fs::read_to_string(dir.join(name));
        Ok(Self {
            allowed: PublicShell::load_admin(dir, "admin-comments.html", BODY)?,
            unavailable: PublicShell::load_admin(dir, "admin-comments-unavailable.html", BODY)?,
            queue_header: Template::parse(
                &read("partials/admin-comments-queue-header.html")?,
                &[(STATUS, 1)],
            )?,
            guest_header: Template::parse(
                &read("partials/admin-comments-guest-header.html")?,
                &[],
            )?,
            rules_header: Template::parse(
                &read("partials/admin-comments-rules-header.html")?,
                &[(STATUS, 1)],
            )?,
            policy: Template::parse(
                &read("partials/comment-moderation-policy.html")?,
                &[
                    ("__SLORAY_POLICY_VERSION__", 1),
                    ("__SLORAY_POLICY_MAX_CHARS__", 1),
                    ("__SLORAY_POLICY_MAX_URLS__", 1),
                    ("__SLORAY_POLICY_MAX_QUOTES__", 1),
                    ("__SLORAY_POLICY_HOLD_TERMS__", 1),
                    (" __SLORAY_POLICY_ENABLED_ATTR__", 1),
                    (" __SLORAY_POLICY_ALLOW_READERS_ATTR__", 1),
                    (" __SLORAY_POLICY_ALLOW_GUESTS_ATTR__", 1),
                ],
            )?,
            compiler,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
    ) -> Response {
        let params: Vec<_> =
            url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()).collect();
        let param = |name| {
            params
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_ref())
        };
        let status = match param("status") {
            Some("approved") => "approved",
            Some("spam") => "spam",
            _ => "pending",
        };
        let rules = param("view") == Some("rules");
        let cursor = param("cursor").filter(|value| !value.is_empty());
        let (template, name, chrome, actor) = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.is_admin() => (
                &self.allowed,
                user.display_name,
                PublicChrome::load_admin(state, user.id).await,
                Some(Actor {
                    id: user.id,
                    admin: true,
                }),
            ),
            Ok(Some(_)) if rules => {
                return (
                    StatusCode::FORBIDDEN,
                    [
                        (header::CACHE_CONTROL, "no-store"),
                        (header::VARY, "Cookie"),
                    ],
                    "权限不足",
                )
                    .into_response();
            }
            Ok(Some(_)) => return crate::AppError::Forbidden.into_response(),
            Ok(None) => {
                let mut response = PublicChrome::load_admin_redirect(state).await.response(
                    StatusCode::FOUND,
                    String::new(),
                    "no-store",
                    headers,
                );
                response
                    .headers_mut()
                    .insert(header::LOCATION, HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "comment review session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                (&self.unavailable, String::new(), chrome, None)
            }
        };
        let mut body = if rules {
            self.rules_header.render(&[status])
        } else if actor.is_some() {
            self.queue_header.render(&[status])
        } else {
            self.guest_header.render(&[])
        };
        let (code, content) = if rules {
            let policy = match (actor, state.db().await) {
                (Some(actor), Ok(db)) => moderation::get(&db, actor).await.ok(),
                _ => None,
            };
            if let Some(policy) = policy {
                (StatusCode::OK, self.render_policy(&policy))
            } else {
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    r#"<p role="alert">审核规则暂时不可用。</p>"#.into(),
                )
            }
        } else {
            let queue = match (actor, state.db().await) {
                (Some(actor), Ok(db)) => comments::queue(&db, actor, status, cursor, 20).await.ok(),
                _ => None,
            };
            let previews = match &queue {
                Some(queue) => match self.previews(queue).await {
                    Ok(value) => value,
                    Err(error) => {
                        tracing::warn!(%error, "comment review preview unavailable");
                        return content_not_ready();
                    }
                },
                None => BTreeMap::new(),
            };
            (
                if queue.is_some() {
                    StatusCode::OK
                } else {
                    StatusCode::SERVICE_UNAVAILABLE
                },
                admin_comment_queue::render(queue.as_ref(), status, cursor.is_some(), &previews),
            )
        };
        body.push_str(&content);
        let page = PageView {
            title: if rules {
                "自动审核规则".into()
            } else {
                "评论审核".into()
            },
            description: None,
            canonical_path: "/admin/comments".into(),
            body,
            status: code,
            dock_kind: "admin",
        };
        chrome.response(
            code,
            template.render_admin(&page, &chrome, &name),
            "no-store",
            headers,
        )
    }

    fn render_policy(&self, policy: &ModerationPolicy) -> String {
        let checked = |value| if value { " checked" } else { "" };
        self.policy.render(&[
            &policy.version.to_string(),
            &policy.max_chars.to_string(),
            &policy.max_urls.to_string(),
            &policy.max_quotes.to_string(),
            &escape(&policy.hold_terms.join("\n")),
            checked(policy.enabled),
            checked(policy.allow_readers),
            checked(policy.allow_guests),
        ])
    }

    async fn previews(&self, queue: &ReviewPage) -> anyhow::Result<BTreeMap<Uuid, String>> {
        let (ids, sources): (Vec<_>, Vec<_>) = queue
            .items
            .iter()
            .filter(|item| item.body_format == "markdown_v1")
            .map(|item| (item.id, item.body_md.as_str()))
            .unzip();
        if sources.is_empty() {
            return Ok(BTreeMap::new());
        }
        let compiler = self
            .compiler
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("comment preview compiler missing"))?;
        Ok(ids
            .into_iter()
            .zip(compiler.comments(&sources).await?)
            .collect())
    }
}
