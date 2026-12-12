//! The `sprite` protocol: Pokémon HOME renders, fetched from the CDN once and then served from
//! <data>/sprite-cache. Thumbnails are produced on demand and cached next to the originals.
//! The same folder layout as the Electron build, so its cache is used as it is.
//!
//!   sprite-cache/full/<path>      the 512 px original
//!   sprite-cache/w<px>/<path>     a downscaled copy

use crate::fs_util::{atomic_write, read_if_exists};
use crate::sprite_request::{is_png, parse_sprite_request};
use futures_util::future::{BoxFuture, FutureExt, Shared};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::http::{header, Method, Response, StatusCode};
use tokio::sync::Semaphore;

/// Pinned to one commit: the datasets' sprite keys are only valid against the commit they were built from (shared/sprites.ts).
pub const SPRITES_COMMIT: &str = "35fdbe9bdec8f519f882c3edc3c0185f08af4d86";
const HOME_DIR: &str = "sprites/pokemon/other/home";

pub fn cdn_primary() -> String {
    format!("https://cdn.jsdelivr.net/gh/PokeAPI/sprites@{SPRITES_COMMIT}/{HOME_DIR}/")
}
pub fn cdn_fallback() -> String {
    format!("https://raw.githubusercontent.com/PokeAPI/sprites/{SPRITES_COMMIT}/{HOME_DIR}/")
}

const MAX_UPSTREAM_FETCHES: usize = 8;
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(20);
/// HOME renders top out around 260 kB; anything far beyond that is not a sprite.
const MAX_SPRITE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub enum Loaded {
    Ok(Arc<Vec<u8>>),
    /// The status to answer with.
    Failed(u16),
}

/// Status 0 stands for a network error or timeout.
pub struct Fetched {
    pub status: u16,
    pub bytes: Option<Vec<u8>>,
}

/// One GET of `url`. Swapped out in tests.
pub type Fetcher = Arc<dyn Fn(String) -> BoxFuture<'static, Fetched> + Send + Sync>;

#[derive(Serialize, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpriteCacheInfo {
    pub files: u64,
    pub bytes: u64,
}

pub struct SpriteService {
    root: PathBuf,
    fetch: Fetcher,
    limiter: Semaphore,
    inflight: Mutex<HashMap<String, Shared<BoxFuture<'static, Loaded>>>>,
    warned_about_cache: AtomicBool,
    /// Requests that went to the network, for the tests and the log.
    pub upstream_requests: AtomicU64,
}

/// The real network: no cookies, no HTTP cache (the disk cache is the cache), a time limit and a size cap.
/// Requests say "Pelagix/<app_version>" and nothing else about the sender.
pub fn http_fetcher(app_version: &str) -> Fetcher {
    let client = reqwest::Client::builder()
        .timeout(UPSTREAM_TIMEOUT)
        .user_agent(crate::updates::releases::user_agent(app_version))
        .build()
        .expect("HTTP client");
    Arc::new(move |url: String| {
        let client = client.clone();
        async move {
            let Ok(mut response) = client.get(&url).send().await else { return Fetched { status: 0, bytes: None } };
            let status = response.status().as_u16();
            if status != 200 {
                return Fetched { status, bytes: None };
            }
            let mut bytes = Vec::new();
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        bytes.extend_from_slice(&chunk);
                        if bytes.len() > MAX_SPRITE_BYTES {
                            return Fetched { status: 502, bytes: None };
                        }
                    }
                    Ok(None) => break,
                    Err(_) => return Fetched { status: 0, bytes: None },
                }
            }
            if !is_png(&bytes) {
                return Fetched { status: 502, bytes: None };
            }
            Fetched { status: 200, bytes: Some(bytes) }
        }
        .boxed()
    })
}

impl SpriteService {
    pub fn new(data_dir: &Path, fetch: Fetcher) -> Arc<Self> {
        Arc::new(SpriteService {
            root: data_dir.join("sprite-cache"),
            fetch,
            limiter: Semaphore::new(MAX_UPSTREAM_FETCHES),
            inflight: Mutex::new(HashMap::new()),
            warned_about_cache: AtomicBool::new(false),
            upstream_requests: AtomicU64::new(0),
        })
    }

    fn cache_file(&self, bucket: &str, path: &str) -> PathBuf {
        let mut file = self.root.join(bucket);
        for part in path.split('/') {
            file.push(part);
        }
        file
    }

    /// An unreadable or broken cache entry is just a miss.
    fn read_cached(file: &Path) -> Option<Vec<u8>> {
        read_if_exists(file).ok().flatten().filter(|bytes| is_png(bytes))
    }

    /// A cache that cannot be written must never fail the response.
    fn write_cached(&self, file: &Path, bytes: &[u8]) {
        if let Err(err) = atomic_write(file, bytes, false) {
            if !self.warned_about_cache.swap(true, Ordering::Relaxed) {
                log::warn!("[sprites] cache write failed; sprites will be refetched: {err}");
            }
        }
    }

    /// One run per key at a time: a request arriving while the same file is being fetched,
    /// resized or written waits for that run instead of starting another.
    async fn dedupe(self: &Arc<Self>, key: String, make: impl FnOnce() -> BoxFuture<'static, Loaded>) -> Loaded {
        let run = {
            let mut map = self.inflight.lock().unwrap();
            match map.get(&key) {
                Some(run) => run.clone(),
                None => {
                    let run = make().shared();
                    map.insert(key.clone(), run.clone());
                    run
                }
            }
        };
        let result = run.clone().await;
        let mut map = self.inflight.lock().unwrap();
        if map.get(&key).is_some_and(|current| current.ptr_eq(&run)) {
            map.remove(&key);
        }
        result
    }

    async fn fetch_upstream(self: &Arc<Self>, path: &str) -> Loaded {
        let _permit = self.limiter.acquire().await.expect("limiter");
        self.upstream_requests.fetch_add(1, Ordering::Relaxed);
        let primary = (self.fetch)(format!("{}{path}", cdn_primary())).await;
        if let Some(bytes) = primary.bytes {
            return Loaded::Ok(Arc::new(bytes));
        }
        let fallback = (self.fetch)(format!("{}{path}", cdn_fallback())).await;
        if let Some(bytes) = fallback.bytes {
            return Loaded::Ok(Arc::new(bytes));
        }
        Loaded::Failed(if primary.status == 404 && fallback.status == 404 { 404 } else { 502 })
    }

    pub async fn load_full(self: &Arc<Self>, path: &str) -> Loaded {
        let me = Arc::clone(self);
        let path = path.to_string();
        self.dedupe(format!("full/{path}"), move || {
            async move {
                let file = me.cache_file("full", &path);
                if let Some(bytes) = Self::read_cached(&file) {
                    return Loaded::Ok(Arc::new(bytes));
                }
                let fetched = me.fetch_upstream(&path).await;
                match &fetched {
                    Loaded::Ok(bytes) => {
                        log::info!("[sprites] downloaded {path}");
                        me.write_cached(&file, bytes);
                    }
                    Loaded::Failed(status) => log::warn!("[sprites] could not download {path}: {status}"),
                }
                fetched
            }
            .boxed()
        })
        .await
    }

    pub async fn load_thumb(self: &Arc<Self>, path: &str, width: u32) -> Loaded {
        let me = Arc::clone(self);
        let path = path.to_string();
        self.dedupe(format!("w{width}/{path}"), move || {
            async move {
                let file = me.cache_file(&format!("w{width}"), &path);
                if let Some(bytes) = Self::read_cached(&file) {
                    return Loaded::Ok(Arc::new(bytes));
                }
                let full = match me.load_full(&path).await {
                    Loaded::Ok(bytes) => bytes,
                    failed => return failed,
                };
                let resized = tokio::task::spawn_blocking(move || resize_png(&full, width)).await.ok().flatten();
                let Some(bytes) = resized else {
                    // Undecodable original: drop it so the next request fetches a fresh copy.
                    let _ = fs::remove_file(me.cache_file("full", &path));
                    return Loaded::Failed(502);
                };
                me.write_cached(&file, &bytes);
                Loaded::Ok(Arc::new(bytes))
            }
            .boxed()
        })
        .await
    }

    /// Answers one request of the page.
    pub async fn handle(self: &Arc<Self>, method: &Method, uri: &str) -> Response<Vec<u8>> {
        let empty = |status: u16| Response::builder().status(status).body(Vec::new()).unwrap();
        if method != Method::GET && method != Method::HEAD {
            return empty(405);
        }
        let Some(request) = parse_sprite_request(uri) else { return empty(400) };
        let loaded = match request.width {
            None => self.load_full(&request.path).await,
            Some(width) => self.load_thumb(&request.path, width).await,
        };
        match loaded {
            Loaded::Failed(status) => empty(status),
            Loaded::Ok(bytes) => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/png")
                .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .body(if method == Method::HEAD { Vec::new() } else { bytes.as_ref().clone() })
                .unwrap(),
        }
    }

    pub fn cache_info(&self) -> io::Result<SpriteCacheInfo> {
        fn walk(dir: &Path, info: &mut SpriteCacheInfo) -> io::Result<()> {
            for entry in fs::read_dir(dir)? {
                let Ok(entry) = entry else { continue };
                let Ok(kind) = entry.file_type() else { continue };
                if kind.is_dir() {
                    let _ = walk(&entry.path(), info);
                } else if kind.is_file() {
                    // Deleted while walking: not counted.
                    if let Ok(meta) = entry.metadata() {
                        info.files += 1;
                        info.bytes += meta.len();
                    }
                }
            }
            Ok(())
        }
        let mut info = SpriteCacheInfo { files: 0, bytes: 0 };
        match walk(&self.root, &mut info) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(info),
            Err(err) => Err(err),
            Ok(()) => Ok(info),
        }
    }

    pub fn clear(&self) -> io::Result<()> {
        let mut attempt = 0;
        loop {
            match fs::remove_dir_all(&self.root) {
                Ok(()) => return Ok(()),
                Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(_) if attempt < 4 => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(err) => return Err(err),
            }
        }
    }
}

/// The render scaled to `width`, keeping its proportions, as a PNG. None when the bytes do not decode.
pub fn resize_png(bytes: &[u8], width: u32) -> Option<Vec<u8>> {
    let image = image::load_from_memory_with_format(bytes, image::ImageFormat::Png).ok()?;
    let (w, h) = (image.width(), image.height());
    if w == 0 || h == 0 {
        return None;
    }
    let height = ((h as f64) * (width as f64) / (w as f64)).round().max(1.0) as u32;
    let resized = image.resize_exact(width, height, image::imageops::FilterType::Lanczos3);
    let mut out = Vec::new();
    resized.write_to(&mut io::Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(image).write_to(&mut io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    }

    /// A network that answers from a table and counts what it was asked.
    fn network(answers: Vec<(&'static str, u16)>, calls: Arc<Mutex<Vec<String>>>, delay_ms: u64) -> Fetcher {
        let body = png(512, 512);
        Arc::new(move |url: String| {
            let calls = Arc::clone(&calls);
            let body = body.clone();
            let status = answers.iter().find(|(host, _)| url.contains(host)).map(|(_, s)| *s).unwrap_or(0);
            async move {
                calls.lock().unwrap().push(url);
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                Fetched { status, bytes: (status == 200).then_some(body) }
            }
            .boxed()
        })
    }

    fn status(response: &Response<Vec<u8>>) -> u16 {
        response.status().as_u16()
    }

    #[tokio::test]
    async fn fetches_once_then_serves_from_the_disk_cache() {
        let dir = tempfile::tempdir().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let service = SpriteService::new(dir.path(), network(vec![("jsdelivr", 200)], Arc::clone(&calls), 0));
        let first = service.handle(&Method::GET, "sprite://localhost/home/25.png").await;
        assert_eq!(status(&first), 200);
        assert!(is_png(first.body()));
        assert_eq!(first.headers()["content-type"], "image/png");
        assert_eq!(first.headers()["access-control-allow-origin"], "*");
        assert!(dir.path().join("sprite-cache").join("full").join("25.png").exists());

        // A second service on the same folder (a restart) asks nobody.
        let again = SpriteService::new(dir.path(), network(vec![], Arc::clone(&calls), 0));
        assert_eq!(status(&again.handle(&Method::GET, "sprite://localhost/home/25.png").await), 200);
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert_eq!(service.cache_info().unwrap().files, 1);
    }

    #[tokio::test]
    async fn falls_back_to_the_second_host_and_reports_what_failed() {
        let dir = tempfile::tempdir().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let service = SpriteService::new(dir.path(), network(vec![("jsdelivr", 503), ("githubusercontent", 200)], Arc::clone(&calls), 0));
        assert_eq!(status(&service.handle(&Method::GET, "sprite://localhost/home/shiny/25.png").await), 200);
        let urls = calls.lock().unwrap().clone();
        assert_eq!(urls, vec![format!("{}shiny/25.png", cdn_primary()), format!("{}shiny/25.png", cdn_fallback())]);

        let missing = SpriteService::new(dir.path(), network(vec![("jsdelivr", 404), ("githubusercontent", 404)], Arc::new(Mutex::new(Vec::new())), 0));
        assert_eq!(status(&missing.handle(&Method::GET, "sprite://localhost/home/9999.png").await), 404);
        let offline = SpriteService::new(dir.path(), network(vec![("jsdelivr", 404)], Arc::new(Mutex::new(Vec::new())), 0));
        assert_eq!(status(&offline.handle(&Method::GET, "sprite://localhost/home/9998.png").await), 502);
    }

    #[tokio::test]
    async fn makes_and_caches_thumbnails_of_the_requested_width() {
        let dir = tempfile::tempdir().unwrap();
        let service = SpriteService::new(dir.path(), network(vec![("jsdelivr", 200)], Arc::new(Mutex::new(Vec::new())), 0));
        let response = service.handle(&Method::GET, "sprite://localhost/home/25.png?w=128").await;
        assert_eq!(status(&response), 200);
        let thumb = image::load_from_memory(response.body()).unwrap();
        assert_eq!((thumb.width(), thumb.height()), (128, 128));
        assert!(dir.path().join("sprite-cache").join("w128").join("25.png").exists());
        assert!(dir.path().join("sprite-cache").join("full").join("25.png").exists());
        assert_eq!(service.cache_info().unwrap().files, 2);
    }

    #[tokio::test]
    async fn answers_head_bad_requests_and_other_methods() {
        let dir = tempfile::tempdir().unwrap();
        let service = SpriteService::new(dir.path(), network(vec![("jsdelivr", 200)], Arc::new(Mutex::new(Vec::new())), 0));
        let head = service.handle(&Method::HEAD, "sprite://localhost/home/25.png").await;
        assert_eq!(status(&head), 200);
        assert!(head.body().is_empty());
        assert_eq!(status(&service.handle(&Method::POST, "sprite://localhost/home/25.png").await), 405);
        assert_eq!(status(&service.handle(&Method::GET, "sprite://localhost/home/../save.json").await), 400);
    }

    #[tokio::test]
    async fn shares_one_download_between_concurrent_requests() {
        let dir = tempfile::tempdir().unwrap();
        let calls = Arc::new(Mutex::new(Vec::new()));
        let service = SpriteService::new(dir.path(), network(vec![("jsdelivr", 200)], Arc::clone(&calls), 50));
        let requests = (0..10).map(|i| {
            let service = Arc::clone(&service);
            let uri = if i % 2 == 0 { "sprite://localhost/home/25.png" } else { "sprite://localhost/home/25.png?w=96" };
            tokio::spawn(async move { status(&service.handle(&Method::GET, uri).await) })
        });
        for request in requests.collect::<Vec<_>>() {
            assert_eq!(request.await.unwrap(), 200);
        }
        assert_eq!(calls.lock().unwrap().len(), 1);
        assert!(service.inflight.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn never_runs_more_than_eight_downloads_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let body = png(8, 8);
        let (a, p) = (Arc::clone(&active), Arc::clone(&peak));
        let fetch: Fetcher = Arc::new(move |_url: String| {
            let (a, p, body) = (Arc::clone(&a), Arc::clone(&p), body.clone());
            async move {
                let now = a.fetch_add(1, Ordering::SeqCst) + 1;
                p.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                a.fetch_sub(1, Ordering::SeqCst);
                Fetched { status: 200, bytes: Some(body) }
            }
            .boxed()
        });
        let service = SpriteService::new(dir.path(), fetch);
        let requests: Vec<_> = (1..=30)
            .map(|n| {
                let service = Arc::clone(&service);
                tokio::spawn(async move { status(&service.handle(&Method::GET, &format!("sprite://localhost/home/{n}.png")).await) })
            })
            .collect();
        for request in requests {
            assert_eq!(request.await.unwrap(), 200);
        }
        assert_eq!(peak.load(Ordering::SeqCst), MAX_UPSTREAM_FETCHES);
        assert_eq!(service.upstream_requests.load(Ordering::SeqCst), 30);
    }

    #[tokio::test]
    async fn drops_an_undecodable_original_and_ignores_a_broken_cache_entry() {
        let dir = tempfile::tempdir().unwrap();
        let full = dir.path().join("sprite-cache").join("full");
        fs::create_dir_all(&full).unwrap();
        // Starts like a PNG, but is none.
        let mut broken = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
        broken.extend_from_slice(b"garbage");
        fs::write(full.join("1.png"), &broken).unwrap();
        let service = SpriteService::new(dir.path(), network(vec![], Arc::new(Mutex::new(Vec::new())), 0));
        assert_eq!(status(&service.handle(&Method::GET, "sprite://localhost/home/1.png?w=96").await), 502);
        assert!(!full.join("1.png").exists());

        // A cached file that is not a PNG at all counts as a miss.
        fs::write(full.join("2.png"), b"<html>").unwrap();
        let online = SpriteService::new(dir.path(), network(vec![("jsdelivr", 200)], Arc::new(Mutex::new(Vec::new())), 0));
        assert_eq!(status(&online.handle(&Method::GET, "sprite://localhost/home/2.png").await), 200);
        assert!(is_png(&fs::read(full.join("2.png")).unwrap()));
    }

    #[test]
    fn counts_and_clears_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let service = SpriteService::new(dir.path(), network(vec![], Arc::new(Mutex::new(Vec::new())), 0));
        assert_eq!(service.cache_info().unwrap(), SpriteCacheInfo { files: 0, bytes: 0 });
        let shiny = dir.path().join("sprite-cache").join("full").join("shiny");
        fs::create_dir_all(&shiny).unwrap();
        fs::write(shiny.join("1.png"), [0u8; 10]).unwrap();
        fs::write(dir.path().join("sprite-cache").join("full").join("2.png"), [0u8; 5]).unwrap();
        assert_eq!(service.cache_info().unwrap(), SpriteCacheInfo { files: 2, bytes: 15 });
        service.clear().unwrap();
        assert!(!dir.path().join("sprite-cache").exists());
        service.clear().unwrap();
    }
}
