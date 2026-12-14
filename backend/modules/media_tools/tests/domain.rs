//! Domain tests for media-tools-module (spec T-40 s1).
use media_tools::domain::{MAX_CLIP_MS, MediaError, MediaUrl, OutputFormat, Platform, TrimRange};

fn parse(raw: &str) -> Result<MediaUrl, MediaError> {
    MediaUrl::parse(raw)
}

#[test]
fn parse_accepts_supported_urls_with_platform() {
    let cases = [
        ("https://www.youtube.com/watch?v=abc", Platform::Youtube),
        ("https://youtu.be/abc", Platform::Youtube),
        ("https://www.youtube.com/shorts/abc", Platform::Youtube),
        ("https://m.youtube.com/watch?v=abc", Platform::Youtube),
        ("https://www.facebook.com/reel/123", Platform::Facebook),
        ("https://fb.watch/xyz", Platform::Facebook),
        ("https://www.facebook.com/user/videos/123", Platform::Facebook),
    ];
    for (raw, platform) in cases {
        let url = parse(raw).unwrap_or_else(|e| panic!("{raw} should be accepted: {e:?}"));
        assert_eq!(url.platform(), platform, "{raw}");
    }
}

#[test]
fn parse_trims_surrounding_whitespace() {
    let url = parse("  https://youtu.be/abc \n").expect("trimmed url");
    assert_eq!(url.platform(), Platform::Youtube);
    assert_eq!(url.as_str(), "https://youtu.be/abc");
}

#[test]
fn parse_rejects_unsupported_hosts() {
    for raw in [
        "https://evilyoutube.com/watch?v=a",
        "https://youtube.com.evil.com/x",
        "https://user@youtube.com/x",
        "http://localhost/x",
        "http://127.0.0.1/x",
        "https://example.com",
    ] {
        assert!(
            matches!(parse(raw), Err(MediaError::UnsupportedHost)),
            "{raw} should be UnsupportedHost"
        );
    }
}

#[test]
fn parse_rejects_invalid_urls() {
    for raw in [
        "",
        "abc",
        "ftp://youtube.com/x",
        "file:///etc/passwd",
        "--exec=whoami",
        "https://youtu.be/a b",
        "https://youtu.be/a\nb",
    ] {
        assert!(
            matches!(parse(raw), Err(MediaError::InvalidUrl)),
            "{raw:?} should be InvalidUrl"
        );
    }
}

#[test]
fn error_codes_are_stable() {
    assert_eq!(MediaError::InvalidUrl.code(), "invalid_url");
    assert_eq!(MediaError::UnsupportedHost.code(), "unsupported_host");
    assert_eq!(MediaError::InvalidRange.code(), "invalid_range");
    assert_eq!(MediaError::RangeTooLong.code(), "range_too_long");
    assert_eq!(MediaError::MediaUnavailable.code(), "media_unavailable");
    assert_eq!(MediaError::ToolMissing.code(), "tool_missing");
    assert_eq!(MediaError::Timeout.code(), "timeout");
}

#[test]
fn trim_range_valid() {
    let range = TrimRange::new(0, 1000).expect("valid");
    assert_eq!(range.duration_ms(), 1000);
    assert_eq!(range.start_ms(), 0);
    assert_eq!(range.end_ms(), 1000);
}

#[test]
fn trim_range_rejects_empty_or_reversed() {
    assert!(matches!(TrimRange::new(1000, 1000), Err(MediaError::InvalidRange)));
    assert!(matches!(TrimRange::new(2000, 1000), Err(MediaError::InvalidRange)));
}

#[test]
fn trim_range_enforces_max_length() {
    assert_eq!(MAX_CLIP_MS, 600_000);
    let ok = TrimRange::new(0, MAX_CLIP_MS).expect("exactly max");
    assert_eq!(ok.duration_ms(), MAX_CLIP_MS);
    assert!(matches!(
        TrimRange::new(0, MAX_CLIP_MS + 1),
        Err(MediaError::RangeTooLong)
    ));
}

#[test]
fn output_format_extension_and_mime() {
    assert_eq!(OutputFormat::Audio.extension(), "mp3");
    assert_eq!(OutputFormat::Audio.content_type(), "audio/mpeg");
    assert_eq!(OutputFormat::Video.extension(), "mp4");
    assert_eq!(OutputFormat::Video.content_type(), "video/mp4");
}

#[test]
fn output_format_serde_strings() {
    assert_eq!(serde_json::to_string(&OutputFormat::Audio).unwrap(), "\"audio\"");
    assert_eq!(serde_json::to_string(&OutputFormat::Video).unwrap(), "\"video\"");
    assert_eq!(
        serde_json::from_str::<OutputFormat>("\"audio\"").unwrap(),
        OutputFormat::Audio
    );
    assert_eq!(
        serde_json::from_str::<OutputFormat>("\"video\"").unwrap(),
        OutputFormat::Video
    );
    assert!(serde_json::from_str::<OutputFormat>("\"gif\"").is_err());
}
