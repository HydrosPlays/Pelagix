//! Pure helpers behind the `sprite` protocol.
//!
//! The page asks for `http://sprite.localhost/home/<path>[?w=<px>]`: that is how WebView2 addresses
//! a custom scheme. Tauri hands the handler the same request as `sprite://localhost/home/<path>[?w=<px>]`,
//! which is what is checked here.
//!
//! <path> is what homeSpritePath() in shared/sprites.ts returns: `25.png`, `shiny/201-b.png`,
//! `shiny/female/25.png`.

use regex::Regex;
use std::sync::LazyLock;

pub const SPRITE_SCHEME: &str = "sprite";
/// The host Tauri puts on every request of a custom scheme.
pub const SPRITE_HOST: &str = "localhost";
/// The one folder under the scheme: Pokémon HOME renders.
pub const SPRITE_FOLDER: &str = "home";
pub const THUMB_WIDTHS: [u32; 5] = [96, 128, 160, 256, 384];

static PATH_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^/home/((?:shiny/)?(?:female/)?[a-z0-9-]+\.png)$").unwrap());
static QUERY_PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^w=(96|128|160|256|384)$").unwrap());

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteRequest {
    /// Path relative to the HOME sprite folder, forward slashes.
    pub path: String,
    /// Thumbnail width in pixels, or None for the original 512 px render.
    pub width: Option<u32>,
    /// Cache bucket: `full` or `w<width>`.
    pub bucket: String,
}

/// Strictly validates a request URL. Returns None for anything that is not exactly the documented shape.
pub fn parse_sprite_request(raw: &str) -> Option<SpriteRequest> {
    let url = url::Url::parse(raw).ok()?;
    if url.scheme() != SPRITE_SCHEME || url.host_str() != Some(SPRITE_HOST) {
        return None;
    }
    if url.port().is_some() || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return None;
    }
    // Matched undecoded on purpose: percent-escapes, dots and backslashes never reach the file system.
    let path = PATH_PATTERN.captures(url.path())?.get(1)?.as_str().to_string();
    match url.query() {
        None => Some(SpriteRequest { path, width: None, bucket: "full".into() }),
        Some(query) => {
            let width: u32 = QUERY_PATTERN.captures(query)?.get(1)?.as_str().parse().ok()?;
            Some(SpriteRequest { path, width: Some(width), bucket: format!("w{width}") })
        }
    }
}

const PNG_SIGNATURE: [u8; 8] = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/// True when the bytes start like a PNG. Guards the cache against captive-portal pages and torn files.
pub fn is_png(bytes: &[u8]) -> bool {
    bytes.len() > PNG_SIGNATURE.len() && bytes.starts_with(&PNG_SIGNATURE)
}

/// What the page writes for a render (src/renderer/src/lib/sprites.ts), as Tauri passes it on.
pub fn webview_url_to_request(url: &str) -> String {
    url.replacen("http://sprite.", "sprite://", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(path_and_query: &str) -> Option<SpriteRequest> {
        parse_sprite_request(&format!("sprite://localhost/home/{path_and_query}"))
    }

    #[test]
    fn accepts_every_path_shape_home_sprite_path_produces() {
        assert_eq!(parse("25.png"), Some(SpriteRequest { path: "25.png".into(), width: None, bucket: "full".into() }));
        assert_eq!(parse("shiny/201-b.png").unwrap().path, "shiny/201-b.png");
        assert_eq!(parse("female/25.png").unwrap().path, "female/25.png");
        assert_eq!(
            parse("shiny/female/25.png?w=128"),
            Some(SpriteRequest { path: "shiny/female/25.png".into(), width: Some(128), bucket: "w128".into() })
        );
        assert_eq!(parse("869-ruby-swirl-star-sweet.png?w=384").unwrap().bucket, "w384");
    }

    #[test]
    fn accepts_the_urls_the_page_builds_for_every_size() {
        // src/renderer/src/lib/sprites.ts: `http://sprite.localhost/home/<path>` and `?w=<size>`.
        for (query, width) in [("", None), ("?w=96", Some(96)), ("?w=128", Some(128)), ("?w=160", Some(160)), ("?w=256", Some(256)), ("?w=384", Some(384))] {
            let page = format!("http://sprite.localhost/home/shiny/201-b.png{query}");
            let parsed = parse_sprite_request(&webview_url_to_request(&page)).unwrap();
            assert_eq!(parsed.path, "shiny/201-b.png");
            assert_eq!(parsed.width, width);
        }
    }

    #[test]
    fn accepts_exactly_the_five_thumbnail_widths() {
        for w in THUMB_WIDTHS {
            assert_eq!(parse(&format!("1.png?w={w}")).unwrap().width, Some(w));
        }
        for w in ["0", "64", "100", "512", "1280", "0128", "128px", "-128", "1e2", ""] {
            assert_eq!(parse(&format!("1.png?w={w}")), None, "{w}");
        }
    }

    #[test]
    fn rejects_everything_else() {
        let bad = [
            "sprite://localhost/pokemon/25.png",
            "sprite://localhost/HOME/25.png",
            "sprite://home/25.png",
            "sprite://other/home/25.png",
            "sprite://localhost:80/home/25.png",
            "sprite://user@localhost/home/25.png",
            "sprite://localhost/home/25.png#frag",
            "sprite://localhost/home/25.png?w=128&x=1",
            "sprite://localhost/home/25.png?x=1",
            "sprite://localhost/home/25.png?W=128",
            "sprite://localhost/home/25.PNG",
            "sprite://localhost/home/Pikachu.png",
            "sprite://localhost/home/25.jpg",
            "sprite://localhost/home/25",
            "sprite://localhost/home/.png",
            "sprite://localhost/home/",
            "sprite://localhost/home",
            "sprite://localhost/home//25.png",
            "sprite://localhost/home/female/shiny/25.png",
            "sprite://localhost/home/shiny/shiny/25.png",
            "sprite://localhost/home/other/25.png",
            "sprite://localhost/home/shiny/female/extra/25.png",
            "sprite://localhost/home/..%2f..%2fsave.json",
            "sprite://localhost/home/shiny%2f25.png",
            "sprite://localhost/home/shiny\\25.png",
            "sprite://localhost/home/25_1.png",
            "sprite://localhost/home/25.png/",
            "sprite://localhost/home/25.png%00",
            "http://sprite.localhost/home/25.png",
            "https://localhost/home/25.png",
            "file:///C:/25.png",
            "not a url",
        ];
        for url in bad {
            assert_eq!(parse_sprite_request(url), None, "{url}");
        }
    }

    #[test]
    fn never_yields_a_path_that_could_leave_the_cache_folder() {
        // The URL parser collapses dot segments before the pattern sees them: what survives is a
        // plain sprite path under home/, or nothing at all.
        for url in ["sprite://localhost/home/shiny/../25.png", "sprite://localhost/home/./25.png", "sprite://localhost/home/shiny/%2e%2e/25.png"] {
            assert_eq!(parse_sprite_request(url).map(|r| r.path), Some("25.png".to_string()), "{url}");
        }
        for url in ["sprite://localhost/home/../25.png", "sprite://localhost/home/../../save.json", "sprite://localhost/home/%2e%2e/%2e%2e/25.png"] {
            assert_eq!(parse_sprite_request(url), None, "{url}");
        }
    }

    #[test]
    fn checks_the_png_signature() {
        assert!(is_png(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13]));
        assert!(!is_png(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]));
        assert!(!is_png(b"<!doctype html><html>captive portal</html>"));
        assert!(!is_png(&[]));
    }
}
