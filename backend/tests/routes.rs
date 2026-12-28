//! HTTP-level integration tests against an in-memory database,
//! one fresh app per test. The HTML suite runs on the unmounted
//! pre-cutover table until the retire phase; the cutover tests
//! at the end run on the production table.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use praeludium::db::{App, open_memory};
use praeludium::handlers::{html_router, router_with_app_dir};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

fn test_app() -> (axum::Router, Arc<App>) {
    let app = Arc::new(App {
        db: Mutex::new(open_memory().unwrap()),
        data_dir: std::env::temp_dir().join(format!("praeludium-test-{}", std::process::id())),
        current_user_id: praeludium::db::SEEDED_USER_ID,
    });
    let r = html_router(app.clone());
    (r, app)
}

fn test_router() -> axum::Router {
    test_app().0
}

/// Insert a theater named after the audition label and return
/// its id. The derived audition name reads "{name}: Cello
/// (Fila)", so body assertions on the label keep working.
fn seed_theater(db: &rusqlite::Connection, name: &str) -> i64 {
    db.execute(
        "INSERT OR IGNORE INTO theaters(name, short_name, city) VALUES(?, ?, '')",
        rusqlite::params![name, name],
    )
    .unwrap();
    db.query_row(
        "SELECT id FROM theaters WHERE short_name = ?",
        rusqlite::params![name],
        |row| row.get(0),
    )
    .unwrap()
}

/// Insert an audition directly and enroll the user in it with
/// the given priority weight. Returns the auto-assigned id.
fn seed_audition(app: &App, name: &str, date: &str, weight: i64) -> i64 {
    let db = app.db.lock().unwrap();
    let theater_id = seed_theater(&db, name);
    db.execute(
        "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
        VALUES(?, 3, 4, ?)",
        rusqlite::params![theater_id, date],
    )
    .unwrap();
    let id = db.last_insert_rowid();
    praeludium::db::ensure_test_user(&db).unwrap();
    db.execute(
        "INSERT INTO enrollments(user_id, audition_id, weight) VALUES(1, ?, ?)",
        rusqlite::params![id, weight],
    )
    .unwrap();
    id
}

/// Insert an audition directly without enrolling. An unenrolled
/// audition carries no priority weight for the user.
fn seed_open_audition(app: &App, name: &str, date: &str, _weight: i64) -> i64 {
    let db = app.db.lock().unwrap();
    let theater_id = seed_theater(&db, name);
    db.execute(
        "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
        VALUES(?, 3, 4, ?)",
        rusqlite::params![theater_id, date],
    )
    .unwrap();
    db.last_insert_rowid()
}

/// Insert a piece directly. Returns the auto-assigned id.
fn seed_piece(app: &App, composer: &str, work: &str, kind: &str, difficulty: i64) -> i64 {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO pieces(composer, work, kind, difficulty) VALUES(?,?,?,?)",
        rusqlite::params![composer, work, kind, difficulty],
    )
    .unwrap();
    db.last_insert_rowid()
}

/// Link a piece to an audition directly.
fn link(app: &App, piece: i64, audition: i64) {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?,?)",
        rusqlite::params![piece, audition],
    )
    .unwrap();
}

/// Link a piece to an audition with a note and an optional flag.
fn link_full(app: &App, piece: i64, audition: i64, note: &str, optional: bool) {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO piece_audition(piece_id, audition_id, note, optional) VALUES(?,?,?,?)",
        rusqlite::params![piece, audition, note, optional as i64],
    )
    .unwrap();
}

/// Link a piece to an audition as one alternative of a named choice.
fn link_choice(app: &App, piece: i64, audition: i64, cluster: &str) {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO piece_audition(piece_id, audition_id, optional, cluster) VALUES(?,?,1,?)",
        rusqlite::params![piece, audition, cluster],
    )
    .unwrap();
}

/// Insert a round directly. Returns the auto-assigned id.
fn seed_round(app: &App, audition: i64, name: &str) -> i64 {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO audition_rounds(audition_id, position, name) VALUES(?, 1, ?)",
        rusqlite::params![audition, name],
    )
    .unwrap();
    db.last_insert_rowid()
}

/// Declare a baseline for every piece that lacks a valued session.
/// The home plan renders only once no active piece waits for a
/// baseline, so plan tests declare baselines for the seeded
/// repertoire too.
fn declare_all_baselines(app: &App) {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO sessions(date, piece_id, minutes, confidence, note)
         SELECT '2026-10-20', id, 0, 3, 'baseline' FROM pieces
         WHERE id NOT IN (SELECT piece_id FROM sessions)",
        [],
    )
    .unwrap();
}

/// Insert one session row directly, for diary and plan fixtures.
fn seed_session(app: &App, date: &str, piece: i64, minutes: i64, conf: i64, note: &str) {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO sessions(date, piece_id, minutes, confidence, note) VALUES(?,?,?,?,?)",
        rusqlite::params![date, piece, minutes, conf, note],
    )
    .unwrap();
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
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn hx_form_req(path: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(path)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("HX-Request", "true")
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn hx_req(path: &str) -> Request<Body> {
    Request::builder()
        .method("GET")
        .uri(path)
        .header("HX-Request", "true")
        .body(Body::empty())
        .unwrap()
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// A date n days before today, as YYYY-MM-DD.
fn days_ago(n: i64) -> String {
    (chrono::Local::now() - chrono::Duration::days(n))
        .format("%Y-%m-%d")
        .to_string()
}

/// A date n days after today, as YYYY-MM-DD.
fn days_ahead(n: i64) -> String {
    (chrono::Local::now() + chrono::Duration::days(n))
        .format("%Y-%m-%d")
        .to_string()
}

/// The ranked strip section of a rendered home page.
fn strip_section(body: &str) -> &str {
    let start = body.find("<div class=\"strip\">").unwrap();
    let end = body[start..].find("</section>").unwrap() + start;
    &body[start..end]
}

/// The "Da dove parti?" baseline section of a rendered home page.
fn baseline_section(body: &str) -> &str {
    let start = body.find("<section id=\"baseline\"").unwrap();
    let end = body[start..].find("</section>").unwrap() + start;
    &body[start..end]
}

#[tokio::test]
async fn empty_app_pages_render() {
    let r = test_router();
    for path in ["/", "/pieces", "/auditions", "/diary", "/settings"] {
        let resp = r.clone().oneshot(req("GET", path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "GET {path}");
        let body = body_string(resp).await;
        assert!(body.contains("præludium"), "GET {path} body");
    }
    // The pages render the seeded repertoire, not empty lists.
    let resp = r.clone().oneshot(req("GET", "/auditions")).await.unwrap();
    assert!(
        body_string(resp).await.contains("Santa Cecilia"),
        "seeded audition lists"
    );
    let resp = r.clone().oneshot(req("GET", "/pieces")).await.unwrap();
    assert!(
        body_string(resp).await.contains("Beethoven"),
        "seeded piece lists"
    );
}

#[tokio::test]
async fn piece_and_session_flow() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Test Audition", "2027-01-10", 4);
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);
    let resp = r.clone().oneshot(req("GET", "/pieces")).await.unwrap();
    assert!(body_string(resp).await.contains("Bach"));
    // The piece waits for its baseline declaration on the home page.
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert!(body_string(resp).await.contains("baseline"));
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/pieces/{pid}/baseline"), "confidence=3"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/availability",
            &format!("date={}&start=09:00&end=12:00&label=", today()),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=30&confidence=4"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r.clone().oneshot(req("GET", "/diary")).await.unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Bach"), "diary shows the practiced piece");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{}", today())))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{pid}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn validation_errors_match() {
    let r = test_router();
    let resp = r
        .clone()
        .oneshot(form_req("/session", "piece_id=0&minutes=1&confidence=3"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req("/settings/language", "lang=xx"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/settings",
            "urgency_k=-1&urgency_horizon=60&recency_cap=1&diff_horizon=0.25&diff_boost=0.075",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary/piece/999"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary/day/2026-13-40"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn language_cookie_flow() {
    let r = test_router();
    let resp = r
        .clone()
        .oneshot(form_req("/settings/language", "lang=it"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("lang=it"), "cookie: {cookie}");
    assert!(cookie.contains("HttpOnly") && cookie.contains("Secure"));
    let resp = r
        .clone()
        .oneshot(form_req("/settings/language", "lang=auto"))
        .await
        .unwrap();
    let cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("Max-Age=0"), "cookie: {cookie}");
}

#[tokio::test]
async fn mock_flow() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Mock Cup", "2027-02-01", 3);
    let pid = seed_piece(&app, "Brahms", "Sonata", "excerpt", 5);
    link(&app, pid, aid);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock"),
            "mode=sample&count=1&record=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        resp.headers().get(header::LOCATION).unwrap(),
        &format!("/auditions/{aid}/mock/1")
    );
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Brahms"), "mock run shows the piece");
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            "item_id=1&confidence=5&note=ok",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("5/5") || body.contains("5,5") || body.contains('5'));
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/readiness")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{aid}/mock/1/delete"), ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn mock_skip_current_and_rated() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Skip Cup", "2027-02-01", 3);
    for composer in ["Alpha", "Beta", "Gamma"] {
        let pid = seed_piece(&app, composer, "Piece", "excerpt", 3);
        link(&app, pid, aid);
    }
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{aid}/mock"), "mode=all"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let items = app.mock_by_id(1).unwrap().items;
    assert_eq!(items.len(), 3);
    // The run page offers the skip button for the current piece.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    assert!(body_string(resp).await.contains("/skip"));
    // Skip the current piece: the mock advances, no rating.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/skip"),
            &format!("item_id={}", items[0].id),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    // A skipped item cannot take a rating afterwards.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            &format!("item_id={}&confidence=5", items[0].id),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    // Rate the second piece, then skip it retroactively: the
    // rating clears and the piece leaves every consumer.
    for form in [format!("item_id={}&confidence=3&note=weak", items[1].id)] {
        let resp = r
            .clone()
            .oneshot(form_req(&format!("/auditions/{aid}/mock/1/rate"), &form))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    }
    assert_eq!(app.mock_by_id(1).unwrap().rated, 1);
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/skip"),
            &format!("item_id={}", items[1].id),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let mock = app.mock_by_id(1).unwrap();
    assert_eq!(mock.rated, 0);
    assert_eq!(mock.skipped, 2);
    assert!(mock.items[0].skipped && mock.items[1].skipped);
    assert_eq!(mock.items[1].confidence, 0);
    assert_eq!(mock.items[1].note, "");
    assert!(
        app.mock_observations(items[1].piece_id, Some(aid))
            .unwrap()
            .is_empty(),
        "a skipped piece feeds no preparation observation"
    );
    // Rate the last piece: the mock completes, progress counts
    // rated over non-skipped, the summary marks the skips.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            &format!("item_id={}&confidence=4", items[2].id),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("1 of 1"), "progress excludes skips: {body}");
    assert!(body.contains("2 skipped"), "skipped count shows");
    assert!(
        body.contains("Mark as skipped"),
        "the summary button marks, it does not skip"
    );
    // The diary day card counts the same way.
    let today = praeludium::db::today_str();
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{today}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("1 of 1"), "day card progress: {body}");
    assert!(body.contains("2 skipped"), "day card skipped count");
    // Skipping the last rated piece leaves no diary mock.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/skip"),
            &format!("item_id={}", items[2].id),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{today}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        !body.contains(&format!("/auditions/{aid}/mock/1")),
        "an all-skipped mock leaves no diary entry"
    );
    // A bad item and a foreign mock fail cleanly.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/skip"),
            "item_id=abc",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/9/skip"),
            "item_id=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn legacy_redirects_and_static() {
    let r = test_router();
    let resp = r.clone().oneshot(req("GET", "/pezzi")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::MOVED_PERMANENTLY);
    assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/pieces");
    let resp = r
        .clone()
        .oneshot(form_req("/sessione", "piece_id=1&minutes=1&confidence=1"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(resp.headers().get(header::LOCATION).unwrap(), "/session");
    let resp = r
        .clone()
        .oneshot(req("GET", "/static/app.css"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(req("GET", "/static/nope.css"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = r
        .clone()
        .oneshot(req("GET", "/no-such-page"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    assert_eq!(body_string(resp).await, "404 page not found\n");
    let resp = r.clone().oneshot(req("DELETE", "/pieces")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);
}

/// The web app manifest carries the maskable and monochrome icons
/// Android needs for adaptive and themed launcher icons; without
/// it the home-screen shortcut falls back to the favicon and the
/// system auto-themes it inverted. The link opts into credentials
/// because browsers otherwise fetch the manifest anonymously and
/// an authenticating proxy answers 401.
#[tokio::test]
async fn manifest_and_launcher_icons() {
    let r = test_router();
    let resp = r
        .clone()
        .oneshot(req("GET", "/static/manifest.webmanifest"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/manifest+json"
    );
    let body = body_string(resp).await;
    assert!(body.contains("\"purpose\": \"maskable\""), "{body}");
    assert!(body.contains("\"purpose\": \"monochrome\""), "{body}");
    for icon in [
        "/static/icon-192.png",
        "/static/icon-512.png",
        "/static/icon-maskable-512.png",
        "/static/icon-monochrome-512.png",
    ] {
        let resp = r.clone().oneshot(req("GET", icon)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{icon}");
        assert_eq!(
            resp.headers().get(header::CONTENT_TYPE).unwrap(),
            "image/png",
            "{icon}"
        );
    }
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains(
            "<link rel=\"manifest\" href=\"/static/manifest.webmanifest\" \
             crossorigin=\"use-credentials\">"
        ),
        "layout links the manifest with credentials"
    );
}

#[tokio::test]
async fn recording_upload_share_and_range() {
    let dir = std::env::temp_dir().join(format!("praeludium-test-rec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let app = Arc::new(App {
        db: Mutex::new(open_memory().unwrap()),
        data_dir: dir.clone(),
        current_user_id: praeludium::db::SEEDED_USER_ID,
    });
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    let r = html_router(app);
    let boundary = "testboundary42";
    let payload = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"taken_on\"\r\n\r\n{}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"duration_sec\"\r\n\r\n12\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"take.webm\"\r\nContent-Type: audio/webm\r\n\r\nWEBMDATA0123456789\r\n--{boundary}--\r\n",
        today()
    );
    let upload = Request::builder()
        .method("POST")
        .uri(format!("/pieces/{pid}/recordings"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(payload))
        .unwrap();
    let resp = r.clone().oneshot(upload).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(body_string(resp).await.contains("\"id\":1"));
    let resp = r
        .clone()
        .oneshot(req("GET", "/recordings/1/audio"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(body_string(resp).await, "WEBMDATA0123456789");
    let ranged = Request::builder()
        .method("GET")
        .uri("/recordings/1/audio")
        .header(header::RANGE, "bytes=4-7")
        .body(Body::empty())
        .unwrap();
    let resp = r.clone().oneshot(ranged).await.unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(body_string(resp).await, "DATA");
    let resp = r
        .clone()
        .oneshot(form_req("/recordings/1/share", ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{pid}")))
        .await
        .unwrap();
    let page = body_string(resp).await;
    let start = page.find("/share/").unwrap() + "/share/".len();
    let token: String = page[start..].chars().take(48).collect();
    assert_eq!(token.len(), 48);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/share/{token}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(form_req("/recordings/1/share/revoke", ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/share/{token}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn audition_detail_shows_seed_links() {
    let r = test_router();
    // The seeded Santa Cecilia audition carries links and rounds.
    let resp = r.clone().oneshot(req("GET", "/auditions/1")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("santacecilia.it"),
        "detail lists the seeded link host"
    );
    assert!(
        body.contains("Bando ufficiale"),
        "detail lists the seeded link label"
    );
    let resp = r
        .clone()
        .oneshot(req("GET", "/auditions/999"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = r
        .clone()
        .oneshot(req("GET", "/auditions/abc"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    // The removed write routes are gone: POST on the kept path
    // answers 405, a removed sub-route answers 404.
    let resp = r
        .clone()
        .oneshot(form_req("/auditions", "name=Cup&date=2027-01-10&weight=4"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::METHOD_NOT_ALLOWED);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/auditions/1/links",
            "link_url=https://example.org/x",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn piece_filters_listing() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Cup", "2027-01-10", 4);
    let rid = seed_round(&app, aid, "Finale");
    let pid = seed_piece(&app, "Bach", "Suite II", "excerpt", 4);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO piece_audition(piece_id, audition_id, round_id, note) VALUES(?,?,?,?)",
            rusqlite::params![pid, aid, rid, "da capo"],
        )
        .unwrap();
    }
    // Filters scope to the linked excerpt.
    let resp = r
        .clone()
        .oneshot(req(
            "GET",
            &format!("/pieces?audition={aid}&kind=excerpt&q=Suite"),
        ))
        .await
        .unwrap();
    assert!(body_string(resp).await.contains("Suite II"));
    let resp = r
        .clone()
        .oneshot(req("GET", "/pieces?q=nomatch"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(req("GET", "/pieces/xyz/edit"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn today_skip_and_availability_delete() {
    let (r, app) = test_app();
    let aid = seed_open_audition(&app, "Cup", "2027-01-10", 4);
    // A new audition starts unenrolled: enroll it so the piece
    // reaches the plan.
    r.clone()
        .oneshot(form_req(&format!("/auditions/{aid}/enrollment"), ""))
        .await
        .unwrap();
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);
    r.clone()
        .oneshot(form_req(&format!("/pieces/{pid}/baseline"), "confidence=4"))
        .await
        .unwrap();
    r.clone()
        .oneshot(form_req(
            "/availability",
            &format!("date={}&start=08:00&end=23:00&label=", today()),
        ))
        .await
        .unwrap();
    declare_all_baselines(&app);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("plan-card"), "plan shows the piece: {body}");
    let resp = r
        .clone()
        .oneshot(form_req("/session/skip", &format!("piece_id={pid}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("skipped-card"), "home shows the skip card");
    // Logging minutes after the skip clears the marker.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=10&confidence=3"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert!(!body_string(resp).await.contains("skipped-card"));
    // The diary day page groups and labels the day.
    seed_session(&app, &today(), pid, 0, 0, "postponed");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{}", today())))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(form_req("/availability/delete", "id=1"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=5&confidence=3&bpm=999"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
}

#[tokio::test]
async fn settings_save_and_diary_filter() {
    let (r, app) = test_app();
    let resp = r
        .clone()
        .oneshot(form_req(
            "/settings",
            "urgency_k=2.5&urgency_horizon=45&recency_cap=1.2&diff_horizon=0.3&diff_boost=0.1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r.clone().oneshot(req("GET", "/settings")).await.unwrap();
    assert!(body_string(resp).await.contains("2.5"));
    let aid = seed_audition(&app, "Cup", "2027-01-10", 4);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary?c={aid}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r.clone().oneshot(req("GET", "/diary?c=abc")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(req("GET", "/share/sometoken/audio"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let resp = r
        .clone()
        .oneshot(form_req("/pieces/77/recordings", ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn diary_all_map_hides_past_only_pieces() {
    let (r, app) = test_app();
    let past = seed_audition(&app, "Pastcup", "2000-01-01", 3);
    let next = seed_audition(&app, "Nextcup", "2999-01-01", 3);
    let past_only = seed_piece(&app, "Pastonly", "Work", "solo", 3);
    let shared = seed_piece(&app, "Sharedpiece", "Work", "solo", 3);
    let future_only = seed_piece(&app, "Futureonly", "Work", "solo", 3);
    link(&app, past_only, past);
    link(&app, shared, past);
    link(&app, shared, next);
    link(&app, future_only, next);

    let resp = r.clone().oneshot(req("GET", "/diary")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("Sharedpiece"),
        "shared piece stays in all view"
    );
    assert!(body.contains("Futureonly"), "future piece in all view");
    assert!(
        !body.contains("Pastonly"),
        "past-only piece hidden in all view"
    );
    assert!(
        body.contains(&format!(
            "class=\"badge muted\" data-variant=\"outline\" href=\"&#x2f;diary?c={past}\""
        )),
        "unselected past chip stays muted outline"
    );

    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary?c={past}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("Pastonly"), "past chip shows its pieces");
    assert!(body.contains("Sharedpiece"), "past chip shows shared piece");
    assert!(
        !body.contains("Futureonly"),
        "past chip hides future-only piece"
    );
    assert!(
        body.contains("class=\"badge\" data-variant=\"primary\" href=\"&#x2f;diary\""),
        "selected past chip renders as a normal selected chip"
    );
    assert!(
        !body.contains("class=\"badge muted\" data-variant=\"primary\""),
        "selected past chip is not muted"
    );
}

#[tokio::test]
async fn mock_with_round_and_rerate_guard() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Cup", "2027-01-10", 4);
    let rid = seed_round(&app, aid, "Finale");
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO piece_audition(piece_id, audition_id, round_id) VALUES(?,?,?)",
            rusqlite::params![pid, aid, rid],
        )
        .unwrap();
    }
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{aid}/mock"), "round_id=99"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock"),
            &format!("round_id={rid}&mode=sample&count=5"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            "item_id=1&confidence=2",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    // Second rating of the same item is a no-op by design.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            "item_id=1&confidence=5",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert!(body_string(resp).await.contains("2"));
    let resp = r
        .clone()
        .oneshot(form_req("/auditions/9/mock", "mode=sample&count=1"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn auditions_list_and_diary_markers() {
    let (r, app) = test_app();
    // One concluded audition (past, not archived) and one upcoming
    // with a linked piece and a link row.
    let past = seed_open_audition(&app, "Past Cup", "2020-01-10", 2);
    let next = seed_open_audition(&app, "Next Cup", "2027-01-10", 4);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO audition_links(audition_id, label, url) VALUES(?, 'Bando', 'https://example.org/x')",
            rusqlite::params![next],
        )
        .unwrap();
    }
    let bach = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, bach, next);
    let resp = r.clone().oneshot(req("GET", "/auditions")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("Past Cup") && body.contains("Next Cup"));
    // The past audition shows the Past badge and no archived
    // string anywhere on the page.
    assert!(
        body.contains("<span class=\"badge muted\">past</span>"),
        "past badge on the list: {body}"
    );
    assert!(
        !body.to_lowercase().contains("archived"),
        "no archived string on the list: {body}"
    );
    // The past detail page shows the badge and no enrollment
    // toggle; the upcoming detail page keeps the toggle.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{past}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("<span class=\"badge muted\">past</span>"),
        "past badge on the detail page: {body}"
    );
    assert!(
        !body.contains("/enrollment"),
        "no enrollment toggle on a past audition: {body}"
    );
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{next}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(
        body_string(resp).await.contains("/enrollment"),
        "upcoming audition keeps the toggle"
    );
    // Diary day with every marker kind on a fixed past date.
    let day = "2026-10-12";
    seed_session(&app, day, bach, 0, 0, "skipped");
    let vivaldi = seed_piece(&app, "Vivaldi", "Concerto", "solo", 2);
    seed_session(&app, day, vivaldi, 0, 0, "auto-skipped");
    let haydn = seed_piece(&app, "Haydn", "Sonata", "solo", 2);
    seed_session(&app, day, haydn, 0, 0, "auto-skipped");
    seed_session(&app, day, haydn, 25, 3, "");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{day}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("Bach"), "skipped card: {body}");
    assert!(body.contains("Vivaldi"), "auto skipped card: {body}");
    assert!(body.contains("Haydn"), "practiced entry: {body}");
    // The diary list groups the same sessions.
    let resp = r.clone().oneshot(req("GET", "/diary")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(body_string(resp).await.contains("Haydn"));
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary?c={next}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn piece_detail_score_and_availability_validation() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Cup", "2027-01-10", 4);
    let bach = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, bach, aid);
    let solo = seed_piece(&app, "Solo", "Etude", "solo", 1);
    // A piece in the plan shows its score panel; a piece without
    // auditions renders the plain page.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{bach}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(body_string(resp).await.contains("Bach"));
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{solo}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    // Availability validation: bad clock values and empty spans.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/availability",
            "date=2026-10-20&start=25:00&end=26:00&label=",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/availability",
            "date=2026-10-20&start=10:00&end=10:00&label=",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req("/availability", "start=09:00&end=10:00&label=x"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(form_req("/availability/delete", "id=0"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", "/auditions/999/readiness"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    // Home in another language through the cookie.
    let localized = Request::builder()
        .method("GET")
        .uri("/")
        .header(header::COOKIE, "lang=de")
        .body(Body::empty())
        .unwrap();
    let resp = r.clone().oneshot(localized).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn recording_delete_flow() {
    let dir = std::env::temp_dir().join(format!("praeludium-test-del-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let app = Arc::new(App {
        db: Mutex::new(open_memory().unwrap()),
        data_dir: dir.clone(),
        current_user_id: praeludium::db::SEEDED_USER_ID,
    });
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    let r = html_router(app);
    let boundary = "delboundary";
    let payload = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"t.webm\"\r\nContent-Type: audio/webm\r\n\r\nDATA\r\n--{boundary}--\r\n"
    );
    let upload = Request::builder()
        .method("POST")
        .uri(format!("/pieces/{pid}/recordings"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(payload))
        .unwrap();
    let resp = r.clone().oneshot(upload).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    // Upload without the audio field is a 400.
    let payload2 = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"taken_on\"\r\n\r\n{}\r\n--{boundary}--\r\n",
        today()
    );
    let upload2 = Request::builder()
        .method("POST")
        .uri(format!("/pieces/{pid}/recordings"))
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(payload2))
        .unwrap();
    let resp = r.clone().oneshot(upload2).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req("/recordings/1/delete", ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", "/recordings/1/audio"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn segment_link_time_flow_and_delete_guard() {
    use praeludium::db::Segment;
    let (r, app) = test_app();
    let roma = seed_audition(&app, "Roma", "2026-12-06", 4);
    let napoli = seed_audition(&app, "Napoli", "2026-12-06", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto in Re", "solo", 3);

    // The segment is born on the piece and selected for the Roma link.
    let seg_id = app
        .add_segment(&Segment {
            piece_id: pid,
            alias: "Cadenza".into(),
            start_kind: "bar".into(),
            start_value: "100".into(),
            end_kind: "bar".into(),
            end_value: "130".into(),
            ..Default::default()
        })
        .unwrap();
    link(&app, pid, roma);
    link(&app, pid, napoli);
    app.set_link_segments(pid, roma, &[seg_id]).unwrap();
    let segs = app.segments_for_piece(pid).unwrap();
    assert_eq!(segs.len(), 1);
    assert_eq!(segs[0].label, "Cadenza");
    assert_eq!(app.link_segment_ids(pid, roma).unwrap(), vec![seg_id]);

    // The audition program names the part; the piece page has
    // no segment management surface.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{roma}")))
        .await
        .unwrap();
    assert!(body_string(resp).await.contains("Cadenza"));
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{pid}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Cadenza"));
    assert!(!body.contains("segnew"));

    // Link Napoli to the same segment.
    app.set_link_segments(pid, napoli, &[seg_id]).unwrap();
    assert_eq!(app.link_segment_ids(pid, napoli).unwrap(), vec![seg_id]);

    // Roma drops to the whole piece: the segment survives
    // because Napoli still asks for it.
    app.set_link_segments(pid, roma, &[]).unwrap();
    assert!(app.link_segment_ids(pid, roma).unwrap().is_empty());
    assert_eq!(app.segments_for_piece(pid).unwrap().len(), 1);
    assert!(!app.delete_segment(seg_id).unwrap());

    // Napoli drops it too: no link references it, it deletes.
    app.set_link_segments(pid, napoli, &[]).unwrap();
    assert!(app.delete_segment(seg_id).unwrap());
    assert!(app.segments_for_piece(pid).unwrap().is_empty());
}

#[tokio::test]
async fn session_logging_with_segment_scope() {
    use praeludium::db::Segment;
    let (r, app) = test_app();
    let roma = seed_audition(&app, "Roma", "2026-12-06", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto in Re", "solo", 3);
    let seg_id = app
        .add_segment(&Segment {
            piece_id: pid,
            alias: "Cadenza".into(),
            start_kind: "bar".into(),
            start_value: "100".into(),
            end_kind: "bar".into(),
            end_value: "130".into(),
            ..Default::default()
        })
        .unwrap();
    link(&app, pid, roma);
    app.set_link_segments(pid, roma, &[seg_id]).unwrap();

    // Log on the segment: the session carries it and the piece
    // page names it.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=25&confidence=4&segment_id={seg_id}"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    {
        let db = app.db.lock().unwrap();
        let stored: Option<i64> = db
            .query_row(
                "SELECT segment_id FROM sessions WHERE piece_id=?",
                rusqlite::params![pid],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(stored, Some(seg_id));
    }
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{pid}")))
        .await
        .unwrap();
    assert!(body_string(resp).await.contains("Cadenza"));

    // A segment id of another piece falls back to whole piece.
    let bach = seed_piece(&app, "Bach", "Suite", "solo", 3);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={bach}&minutes=10&confidence=3&segment_id={seg_id}"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let db = app.db.lock().unwrap();
    let stored: Option<i64> = db
        .query_row(
            "SELECT segment_id FROM sessions WHERE piece_id=?",
            rusqlite::params![bach],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, None);
}

#[tokio::test]
async fn manual_session_date() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Roma", "2026-12-06", 4);
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);

    // A chosen past date is stored as given.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=25&confidence=4&date=2026-08-15"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let stored: String = app
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT date FROM sessions WHERE piece_id=?",
            rusqlite::params![pid],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, "2026-08-15");
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary/day/2026-08-15"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // A skipped marker on the chosen date clears, as on today.
    seed_session(&app, "2026-08-16", pid, 0, 0, "skipped");
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=10&confidence=3&date=2026-08-16"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let markers: i64 = app
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE piece_id=? AND date='2026-08-16' AND note='skipped'",
            rusqlite::params![pid],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(markers, 0);

    // Malformed and future dates are rejected.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=10&confidence=3&date=2026-02-30"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=10&confidence=3&date=2999-01-01"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);

    // No date still means today.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=10&confidence=3"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let stored: String = app
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT date FROM sessions WHERE piece_id=? AND minutes=10 AND confidence=3 AND date=?",
            rusqlite::params![pid, today()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored, today());
}

#[tokio::test]
async fn today_plan_renders_segmented_items() {
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let napoli = seed_audition(&app, "Napoli", "2027-02-10", 3);
    let pid = seed_piece(&app, "Haydn", "Concerto in Re", "solo", 3);
    link(&app, pid, roma);
    link(&app, pid, napoli);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO segments (id, piece_id, alias) VALUES (30, ?, 'Cadenza')",
            rusqlite::params![pid],
        )
        .unwrap();
        db.execute(
            "INSERT INTO link_segments (piece_id, audition_id, segment_id) VALUES (?, ?, 30)",
            rusqlite::params![pid, roma],
        )
        .unwrap();
        db.execute(
            "INSERT INTO sessions (date, piece_id, minutes, confidence, note) VALUES (?1, ?, 0, 3, 'baseline')",
            rusqlite::params![today, pid],
        )
        .unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    // Two items for one piece: the Cadenza scope for Roma and
    // the whole piece for Napoli. The segmented card names the
    // part and offers the segment choice in its log form.
    assert!(body.contains("Cadenza"), "segment label on the plan");
    assert!(body.contains("segment_id"), "segment select on the card");
    assert!(body.contains("Roma") && body.contains("Napoli"));
}

#[tokio::test]
async fn today_strip_matches_build_plan_order_and_count() {
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let never = seed_piece(&app, "Haydn", "Concerto", "solo", 1);
    let three_days = seed_piece(&app, "Bach", "Suite", "solo", 1);
    let yesterday = seed_piece(&app, "Mozart", "Sonata", "solo", 1);
    for pid in [never, three_days, yesterday] {
        link(&app, pid, roma);
    }
    seed_session(&app, &days_ago(3), three_days, 20, 3, "");
    seed_session(&app, &days_ago(1), yesterday, 20, 3, "");
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    // Never practiced ranks first, three days ago second,
    // yesterday last: the rest penalty halves its score.
    let expected = app.build_plan(&today).unwrap();
    assert_eq!(expected.len(), 3);
    assert_eq!(expected[0].piece.id, never);
    assert_eq!(expected[1].piece.id, three_days);
    assert_eq!(expected[2].piece.id, yesterday);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("<div class=\"strip-wrap\">"),
        "strip sits in its fade wrapper"
    );
    let strip = strip_section(&body);
    assert_eq!(
        strip.matches("strip-card").count(),
        3,
        "the strip holds every scored item"
    );
    let titles = ["Haydn — Concerto", "Bach — Suite", "Mozart — Sonata"];
    let mut pos = 0;
    for title in titles {
        let at = strip[pos..].find(title).unwrap();
        pos += at;
    }
    // The plan cards below agree on the order.
    let plan_start = body.find("<h2>The plan</h2>").unwrap();
    let plan_end = body[plan_start..].find("</section>").unwrap() + plan_start;
    let plan = &body[plan_start..plan_end];
    let mut pos = 0;
    for title in titles {
        let at = plan[pos..].find(title).unwrap();
        pos += at;
    }
}

#[tokio::test]
async fn today_strip_has_scroll_buttons_and_fixed_links() {
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let never = seed_piece(&app, "Haydn", "Concerto", "solo", 1);
    let three_days = seed_piece(&app, "Bach", "Suite", "solo", 1);
    let yesterday = seed_piece(&app, "Mozart", "Sonata", "solo", 1);
    for pid in [never, three_days, yesterday] {
        link(&app, pid, roma);
    }
    seed_session(&app, &days_ago(3), three_days, 20, 3, "");
    seed_session(&app, &days_ago(1), yesterday, 20, 3, "");
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    // The buttons sit in the strip wrapper, with localized labels.
    assert!(
        body.contains(
            "<button type=\"button\" class=\"strip-nav strip-prev\" aria-label=\"Scroll left\">"
        ),
        "previous button with its label"
    );
    assert!(
        body.contains(
            "<button type=\"button\" class=\"strip-nav strip-next\" aria-label=\"Scroll right\">"
        ),
        "next button with its label"
    );
    // No strip card link is natively draggable: a drag on a card
    // scrolls the strip instead of dragging the link.
    let strip = strip_section(&body);
    assert_eq!(
        strip.matches("draggable=\"false\"").count(),
        3,
        "every strip card link is fixed"
    );
    // The script toggles the previous button and moves the strip
    // by one visible width on a button click.
    assert!(body.contains("/static/strip.js"), "strip module loaded");
    let strip_js = std::fs::read_to_string("static/strip.js").unwrap();
    assert!(strip_js.contains("has-prev"), "previous-button toggle");
    assert!(strip_js.contains("scrollTo"), "button scroll handler");
}

// The z-index of a rule block in the served stylesheet.
fn rule_z_index(css: &str, selector: &str) -> Option<u32> {
    let start = css.find(selector)?;
    let after = &css[start..];
    let end = after.find('}')?;
    let block = &after[..end];
    let at = block.find("z-index:")?;
    let rest = block[at + "z-index:".len()..].trim_start();
    rest.split(';').next()?.trim().parse().ok()
}

#[test]
fn strip_nav_buttons_stack_above_prep_pins() {
    let css = std::fs::read_to_string("static/app.css").unwrap();
    let nav = rule_z_index(&css, ".strip-nav {").unwrap();
    let pin = rule_z_index(&css, ".card .prep-pin {").unwrap();
    assert!(
        nav > pin,
        "strip buttons ({nav}) must sit above prep pins ({pin})"
    );
}

#[test]
fn strip_left_fade_appears_when_scrolled_right() {
    let css = std::fs::read_to_string("static/app.css").unwrap();
    let at = css.find(".strip-wrap::before {").unwrap();
    let end = css[at..].find('}').unwrap();
    let block = &css[at..at + end];
    assert!(block.contains("left: 0"), "left fade sits on the left edge");
    assert!(
        block.contains("linear-gradient(to left, transparent, var(--bg))"),
        "left fade runs from the left edge"
    );
    assert!(
        block.contains("z-index: 1"),
        "left fade sits above the opaque cards"
    );
    assert!(
        css.contains(".strip-wrap.has-prev::before"),
        "left fade shows while scrolled right"
    );
}

#[test]
fn basecoat_builtins_carry_components() {
    // Owner directive: reuse htmx and Basecoat builtins as
    // much as possible and customize only the palette, so
    // the authored sheet must not redefine the button,
    // badge, select, or card child padding defaults. The
    // nested subcard is a small Basecoat card itself, which
    // gives it the reduced inner inset; the single authored
    // adjustment is its outer margin, so its title lines up
    // with single card titles.
    let css = std::fs::read_to_string("static/app.css").unwrap();
    for selector in [
        "\n.btn {",
        "\n.badge {",
        "\n.select {",
        ".card > :where(section, div, header, footer)",
    ] {
        assert!(!css.contains(selector), "builtin redefined: {selector}");
    }
    let detail = std::fs::read_to_string("templates/audition_detail_content.html").unwrap();
    assert!(
        detail.contains("<div class=\"card subcard\" data-size=\"sm\">"),
        "subcard is a nested small Basecoat card"
    );
    assert!(
        css.contains(".card.subcard {\n  margin: 0 var(--space-s);\n  padding-inline: 0;\n}"),
        "subcard outer margin is the one spacing adjustment"
    );
    let header = std::fs::read_to_string("templates/header.html").unwrap();
    assert!(
        header.contains("<nav class=\"tabs\""),
        "desktop nav is the Basecoat tabs component"
    );
    // Direct links inside a card take the same inset as the
    // other direct children, so the readiness row and its
    // progress bar stay inside the card padding.
    assert!(
        css.contains(
            ".card > :where(p:not(.formula, .empty), form, ul, ol, details, h2, h3, pre, a)"
        ),
        "direct card links take the card inset"
    );
    // Boxed direct children take the inset as margin, so
    // their border and background stay off the card edge.
    assert!(
        css.contains(".card > :where(.formula, .empty, .alert)"),
        "boxed card children take the inset as margin"
    );
    // The authored link color covers plain links only, or
    // it paints selected chips and primary buttons in the
    // same brown as their background.
    assert!(
        css.contains("a:not(.btn, .badge, .ptile, .card-link, .brand, nav.tabs a)"),
        "link color leaves component links to Basecoat"
    );
    // The theme toggle carries no tooltip: it only created
    // visual artifacts above the navbar. The aria-label
    // stays for assistive technology.
    assert!(
        !header.contains("data-tooltip"),
        "theme toggle has no tooltip"
    );
    assert!(
        header.contains("aria-label=\"{{ t(\"theme.toggle\") }}\""),
        "theme toggle keeps its aria-label"
    );
    // Three colour scheme states, one icon and one
    // aria-label each: system, light, dark.
    for icon in ["icon-auto", "icon-sun", "icon-moon"] {
        assert!(header.contains(icon), "theme icon {icon}");
    }
    for state in ["system", "light", "dark"] {
        assert!(
            header.contains(&format!(
                "data-label-{state}=\"{{{{ t(\"theme.{state}\") }}}}\""
            )),
            "theme label {state}"
        );
        assert!(
            css.contains(&format!("html[data-theme-state=\"{state}\"]")),
            "theme icon state {state}"
        );
    }
    // The cycle returns to system, which clears the
    // stored choice and follows the system scheme live.
    let theme = std::fs::read_to_string("static/theme.js").unwrap();
    assert!(
        theme.contains("system: \"light\", light: \"dark\", dark: \"system\""),
        "theme cycle order"
    );
    assert!(
        theme.contains("localStorage.removeItem(key)"),
        "system state clears the stored choice"
    );
    assert!(
        theme.contains("media.addEventListener(\"change\""),
        "system state follows scheme changes live"
    );
    assert!(
        theme.contains("dataset.themeState = current"),
        "state published for the icon"
    );
    // The navbar brand mark is the æ logo asset itself,
    // not a letter tile.
    assert!(
        header.contains("<img class=\"brand-mark\" src=\"/static/favicon.svg\""),
        "brand mark reuses the logo asset"
    );
    assert!(
        !header.contains("<span class=\"brand-mark\">P</span>"),
        "no letter tile brand mark"
    );
    // The pieces filter form is a grid that stacks full width
    // on mobile instead of the broken flex row.
    assert!(
        css.contains(".card.filters {\n  display: grid;"),
        "filters grid"
    );
    let at = css.find("@media (width <= 640px)").unwrap();
    let mobile = &css[at..];
    assert!(
        mobile.contains(".filters {\n    grid-template-columns: 1fr;"),
        "filters stack on mobile"
    );
}

#[test]
fn mobile_nav_is_a_two_row_tabs_bar() {
    // Basecoat has no bottom tab bar component, so mobile
    // keeps the builtin tabs in a compact two-row navbar:
    // brand and theme toggle first, tabs second, no fixed
    // custom bar and no safe-area padding residue.
    let css = std::fs::read_to_string("static/app.css").unwrap();
    let mobile = &css[css.find("@media (width <= 560px)").unwrap()..];
    let mobile = &mobile[..mobile.find("@media (prefers-reduced-motion").unwrap()];
    assert!(mobile.contains("order: 3"), "tabs on the second row");
    assert!(
        mobile.contains("flex: 1 1 100%"),
        "tabs row spans the header"
    );
    assert!(
        mobile.contains("overflow-x: auto"),
        "tabs scroll instead of wrapping"
    );
    assert!(!mobile.contains("position: fixed"), "no fixed tab bar");
    assert!(
        !css.contains("env(safe-area-inset-bottom)"),
        "no safe-area residue"
    );
    assert!(
        !css.contains("overflow-x: clip"),
        "root overflow clip must not mask page overflow"
    );
    let header = std::fs::read_to_string("templates/header.html").unwrap();
    assert!(header.contains("aria-current"), "active tab announced");
    assert!(!header.contains("nav-icon"), "no tab bar icons");
    // List cards use the small Basecoat card size, so the
    // vertical gap between text rows stays compact.
    for template in [
        "templates/auditions_content.html",
        "templates/pieces_list.html",
        "templates/strip_partial.html",
    ] {
        let body = std::fs::read_to_string(template).unwrap();
        assert!(
            body.contains("data-size=\"sm\""),
            "small list cards in {template}"
        );
    }
}

#[tokio::test]
async fn today_done_card_shows_prep_after_practice() {
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 3);
    link(&app, pid, roma);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    seed_session(&app, &today, pid, 15, 0, "");
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let done_at = body.find("<h2>Done and skipped</h2>").unwrap();
    let done = &body[done_at..];
    assert!(
        done.contains("Haydn — Concerto"),
        "practiced piece is in the done section"
    );
    assert!(
        !done.contains("prep-dot lv0"),
        "done card dots are not zero after practice: {done}"
    );
}

#[tokio::test]
async fn today_extra_done_card_shows_prep_after_practice() {
    // A piece practiced outside the plan reaches the done section
    // as an extra done card: its dots must still carry its level.
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 3);
    link(&app, pid, roma);
    declare_all_baselines(&app);
    seed_session(&app, &today, pid, 15, 0, "");
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let done_at = body.find("<h2>Done and skipped</h2>").unwrap();
    let done = &body[done_at..];
    assert!(
        done.contains("Haydn — Concerto"),
        "practiced piece is in the done section"
    );
    assert!(
        !done.contains("prep-dot lv0"),
        "extra done card dots are not zero after practice: {done}"
    );
}

#[tokio::test]
async fn today_baseline_keeps_enrolled_only_and_one_per_cluster() {
    let (r, app) = test_app();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let fenice = seed_open_audition(&app, "Fenice", "2027-02-01", 3);
    let fenice_only = seed_piece(&app, "Mozart", "Sinfonia n. 40", "excerpt", 2);
    link(&app, fenice_only, fenice);
    let kept = seed_piece(&app, "Bach", "Suite", "solo", 2);
    link(&app, kept, roma);
    let piatti_first = seed_piece(&app, "Piatti", "Capriccio n. 6", "solo", 3);
    link_choice(&app, piatti_first, roma, "piatti");
    let piatti_sibling = seed_piece(&app, "Piatti", "Capriccio n. 3", "solo", 3);
    link_choice(&app, piatti_sibling, roma, "piatti");
    seed_session(&app, "2026-10-20", piatti_first, 0, 3, "baseline");
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let baseline = baseline_section(&body);
    assert!(baseline.contains("Bach — Suite"), "enrolled piece stays");
    assert!(!baseline.contains("Mozart"), "Fenice-only piece is absent");
    assert!(
        !baseline.contains("Capriccio n. 3"),
        "valued-cluster sibling is absent"
    );
    assert!(
        !baseline.contains("Capriccio n. 6"),
        "valued member needs no card"
    );
}

#[tokio::test]
async fn today_strip_renders_without_availability_or_baseline() {
    let (r, app) = test_app();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 1);
    link(&app, pid, roma);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("What to study today"), "strip heading");
    assert!(body.contains("strip-card"), "strip renders");
    assert!(
        body.contains("<details><summary>Generate study plan</summary>"),
        "generator collapsed"
    );
    assert!(!body.contains("<details open"), "nothing starts open");
    assert!(
        !body.contains("plan-card"),
        "no plan while the baseline is open"
    );
}

#[tokio::test]
async fn today_generator_and_manual_share_one_panel_without_availability() {
    let (r, app) = test_app();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 1);
    link(&app, pid, roma);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    let generator = body.find("Generate study plan").unwrap();
    let manual = body.find("Log a session by hand").unwrap();
    assert!(generator < manual, "generator before manual log");
    assert!(
        !body[generator..manual].contains("</section>"),
        "both details sit in one panel"
    );
    assert!(!body.contains("<details open"), "both start collapsed");
}

#[tokio::test]
async fn today_manual_joins_availability_panel_with_availability() {
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 1);
    link(&app, pid, roma);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("Log a session by hand").count(),
        1,
        "one manual log, inside the availability panel"
    );
    let add = body.find("Add a window").unwrap();
    let manual = body.find("Log a session by hand").unwrap();
    assert!(add < manual, "add-window before manual log");
    assert!(
        !body[add..manual].contains("</section>"),
        "both details sit in one panel"
    );
    assert!(!body.contains("<details open"), "both start collapsed");
}

#[tokio::test]
async fn today_strip_drops_practiced_piece() {
    let (r, app) = test_app();
    let today = today();
    let roma = seed_audition(&app, "Roma", "2027-01-10", 4);
    let rested = seed_piece(&app, "Bach", "Suite", "solo", 1);
    let fresh = seed_piece(&app, "Haydn", "Concerto", "solo", 1);
    link(&app, rested, roma);
    link(&app, fresh, roma);
    seed_session(&app, &days_ago(3), rested, 20, 3, "");
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    let first = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let before_body = body_string(first).await;
    let before = strip_section(&before_body);
    assert!(
        before.find("Haydn — Concerto").unwrap() < before.find("Bach — Suite").unwrap(),
        "never practiced ranks first"
    );
    // A session today drops the piece below the rested one,
    // with no marker: only the rank moves.
    seed_session(&app, &today, fresh, 20, 3, "");
    let second = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let after_body = body_string(second).await;
    let after = strip_section(&after_body);
    assert!(
        after.find("Bach — Suite").unwrap() < after.find("Haydn — Concerto").unwrap(),
        "practiced piece ranks lower"
    );
    assert!(!after.contains("badge done"), "no done marker on the strip");
}

#[tokio::test]
async fn link_note_round_trip() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Roma", "2026-12-06", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 3);
    link_full(&app, pid, aid, "ed. Schott", false);
    assert_eq!(
        app.piece_auditions(pid, &today()).unwrap()[0].note,
        "ed. Schott"
    );
    // The audition page and the piece page render the note as a note.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert!(
        body_string(resp).await.contains("Note: ed. Schott"),
        "note on the audition page"
    );
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{pid}")))
        .await
        .unwrap();
    assert!(
        body_string(resp).await.contains("Note: ed. Schott"),
        "note on the piece page"
    );
}

#[tokio::test]
async fn mock_item_shows_extracts_and_note() {
    use praeludium::db::Segment;
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Roma", "2026-12-06", 4);
    let pid = seed_piece(&app, "Haydn", "Concerto", "solo", 3);
    link_full(&app, pid, aid, "con cadenza", false);
    let seg_id = app
        .add_segment(&Segment {
            piece_id: pid,
            alias: "Cadenza".into(),
            start_kind: "bar".into(),
            start_value: "100".into(),
            end_kind: "bar".into(),
            end_value: "130".into(),
            ..Default::default()
        })
        .unwrap();
    app.set_link_segments(pid, aid, &[seg_id]).unwrap();
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock"),
            "mode=sample&count=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains("Excerpts: Cadenza"),
        "extract labels on the mock item"
    );
    assert!(
        body.contains("Note: con cadenza"),
        "link note on the mock item"
    );
}

#[tokio::test]
async fn mock_setup_defaults_and_launch_choices() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Choice Cup", &days_ahead(30), 3);
    let mandatory = seed_piece(&app, "Zmandatory", "Excerpt", "excerpt", 3);
    link(&app, mandatory, aid);
    let weak = seed_piece(&app, "Zchoice", "Aaa", "solo", 3);
    link_choice(&app, weak, aid, "choice");
    let strong = seed_piece(&app, "Zchoice", "Bbb", "solo", 3);
    link_choice(&app, strong, aid, "choice");
    seed_session(&app, &today(), strong, 180, 5, "");
    seed_session(&app, &today(), weak, 10, 1, "");

    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("name=\"mode\" value=\"all\" checked"),
        "all pieces is the default mode"
    );
    assert!(
        body.contains("name=\"mode\" value=\"sample\""),
        "sample mode radio"
    );
    assert!(
        body.contains("name=\"count\" min=\"1\" value=\"5\""),
        "sample size defaults to 5 with no maximum"
    );
    assert!(
        body.contains("name=\"best_only\" value=\"1\" checked"),
        "best cluster member only by default"
    );
    assert!(body.contains("All pieces"), "all pieces label");
    assert!(
        body.contains("Only the best of each choice cluster"),
        "best only label"
    );

    // All pieces with the best member only: the mandatory piece
    // and the strong cluster member, never the weak one.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock"),
            "mode=all&best_only=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let mock = app.mock_by_id(1).unwrap();
    let mut ids: Vec<i64> = mock.items.iter().map(|it| it.piece_id).collect();
    ids.sort_unstable();
    let mut want = vec![mandatory, strong];
    want.sort_unstable();
    assert_eq!(ids, want);

    // All pieces without best_only: every cluster member.
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{aid}/mock"), "mode=all"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(app.mock_by_id(2).unwrap().items.len(), 3);

    // A random sample of two from the best-only pool of two.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock"),
            "mode=sample&count=2&best_only=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(app.mock_by_id(3).unwrap().items.len(), 2);

    // A sample above the pool clamps to the pool; a sample of
    // zero or an unreadable size counts as one.
    for (mock_id, form) in [
        (4, "mode=sample&count=99&best_only=1"),
        (5, "mode=sample&count=0&best_only=1"),
        (6, "mode=sample&count=abc&best_only=1"),
    ] {
        let resp = r
            .clone()
            .oneshot(form_req(&format!("/auditions/{aid}/mock"), form))
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::SEE_OTHER);
        let want = if mock_id == 4 { 2 } else { 1 };
        assert_eq!(app.mock_by_id(mock_id).unwrap().items.len(), want, "{form}");
    }
}

#[tokio::test]
async fn mock_run_history_and_optional_badge() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "History Cup", &days_ahead(30), 3);
    let past = seed_piece(&app, "Zpast", "Played", "excerpt", 3);
    link(&app, past, aid);
    let choice = seed_piece(&app, "Zchoice", "Current", "solo", 3);
    link_choice(&app, choice, aid, "choice");
    let future = seed_piece(&app, "Zfuture", "Hidden", "excerpt", 3);
    link(&app, future, aid);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "UPDATE pieces SET movement='II movimento' WHERE id=?",
            rusqlite::params![choice],
        )
        .unwrap();
        db.execute(
            "INSERT INTO mocks(audition_id, date, record_take) VALUES(?, ?, 0)",
            rusqlite::params![aid, today()],
        )
        .unwrap();
        db.execute(
            "INSERT INTO mock_items(mock_id, piece_id, position) VALUES(1, ?, 1), (1, ?, 2), (1, ?, 3)",
            rusqlite::params![past, choice, future],
        )
        .unwrap();
    }
    // Rate the first piece; the run then shows it in the
    // compressed history, marks the optional current piece, and
    // keeps the future piece hidden.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            "item_id=1&confidence=4&note=done-note",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Already played"), "history heading");
    assert!(body.contains("Zpast"), "rated piece in the history");
    assert!(body.contains("done-note"), "rating note in the history");
    assert!(body.contains("confidence 4"), "rating in the history");
    assert!(body.contains("Zchoice"), "current piece");
    assert!(body.contains("II movimento"), "current movement");
    assert!(body.contains("Optional"), "optional badge on the current");
    assert!(!body.contains("Zfuture"), "future piece stays hidden");

    // Rate the optional piece; its badge moves into the history
    // and the mandatory current piece carries none.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            "item_id=2&confidence=5&note=choice-note",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Zfuture"), "last piece is current");
    assert!(body.contains("choice-note"), "optional note in history");
    assert_eq!(
        body.matches("Optional").count(),
        1,
        "one badge, in the history row"
    );

    // The final summary keeps the badge and the movement.
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{aid}/mock/1/rate"),
            "item_id=3&confidence=3",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/mock/1")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Mock complete"), "summary heading");
    assert_eq!(body.matches("Optional").count(), 1, "summary badge");
    assert!(body.contains("II movimento"), "summary movement");
}

#[tokio::test]
async fn hindemith_seed_movements() {
    let (_r, app) = test_app();
    let db = app.db.lock().unwrap();
    let mut stmt = db
        .prepare("SELECT movement FROM pieces WHERE composer='Hindemith' ORDER BY id")
        .unwrap();
    let movements: Vec<String> = stmt
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        movements,
        vec![
            "I movimento",
            "II movimento",
            "III movimento",
            "IV movimento",
            "V movimento"
        ]
    );
}

#[tokio::test]
async fn mock_rating_moves_preparation_and_shows_in_diary() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Mock Prep Cup", &days_ahead(30), 3);
    let other = seed_audition(&app, "Other Cup", &days_ahead(40), 3);
    let piece = seed_piece(&app, "Zprep", "Excerpt", "excerpt", 3);
    link(&app, piece, aid);
    link(&app, piece, other);
    seed_session(&app, &days_ago(2), piece, 60, 2, "");

    let tile = |app: &App, selected: Option<std::collections::HashSet<i64>>| {
        let filter = match &selected {
            Some(sel) => praeludium::prepmap::PrepFilter::Selected(sel),
            None => praeludium::prepmap::PrepFilter::All,
        };
        app.prep_tiles_for(&today(), 1.6, filter, "en")
            .unwrap()
            .into_iter()
            .find(|t| t.piece_id == piece)
            .unwrap()
    };
    let before = tile(&app, None);
    assert!((before.avg_conf - 2.0).abs() < f64::EPSILON);

    // A rated mock today: the security rating of the take is a
    // confidence observation, with no study minutes.
    let mock_id = {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO mocks(audition_id, date, record_take) VALUES(?, ?, 0)",
            rusqlite::params![aid, today()],
        )
        .unwrap();
        let mock_id = db.last_insert_rowid();
        db.execute(
            "INSERT INTO mock_items(mock_id, piece_id, position, confidence) VALUES(?, ?, 1, 5)",
            rusqlite::params![mock_id, piece],
        )
        .unwrap();
        mock_id
    };
    let after = tile(&app, None);
    assert!(
        (after.avg_conf - 3.5).abs() < f64::EPSILON,
        "{}",
        after.avg_conf
    );
    assert!(
        after.prep > before.prep,
        "{} vs {}",
        after.prep,
        before.prep
    );
    assert_eq!(after.minutes, 60, "no study volume from the mock");
    assert_eq!(after.sessions, 1, "session count stays study only");
    // Scoped readings: the mock counts for its own audition only.
    let scoped_a = tile(&app, Some([aid].into_iter().collect()));
    assert!((scoped_a.avg_conf - 3.5).abs() < f64::EPSILON);
    let scoped_b = tile(&app, Some([other].into_iter().collect()));
    assert!((scoped_b.avg_conf - 2.0).abs() < f64::EPSILON);
    // The plan confidence and recency read the take too.
    let (conf, rated) = app.latest_confidence(piece).unwrap();
    assert!(rated && (conf - 5.0).abs() < f64::EPSILON);
    assert_eq!(app.days_since_practice(piece, &today()).unwrap(), Some(0));

    // The diary list carries the mock badge for today.
    let resp = r.clone().oneshot(req("GET", "/diary")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("Mock audition"), "mock badge in diary list");
    assert!(body.contains("average 5"), "mock mean in diary list");
    // The day page links to the mock summary.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{}", today())))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains(&format!("/auditions/{aid}/mock/{mock_id}")),
        "day page mock link"
    );
    assert!(body.contains("Mock Prep Cup"), "day page audition name");

    // A mock-only day, with no study session, is a diary day.
    let yesterday_mock = {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO mocks(audition_id, date, record_take) VALUES(?, ?, 0)",
            rusqlite::params![other, days_ago(1)],
        )
        .unwrap();
        let mock_id = db.last_insert_rowid();
        db.execute(
            "INSERT INTO mock_items(mock_id, piece_id, position, confidence) VALUES(?, ?, 1, 4)",
            rusqlite::params![mock_id, piece],
        )
        .unwrap();
        mock_id
    };
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/day/{}", days_ago(1))))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains(&format!("/auditions/{other}/mock/{yesterday_mock}")),
        "mock-only day link"
    );
    assert!(
        !body.contains("No session logged on this day."),
        "mock-only day is not empty"
    );
    let resp = r.clone().oneshot(req("GET", "/diary")).await.unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains(&format!("/diary/day/{}", days_ago(1))),
        "mock-only day in diary list"
    );
}

#[tokio::test]
async fn diary_days_pagination() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Roma", "2026-12-06", 4);
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);
    // 35 practiced days: three full pages of 10 and a final page of 5.
    for d in 1..=31 {
        seed_session(&app, &format!("2026-08-{d:02}"), pid, 30, 3, "");
    }
    for d in 1..=4 {
        seed_session(&app, &format!("2026-09-{d:02}"), pid, 30, 3, "");
    }
    let resp = r.clone().oneshot(req("GET", "/diary")).await.unwrap();
    let body = body_string(resp).await;
    assert_eq!(body.matches("/diary/day/").count(), 10, "page 1 day cards");
    assert!(
        body.contains("href=\"&#x2f;diary?page=2\">Next</a>"),
        "next href on page 1"
    );
    assert!(body.contains("Page 1 of 4"), "page label on page 1");
    assert!(
        !body.contains("/diary/day/2026-08-01"),
        "oldest day not on page 1"
    );
    // The audition selection rides along in the pager hrefs.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary?c={aid}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains(&format!("href=\"&#x2f;diary?c={aid}&amp;page=2\">Next</a>")),
        "filtered next href"
    );
    // Page 2: another full page, prev back to the plain URL.
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary?page=2"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert_eq!(body.matches("/diary/day/").count(), 10, "page 2 day cards");
    assert!(
        body.contains("href=\"&#x2f;diary\">Previous</a>"),
        "prev href on page 2"
    );
    assert!(
        body.contains("href=\"&#x2f;diary?page=3\">Next</a>"),
        "next href on page 2"
    );
    assert!(body.contains("Page 2 of 4"), "page label on page 2");
    // Page 4: the remaining 5 days, including the oldest day.
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary?page=4"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert_eq!(body.matches("/diary/day/").count(), 5, "page 4 day cards");
    assert!(
        body.contains("/diary/day/2026-08-01"),
        "oldest day on page 4"
    );
    assert!(
        body.contains("href=\"&#x2f;diary?page=3\">Previous</a>"),
        "prev href on page 4"
    );
    assert!(!body.contains("Next</a>"), "no next on the last page");
    assert!(body.contains("Page 4 of 4"), "page label on page 4");
    // Out-of-range pages clamp: 99 to the last, 0 to the first.
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary?page=99"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("/diary/day/").count(),
        5,
        "clamped to last page"
    );
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary?page=0"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("/diary/day/").count(),
        10,
        "page 0 clamps to first"
    );
}

#[tokio::test]
async fn link_optional_round_trip() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    // The piece links as an optional choice.
    let pid = seed_piece(&app, "Dvorak", "Concerto", "solo", 3);
    link_full(&app, pid, aid, "", true);
    assert!(app.piece_auditions(pid, &today()).unwrap()[0].optional);
    // The audition page and the piece page render the badge.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert!(
        body_string(resp).await.contains("Optional"),
        "badge on the audition page"
    );
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/diary/piece/{pid}")))
        .await
        .unwrap();
    assert!(
        body_string(resp).await.contains("Optional"),
        "badge on the piece page"
    );
    // A piece linked without the flag defaults to required.
    let haydn = seed_piece(&app, "Haydn", "Concerto", "solo", 3);
    link(&app, haydn, aid);
    assert!(!app.piece_auditions(haydn, &today()).unwrap()[0].optional);
}

#[tokio::test]
async fn pool_card_on_audition_page_and_prepmap() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    let dvorak = seed_piece(&app, "Dvorak", "Concerto", "solo", 3);
    let schumann = seed_piece(&app, "Schumann", "Concerto", "solo", 3);
    let elgar = seed_piece(&app, "Elgar", "Concerto", "solo", 3);
    let haydn = seed_piece(&app, "Haydn", "Concerto in Re", "solo", 3);
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO piece_audition (piece_id, audition_id, cluster, optional) VALUES (?, ?, 'concerto', 1), (?, ?, 'concerto', 1), (?, ?, 'concerto', 1), (?, ?, NULL, 0)",
            rusqlite::params![dvorak, aid, schumann, aid, elgar, aid, haydn, aid],
        )
        .unwrap();
    }
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    // Four linked pieces render as two cards: one pool card
    // with the three alternatives, one single card.
    assert_eq!(
        body.matches("<article class=\"card reveal").count(),
        2,
        "pool members share one card"
    );
    // The pool card is composite: one subcard per member, each
    // with its own head link, inside a single outer card.
    assert_eq!(
        body.matches("<div class=\"card subcard\" data-size=\"sm\">")
            .count(),
        3,
        "pool card has one subcard per member"
    );
    for id in [dvorak, schumann, elgar] {
        assert!(
            body.contains(&format!("href=\"/diary/piece/{id}\"")),
            "pool subcard links member {id}"
        );
    }
    assert!(body.contains("Optional"), "optional badge on the page");
    // The preparation map carries one tile for the pool,
    // labelled with every member.
    assert!(
        body.contains("Dvorak — Concerto &#x2f; Elgar — Concerto &#x2f; Schumann — Concerto"),
        "pool tile lists every member"
    );
}

#[tokio::test]
async fn optional_tile_badge_audition_and_diary_scope() {
    let (r, app) = test_app();
    let carlo = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    let roma = seed_audition(&app, "Roma", "2027-01-20", 4);
    let dvorak = seed_piece(&app, "Dvorak", "Concerto", "solo", 3);
    let haydn = seed_piece(&app, "Haydn", "Concerto in Re", "solo", 3);
    // Dvorak is a choice for San Carlo but mandatory for Roma.
    link_full(&app, dvorak, carlo, "", true);
    link_full(&app, dvorak, roma, "", false);
    link_full(&app, haydn, carlo, "", false);
    // Audition map: the choice tile carries the badge in both
    // layouts, the mandatory tile does not.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{carlo}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("class=\"ptile-badge\"").count(),
        2,
        "audition map badges the choice tile in both layouts"
    );
    // Diary map: no badge unfiltered, or for Roma where the
    // piece is mandatory; badge only for the single San Carlo view.
    for (path, badges) in [
        ("/diary".to_string(), 0),
        (format!("/diary?c={roma}"), 0),
        (format!("/diary?c={carlo},{roma}"), 0),
        (format!("/diary?c={carlo}"), 2),
    ] {
        let resp = r.clone().oneshot(req("GET", &path)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = body_string(resp).await;
        assert_eq!(
            body.matches("class=\"ptile-badge\"").count(),
            badges,
            "diary map badge count for {path}"
        );
    }
}

#[tokio::test]
async fn pool_plan_card_shared_weight_and_member_choice() {
    let (r, app) = test_app();
    let today = today();
    let aid = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    let dvorak = seed_piece(&app, "Dvorak", "Concerto", "solo", 3);
    let schumann = seed_piece(&app, "Schumann", "Concerto", "solo", 3);
    link_choice(&app, dvorak, aid, "concerto");
    link_choice(&app, schumann, aid, "concerto");
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO sessions (date, piece_id, minutes, confidence, note) VALUES (?1, ?, 0, 3, 'baseline'), (?1, ?, 0, 3, 'baseline')",
            rusqlite::params![today, dvorak, schumann],
        )
        .unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    // One plan card for the pool, with a member selector in
    // its log form next to the manual form's own selector.
    assert_eq!(
        body.matches("<article class=\"card plan-card reveal\">")
            .count(),
        1,
        "pool members share one plan card"
    );
    assert_eq!(
        body.matches("<select class=\"select\" name=\"piece_id\"")
            .count(),
        2,
        "pool card carries a member selector"
    );
    // The pool counts the audition weight once, not per member.
    assert!(body.contains("base 4.0"), "shared weight");
    assert!(!body.contains("base 8.0"), "weight not summed per member");
    // Logging through the pool card records on the picked
    // member only.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={schumann}&minutes=20&confidence=4"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let db = app.db.lock().unwrap();
    let logged: i64 = db
        .query_row(
            "SELECT COALESCE(SUM(minutes), 0) FROM sessions WHERE piece_id=?1 AND date=?2 AND minutes>0",
            rusqlite::params![schumann, today],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(logged, 20, "session on the picked member");
    let other: i64 = db
        .query_row(
            "SELECT COALESCE(SUM(minutes), 0) FROM sessions WHERE piece_id=?1 AND date=?2 AND minutes>0",
            rusqlite::params![dvorak, today],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(other, 0, "no session on the other member");
}

#[tokio::test]
async fn strip_cluster_card_shows_leader_only() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    let alpha = seed_piece(&app, "Leaderalpha", "Capriccio", "solo", 3);
    let beta = seed_piece(&app, "Hiddenbeta", "Capriccio", "solo", 3);
    let gamma = seed_piece(&app, "Hiddengamma", "Capriccio", "solo", 3);
    for id in [alpha, beta, gamma] {
        link_choice(&app, id, aid, "capricci");
    }
    seed_session(&app, &today(), alpha, 60, 5, "");
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let strip = strip_section(&body);
    assert!(strip.contains("Leaderalpha — Capriccio"), "leader in strip");
    assert!(
        strip.contains(&format!("href=\"/diary/piece/{alpha}\"")),
        "strip card links the leader"
    );
    assert!(
        !strip.contains("Hiddenbeta"),
        "hidden member off the strip card"
    );
    assert!(
        !strip.contains("Hiddengamma"),
        "hidden member off the strip card"
    );
    assert!(strip.contains("+ 2 hidden"), "hidden count chip");
    assert!(strip.contains("Optional"), "optional badge kept");
}

#[tokio::test]
async fn strip_cluster_card_without_info_lists_every_member() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    let alpha = seed_piece(&app, "Noinfoalpha", "Capriccio", "solo", 3);
    let beta = seed_piece(&app, "Noinfobeta", "Capriccio", "solo", 3);
    for id in [alpha, beta] {
        link_choice(&app, id, aid, "capricci");
    }
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let strip = strip_section(&body);
    assert!(strip.contains("Noinfoalpha — Capriccio"), "member listed");
    assert!(strip.contains("Noinfobeta — Capriccio"), "member listed");
    assert!(
        strip.contains(&format!("href=\"/diary/piece/{alpha}\"")),
        "member link kept"
    );
    assert!(
        strip.contains(&format!("href=\"/diary/piece/{beta}\"")),
        "member link kept"
    );
}

#[tokio::test]
async fn pool_member_with_mandatory_link_planned_normally() {
    let (r, app) = test_app();
    let today = today();
    let carlo = seed_audition(&app, "San Carlo", "2027-01-10", 4);
    let cagliari = seed_audition(&app, "Cagliari", "2027-02-10", 3);
    let dvorak = seed_piece(&app, "Dvorak", "Concerto", "solo", 3);
    let schumann = seed_piece(&app, "Schumann", "Concerto", "solo", 3);
    link_choice(&app, dvorak, carlo, "concerto");
    link_full(&app, dvorak, cagliari, "", false);
    link_choice(&app, schumann, carlo, "concerto");
    {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO sessions (date, piece_id, minutes, confidence, note) VALUES (?1, ?, 0, 3, 'baseline'), (?1, ?, 0, 3, 'baseline')",
            rusqlite::params![today, dvorak, schumann],
        )
        .unwrap();
        db.execute(
            "INSERT INTO availability (date, start_min, end_min, kind) VALUES (?1, 0, 1439, 'free')",
            rusqlite::params![today],
        )
        .unwrap();
    }
    declare_all_baselines(&app);
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    // The mandatory-elsewhere member leaves the pool: two
    // single cards, no pool selector beyond the manual form.
    assert_eq!(
        body.matches("<article class=\"card plan-card reveal\">")
            .count(),
        2,
        "no pool card when a member is mandatory elsewhere"
    );
    assert_eq!(
        body.matches("<select class=\"select\" name=\"piece_id\"")
            .count(),
        1,
        "no pool member selector"
    );
}

#[tokio::test]
async fn enrollment_toggle_round_trip() {
    let (r, app) = test_app();
    let aid = seed_open_audition(&app, "Cup", "2027-01-10", 4);
    // A new audition starts unenrolled: no badge, enroll button.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(!body.contains("Enrolled"), "starts unenrolled: {body}");
    assert!(body.contains("Enroll"), "enroll button shows");
    // Enroll: the row appears and the badge flips to Unenroll.
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{aid}/enrollment"), ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        enrollment_count(&app, aid),
        1,
        "one enrollments row after enroll"
    );
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Enrolled"), "badge shows after enroll");
    assert!(body.contains("Unenroll"), "unenroll button shows");
    // Unenroll: the row is gone and the badge with it.
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{aid}/enrollment"), ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(enrollment_count(&app, aid), 0, "no row after unenroll");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert!(!body_string(resp).await.contains("Enrolled"));
    // An unknown audition is a 404, not a flip.
    let resp = r
        .clone()
        .oneshot(form_req("/auditions/999/enrollment", ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn enrollment_toggle_ensures_user_on_fresh_database() {
    let (r, app) = test_app();
    // A fresh database holds no users row (Phase 1).
    let users: i64 = {
        let db = app.db.lock().unwrap();
        db.query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))
            .unwrap()
    };
    assert_eq!(users, 0, "fresh database holds no users row");
    let audition_id = {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
            VALUES(1, 3, 4, '2027-03-01')",
            [],
        )
        .unwrap();
        db.last_insert_rowid()
    };
    let resp = r
        .clone()
        .oneshot(form_req(
            &format!("/auditions/{audition_id}/enrollment"),
            "",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        enrollment_count(&app, audition_id),
        1,
        "one enrollments row after enroll"
    );
}

fn enrollment_count(app: &App, audition_id: i64) -> i64 {
    let db = app.db.lock().unwrap();
    db.query_row(
        "SELECT COUNT(*) FROM enrollments WHERE user_id=1 AND audition_id=?",
        rusqlite::params![audition_id],
        |row| row.get(0),
    )
    .unwrap()
}

#[tokio::test]
async fn plan_excludes_unenrolled_and_diary_stays_open() {
    let (r, app) = test_app();
    let aid = seed_open_audition(&app, "Cup", "2027-01-10", 4);
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);
    r.clone()
        .oneshot(form_req(&format!("/pieces/{pid}/baseline"), "confidence=4"))
        .await
        .unwrap();
    r.clone()
        .oneshot(form_req(
            "/availability",
            &format!("date={}&start=08:00&end=23:00&label=", today()),
        ))
        .await
        .unwrap();
    declare_all_baselines(&app);
    // Unenrolled: the piece is linked but the plan is empty.
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("<article class=\"card plan-card reveal\">")
            .count(),
        0,
        "no plan card while unenrolled"
    );
    // Diary logging still works on the unenrolled piece. The
    // session is dated in the past, so today stays unpracticed
    // and the plan card below still renders as a plan item.
    let resp = r
        .clone()
        .oneshot(form_req(
            "/session",
            &format!("piece_id={pid}&minutes=10&confidence=3&date=2026-01-05"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let logged: i64 = {
        let db = app.db.lock().unwrap();
        db.query_row(
            "SELECT COUNT(*) FROM sessions WHERE piece_id=? AND minutes=10",
            rusqlite::params![pid],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(logged, 1, "session saved while unenrolled");
    // Enroll: the same piece reaches the plan.
    r.clone()
        .oneshot(form_req(&format!("/auditions/{aid}/enrollment"), ""))
        .await
        .unwrap();
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("<article class=\"card plan-card reveal\">")
            .count(),
        1,
        "one plan card after enroll"
    );
}

#[tokio::test]
async fn manual_log_list_shows_enrolled_pieces_only() {
    let (r, app) = test_app();
    let cup = seed_open_audition(&app, "Cup", "2027-01-10", 4);
    let plate = seed_open_audition(&app, "Plate", "2027-02-10", 3);
    let bach = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, bach, cup);
    let haydn = seed_piece(&app, "Haydn", "Concerto", "solo", 3);
    link(&app, haydn, plate);
    // Enroll only in Cup: the manual log list keeps the Cup piece
    // and drops the Plate piece.
    r.clone()
        .oneshot(form_req(&format!("/auditions/{cup}/enrollment"), ""))
        .await
        .unwrap();
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    let form = body
        .split_once("action=\"/session\" class=\"checkin\"")
        .expect("checkin form")
        .1
        .split_once("</form>")
        .expect("checkin form end")
        .0;
    assert!(
        form.contains(&format!("<option value=\"{bach}\">")),
        "enrolled piece listed"
    );
    assert!(
        !form.contains(&format!("<option value=\"{haydn}\">")),
        "unenrolled piece hidden"
    );
}

#[tokio::test]
async fn seed_has_no_archived_column() {
    let (_r, app) = test_app();
    {
        let mut db = app.db.lock().unwrap();
        praeludium::seed::apply_seed(&mut db, &praeludium::seed_data::SEED).unwrap();
        for table in ["auditions", "pieces"] {
            let n: i64 = db
                .query_row(
                    &format!(
                        "SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name='archived_at'"
                    ),
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            assert_eq!(n, 0, "{table} has no archived_at column");
        }
        let pieces: i64 = db
            .query_row("SELECT COUNT(*) FROM pieces", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pieces, 49);
        let links: i64 = db
            .query_row("SELECT COUNT(*) FROM piece_audition", [], |row| row.get(0))
            .unwrap();
        assert_eq!(links, 100);
        // 35 link-segments, not 34: the seed never held the
        // (18, 5, 18) row the spec assumed to remove, so the
        // five Fenice rows add to the 30 already there.
        let link_segments: i64 = db
            .query_row("SELECT COUNT(*) FROM link_segments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(link_segments, 35);
        let segments: i64 = db
            .query_row("SELECT COUNT(*) FROM segments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(segments, 25);
        let rounds: i64 = db
            .query_row("SELECT COUNT(*) FROM audition_rounds", [], |row| row.get(0))
            .unwrap();
        assert_eq!(rounds, 13);
        let diff = praeludium::seed::compare_seed(&db, &praeludium::seed_data::SEED).unwrap();
        assert!(diff.auditions.missing.is_empty());
        assert!(diff.auditions.different.is_empty());
        assert!(diff.pieces.missing.is_empty());
        assert!(diff.pieces.different.is_empty());
    }
}

#[tokio::test]
async fn enrollment_toggle_round_trips_and_past_sorts_last() {
    let (r, app) = test_app();
    let past = seed_open_audition(&app, "Past Cup", "2020-01-10", 2);
    let next = seed_open_audition(&app, "Next Cup", "2027-01-10", 4);
    // The list orders upcoming first, then past, each by date.
    let resp = r.clone().oneshot(req("GET", "/auditions")).await.unwrap();
    let body = body_string(resp).await;
    assert!(
        body.find("Next Cup").unwrap() < body.find("Past Cup").unwrap(),
        "upcoming sorts before past: {body}"
    );
    // The toggle round-trips on the upcoming audition.
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{next}/enrollment"), ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{next}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains(">Unenroll</button>"),
        "enrolled shows Unenroll: {body}"
    );
    let resp = r
        .clone()
        .oneshot(form_req(&format!("/auditions/{next}/enrollment"), ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SEE_OTHER);
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{next}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(
        body.contains(">Enroll</button>"),
        "unenrolled shows Enroll: {body}"
    );
    // The past detail page shows the badge and no toggle.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{past}")))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("<span class=\"badge muted\">past</span>"));
    assert!(!body.contains("/enrollment"));
}

/// A future enrolled audition shaped like the San Carlo
/// call: ten mandatory singles, a Haydn choice whose
/// D-major member is mandatory elsewhere, and a concerto
/// choice whose Dvořák member is mandatory elsewhere.
/// Returns the audition id and the choice piece ids in
/// order: Haydn D, Haydn C, Dvořák, Schumann, Elgar.
fn seed_two_choice_audition(app: &App) -> (i64, [i64; 5]) {
    let aid = seed_audition(app, "San Carlo", &days_ahead(30), 4);
    let other = seed_open_audition(app, "Other", &days_ahead(60), 3);
    for (composer, work, kind, difficulty) in [
        ("Beethoven", "Sinfonia n. 5", "excerpt", 4),
        ("Beethoven", "Sinfonia n. 5", "excerpt", 2),
        ("Beethoven", "Sinfonia n. 7", "excerpt", 3),
        ("Brahms", "Sinfonia n. 2", "excerpt", 4),
        (
            "Mendelssohn",
            "Sogno di una notte di mezza estate",
            "excerpt",
            4,
        ),
        ("Čajkovskij", "Sinfonia n. 6", "excerpt", 3),
        ("Verdi", "Messa da Requiem", "excerpt", 5),
        ("Verdi", "I vespri siciliani", "excerpt", 3),
        ("Verdi", "Aida", "excerpt", 4),
        ("Prokofiev", "Romeo e Giulietta op. 64", "excerpt", 5),
    ] {
        let pid = seed_piece(app, composer, work, kind, difficulty);
        link(app, pid, aid);
    }
    let haydn_d = seed_piece(app, "Haydn", "Concerto in Re maggiore", "excerpt", 5);
    let haydn_c = seed_piece(app, "Haydn", "Concerto in Do maggiore", "solo", 3);
    let dvorak = seed_piece(app, "Dvořák", "Concerto op. 104", "solo", 3);
    let schumann = seed_piece(app, "Schumann", "Concerto", "solo", 3);
    let elgar = seed_piece(app, "Elgar", "Concerto", "solo", 3);
    link_choice(app, haydn_d, aid, "haydn");
    link_choice(app, haydn_c, aid, "haydn");
    link_choice(app, dvorak, aid, "concerto");
    link_choice(app, schumann, aid, "concerto");
    link_choice(app, elgar, aid, "concerto");
    // The D-major Haydn and the Dvořák are mandatory at
    // another audition, so they never pool.
    link(app, haydn_d, other);
    link(app, dvorak, other);
    (aid, [haydn_d, haydn_c, dvorak, schumann, elgar])
}

#[tokio::test]
async fn seeded_pieces_keep_links_and_plan_follows_enrollment() {
    let (r, app) = test_app();
    let (_aid, [haydn_d, haydn_c, dvorak, schumann, elgar]) = seed_two_choice_audition(&app);
    // Mahler 2 is required only by an audition nobody
    // enrolled in, so it stays out of the plan.
    let unenrolled = seed_open_audition(&app, "Unenrolled", &days_ahead(60), 3);
    let mahler = seed_piece(&app, "Mahler", "Sinfonia n. 2", "excerpt", 2);
    link(&app, mahler, unenrolled);
    // The pieces list shows the four former archived pieces with
    // their audition chips and no archived filter.
    let mut body = String::new();
    for page in 1..=3 {
        let resp = r
            .clone()
            .oneshot(req("GET", &format!("/pieces?page={page}")))
            .await
            .unwrap();
        body.push_str(&body_string(resp).await);
    }
    for piece in [
        "Concerto in Do maggiore",
        "Schumann — Concerto",
        "Elgar — Concerto",
        "Mahler — Sinfonia n. 2",
    ] {
        assert!(body.contains(piece), "pieces list shows {piece}");
    }
    assert!(
        !body.to_lowercase().contains("archived"),
        "no archived filter on the pieces list"
    );
    // The plan holds one pool item for the concerto choice,
    // with its pool-only members; the Haydn choice has one
    // eligible member and forms no pool card, and Mahler 2
    // stays out, its auditions being unenrolled.
    let items = app.build_plan(&today()).unwrap();
    let pools: Vec<_> = items.iter().filter(|it| !it.pool.is_empty()).collect();
    assert_eq!(pools.len(), 1, "one pool item for the concerto choice");
    let mut members: Vec<i64> = pools[0].pool.iter().map(|p| p.id).collect();
    members.sort_unstable();
    let mut expected = vec![schumann, elgar];
    expected.sort_unstable();
    assert_eq!(members, expected, "pool members");
    let ids: Vec<i64> = items.iter().map(|it| it.piece.id).collect();
    assert!(!ids.contains(&schumann), "no single item for a pool member");
    assert!(ids.contains(&haydn_c), "Haydn C major keeps a single item");
    assert!(ids.contains(&haydn_d), "Haydn D major keeps a single item");
    assert!(ids.contains(&dvorak), "Dvorak keeps a single item");
    assert!(!ids.contains(&mahler), "plan holds no Mahler 2");
}

#[tokio::test]
async fn catalog_audit_seed_matches_calls() {
    let (r, app) = test_app();
    {
        let mut db = app.db.lock().unwrap();
        praeludium::seed::apply_seed(&mut db, &praeludium::seed_data::SEED).unwrap();
        // No San Carlo link carries a round; the five optionals
        // are the candidate choices of Article 6.
        let rounded: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM piece_audition WHERE audition_id=3 AND round_id IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(rounded, 0, "no San Carlo link carries a round");
        let optionals: Vec<i64> = {
            let mut stmt = db
                .prepare(
                    "SELECT piece_id FROM piece_audition WHERE audition_id=3 AND optional=1 ORDER BY piece_id",
                )
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect()
        };
        assert_eq!(optionals, vec![25, 27, 28, 29, 30], "San Carlo optionals");
        // Fila: Brahms 3 is linked, Tosca is not.
        let fila_tosca: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM piece_audition WHERE audition_id=5 AND piece_id=20",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fila_tosca, 0, "Fila holds no Tosca link");
        let fila_brahms: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM piece_audition WHERE audition_id=5 AND piece_id=7",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fila_brahms, 1, "Fila holds Brahms 3");
        // The Fila Otello link carries no segment; the Secondo
        // link keeps its segment.
        let fila_otello_segments: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM link_segments WHERE piece_id=18 AND audition_id=5",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fila_otello_segments, 0, "Fila Otello link is whole");
        let secondo_otello_segments: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM link_segments WHERE piece_id=18 AND audition_id=4",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            secondo_otello_segments, 1,
            "Secondo Otello link keeps its segment"
        );
        // La Fenice: fifteen links, no Elgar.
        let fenice: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM piece_audition WHERE audition_id=6",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fenice, 15, "La Fenice holds fifteen links");
        let fenice_elgar: i64 = db
            .query_row(
                "SELECT COUNT(*) FROM piece_audition WHERE audition_id=6 AND piece_id=30",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(fenice_elgar, 0, "La Fenice holds no Elgar");
    }
    // The pages show the same: Brahms 3 on Fila, no Tosca; the
    // new Fenice pieces, no Elgar.
    let resp = r.clone().oneshot(req("GET", "/auditions/5")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("Brahms — Sinfonia n. 3"),
        "Fila page shows Brahms 3"
    );
    assert!(!body.contains("Tosca"), "Fila page shows no Tosca");
    let otello = body
        .split_once("Verdi — Otello")
        .expect("Otello card")
        .1
        .split_once("</article>")
        .expect("Otello card end")
        .0;
    assert!(
        !otello.contains("Excerpts:"),
        "Fila Otello card has no segment"
    );
    let resp = r.clone().oneshot(req("GET", "/auditions/6")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    for piece in [
        "Mozart — Sinfonia n. 40",
        "Wagner — Tristano e Isotta",
        "Haydn — Concerto in Re maggiore",
    ] {
        assert!(body.contains(piece), "Fenice page shows {piece}");
    }
    assert!(!body.contains("Elgar"), "Fenice page shows no Elgar");
    // The Mahler combined piece keeps its row and its diary:
    // five past sessions still list on its page.
    for date in [
        "2026-10-05",
        "2026-10-06",
        "2026-10-07",
        "2026-10-08",
        "2026-10-09",
    ] {
        seed_session(&app, date, 21, 20, 3, "");
    }
    let resp = r
        .clone()
        .oneshot(req("GET", "/diary/piece/21"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("Mahler — Sinfonia n. 2"),
        "diary page for piece 21"
    );
    assert_eq!(
        body.matches("<article class=\"card reveal\" data-size=\"sm\">")
            .count(),
        5,
        "diary page lists five sessions"
    );
}

#[tokio::test]
async fn san_carlo_two_choice_clusters() {
    let (r, app) = test_app();
    let (aid, [haydn_d, haydn_c, dvorak, schumann, elgar]) = seed_two_choice_audition(&app);
    // The plan holds one pool item, for the concerto choice,
    // with its pool-only members; the Haydn choice has one
    // eligible member and forms no pool card.
    let items = app.build_plan(&today()).unwrap();
    let pools: Vec<_> = items.iter().filter(|it| !it.pool.is_empty()).collect();
    assert_eq!(pools.len(), 1, "one pool item for the concerto choice");
    let mut members: Vec<i64> = pools[0].pool.iter().map(|p| p.id).collect();
    members.sort_unstable();
    let mut expected = vec![schumann, elgar];
    expected.sort_unstable();
    assert_eq!(members, expected, "pool members are the pool-only pieces");
    let ids: Vec<i64> = items.iter().map(|it| it.piece.id).collect();
    assert!(ids.contains(&haydn_d), "Haydn D major keeps a single item");
    assert!(ids.contains(&haydn_c), "Haydn C major keeps a single item");
    assert!(ids.contains(&dvorak), "Dvorak keeps a single item");
    // The detail page carries two composite cards, one per
    // choice, five subcards in total, ten single cards, and
    // no round badge.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("<article class=\"card reveal pool-card\">")
            .count(),
        2,
        "two pool cards"
    );
    assert_eq!(
        body.matches("<div class=\"card subcard\" data-size=\"sm\">")
            .count(),
        5,
        "pool cards have five subcards in total"
    );
    assert_eq!(
        body.matches("<article class=\"card reveal\" data-size=\"sm\">")
            .count(),
        10,
        "ten single cards"
    );
    assert!(
        !body.contains("<span class=\"badge\">Eliminatoria</span>"),
        "no Eliminatoria badge"
    );
    assert!(
        !body.contains("<span class=\"badge\">Finale</span>"),
        "no Finale badge"
    );
    assert_eq!(
        body.matches("<span class=\"badge\">Optional</span>")
            .count(),
        5,
        "five optional badges"
    );
    // The preparation map merges each choice into its own tile.
    assert!(
        body.contains("Haydn — Concerto in Do maggiore &#x2f; Haydn — Concerto in Re maggiore"),
        "Haydn tile lists its two members"
    );
    assert!(
        body.contains(
            "Dvořák — Concerto op. 104 &#x2f; Elgar — Concerto &#x2f; Schumann — Concerto"
        ),
        "concerto tile lists its three members"
    );
}

#[tokio::test]
async fn santa_cecilia_piatti_cluster() {
    let (r, app) = test_app();
    // A future enrolled audition shaped like the Santa
    // Cecilia call: sixteen mandatory singles and the
    // Piatti choice of four Capriccios.
    let aid = seed_audition(&app, "Santa Cecilia", &days_ahead(30), 5);
    for (composer, work, kind, difficulty) in [
        ("Beethoven", "Sinfonia n. 5", "excerpt", 4),
        ("Beethoven", "Sinfonia n. 5", "excerpt", 2),
        ("Brahms", "Sinfonia n. 2", "excerpt", 4),
        ("Mendelssohn", "Sinfonia n. 4 «Italiana»", "excerpt", 4),
        ("Mendelssohn", "Sinfonia n. 4 «Italiana»", "excerpt", 4),
        ("Čajkovskij", "Sinfonia n. 6", "excerpt", 3),
        ("Čajkovskij", "Sinfonia n. 4", "excerpt", 3),
        ("Verdi", "Messa da Requiem", "excerpt", 5),
        ("Strauss", "Don Juan", "excerpt", 5),
        ("Šostakovič", "Sinfonia n. 5", "excerpt", 3),
        ("Haydn", "Concerto in Re maggiore", "excerpt", 5),
        (
            "Hindemith",
            "Sonata per violoncello solo op. 25 n. 3",
            "solo",
            3,
        ),
        (
            "Hindemith",
            "Sonata per violoncello solo op. 25 n. 3",
            "solo",
            3,
        ),
        (
            "Hindemith",
            "Sonata per violoncello solo op. 25 n. 3",
            "solo",
            3,
        ),
        (
            "Hindemith",
            "Sonata per violoncello solo op. 25 n. 3",
            "solo",
            3,
        ),
        (
            "Hindemith",
            "Sonata per violoncello solo op. 25 n. 3",
            "solo",
            3,
        ),
    ] {
        let pid = seed_piece(&app, composer, work, kind, difficulty);
        link(&app, pid, aid);
    }
    let mut capriccios = Vec::new();
    for work in [
        "Capriccio n. 6 (op. 25)",
        "Capriccio n. 3 (op. 25)",
        "Capriccio n. 10 (op. 25)",
        "Capriccio n. 12 (op. 25)",
    ] {
        let pid = seed_piece(&app, "Piatti", work, "solo", 4);
        link_choice(&app, pid, aid, "piatti");
        capriccios.push(pid);
    }
    // The plan holds one pool item, for the Piatti choice,
    // with its four pool-only members.
    let items = app.build_plan(&today()).unwrap();
    let pools: Vec<_> = items.iter().filter(|it| !it.pool.is_empty()).collect();
    assert_eq!(pools.len(), 1, "one pool item for the Piatti choice");
    let mut members: Vec<i64> = pools[0].pool.iter().map(|p| p.id).collect();
    members.sort_unstable();
    capriccios.sort_unstable();
    assert_eq!(members, capriccios, "pool members are the four Capriccios");
    // The detail page carries one composite card with four
    // subcards, sixteen single cards, and four optional badges.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("<article class=\"card reveal pool-card\">")
            .count(),
        1,
        "one pool card"
    );
    assert_eq!(
        body.matches("<div class=\"card subcard\" data-size=\"sm\">")
            .count(),
        4,
        "pool card has four subcards"
    );
    assert_eq!(
        body.matches("<article class=\"card reveal\" data-size=\"sm\">")
            .count(),
        16,
        "sixteen single cards"
    );
    assert_eq!(
        body.matches("<span class=\"badge\">Optional</span>")
            .count(),
        4,
        "four optional badges"
    );
    // The preparation map merges the choice into one tile.
    assert!(
        body.contains(
            "Piatti — Capriccio n. 10 (op. 25) &#x2f; Piatti — Capriccio n. 12 (op. 25) &#x2f; Piatti — Capriccio n. 3 (op. 25) &#x2f; Piatti — Capriccio n. 6 (op. 25)"
        ),
        "Piatti tile lists its four members"
    );
}

#[tokio::test]
async fn la_fenice_concerto_pool() {
    let (r, app) = test_app();
    {
        let mut db = app.db.lock().unwrap();
        praeludium::seed::apply_seed(&mut db, &praeludium::seed_data::SEED).unwrap();
    }
    // La Fenice shows one pool card with its two concerto choices.
    let resp = r.clone().oneshot(req("GET", "/auditions/6")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert_eq!(
        body.matches("<article class=\"card reveal pool-card\">")
            .count(),
        1,
        "one pool card on La Fenice"
    );
    assert_eq!(
        body.matches("<div class=\"card subcard\" data-size=\"sm\">")
            .count(),
        2,
        "pool card has two subcards"
    );
}

/// One audition with a three-piece choice and two singles.
/// Returns the audition id and the five piece ids in list
/// order: best, middle, untouched, high, low.
fn seed_cluster_readiness(app: &App, name: &str) -> (i64, [i64; 5]) {
    let aid = seed_audition(app, name, "2027-01-08", 3);
    let best = seed_piece(app, "Choice", "Best", "solo", 1);
    let mid = seed_piece(app, "Choice", "Mid", "solo", 1);
    let none = seed_piece(app, "Choice", "None", "solo", 1);
    let high = seed_piece(app, "Solo", "High", "solo", 1);
    let low = seed_piece(app, "Solo", "Low", "solo", 1);
    link_choice(app, best, aid, "concerto");
    link_choice(app, mid, aid, "concerto");
    link_choice(app, none, aid, "concerto");
    link(app, high, aid);
    link(app, low, aid);
    (aid, [best, mid, none, high, low])
}

#[tokio::test]
async fn cluster_readiness_counts_once_at_best_member() {
    let (r, app) = test_app();
    let (aid, ids) = seed_cluster_readiness(&app, "Choice Test");
    let day = today();
    // Zero-minute ratings carry confidence only: 0.6, 0.3.
    seed_session(&app, &day, ids[0], 0, 5, "");
    seed_session(&app, &day, ids[1], 0, 3, "");
    // 36 minutes at confidence 5 is 0.8; 12 minutes at
    // confidence 3 is 0.4. Both sit today, so neither decays.
    seed_session(&app, &day, ids[3], 36, 5, "");
    seed_session(&app, &day, ids[4], 12, 3, "");
    // The auditions list pin reads the unit mean:
    // (0.6 + 0.8 + 0.4) / 3 = 0.6.
    let resp = r.clone().oneshot(req("GET", "/auditions")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    let at = body.find("Choice Test").expect("custom audition lists");
    assert!(
        body[..at].contains("Confidence 60%"),
        "pin shows the unit mean"
    );
    // The readiness page counts three units: the cluster is
    // untouched, both singles are touched.
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/readiness")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("2&#x2f;3 · 66%"), "coverage counts units");
    assert!(
        body.contains("Choice — Best"),
        "weakest shows the best member"
    );
    assert!(
        !body.contains("Choice — Mid"),
        "weakest hides the other members"
    );
    assert!(
        !body.contains("Choice — None"),
        "weakest hides the other members"
    );
}

#[tokio::test]
async fn cluster_coverage_counts_a_touch_through_any_member() {
    let (r, app) = test_app();
    let (aid, ids) = seed_cluster_readiness(&app, "Choice Touch");
    let day = today();
    // The best member stays untouched; the middle member is
    // the only touched member of the cluster. Both singles
    // are touched.
    seed_session(&app, &day, ids[0], 0, 5, "");
    seed_session(&app, &day, ids[1], 30, 0, "");
    seed_session(&app, &day, ids[3], 30, 0, "");
    seed_session(&app, &day, ids[4], 30, 0, "");
    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/auditions/{aid}/readiness")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(
        body.contains("3&#x2f;3 · 100%"),
        "cluster counts as touched"
    );
}

#[tokio::test]
async fn htmx_actions_return_fragments_plain_posts_redirect() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Test Audition", "2027-01-10", 4);
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);
    // Baseline through htmx returns the today fragment with a
    // retarget when it was the last pending declaration.
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            &format!("/pieces/{pid}/baseline"),
            "confidence=3",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("HX-Retarget").unwrap(),
        "#main",
        "final baseline retargets the page region"
    );
    // Availability add through htmx returns the today fragment.
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            "/availability",
            &format!("date={}&start=09:00&end=12:00&label=", today()),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("09:00"), "fragment shows the window");
    assert!(!body.contains("<html"), "fragment has no page shell");
    // Session log through htmx returns the today fragment.
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            "/session",
            &format!("piece_id={pid}&minutes=25&confidence=4"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(body_string(resp).await.contains("25"));
    // Invalid input through htmx returns the error fragment
    // retargeted into the form; the plain post gets the error page.
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            "/availability",
            &format!("date={}&start=12:00&end=09:00&label=", today()),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        resp.headers().get("HX-Retarget").unwrap(),
        "find .form-error"
    );
    assert!(body_string(resp).await.contains("alert"));
    let resp = r
        .clone()
        .oneshot(form_req(
            "/availability",
            &format!("date={}&start=12:00&end=09:00&label=", today()),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    assert!(body_string(resp).await.contains("<html"));
    // Pieces filter through htmx returns only the list.
    let resp = r.clone().oneshot(hx_req("/pieces?q=bach")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(body.contains("pieces-list"));
    assert!(!body.contains("<html"));
    // Enrollment through htmx returns the audition fragment.
    let resp = r
        .clone()
        .oneshot(hx_form_req(&format!("/auditions/{aid}/enrollment"), ""))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(!body_string(resp).await.contains("<html"));
    // Settings save through htmx returns the settings fragment;
    // a bad coefficient returns the error fragment.
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            "/settings",
            "urgency_horizon=30&urgency_k=1&recency_cap=7&diff_horizon=30&diff_boost=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            "/settings",
            "urgency_horizon=0&urgency_k=1&recency_cap=7&diff_horizon=30&diff_boost=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
    // Language through htmx returns the whole body in the new
    // language and still sets the cookie.
    let resp = r
        .clone()
        .oneshot(hx_form_req("/settings/language", "lang=it"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers().contains_key("set-cookie"));
    assert!(body_string(resp).await.contains("Impostazioni"));
}

#[tokio::test]
async fn htmx_mock_flow_pushes_urls() {
    let (r, app) = test_app();
    let aid = seed_audition(&app, "Test Audition", "2027-01-10", 4);
    let pid = seed_piece(&app, "Bach", "Suite", "solo", 3);
    link(&app, pid, aid);
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            &format!("/auditions/{aid}/mock"),
            "mode=sample&count=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let push = resp
        .headers()
        .get("HX-Push-Url")
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(
        push.starts_with(&format!("/auditions/{aid}/mock/")),
        "{push}"
    );
    assert!(!body_string(resp).await.contains("<html"));
    // Empty pool through htmx is an error fragment.
    let empty = seed_audition(&app, "Empty Cup", "2027-02-01", 3);
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            &format!("/auditions/{empty}/mock"),
            "mode=sample&count=1",
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn layout_loads_pinned_cdn_assets_without_inline_scripts() {
    let (r, _app) = test_app();
    let resp = r.clone().oneshot(req("GET", "/")).await.unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("cdn.jsdelivr.net/npm/htmx.org@4.0.2"));
    assert!(body.contains("cdn.jsdelivr.net/npm/basecoat-css@1.5.2"));
    assert!(body.contains("integrity=\"sha256-"));
    assert!(body.contains("/static/app.css"));
    assert!(body.contains("/static/theme.js"));
    assert!(!body.contains("<script>"), "no inline script blocks");
    assert!(
        !body.contains("/static/recorder.js"),
        "recorder loads only where needed"
    );
}

#[tokio::test]
async fn pieces_pagination_pages_filters_and_clamp() {
    let (r, app) = test_app();
    for i in 0..30 {
        seed_piece(&app, "Pager", &format!("Work {i:02}"), "solo", 2);
    }
    // Page 1 holds a full page and links onward with the
    // filter preserved.
    let resp = r
        .clone()
        .oneshot(req("GET", "/pieces?q=Pager"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Work 00"), "first page starts the list");
    assert!(
        body.contains("q=Pager&amp;page=2"),
        "next link preserves the search: {body}"
    );
    assert!(body.contains("Page 1 of 2"), "page indicator: {body}");
    // Page 2 holds the remainder through htmx as a fragment.
    let resp = r
        .clone()
        .oneshot(hx_req("/pieces?q=Pager&page=2"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Work 29"), "second page ends the list");
    assert!(!body.contains("<html"), "htmx page is a fragment");
    // Out-of-range pages clamp to the last page.
    let resp = r
        .clone()
        .oneshot(req("GET", "/pieces?q=Pager&page=99"))
        .await
        .unwrap();
    let body = body_string(resp).await;
    assert!(body.contains("Page 2 of 2"), "clamped page: {body}");
    assert!(body.contains("Work 29"));
}

#[tokio::test]
async fn settings_priorities_show_enrolled_upcoming_only() {
    let (r, app) = test_app();
    seed_audition(&app, "Enrolled Future", &days_ahead(30), 5);
    seed_open_audition(&app, "Open Future", &days_ahead(40), 4);
    seed_audition(&app, "Enrolled Past", &days_ago(10), 3);
    let resp = r.clone().oneshot(req("GET", "/settings")).await.unwrap();
    let body = body_string(resp).await;
    let start = body.find("Current audition priorities").unwrap();
    let section = &body[start..];
    assert!(
        section.contains("Enrolled Future"),
        "enrolled upcoming listed"
    );
    assert!(!section.contains("Open Future"), "not enrolled hidden");
    assert!(!section.contains("Enrolled Past"), "past hidden");
}

#[tokio::test]
async fn auditions_split_past_and_reorder_updates_weights() {
    let (r, app) = test_app();
    {
        let db = app.db.lock().unwrap();
        for table in [
            "piece_audition",
            "audition_links",
            "audition_rounds",
            "enrollments",
            "auditions",
        ] {
            db.execute(&format!("DELETE FROM {table}"), []).unwrap();
        }
    }
    let past = seed_audition(&app, "Past Cup", &days_ago(5), 2);
    let a = seed_audition(&app, "Alpha Cup", &days_ahead(30), 3);
    let b = seed_audition(&app, "Beta Cup", &days_ahead(40), 5);
    let c = seed_audition(&app, "Gamma Cup", &days_ahead(50), 4);
    // Upcoming reads in priority order; past sits in its
    // own section below.
    let resp = r.clone().oneshot(req("GET", "/auditions")).await.unwrap();
    let body = body_string(resp).await;
    let beta = body.find("Beta Cup").unwrap();
    let gamma = body.find("Gamma Cup").unwrap();
    let alpha = body.find("Alpha Cup").unwrap();
    let past_head = body.find("Past auditions").unwrap();
    let past_pos = body.find("Past Cup").unwrap();
    assert!(beta < gamma && gamma < alpha, "priority order: {body}");
    assert!(
        alpha < past_head && past_head < past_pos,
        "past section last"
    );
    assert!(body.contains("data-drag-handle"), "drag handles render");
    // Reorder through htmx: Alpha first, then Gamma, Beta.
    let resp = r
        .clone()
        .oneshot(hx_form_req(
            "/auditions/reorder",
            &format!("order={a},{c},{b}"),
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = body_string(resp).await;
    assert!(!body.contains("<html"), "reorder returns the fragment");
    assert!(
        body.find("Alpha Cup").unwrap() < body.find("Gamma Cup").unwrap(),
        "new order renders"
    );
    let weight = |id: i64| -> i64 {
        let db = app.db.lock().unwrap();
        db.query_row(
            "SELECT weight FROM enrollments WHERE user_id=1 AND audition_id=?",
            [id],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert_eq!(weight(a), 5, "first place is priority 5");
    assert_eq!(weight(c), 4, "second of three is priority 4");
    assert_eq!(weight(b), 3, "third place is priority 3");
    assert_eq!(weight(past), 2, "past weight untouched");
    // No move buttons: the drag handle is the only reorder
    // control, with no no-JavaScript fallback by owner choice.
    assert!(!body.contains("/move"), "no move fallback: {body}");
    let resp = r.clone().oneshot(req("GET", "/auditions")).await.unwrap();
    let body = body_string(resp).await;
    assert!(
        body.find("Alpha Cup").unwrap() < body.find("Gamma Cup").unwrap()
            && body.find("Gamma Cup").unwrap() < body.find("Beta Cup").unwrap(),
        "reorder persists after reload: {body}"
    );
}

/// A fixture app build: entry document, one hashed asset, the
/// manifest, the favicon, and the launcher icons.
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
    let app = Arc::new(App {
        db: Mutex::new(open_memory().unwrap()),
        data_dir: dir.clone(),
        current_user_id: praeludium::db::SEEDED_USER_ID,
    });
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
