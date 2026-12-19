//! Artist photos and album covers, fetched from the Discogs API once and
//! kept on disk. A fake Discogs on a local port stands in for the real one.

mod common;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use common::Backend;
use serde_json::{Value, json};
use server::images::{Credentials, Discogs};

const DRAKE: u32 = 151199;
const KENDRICK: u32 = 1567208;
/// The master of Good Kid, M.A.A.d City, with Poetic Justice.
const GKMC: u32 = 489469;

/// Where the server serves Drake's photo.
fn drake_photo() -> String {
    format!("/api/artists/{DRAKE}/photo")
}

const DRAKE_PHOTO: &[u8] = b"\xFF\xD8\xFF\xE0 a photo of Drake";
const GKMC_COVER: &[u8] = b"\x89PNG\r\n\x1a\n the cover of Good Kid";

/// A Discogs API on a local port: answers what it was told to and writes
/// down every request.
#[derive(Clone)]
struct FakeDiscogs {
    address: SocketAddr,
    state: Arc<FakeState>,
}

/// Status, content type and body.
type Answer = (StatusCode, &'static str, Vec<u8>);

#[derive(Default)]
struct FakeState {
    /// What to answer per path.
    answers: Mutex<HashMap<String, Answer>>,
    requests: Mutex<Vec<Recorded>>,
}

/// A request the fake got.
#[derive(Clone)]
struct Recorded {
    path: String,
    /// The Authorization header; empty without one.
    auth: String,
    agent: String,
}

impl FakeDiscogs {
    async fn start() -> Self {
        let state = Arc::new(FakeState::default());
        let app = Router::new().fallback(answer).with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let fake = FakeDiscogs { address, state };
        fake.answer_json(&format!("/artists/{DRAKE}"), fake.drake());
        fake.answer(
            "/img/drake-150.jpg",
            StatusCode::OK,
            "image/jpeg",
            DRAKE_PHOTO,
        );
        // Discogs has no photo of Kendrick.
        fake.answer_json(
            &format!("/artists/{KENDRICK}"),
            json!({ "id": KENDRICK, "name": "Kendrick Lamar" }),
        );
        fake.answer_json(&format!("/masters/{GKMC}"), json!({
            "id": GKMC,
            "images": [{ "type": "primary", "uri": fake.url("/img/gkmc.png"), "uri150": fake.url("/img/gkmc-150.png") }],
        }));
        fake.answer("/img/gkmc-150.png", StatusCode::OK, "image/png", GKMC_COVER);
        fake
    }

    /// Drake as the API has him: a secondary and a primary image.
    fn drake(&self) -> Value {
        json!({
            "id": DRAKE,
            "name": "Drake",
            "images": [
                { "type": "secondary", "uri": self.url("/img/other.jpg"), "uri150": self.url("/img/other-150.jpg") },
                { "type": "primary", "uri": self.url("/img/drake.jpg"), "uri150": self.url("/img/drake-150.jpg") },
            ],
        })
    }

    fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.address)
    }

    /// Our Discogs: the fake's address with a personal token.
    fn discogs(&self) -> Discogs {
        Discogs::new(self.url(""), Credentials::Token("secret-token".into()))
    }

    fn answer(&self, path: &str, status: StatusCode, content_type: &'static str, body: &[u8]) {
        self.state
            .answers
            .lock()
            .unwrap()
            .insert(path.into(), (status, content_type, body.to_vec()));
    }

    fn answer_json(&self, path: &str, body: Value) {
        self.answer(
            path,
            StatusCode::OK,
            "application/json",
            body.to_string().as_bytes(),
        );
    }

    /// The requests, in order.
    fn requests(&self) -> Vec<Recorded> {
        self.state.requests.lock().unwrap().clone()
    }

    /// The paths asked for, in order.
    fn requested(&self) -> Vec<String> {
        self.requests()
            .into_iter()
            .map(|request| request.path)
            .collect()
    }
}

async fn answer(State(state): State<Arc<FakeState>>, request: Request) -> Response {
    let path = request.uri().path().to_owned();
    let header = |name| {
        request
            .headers()
            .get(name)
            .map(|value| value.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let recorded = Recorded {
        path: path.clone(),
        auth: header(header::AUTHORIZATION),
        agent: header(header::USER_AGENT),
    };
    state.requests.lock().unwrap().push(recorded);
    match state.answers.lock().unwrap().get(&path) {
        Some((status, content_type, body)) => (
            *status,
            [(header::CONTENT_TYPE, *content_type)],
            body.clone(),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            "{\"message\": \"Resource not found.\"}",
        )
            .into_response(),
    }
}

#[tokio::test]
async fn an_artist_photo_is_fetched_once_and_then_comes_from_disk() {
    let discogs = FakeDiscogs::start().await;
    let mut backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));

    let first = backend.get_raw(&drake_photo()).await;
    let second = backend.get_raw(&drake_photo()).await;
    // After a restart, even without a token, the photo is still on disk.
    backend.restart(None);
    let after_restart = backend.get_raw(&drake_photo()).await;

    for (status, headers, body) in [first, second, after_restart] {
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
        assert_eq!(body, DRAKE_PHOTO);
    }
    // The primary image, in the small size.
    assert_eq!(
        discogs.requested(),
        [format!("/artists/{DRAKE}"), "/img/drake-150.jpg".into()]
    );
}

#[tokio::test]
async fn a_cover_is_fetched_once_and_then_comes_from_disk() {
    let discogs = FakeDiscogs::start().await;
    let backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));

    for _ in 0..2 {
        let (status, headers, body) = backend
            .get_raw(&format!("/api/covers/masters/{GKMC}"))
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "image/png");
        assert_eq!(body, GKMC_COVER);
    }
    assert_eq!(
        discogs.requested(),
        [format!("/masters/{GKMC}"), "/img/gkmc-150.png".into()]
    );
}

#[tokio::test]
async fn that_an_artist_has_no_photo_is_remembered() {
    let discogs = FakeDiscogs::start().await;
    let mut backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));

    let (first, _, _) = backend
        .get_raw(&format!("/api/artists/{KENDRICK}/photo"))
        .await;
    let (second, _, _) = backend
        .get_raw(&format!("/api/artists/{KENDRICK}/photo"))
        .await;
    backend.restart(Some(discogs.discogs()));
    let (after_restart, _, _) = backend
        .get_raw(&format!("/api/artists/{KENDRICK}/photo"))
        .await;

    assert_eq!([first, second, after_restart], [StatusCode::NOT_FOUND; 3]);
    assert_eq!(discogs.requested(), [format!("/artists/{KENDRICK}")]);
}

#[tokio::test]
async fn an_artist_discogs_does_not_know_is_remembered_as_without_photo() {
    let discogs = FakeDiscogs::start().await;
    let backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));

    for _ in 0..2 {
        let (status, _, _) = backend.get_raw("/api/artists/999999/photo").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(discogs.requested(), ["/artists/999999"]);
}

#[tokio::test]
async fn without_a_token_an_image_is_not_found_and_discogs_is_not_asked() {
    let discogs = FakeDiscogs::start().await;
    let mut backend = Backend::from_mini_discogs_with(None);

    let (status, _, _) = backend.get_raw(&drake_photo()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = backend
        .get_raw(&format!("/api/covers/masters/{GKMC}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(discogs.requested().is_empty());

    // Not found is not remembered: with a token the photo comes after all.
    backend.restart(Some(discogs.discogs()));
    let (status, _, body) = backend.get_raw(&drake_photo()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, DRAKE_PHOTO);
}

#[tokio::test]
async fn when_discogs_fails_it_is_asked_again_next_time() {
    let discogs = FakeDiscogs::start().await;
    let backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));
    discogs.answer(
        &format!("/artists/{DRAKE}"),
        StatusCode::TOO_MANY_REQUESTS,
        "application/json",
        b"{\"message\": \"You are making requests too quickly.\"}",
    );

    let (status, _, _) = backend.get_raw(&drake_photo()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    // Discogs is back.
    discogs.answer_json(&format!("/artists/{DRAKE}"), discogs.drake());
    let (status, _, body) = backend.get_raw(&drake_photo()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, DRAKE_PHOTO);
    assert_eq!(
        discogs.requested(),
        [
            format!("/artists/{DRAKE}"),
            format!("/artists/{DRAKE}"),
            "/img/drake-150.jpg".into()
        ]
    );
}

#[tokio::test]
async fn an_image_asked_for_twice_at_once_is_fetched_once() {
    let discogs = FakeDiscogs::start().await;
    let backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));

    let uri = drake_photo();
    let ((_, _, a), (_, _, b)) = tokio::join!(backend.get_raw(&uri), backend.get_raw(&uri));

    assert_eq!(a, DRAKE_PHOTO);
    assert_eq!(b, DRAKE_PHOTO);
    assert_eq!(
        discogs.requested(),
        [format!("/artists/{DRAKE}"), "/img/drake-150.jpg".into()]
    );
}

#[tokio::test]
async fn discogs_gets_the_token_and_our_own_user_agent() {
    let discogs = FakeDiscogs::start().await;
    let backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));

    backend.get_raw(&drake_photo()).await;

    let requests = discogs.requests();
    assert_eq!(requests[0].auth, "Discogs token=secret-token");
    assert!(
        requests[0].agent.starts_with("HopCount/"),
        "{}",
        requests[0].agent
    );
    // The image itself comes from Discogs' image server, without the token.
    assert_eq!(requests[1].auth, "");
    assert!(
        requests[1].agent.starts_with("HopCount/"),
        "{}",
        requests[1].agent
    );
}

#[tokio::test]
async fn a_token_discogs_refuses_counts_as_no_token() {
    let discogs = FakeDiscogs::start().await;
    let backend = Backend::from_mini_discogs_with(Some(discogs.discogs()));
    discogs.answer(
        &format!("/artists/{DRAKE}"),
        StatusCode::UNAUTHORIZED,
        "application/json",
        b"{\"message\": \"You must authenticate to access this resource.\"}",
    );

    let (status, _, _) = backend.get_raw(&drake_photo()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // The next picture doesn't ask Discogs any more.
    let (status, _, _) = backend
        .get_raw(&format!("/api/covers/masters/{GKMC}"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(discogs.requested(), [format!("/artists/{DRAKE}")]);
}

#[tokio::test]
async fn a_key_and_secret_work_as_well() {
    let discogs = FakeDiscogs::start().await;
    let credentials = Credentials::KeyAndSecret {
        key: "the-key".into(),
        secret: "the-secret".into(),
    };
    let backend = Backend::from_mini_discogs_with(Some(Discogs::new(discogs.url(""), credentials)));

    backend.get_raw(&drake_photo()).await;

    assert_eq!(
        discogs.requests()[0].auth,
        "Discogs key=the-key, secret=the-secret"
    );
}

#[tokio::test]
async fn a_path_points_to_the_photos_and_the_cover() {
    let backend = Backend::from_mini_discogs();

    let path = backend.path("Drake", "Kendrick Lamar").await;

    assert_eq!(
        path["artists"][0]["image"],
        format!("/api/artists/{DRAKE}/photo")
    );
    assert_eq!(
        path["artists"][1]["image"],
        format!("/api/artists/{KENDRICK}/photo")
    );
    assert_eq!(
        path["links"][0]["cover"],
        format!("/api/covers/masters/{GKMC}")
    );
}

#[tokio::test]
async fn a_proof_track_without_a_master_has_the_cover_of_its_release() {
    let backend = Backend::from_mini_discogs();

    // Release 5001, "Fallin' In Love", has no master.
    let path = backend.path("Shazz", "Derek Bays").await;

    assert_eq!(path["links"][0]["cover"], "/api/covers/releases/5001");
}

#[tokio::test]
async fn the_artists_found_by_name_have_no_photo() {
    // Suggestions while typing would ask Discogs for ten photos a keystroke.
    let backend = Backend::from_mini_discogs();

    let (_, artists) = backend.get("/api/artists?q=drake").await;

    assert!(artists[0].get("image").is_none(), "{artists}");
}
