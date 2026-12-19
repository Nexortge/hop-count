//! Artist photos and album covers from the Discogs API.
//!
//! The dumps have no pictures, so the server asks the Discogs API for them
//! (ADR 0002). Every picture is asked for once and kept on disk, and so is
//! the answer that there is none: the API allows about 60 requests a minute.
//! The token stays on the server; the browser only gets the image itself.
//!
//! The cache directory mirrors the API: the photo of artist 151199 is the
//! file `artists/151199`, the cover of master 489469 `masters/489469`, and
//! `artists/1567208.none` says that artist has no photo.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use graph::DiscogsId;
use reqwest::StatusCode;
use serde::Deserialize;
use tokio::time::Instant;

/// Where the real Discogs API is.
pub const DISCOGS_API: &str = "https://api.discogs.com";

/// Who the server says it is to Discogs, as Discogs asks of every client.
const USER_AGENT: &str = concat!("HopCount/", env!("CARGO_PKG_VERSION"));

/// The API's limit: requests per minute.
const REQUESTS_PER_MINUTE: usize = 60;

/// How long one request to Discogs may take.
const TIMEOUT: Duration = Duration::from_secs(15);

/// What a picture is of.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Subject {
    /// The photo of an artist.
    Artist(DiscogsId),
    /// The cover of a master release.
    Master(u32),
    /// The cover of a release.
    Release(u32),
}

impl Subject {
    /// Where this server serves the picture: one of its routes.
    pub fn url(self) -> String {
        match self {
            Subject::Artist(id) => format!("/api/artists/{id}/photo"),
            Subject::Master(id) => format!("/api/covers/masters/{id}"),
            Subject::Release(id) => format!("/api/covers/releases/{id}"),
        }
    }

    /// Its path in the Discogs API, and in the cache directory.
    fn path(self) -> String {
        match self {
            Subject::Artist(id) => format!("artists/{id}"),
            Subject::Master(id) => format!("masters/{id}"),
            Subject::Release(id) => format!("releases/{id}"),
        }
    }
}

/// How the server signs in to Discogs.
#[derive(Clone)]
pub enum Credentials {
    /// A personal access token.
    Token(String),
    /// The consumer key and secret of an app.
    KeyAndSecret { key: String, secret: String },
}

impl Credentials {
    fn header(&self) -> String {
        match self {
            Credentials::Token(token) => format!("Discogs token={token}"),
            Credentials::KeyAndSecret { key, secret } => {
                format!("Discogs key={key}, secret={secret}")
            }
        }
    }
}

/// Never shows the secret, not even in a debug print.
impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Credentials::Token(_) => f.write_str("Token(…)"),
            Credentials::KeyAndSecret { .. } => f.write_str("KeyAndSecret(…)"),
        }
    }
}

/// The Discogs API the pictures come from.
#[derive(Clone, Debug)]
pub struct Discogs {
    api: String,
    credentials: Credentials,
}

impl Discogs {
    /// The API at `api` (such as [`DISCOGS_API`]), signed in with `credentials`.
    pub fn new(api: impl Into<String>, credentials: Credentials) -> Self {
        Discogs {
            api: api.into().trim_end_matches('/').to_owned(),
            credentials,
        }
    }

    /// The real API, with the credentials from the environment:
    /// `DISCOGS_TOKEN`, or else `DISCOGS_CONSUMER_KEY` and
    /// `DISCOGS_CONSUMER_SECRET`. `None` if there are none.
    pub fn from_env() -> Option<Self> {
        let var = |name| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let credentials = match (
            var("DISCOGS_TOKEN"),
            var("DISCOGS_CONSUMER_KEY"),
            var("DISCOGS_CONSUMER_SECRET"),
        ) {
            (Some(token), _, _) => Credentials::Token(token.trim().to_owned()),
            (None, Some(key), Some(secret)) => Credentials::KeyAndSecret {
                key: key.trim().to_owned(),
                secret: secret.trim().to_owned(),
            },
            _ => return None,
        };
        Some(Discogs::new(DISCOGS_API, credentials))
    }
}

/// A picture, ready to send to the browser.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Image {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
}

impl Image {
    fn new(bytes: Vec<u8>) -> Self {
        let content_type = content_type(&bytes);
        Image {
            bytes,
            content_type,
        }
    }
}

/// What looking up a picture gave.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Lookup {
    Found(Image),
    /// There is no picture, or no way to ask Discogs for one.
    NotFound,
    /// Discogs could not be reached or said to wait; asked again next time.
    Unavailable,
}

/// The pictures: from the cache on disk, or else from Discogs.
pub struct Images {
    cache: PathBuf,
    discogs: Option<Fetcher>,
    /// The subjects being fetched right now, so two requests for the same
    /// picture ask Discogs once.
    busy: Mutex<HashMap<Subject, Arc<tokio::sync::Mutex<()>>>>,
}

impl Images {
    /// The pictures kept in `cache`. Without `discogs`, only the ones that
    /// are already there.
    pub fn new(cache: PathBuf, discogs: Option<Discogs>) -> Self {
        Images {
            cache,
            discogs: discogs.map(Fetcher::new),
            busy: Mutex::default(),
        }
    }

    /// The picture of `subject`.
    pub async fn get(&self, subject: Subject) -> Lookup {
        if let Some(known) = self.cached(subject).await {
            return known;
        }
        let Some(discogs) = self.discogs.as_ref().filter(|discogs| !discogs.refused()) else {
            return Lookup::NotFound;
        };

        let lock = self
            .busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(subject)
            .or_default()
            .clone();
        let _turn = lock.lock().await;
        // Whoever had the turn before may have fetched it already.
        if let Some(known) = self.cached(subject).await {
            return known;
        }
        let lookup = match discogs.fetch(subject).await {
            Ok(Some(image)) => {
                self.remember(subject, Some(&image)).await;
                Lookup::Found(image)
            }
            Ok(None) => {
                self.remember(subject, None).await;
                Lookup::NotFound
            }
            Err(Failure::Unavailable) => Lookup::Unavailable,
            // As without a token, and not remembered: with a good token the
            // picture comes after all.
            Err(Failure::Refused) => Lookup::NotFound,
        };
        self.busy
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&subject);
        lookup
    }

    /// What the cache knows: the picture, that there is none, or nothing.
    async fn cached(&self, subject: Subject) -> Option<Lookup> {
        let file = self.file(subject);
        match tokio::fs::read(&file).await {
            Ok(bytes) => return Some(Lookup::Found(Image::new(bytes))),
            Err(err) if err.kind() != ErrorKind::NotFound => {
                eprintln!("cannot read {}: {err}", file.display());
            }
            Err(_) => {}
        }
        tokio::fs::try_exists(none_marker(&file))
            .await
            .unwrap_or(false)
            .then_some(Lookup::NotFound)
    }

    /// Keeps a picture, or that there is none, on disk. A picture that can't
    /// be stored is still shown; it is fetched again next time.
    async fn remember(&self, subject: Subject, image: Option<&Image>) {
        let file = self.file(subject);
        let (path, bytes) = match image {
            Some(image) => (file, image.bytes.as_slice()),
            None => (none_marker(&file), &[][..]),
        };
        // Written to a temporary file first, so a half-written picture is
        // never served.
        let temp = path.with_extension("tmp");
        let written = async {
            if let Some(dir) = path.parent() {
                tokio::fs::create_dir_all(dir).await?;
            }
            tokio::fs::write(&temp, bytes).await?;
            tokio::fs::rename(&temp, &path).await
        };
        if let Err(err) = written.await {
            eprintln!("cannot store {}: {err}", path.display());
        }
    }

    fn file(&self, subject: Subject) -> PathBuf {
        self.cache.join(subject.path())
    }
}

fn none_marker(file: &std::path::Path) -> PathBuf {
    file.with_extension("none")
}

/// Asks Discogs, within its limit.
struct Fetcher {
    discogs: Discogs,
    client: reqwest::Client,
    limit: RateLimit,
    /// Discogs turned the token down: from then on, it isn't asked.
    refused: AtomicBool,
}

/// The part of an artist, master or release the server reads.
#[derive(Deserialize)]
struct WithImages {
    #[serde(default)]
    images: Vec<ImageInfo>,
}

#[derive(Deserialize)]
struct ImageInfo {
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    uri: String,
    /// A square of 150 pixels: enough for a portrait or a cover on a sharp
    /// screen.
    #[serde(default)]
    uri150: String,
}

/// Why there is no answer from Discogs.
enum Failure {
    /// Something went wrong that may be gone next time.
    Unavailable,
    /// Discogs doesn't accept the token.
    Refused,
}

impl Fetcher {
    fn new(discogs: Discogs) -> Self {
        let client = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .build()
            .expect("an HTTP client without special settings");
        Fetcher {
            discogs,
            client,
            limit: RateLimit::new(REQUESTS_PER_MINUTE, Duration::from_secs(60)),
            refused: AtomicBool::new(false),
        }
    }

    fn refused(&self) -> bool {
        self.refused.load(Ordering::Relaxed)
    }

    /// The picture of `subject`; `None` if it has none.
    async fn fetch(&self, subject: Subject) -> Result<Option<Image>, Failure> {
        let url = format!("{}/{}", self.discogs.api, subject.path());
        self.limit.wait().await;
        let response = self
            .client
            .get(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                self.discogs.credentials.header(),
            )
            .send()
            .await
            .map_err(|err| complain(&url, err))?;
        match response.status() {
            StatusCode::NOT_FOUND => return Ok(None),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                eprintln!(
                    "Discogs does not accept the token in .env ({}); no more pictures until the server restarts",
                    response.status()
                );
                self.refused.store(true, Ordering::Relaxed);
                return Err(Failure::Refused);
            }
            _ => {}
        }
        let response = require_success(&url, response)?;
        let info: WithImages = response.json().await.map_err(|err| complain(&url, err))?;
        let Some(image_url) = pick(&info.images) else {
            return Ok(None);
        };

        // The image itself is on Discogs' image server, outside the API and
        // its limit, and needs no token.
        let response = self
            .client
            .get(image_url)
            .send()
            .await
            .map_err(|err| complain(image_url, err))?;
        if matches!(response.status(), StatusCode::NOT_FOUND | StatusCode::GONE) {
            return Ok(None);
        }
        let response = require_success(image_url, response)?;
        let is_image = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("image/"));
        if !is_image {
            eprintln!("{image_url} is not an image");
            return Err(Failure::Unavailable);
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|err| complain(image_url, err))?;
        Ok(Some(Image::new(bytes.to_vec())))
    }
}

/// The primary image, or else the first, in the small size if it has one.
fn pick(images: &[ImageInfo]) -> Option<&str> {
    let image = images
        .iter()
        .find(|image| image.kind == "primary")
        .or(images.first())?;
    [&image.uri150, &image.uri]
        .into_iter()
        .find(|url| !url.is_empty())
        .map(String::as_str)
}

/// The response if it is a success; else reports its status.
fn require_success(url: &str, response: reqwest::Response) -> Result<reqwest::Response, Failure> {
    if response.status().is_success() {
        Ok(response)
    } else {
        eprintln!("{url} answered {}", response.status());
        Err(Failure::Unavailable)
    }
}

/// Reports a failed request; the URL never holds the token.
fn complain(url: &str, err: reqwest::Error) -> Failure {
    eprintln!("{url}: {}", err.without_url());
    Failure::Unavailable
}

/// The kind of image, from its first bytes. Discogs serves JPEG, and now and
/// then PNG, GIF or WebP.
fn content_type(bytes: &[u8]) -> &'static str {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', b'8', ..] => "image/gif",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "image/webp",
        _ => "application/octet-stream",
    }
}

/// At most `max` requests in any window of `per`: a request that would be
/// one too many waits until the oldest one is out of the window.
struct RateLimit {
    max: usize,
    per: Duration,
    /// When the requests in the current window were sent, oldest first.
    sent: tokio::sync::Mutex<VecDeque<Instant>>,
}

impl RateLimit {
    fn new(max: usize, per: Duration) -> Self {
        RateLimit {
            max,
            per,
            sent: tokio::sync::Mutex::default(),
        }
    }

    /// Waits until a request may be sent, and counts it as sent.
    async fn wait(&self) {
        // Held while waiting: the next request waits its turn behind this one.
        let mut sent = self.sent.lock().await;
        loop {
            let now = Instant::now();
            while sent
                .front()
                .is_some_and(|&first| now.duration_since(first) >= self.per)
            {
                sent.pop_front();
            }
            match sent.front() {
                Some(&first) if sent.len() >= self.max => {
                    tokio::time::sleep_until(first + self.per).await;
                }
                _ => break,
            }
        }
        sent.push_back(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn sixty_requests_go_at_once_and_the_sixty_first_waits_a_minute() {
        let limit = RateLimit::new(60, Duration::from_secs(60));
        let start = Instant::now();

        for _ in 0..60 {
            limit.wait().await;
        }
        assert_eq!(start.elapsed(), Duration::ZERO);

        limit.wait().await;
        assert_eq!(start.elapsed(), Duration::from_secs(60));
    }

    #[tokio::test(start_paused = true)]
    async fn the_window_slides() {
        let limit = RateLimit::new(2, Duration::from_secs(60));
        let start = Instant::now();

        limit.wait().await;
        tokio::time::sleep(Duration::from_secs(30)).await;
        limit.wait().await;
        // The first is out of the window after 60 seconds, the second after 90.
        limit.wait().await;
        assert_eq!(start.elapsed(), Duration::from_secs(60));
        limit.wait().await;
        assert_eq!(start.elapsed(), Duration::from_secs(90));
    }

    #[test]
    fn the_kind_of_image_comes_from_its_first_bytes() {
        assert_eq!(content_type(b"\xFF\xD8\xFF\xE0..."), "image/jpeg");
        assert_eq!(content_type(b"\x89PNG\r\n\x1a\n"), "image/png");
        assert_eq!(content_type(b"GIF89a"), "image/gif");
        assert_eq!(content_type(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(content_type(b"<html>"), "application/octet-stream");
    }

    #[test]
    fn the_primary_image_in_the_small_size_is_picked() {
        let image = |kind: &str, uri: &str, uri150: &str| ImageInfo {
            kind: kind.into(),
            uri: uri.into(),
            uri150: uri150.into(),
        };
        let images = [
            image("secondary", "a", "a150"),
            image("primary", "b", "b150"),
        ];
        assert_eq!(pick(&images), Some("b150"));
        assert_eq!(pick(&[image("secondary", "a", "")]), Some("a"));
        assert_eq!(pick(&[image("primary", "", "")]), None);
        assert_eq!(pick(&[]), None);
    }

    #[test]
    fn credentials_never_show_in_a_debug_print() {
        let token = Credentials::Token("secret-token".into());
        assert!(!format!("{token:?}").contains("secret"));
        let pair = Credentials::KeyAndSecret {
            key: "k".into(),
            secret: "secret-value".into(),
        };
        assert!(!format!("{pair:?}").contains("secret-value"));
    }
}
