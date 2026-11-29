use super::*;
use axum::{Router, http::StatusCode, routing::get};
use image::DynamicImage;

#[test]
fn orders_sources_by_identity_and_mailbox() {
    let mut sources = Sources {
        github_id: Some(42),
        qq_number: Some("10000".into()),
        cravatar_hash: Some(vec![1; 16]),
    };
    let urls = sources.urls();
    assert_eq!(
        urls,
        [
            "https://avatars.githubusercontent.com/u/42?s=96",
            "https://cn.cravatar.com/avatar/01010101010101010101010101010101?s=96&d=404",
            "https://q1.qlogo.cn/g?b=qq&nk=10000&s=100",
        ]
    );
    sources.github_id = None;
    assert_eq!(sources.urls(), urls[1..]);
    sources.qq_number = None;
    assert_eq!(sources.urls(), urls[1..2]);
    sources.cravatar_hash = None;
    assert!(sources.urls().is_empty());
    sources.qq_number = Some("10000".into());
    assert_eq!(sources.urls(), urls[2..]);
}

#[tokio::test]
async fn falls_through_missing_invalid_and_oversize_images() {
    let mut png = Cursor::new(Vec::new());
    DynamicImage::new_rgb8(160, 80)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    let app = Router::new()
        .route("/invalid", get(|| async { "not an image" }))
        .route("/oversize", get(|| async { vec![0u8; 512 * 1024 + 1] }))
        .route("/busy", get(|| async { StatusCode::SERVICE_UNAVAILABLE }))
        .route("/image", get(|| async move { png.into_inner() }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = reqwest::Client::new();
    let urls = |paths: &[&str]| paths.iter().map(|path| format!("{base}/{path}")).collect();
    let image = first_thumbnail(
        &client,
        urls(&["missing", "busy", "invalid", "oversize", "image"]),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(image::guess_format(&image).unwrap(), ImageFormat::WebP);
    let image = image::load_from_memory(&image).unwrap();
    assert_eq!((image.width(), image.height()), (96, 48));
    assert!(
        first_thumbnail(&client, urls(&["missing", "invalid", "oversize"]))
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        first_thumbnail(&client, urls(&["busy", "missing"]))
            .await
            .is_err()
    );
    server.abort();
}
