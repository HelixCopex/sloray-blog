use super::*;

#[test]
fn only_public_addresses_survive_resolution() {
    let reserved = [
        "0.1.2.3",
        "10.0.0.1",
        "100.64.0.1",
        "100.127.0.1",
        "127.0.0.1",
        "169.254.0.1",
        "172.16.0.1",
        "172.31.0.1",
        "192.0.0.1",
        "192.0.2.1",
        "192.88.99.1",
        "192.168.0.1",
        "198.18.0.1",
        "198.19.0.1",
        "198.51.100.1",
        "203.0.113.1",
        "224.0.0.1",
        "255.255.255.255",
        "::",
        "::1",
        "::ffff:192.0.2.1",
        "fc00::1",
        "fe80::1",
        "2001:1ff::1",
        "2001:db8::1",
        "2002::1",
        "3fff:fff::1",
    ];
    let public = [
        "8.8.8.8",
        "100.63.255.255",
        "100.128.0.0",
        "172.32.0.1",
        "2606:4700::1",
        "2001:200::1",
    ];
    let addr = |text: &str| SocketAddr::new(text.parse().unwrap(), 443);
    let addrs = public_addresses(reserved.iter().chain(public.iter()).map(|text| addr(text)));
    assert_eq!(addrs, public.map(addr));
}

#[test]
fn reject_nonpublic_origin_and_revalidate_redirect_targets() {
    for origin in [
        "file:///image.png",
        "http://localhost:3000/image.png",
        "http://127.0.0.1/image.png",
        "https://[::1]/image.png",
        "https://user@example.net/image.png",
    ] {
        assert_eq!(
            validate(&Url::parse(origin).unwrap()),
            Err(Error::NonPublicUrl)
        );
    }
    let source = Url::parse("https://example.net/image.png").unwrap();
    assert!(validate(&source.join("./redirected.png").unwrap()).is_ok());
    assert_eq!(
        validate(&source.join("http://127.0.0.1/redirected.png").unwrap()),
        Err(Error::NonPublicUrl)
    );
}

#[test]
fn only_expected_bitmap_signatures_are_accepted() {
    let cases: &[(&[u8], Option<&str>)] = &[
        (b"\x89PNG\r\n\x1a\n", Some("image/png")),
        (b"\xff\xd8\xff", Some("image/jpeg")),
        (b"RIFF\0\0\0\0WEBP", Some("image/webp")),
        (b"GIF87a", Some("image/gif")),
        (b"GIF89a", Some("image/gif")),
        (b"\0\0\0\0ftypavif", Some("image/avif")),
        (b"\0\0\0\0ftypavis", Some("image/avif")),
        (b"<svg/>", None),
        (b"RIFF\0\0\0\0WAVE", None),
        (b"", None),
    ];
    for (bytes, expected) in cases {
        assert_eq!(raster_type(bytes), *expected);
    }
}

#[test]
fn streamed_limit_counts_chunks() {
    let mut body = vec![0; MAX_BYTES - 2];
    append(&mut body, b"ab").unwrap();
    assert_eq!(append(&mut body, b"c"), Err(Error::TooLarge));
    assert_eq!(body.len(), MAX_BYTES);
}

#[tokio::test]
async fn unpinned_fallback_never_resolves() {
    let name = "example.net".parse::<Name>().unwrap();
    assert!(NoDns.resolve(name).await.is_err());
}

#[tokio::test]
async fn ignores_declared_type_and_limits_declared_size() {
    use axum::http::Response;

    let png = b"\x89PNG\r\n\x1a\n".to_vec();
    let response = Response::builder()
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(png.clone())
        .unwrap();
    let image = read_image(response.into()).await.unwrap();
    assert_eq!(image.content_type, "image/png");
    assert_eq!(image.bytes, png);

    let response = Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .body(b"not pixels".to_vec())
        .unwrap();
    assert!(matches!(
        read_image(response.into()).await,
        Err(Error::Unsupported)
    ));
    let response = Response::builder()
        .header(header::CONTENT_LENGTH, (MAX_BYTES + 1).to_string())
        .body(png)
        .unwrap();
    assert!(matches!(
        read_image(response.into()).await,
        Err(Error::TooLarge)
    ));
}
