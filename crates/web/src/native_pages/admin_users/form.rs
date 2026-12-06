//! Presentation of the account form and its non-secret fields.
use std::fmt::Write;

use sloray_auth::profile::AccountAvatar;

use super::{AVATAR_IMAGE, AvatarOption, OPTIONS, source_str};
use crate::html::escape;

fn icon(name: &str) -> String {
    let name = escape(name);
    format!(
        r##"<svg class="icon" data-icon="{name}" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-{name}"></use></svg>"##
    )
}

pub(super) fn page_body(
    user: &sloray_store::entity::users::Model,
    csrf: &str,
    avatar: Option<&AccountAvatar>,
    avatar_error: Option<&str>,
    error: Option<&str>,
    saved: bool,
    draft: Option<&[(String, String)]>,
) -> String {
    let mut body = String::new();
    if let Some(error) = error {
        let _ = write!(
            body,
            r#"<p class="notice err" role="alert">{}</p>"#,
            escape(error)
        );
    } else if saved {
        body.push_str(r#"<p class="notice ok" role="status">头像已保存。</p>"#);
    }
    body.push_str(r#"<div class="account-panels">"#);
    render_avatar_section(&mut body, user, csrf, avatar, avatar_error, draft);
    render_password_section(&mut body, user, csrf);
    body.push_str("</div>");
    body
}

fn render_avatar_section(
    body: &mut String,
    user: &sloray_store::entity::users::Model,
    csrf: &str,
    avatar: Option<&AccountAvatar>,
    avatar_error: Option<&str>,
    draft: Option<&[(String, String)]>,
) {
    let first = user
        .display_name
        .chars()
        .next()
        .map(String::from)
        .unwrap_or_default();
    body.push_str(r#"<section class="account-panel" aria-labelledby="avatar-heading"><h2 id="avatar-heading">个人头像</h2><div class="account-identity"><span class="account-avatar" aria-hidden="true">"#);
    body.push_str(&escape(&first));
    if avatar.is_some_and(|a| a.has_avatar) {
        let _ = write!(
            body,
            r#"<img width="64" height="64" alt="" data-account-image src="{AVATAR_IMAGE}" /></span>"#
        );
    } else {
        body.push_str(r#"<img width="64" height="64" alt="" data-account-image hidden /></span>"#);
    }
    let _ = write!(
        body,
        r#"<div><strong>{}</strong><p>{}</p></div></div>"#,
        escape(&user.display_name),
        escape(&user.email)
    );
    if let Some(error) = avatar_error {
        let _ = write!(
            body,
            r#"<p class="notice err" role="alert">{}</p>"#,
            escape(error)
        );
    }
    if let Some(avatar) = avatar {
        let selected = draft
            .and_then(|form| {
                form.iter()
                    .find(|(k, _)| k == "source")
                    .map(|(_, v)| v.as_str())
            })
            .unwrap_or_else(|| source_str(avatar.source));
        let _ = write!(
            body,
            r#"<form method="post" enctype="application/x-www-form-urlencoded" action="/admin/users" id="account-avatar" aria-labelledby="avatar-heading"><input type="hidden" name="csrf_token" value="{}" /><input type="hidden" name="section" value="avatar" /><fieldset class="avatar-options"><legend>评论头像来源</legend>"#,
            escape(csrf)
        );
        for option in &OPTIONS {
            render_option(body, option, avatar, selected, draft);
        }
        let _ = write!(
            body,
            r###"</fieldset><button type="submit" class="filled">{}保存头像</button></form>"###,
            icon("save")
        );
    }
    body.push_str("</section>");
}

fn render_option(
    body: &mut String,
    option: &AvatarOption,
    avatar: &AccountAvatar,
    selected: &str,
    draft: Option<&[(String, String)]>,
) {
    let source = source_str(option.source);
    body.push_str(r#"<div class="avatar-option"><label class="avatar-choice">"#);
    let _ = write!(
        body,
        r#"<input type="radio" name="source" value="{source}"{} required />"#,
        if selected == source { " checked" } else { "" }
    );
    let _ = write!(body, r#"<span>{}"#, escape(option.name));
    if let Some(hint) = option.hint {
        let _ = write!(body, "<small>{}</small>", escape(hint));
    }
    body.push_str("</span></label>");
    if let Some(link) = option.link {
        let _ = write!(
            body,
            r##"<a class="button-link text source-site" href="{link}" target="_blank" rel="noopener noreferrer" aria-label="打开 {} 官网（新标签页）">官网{}</a>"##,
            escape(option.name),
            icon("arrow_outward")
        );
    }
    if let Some(label) = option.field {
        let value = draft
            .and_then(|form| {
                form.iter()
                    .find(|(k, _)| k == source)
                    .map(|(_, v)| v.as_str())
            })
            .map(str::to_string)
            .unwrap_or_else(|| {
                if source_str(avatar.source) == source {
                    avatar.identifier.clone()
                } else {
                    String::new()
                }
            });
        let mode = option.mode.unwrap_or("text");
        let _ = write!(
            body,
            r#"<div class="source-fields"><label for="avatar-{source}">{}</label><input id="avatar-{source}" name="{source}" type="text" inputmode="{mode}" autocapitalize="off" spellcheck="false" maxlength="254" value="{}" /></div>"#,
            escape(label),
            escape(&value)
        );
    }
    body.push_str("</div>");
}

fn render_password_section(
    body: &mut String,
    user: &sloray_store::entity::users::Model,
    csrf: &str,
) {
    let _ = write!(
        body,
        r#"<section class="account-panel" aria-labelledby="password-heading"><h2 id="password-heading">修改密码</h2><p class="account-help">修改后，所有已登录设备都需要使用新密码重新登录。</p><form method="post" enctype="application/x-www-form-urlencoded" action="/admin/users" id="account-password" aria-labelledby="password-heading"><input type="hidden" name="csrf_token" value="{}" /><input type="hidden" name="section" value="password" /><input type="text" autocomplete="username" value="{}" hidden /><label for="current-password">当前密码</label><input id="current-password" type="password" name="current_password" autocomplete="current-password" required maxlength="1024" /><label for="new-password">新密码</label><input id="new-password" type="password" name="new_password" autocomplete="new-password" required minlength="8" maxlength="1024" aria-describedby="password-length" /><p class="hint" id="password-length">至少 8 个字符。</p><label for="confirm-password">确认新密码</label><input id="confirm-password" type="password" name="confirm_password" autocomplete="new-password" required maxlength="1024" /><label class="show-passwords" hidden><input type="checkbox" data-show-passwords />显示密码</label><button type="submit" class="filled">更新密码</button></form></section>"#,
        escape(csrf),
        escape(&user.email)
    );
}
