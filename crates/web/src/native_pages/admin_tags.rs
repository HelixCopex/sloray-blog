//! Admin tag link editing is a same-origin form; reads happen only after an admin check.
use std::{fmt::Write, path::Path};

use axum::{
    body::Bytes,
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use sloray_content::{
    Actor, Error,
    dto::Tag,
    tag_links::{self, AdminTagPage, UpdateTagLink},
};

use super::{
    public_shell::{PageView, PublicChrome, PublicShell},
    template::Template,
};
use crate::{html::escape, routes::session, state::AppState};

const UNAVAILABLE: &str = "标签服务暂时不可用，请稍后重试。";

pub(crate) struct AdminTagsShell {
    allowed: PublicShell,
    unavailable: PublicShell,
    filter: Template,
}

impl AdminTagsShell {
    pub(crate) fn load(dir: &Path) -> anyhow::Result<Self> {
        Ok(Self {
            allowed: PublicShell::load_admin(
                dir,
                "admin-tags.html",
                "<!--sl:slot:admin-tags-body-->",
            )?,
            unavailable: PublicShell::load_admin(
                dir,
                "admin-tags-unavailable.html",
                "<!--sl:slot:admin-tags-body-->",
            )?,
            filter: Template::parse(
                &std::fs::read_to_string(dir.join("partials/admin-tags-filter.html"))?,
                &[("__SLORAY_ADMIN_TAGS_QUERY__", 1)],
            )?,
        })
    }

    pub(crate) async fn respond(
        &self,
        state: &AppState,
        uri: &Uri,
        headers: &HeaderMap,
        method: &Method,
        body: Bytes,
    ) -> Response {
        let params: Vec<_> =
            url::form_urlencoded::parse(uri.query().unwrap_or_default().as_bytes()).collect();
        let get = |name: &str| {
            params
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_ref())
        };
        let q = get("q").unwrap_or("").to_string();
        let after = get("after").and_then(|value| uuid::Uuid::parse_str(value).ok());
        let saved = get("saved").is_some();

        let user = match session::optional_user(state, headers).await {
            Ok(Some(user)) if user.is_admin() => user,
            Ok(Some(_)) => {
                return (
                    StatusCode::FORBIDDEN,
                    [(header::CACHE_CONTROL, "no-store")],
                    "权限不足",
                )
                    .into_response();
            }
            Ok(None) => {
                let chrome = PublicChrome::load_admin_redirect(state).await;
                let mut response =
                    chrome.response(StatusCode::FOUND, String::new(), "no-store", headers);
                response
                    .headers_mut()
                    .insert(header::LOCATION, HeaderValue::from_static("/login"));
                return response;
            }
            Err(error) => {
                tracing::warn!(%error, "administrator tag session unavailable");
                let mut chrome = PublicChrome::load_admin_guest(state).await;
                chrome.session = None;
                let body = page_body(&self.filter, &q, &notice_problem(UNAVAILABLE), None, "");
                return self.render(
                    &self.unavailable,
                    &chrome,
                    headers,
                    "",
                    body,
                    StatusCode::SERVICE_UNAVAILABLE,
                );
            }
        };
        let actor = Actor {
            id: user.id,
            admin: true,
        };
        let csrf = session::csrf_token(headers);
        let (chrome, listing) = tokio::join!(PublicChrome::load_admin(state, user.id), async {
            let db = state.db().await?;
            Ok::<_, crate::AppError>(tag_links::admin_list(&db, actor, &q, after).await?)
        });
        let (status, list, notice) = match listing {
            Ok(list) => (
                StatusCode::OK,
                Some(list),
                if saved { ok_notice() } else { String::new() },
            ),
            Err(error) => {
                tracing::warn!(%error, "administrator tag list unavailable");
                let message = match &error {
                    crate::AppError::Validation(message) => message.clone(),
                    _ => UNAVAILABLE.to_string(),
                };
                let code = error.into_response().status();
                (code, None, notice_problem(&message))
            }
        };

        if method == Method::POST
            && let Some(response) = self
                .edit(
                    state,
                    &chrome,
                    headers,
                    &user.display_name,
                    actor,
                    &q,
                    after,
                    &csrf,
                    &body,
                )
                .await
        {
            return response;
        }
        let body = page_body(&self.filter, &q, &notice, list.as_ref(), &csrf);
        self.render(
            &self.allowed,
            &chrome,
            headers,
            &user.display_name,
            body,
            status,
        )
    }

    #[allow(clippy::too_many_arguments)]
    async fn edit(
        &self,
        state: &AppState,
        chrome: &PublicChrome,
        headers: &HeaderMap,
        name: &str,
        actor: Actor,
        q: &str,
        after: Option<uuid::Uuid>,
        csrf: &str,
        body: &[u8],
    ) -> Option<Response> {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(body).into_owned().collect();
        let field = |key: &str| {
            form.iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.as_str())
        };
        let token = field("csrf_token").unwrap_or_default();
        if csrf.len() != 64 || !sloray_auth::constant_time_eq(csrf.as_bytes(), token.as_bytes()) {
            return Some(
                (
                    StatusCode::FORBIDDEN,
                    [(header::CACHE_CONTROL, "no-store")],
                    "权限不足",
                )
                    .into_response(),
            );
        }
        let Some(id) = valid_id(field("id").unwrap_or_default()) else {
            let list = self.list(state, actor, q, after).await;
            let body = page_body(
                &self.filter,
                q,
                &notice_problem("标签标识无效。"),
                list.as_ref(),
                csrf,
            );
            return Some(self.render(
                &self.allowed,
                chrome,
                headers,
                name,
                body,
                StatusCode::BAD_REQUEST,
            ));
        };
        let slug = field("slug").unwrap_or_default().trim().to_string();
        let previous_slug = field("previous_slug").unwrap_or_default().to_string();
        let db = match state.db().await {
            Ok(db) => db,
            Err(error) => {
                let body = page_body(&self.filter, q, &notice_problem(UNAVAILABLE), None, csrf);
                return Some(self.render(
                    &self.allowed,
                    chrome,
                    headers,
                    name,
                    body,
                    error.into_response().status(),
                ));
            }
        };
        match tag_links::update(
            &db,
            actor,
            id,
            UpdateTagLink {
                slug,
                previous_slug,
            },
        )
        .await
        {
            Ok(tag) => {
                let mut next = url::form_urlencoded::Serializer::new(String::new());
                if !q.is_empty() {
                    next.append_pair("q", q);
                }
                if let Some(cursor) = after {
                    next.append_pair("after", &cursor.to_string());
                }
                next.append_pair("saved", &tag.id.to_string());
                let mut response =
                    chrome.response(StatusCode::SEE_OTHER, String::new(), "no-store", headers);
                if let Ok(location) =
                    format!("/admin/tags?{}#tag-{}", next.finish(), tag.id).parse()
                {
                    response.headers_mut().insert(header::LOCATION, location);
                }
                Some(response)
            }
            Err(error) => {
                let (code, message) = content_problem(error);
                let list = self.list(state, actor, q, after).await;
                let body = page_body(
                    &self.filter,
                    q,
                    &notice_problem(&message),
                    list.as_ref(),
                    csrf,
                );
                Some(self.render(&self.allowed, chrome, headers, name, body, code))
            }
        }
    }

    async fn list(
        &self,
        state: &AppState,
        actor: Actor,
        q: &str,
        after: Option<uuid::Uuid>,
    ) -> Option<AdminTagPage> {
        let db = state.db().await.ok()?;
        tag_links::admin_list(&db, actor, q, after).await.ok()
    }

    fn render(
        &self,
        template: &PublicShell,
        chrome: &PublicChrome,
        headers: &HeaderMap,
        name: &str,
        body: String,
        status: StatusCode,
    ) -> Response {
        let page = PageView {
            title: "标签管理".into(),
            description: None,
            canonical_path: "/admin/tags".into(),
            body,
            status,
            dock_kind: "admin",
        };
        chrome.response(
            status,
            template.render_admin(&page, chrome, name),
            "no-store",
            headers,
        )
    }
}

fn content_problem(error: Error) -> (StatusCode, String) {
    match error {
        Error::Conflict => (
            StatusCode::CONFLICT,
            "链接名已被占用，或这个标签已在别处修改。请核对当前地址后重试。".into(),
        ),
        Error::Validation(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
        Error::NotFound => (StatusCode::NOT_FOUND, "标签不存在。".into()),
        Error::Forbidden => (StatusCode::FORBIDDEN, "权限不足".into()),
        Error::Database(_) => (StatusCode::SERVICE_UNAVAILABLE, UNAVAILABLE.into()),
    }
}

fn valid_id(id: &str) -> Option<uuid::Uuid> {
    (id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'))
        .then(|| uuid::Uuid::parse_str(id).ok())
        .flatten()
}

fn notice_problem(message: &str) -> String {
    format!(
        r#"<p class="notice err" role="alert">{}</p>"#,
        escape(message)
    )
}

fn ok_notice() -> String {
    r#"<p class="notice ok" role="status">标签链接已保存。</p>"#.into()
}

fn page_body(
    filter: &Template,
    q: &str,
    notice: &str,
    list: Option<&AdminTagPage>,
    csrf: &str,
) -> String {
    let mut body = filter.render(&[&escape(q)]);
    body.push_str(notice);
    match list {
        Some(list) if list.items.is_empty() => {
            let message = if q.is_empty() {
                "还没有标签。在文章编辑器中为文章填写标签后，可以在此设置链接名。"
            } else {
                "没有找到匹配的标签。"
            };
            let _ = write!(body, r#"<p class="card card-filled">{message}</p>"#);
        }
        Some(list) => {
            body.push_str(r#"<ul class="manage-tags" data-admin-tags>"#);
            for tag in &list.items {
                render_tag(&mut body, tag, csrf);
            }
            body.push_str("</ul>");
            if let Some(cursor) = list.next_after {
                let mut next = url::form_urlencoded::Serializer::new(String::new());
                if !q.is_empty() {
                    next.append_pair("q", q);
                }
                next.append_pair("after", &cursor.to_string());
                let _ = write!(
                    body,
                    r#"<a class="button-link outlined" href="/admin/tags?{}">下一页</a>"#,
                    escape(&next.finish())
                );
            }
        }
        None => {}
    }
    body
}

fn render_tag(body: &mut String, tag: &Tag, csrf: &str) {
    let name = escape(&tag.name);
    let _ = write!(
        body,
        r##"<li id="tag-{}" data-admin-tags><div class="identity" data-admin-tags><span class="tag-icon" data-admin-tags><svg class="icon" data-icon="tag" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-tag"></use></svg></span><div data-admin-tags><strong>{name}</strong><span class="current-path" data-admin-tags>/tags/{}</span></div></div>"##,
        tag.id,
        escape(&tag.slug)
    );
    let _ = write!(
        body,
        r#"<form method="post" class="tag-edit" data-admin-tags action="/admin/tags"><input type="hidden" name="id" data-admin-tags value="{}" /><input type="hidden" name="previous_slug" data-admin-tags value="{}" /><input type="hidden" name="csrf_token" data-admin-tags value="{}" /><input aria-label="{name}的链接名" name="slug" data-admin-tags value="{}" required maxlength="160" autocomplete="off" spellcheck="false" /><button class="tonal" data-admin-tags type="submit" aria-label="保存{name}的链接名">保存</button></form></li>"#,
        tag.id,
        escape(&tag.slug),
        escape(csrf),
        escape(&tag.slug)
    );
}
