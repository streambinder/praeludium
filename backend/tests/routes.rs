//! HTTP-level tests of the production route table: the app
//! entry on the client routes, assets and manifest from the app
//! build, the /app/ and legacy GET redirects, the dropped HTML
//! posts, and the public share routes. The JSON API has its own
//! suite in api.rs.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use praeludium::db::App;
use praeludium::handlers::router_with_app_dir;
use std::sync::Arc;
use tower::ServiceExt;

fn seed_piece(app: &App, composer: &str, work: &str, kind: &str, difficulty: i64) -> i64 {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO pieces(composer, work, kind, difficulty) VALUES(?,?,?,?)",
        rusqlite::params![composer, work, kind, difficulty],
    )
    .unwrap();
    db.last_insert_rowid()
}

async fn body_string(resp: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 22)
        .await
        .unwrap();
    String::from_utf8_lossy(&bytes).to_string()
}

fn req(method: &str, path: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .body(Body::empty())
        .unwrap()
}

fn form_req(path: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "http://localhost")
        .header(header::COOKIE, praeludium::test_support::FIXTURE_COOKIE)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn cutover_router() -> (axum::Router, Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "praeludium-cutover-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<div id=\"root\">app-entry</div>").unwrap();
    std::fs::write(dir.join("assets/index-abc123.js"), "console.log(1)").unwrap();
    std::fs::write(
        dir.join("manifest.webmanifest"),
        "{\"start_url\":\"/\",\"scope\":\"/\"}",
    )
    .unwrap();
    std::fs::write(dir.join("favicon.svg"), "<svg/>").unwrap();
    for icon in [
        "icon-192.png",
        "icon-512.png",
        "icon-maskable-512.png",
        "icon-monochrome-512.png",
    ] {
        std::fs::write(dir.join(icon), "png").unwrap();
    }
    let app = Arc::new(praeludium::test_support::test_app_with(
        praeludium::auth::AuthSettings::default(),
        praeludium::test_support::FakeMailer::new(),
        std::sync::Arc::new(chrono::Utc::now),
        dir.clone(),
    ));
    praeludium::test_support::fixture(&app);
    let r = router_with_app_dir(app.clone(), dir.clone());
    (r, app, dir)
}

#[tokio::test]
async fn cutover_app_routes_serve_the_entry() {
    let (r, _app, dir) = cutover_router();
    for path in [
        "/",
        "/pieces",
        "/auditions",
        "/auditions/3",
        "/auditions/3/readiness",
        "/auditions/3/mock",
        "/auditions/3/mock/2",
        "/diary",
        "/diary/day/2026-12-28",
        "/diary/piece/7",
        "/settings",
        "/login",
        "/register",
        "/auth/pending",
        "/auth/verify",
        "/auth/reset",
        "/setup",
    ] {
        let resp = r.clone().oneshot(req("GET", path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        assert_eq!(
            resp.headers().get(header::CACHE_CONTROL).unwrap(),
            "no-cache",
            "{path}"
        );
        assert!(
            body_string(resp).await.contains("app-entry"),
            "{path} serves the entry, not server HTML"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cutover_assets_and_manifest_never_fall_back() {
    let (r, _app, dir) = cutover_router();
    let resp = r
        .clone()
        .oneshot(req("GET", "/assets/index-abc123.js"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CACHE_CONTROL).unwrap(),
        "public, max-age=31536000, immutable"
    );
    for path in [
        "/assets/missing-xyz.js",
        "/icon-999.png",
        "/no-such-page",
        "/auditions/3/unknown",
        "/share/badtoken/extra",
        "/static/app.css",
        "/static/manifest.webmanifest",
        "/healthz",
    ] {
        let resp = r.clone().oneshot(req("GET", path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{path}");
        assert!(
            !body_string(resp).await.contains("app-entry"),
            "{path} must not fall back to the entry"
        );
    }
    let resp = r
        .clone()
        .oneshot(req("GET", "/manifest.webmanifest"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/manifest+json"
    );
    assert!(body_string(resp).await.contains("\"start_url\":\"/\""));
    for path in [
        "/favicon.svg",
        "/icon-192.png",
        "/icon-512.png",
        "/icon-maskable-512.png",
        "/icon-monochrome-512.png",
    ] {
        let resp = r.clone().oneshot(req("GET", path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
    }
    let resp = r.clone().oneshot(req("GET", "/api/nope")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert!(
        resp.headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("application/json"),
        "API misses stay JSON"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cutover_app_prefix_and_legacy_get_redirect() {
    let (r, _app, dir) = cutover_router();
    for (path, to) in [
        ("/app", "/"),
        ("/app/", "/"),
        ("/app/pieces", "/pieces"),
        ("/app/pieces?page=2", "/pieces?page=2"),
        ("/app/auditions/3/mock/2", "/auditions/3/mock/2"),
        ("/app/diary/day/2026-12-28", "/diary/day/2026-12-28"),
        ("/pezzi", "/pieces"),
        ("/pezzi?page=2", "/pieces?page=2"),
        ("/concorsi", "/auditions"),
        ("/concorsi/3", "/auditions/3"),
        ("/diario", "/diary"),
        ("/diario/giorno/2026-12-28", "/diary/day/2026-12-28"),
        ("/diario/pezzo/7", "/diary/piece/7"),
        ("/impostazioni", "/settings"),
    ] {
        let resp = r.clone().oneshot(req("GET", path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::MOVED_PERMANENTLY, "{path}");
        assert_eq!(resp.headers().get(header::LOCATION).unwrap(), to, "{path}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cutover_legacy_post_forwards_and_html_posts_drop() {
    let (r, _app, dir) = cutover_router();
    for path in [
        "/sessione",
        "/sessione/salta",
        "/disponibilita",
        "/disponibilita/elimina",
        "/concorsi/3/link",
        "/session",
        "/availability",
        "/recordings/1/share",
    ] {
        let resp = r.clone().oneshot(form_req(path, "")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "POST {path}");
    }
    // Paths the app owns answer 405 to a form post, not a forward.
    for path in ["/pezzi", "/impostazioni", "/settings"] {
        let resp = r.clone().oneshot(form_req(path, "")).await.unwrap();
        assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED, "POST {path}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn cutover_share_link_survives_on_the_production_table() {
    let (r, app, dir) = cutover_router();
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    let boundary = "cutoverboundary42";
    let payload = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"taken_on\"\r\n\r\n{}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"duration_sec\"\r\n\r\n12\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"take.webm\"\r\nContent-Type: audio/webm\r\n\r\nWEBMDATA0123456789\r\n--{boundary}--\r\n",
        today()
    );
    let upload = Request::builder()
        .method("POST")
        .uri(format!("/api/pieces/{pid}/recordings"))
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "http://localhost")
        .header(header::COOKIE, praeludium::test_support::FIXTURE_COOKIE)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(payload))
        .unwrap();
    let resp = r.clone().oneshot(upload).await.unwrap();
    assert_eq!(resp.status(), StatusCode::CREATED);
    let resp = r
        .clone()
        .oneshot(form_req("/api/recordings/1/share", ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let start = body.find("/share/").unwrap() + "/share/".len();
    let token: String = body[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    assert_eq!(token.len(), 48, "{body}");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/share/{token}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let page = body_string(resp).await;
    assert!(page.contains("Bach"), "{page}");
    assert!(!page.contains("app-entry"), "share stays server-rendered");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/share/{token}/audio")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_string(resp).await, "WEBMDATA0123456789");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn token_landing_routes_send_no_referrer() {
    let (r, _app, dir) = cutover_router();
    for path in ["/auth/verify", "/auth/reset"] {
        let resp = r.clone().oneshot(req("GET", path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{path}");
        assert_eq!(
            resp.headers().get("referrer-policy").unwrap(),
            "no-referrer",
            "{path}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
