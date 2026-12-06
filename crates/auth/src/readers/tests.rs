use super::*;
use axum::{
    Form, Json, Router,
    http::HeaderMap,
    routing::{get, post},
};
use serde_json::json;
use std::collections::HashMap;

#[tokio::test]
async fn selects_only_verified_addresses_after_code_exchange() {
    let app = Router::new()
        .route(
            "/token",
            post(|Form(body): Form<HashMap<String, String>>| async move {
                assert_eq!(body["client_id"], "app");
                assert_eq!(body["client_secret"], "fixture");
                assert_eq!(body["code_verifier"], "browser-proof");
                assert_eq!(body["code"], "test-code");
                assert_eq!(
                    body["redirect_uri"],
                    "https://blog.invalid/api/v1/comment-auth/github/callback"
                );
                Json(json!({"access_token":"test-token"}))
            }),
        )
        .route(
            "/user",
            get(|headers: HeaderMap| async move {
                assert_eq!(headers["authorization"], "Bearer test-token");
                Json(json!({"id":42,"login":"reader"}))
            }),
        )
        .route(
            "/user/emails",
            get(|| async {
                Json(json!([
                    {"email":"other@example.org","verified":false,"primary":false},
                    {"email":"42@QQ.com","verified":true,"primary":true},
                    {"email":"alias@example.org","verified":true,"primary":false}
                ]))
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let oauth = Github::new(Some("https://blog.invalid"), "app".into(), "fixture".into()).unwrap();
    let (profile, emails) = oauth
        .identity(
            "test-code",
            "browser-proof",
            &format!("{base}/token"),
            &base,
        )
        .await
        .unwrap();
    server.abort();
    let reader = Reader {
        github_id: profile.id,
        login: profile.login,
        verified_at: Utc::now(),
        emails,
    };
    assert_eq!(reader.emails.len(), 2);
    assert!(reader.emails[0].primary);
    assert!(reader.verified_mailbox("other@example.org").is_none());
    let qq = reader.verified_mailbox("42@QQ.com").unwrap();
    assert_eq!(qq.qq_number.as_deref(), Some("42"));
    let guest = Mailbox::guest(" 42@qq.com ").unwrap();
    assert_eq!(qq.digest, guest.digest);
    assert_eq!(qq.cravatar_hash, md5::Md5::digest(b"42@qq.com").to_vec());
    assert_eq!(qq.cravatar_hash, guest.cravatar_hash);
    assert!(
        reader
            .verified_mailbox("alias@example.org")
            .unwrap()
            .qq_number
            .is_none()
    );
    assert!(Mailbox::guest("address with spaces@qq.com").is_none());
    assert!(Mailbox::guest("alias@qq.com").unwrap().qq_number.is_none());
}

#[test]
fn return_target_accepts_the_guestbook_and_article_pages() {
    let callback = Url::parse("https://blog.invalid/api/v1/comment-auth/github/callback").unwrap();
    for (return_to, expected) in [
        ("/", "https://blog.invalid/"),
        (
            "/posts/point-cloud-algorithms",
            "https://blog.invalid/posts/point-cloud-algorithms",
        ),
        (
            "/posts/hello?thread=abc",
            "https://blog.invalid/posts/hello?thread=abc",
        ),
        ("/about", "https://blog.invalid/about"),
        ("/tags/标签", "https://blog.invalid/tags/%E6%A0%87%E7%AD%BE"),
        ("/about/", "https://blog.invalid/about/"),
        ("/posts/hello/", "https://blog.invalid/posts/hello/"),
    ] {
        assert_eq!(
            Github::return_target(&callback, return_to)
                .unwrap()
                .as_str(),
            expected,
            "return_to {return_to}"
        );
    }
}

#[test]
fn return_target_rejects_other_origins_reserved_paths_and_fragments() {
    let callback = Url::parse("https://blog.invalid/api/v1/comment-auth/github/callback").unwrap();
    for return_to in [
        "",
        "https://evil.invalid/posts/hello",
        "//evil.invalid/posts/hello",
        "/api/v1/admin/comments",
        "/admin/comments",
        "/login",
        "/setup",
        "/_astro/app.js",
        "/favicon.svg",
        "/posts/hello#comment-auth-incomplete",
        "/posts//hello",
    ] {
        assert!(
            Github::return_target(&callback, return_to).is_err(),
            "accepted {return_to}"
        );
    }
    assert!(
        Github::return_target(&callback, &format!("/posts/{}", "a".repeat(MAX_RETURN_TO))).is_err()
    );
}
