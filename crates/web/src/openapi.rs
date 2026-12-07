use crate::routes::friend_requests;
use crate::routes::{
    activity, captcha, comment_auth, content, guestbook, media, rendering, search, session,
    settings, site, site_pages, tag_links, themes, users,
};
use utoipa::OpenApi;

#[derive(OpenApi)]
#[openapi(
    components(schemas(
        crate::error::ErrorBody,
        crate::error::ErrorDetail,
        sloray_content::friend_requests::RequestStatus
    )),
    paths(
        content::list_posts,
        rendering::read,
        friend_requests::submit,
        friend_requests::queue,
        friend_requests::review,
        guestbook::list,
        guestbook::avatar,
        guestbook::create,
        guestbook::queue,
        guestbook::moderate,
        guestbook::delete,
        content::get_post,
        content::tag_directory,
        content::list_tags,
        content::tag_network,
        tag_links::public_tag,
        tag_links::admin_list,
        tag_links::update,
        content::admin_posts,
        content::admin_post,
        content::create_post,
        content::update_post,
        content::delete_post,
        content::list_revisions,
        site_pages::list,
        site_pages::public_page,
        site_pages::admin_list,
        site_pages::detail,
        site_pages::create,
        site_pages::update,
        site_pages::delete,
        site_pages::revisions,
        site_pages::validate_design,
        themes::public,
        themes::list,
        themes::create,
        themes::update,
        themes::activate,
        themes::delete,
        session::session,
        settings::read,
        settings::update,
        settings::update_site,
        captcha::challenge,
        captcha::verify,
        captcha::score,
        comment_auth::start,
        comment_auth::callback,
        comment_auth::session_info,
        comment_auth::logout,
        activity::avatar,
        activity::list,
        activity::create,
        activity::queue,
        activity::moderate,
        activity::delete,
        activity::read_policy,
        activity::save_policy,
        activity::get_stats,
        activity::view,
        activity::like,
        activity::unlike,
        search::search,
        media::list,
        media::library,
        media::cleanup_preview,
        media::cleanup_bucket,
        media::permit,
        media::complete,
        media::cancel,
        media::public_batch,
        media::get_media,
        media::public_media,
        media::delete,
        site::site,
        site::avatar,
        users::avatar,
        users::save_avatar,
        users::image,
        users::password,
        users::list,
        users::create
    )
)]
pub struct ApiDoc;

pub fn document() -> utoipa::openapi::OpenApi {
    let mut document = serde_json::to_value(ApiDoc::openapi()).expect("OpenAPI serializes");
    document["components"]["securitySchemes"] = serde_json::json!({
        "session": {"type":"apiKey","in":"cookie","name":"sloray_session"},
        "commentReader": {"type":"apiKey","in":"cookie","name":"sloray_reader"}
    });
    for (path, item) in document["paths"].as_object_mut().expect("OpenAPI paths") {
        for (method, operation) in item.as_object_mut().expect("path item") {
            if !["get", "post", "put", "delete", "patch"].contains(&method.as_str()) {
                continue;
            }
            if path == "/api/v1/admin/users" && method == "post" {
                operation["deprecated"] = serde_json::json!(true);
            }
            if path == "/api/v1/comment-auth/session" {
                operation["security"] = serde_json::json!([{}, {"commentReader":[]}]);
            }
            if path.starts_with("/api/v1/admin/") || path.ends_with("/like") {
                operation["security"] = serde_json::json!([{"session":[]}]);
            }
            if ["post", "put", "delete", "patch"].contains(&method.as_str())
                && !path.starts_with("/api/v1/comment-captcha/")
                && path != "/api/v1/render-artifacts/read"
            {
                let parameters = operation
                    .as_object_mut()
                    .expect("operation")
                    .entry("parameters")
                    .or_insert_with(|| serde_json::json!([]))
                    .as_array_mut()
                    .expect("parameters");
                parameters.push(serde_json::json!({"in":"header","name":"X-CSRF-Token","required":true,"schema":{"type":"string"},"description":"Get the token from /api/v1/auth/session. Send the CSRF cookie from the same response."}));
            }
            if method == "get"
                && matches!(
                    path.as_str(),
                    "/api/v1/posts/{slug}"
                        | "/api/v1/pages/{slug}"
                        | "/api/v1/posts/{slug}/comments"
                )
            {
                let parameters = operation
                    .as_object_mut()
                    .expect("operation")
                    .entry("parameters")
                    .or_insert_with(|| serde_json::json!([]));
                parameters.as_array_mut().expect("parameters").push(serde_json::json!({
                    "in":"header", "name":"X-Sloray-Render-Manifest", "required":false,
                    "schema":{"type":"string","enum":["1"]},
                    "description":"For clients that read rendered artifacts. When the rendered body is available, the response includes render_key and an empty source string."
                }));
            }
            if matches!(method.as_str(), "post" | "put")
                && matches!(
                    path.as_str(),
                    "/api/v1/admin/posts"
                        | "/api/v1/admin/posts/{id}"
                        | "/api/v1/admin/pages"
                        | "/api/v1/admin/pages/{id}"
                        | "/api/v1/posts/{slug}/comments"
                        | "/api/v1/admin/comments/{id}"
                )
            {
                for (code, response) in operation["responses"].as_object_mut().expect("responses") {
                    if code.starts_with('2') {
                        response["headers"]["X-Sloray-Render-State"] = serde_json::json!({
                            "schema":{"type":"string","enum":["pending","ready"]},
                            "description":"The server has saved the source. A pending value indicates that rendering is in progress. The server can omit this header for comments awaiting moderation."
                        });
                    }
                }
            }
            for status in [
                "400", "401", "403", "404", "409", "413", "415", "422", "429", "500", "503",
            ] {
                operation["responses"][status] = serde_json::json!({"description":"Standard API error response.","content":{"application/json":{"schema":{"$ref":"#/components/schemas/ErrorBody"}}}});
            }
        }
    }
    serde_json::from_value(document).expect("valid OpenAPI document")
}
