//! HTTP-level tests of the JSON API: every operation
//! against an in-memory database with fake fixtures.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use praeludium::db::{App, today_str};
use praeludium::handlers::router;
use praeludium::test_support::{FIXTURE_COOKIE, fixture, test_app_with};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tower::ServiceExt;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn test_app() -> (axum::Router, Arc<App>) {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let app = Arc::new(test_app_with(
        praeludium::auth::AuthSettings {
            registrations_override: Some(true),
            ..Default::default()
        },
        praeludium::test_support::FakeMailer::new(),
        std::sync::Arc::new(chrono::Utc::now),
        std::env::temp_dir().join(format!("praeludium-api-test-{}-{n}", std::process::id())),
    ));
    fixture(&app);
    let r = router(app.clone());
    (r, app)
}

fn days_ahead(n: i64) -> String {
    let today = chrono::NaiveDate::parse_from_str(&today_str(), "%Y-%m-%d").unwrap();
    (today + chrono::Duration::days(n))
        .format("%Y-%m-%d")
        .to_string()
}

/// One fake enrolled audition in the future and one fake
/// piece linked to it. Returns (audition_id, piece_id).
fn seed_audition_piece(app: &App) -> (i64, i64) {
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT OR IGNORE INTO theaters(name, short_name, city) VALUES('Fake Hall', 'Fake', 'Nowhere')",
        [],
    )
    .unwrap();
    let theater_id: i64 = db
        .query_row(
            "SELECT id FROM theaters WHERE short_name='Fake'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    db.execute(
        "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date) VALUES(?,3,4,?)",
        rusqlite::params![theater_id, days_ahead(60)],
    )
    .unwrap();
    let audition_id = db.last_insert_rowid();
    db.execute(
        "INSERT INTO enrollments(user_id, audition_id, weight) VALUES(1,?,3)",
        rusqlite::params![audition_id],
    )
    .unwrap();
    db.execute(
        "INSERT INTO pieces(composer, work, kind, difficulty) VALUES('FakeComposerZZ','Fake Work','excerpt',3)",
        [],
    )
    .unwrap();
    let piece_id = db.last_insert_rowid();
    db.execute(
        "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?,?)",
        rusqlite::params![piece_id, audition_id],
    )
    .unwrap();
    (audition_id, piece_id)
}

fn req(method: &str, path: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "http://localhost")
        .header(header::COOKIE, FIXTURE_COOKIE)
        .body(Body::empty())
        .unwrap()
}

fn json_req(method: &str, path: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "http://localhost")
        .header(header::COOKIE, FIXTURE_COOKIE)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn body_json(resp: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 22)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null)
}

async fn call(r: &axum::Router, request: Request<Body>) -> (StatusCode, serde_json::Value) {
    let resp = r.clone().oneshot(request).await.unwrap();
    let status = resp.status();
    (status, body_json(resp).await)
}

#[tokio::test]
async fn today_and_availability_flow() {
    let (r, _app) = test_app();
    let (status, body) = call(&r, req("GET", "/api/today")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["date"], today_str());
    assert!(body["items"].is_array());
    assert!(body["ranked"].is_array());
    assert!(body["baseline"].is_array());

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/availability",
            r#"{"start":"09:00","end":"11:30","label":"morning"}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["startMin"], 540);
    assert_eq!(body["endMin"], 690);
    assert_eq!(body["kind"], "free");
    let id = body["id"].as_i64().unwrap();

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/availability",
            r#"{"start":"11:00","end":"10:00"}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "time_invalid");
    assert_eq!(body["messageKey"], "err.time_invalid");
    // The wire carries no localized text: key and args only.
    assert!(body.get("message").is_none());
    assert_eq!(body["messageArgs"], serde_json::json!([]));

    let (status, _) = call(&r, req("DELETE", &format!("/api/availability/{id}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = call(&r, req("DELETE", &format!("/api/availability/{id}"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["code"], "not_found");
}

#[tokio::test]
async fn session_and_skip_flow() {
    let (r, app) = test_app();
    let (_audition, piece) = seed_audition_piece(&app);

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions",
            &format!(r#"{{"pieceId":{piece},"minutes":45,"confidence":4,"note":"fake","bpm":72}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["minutes"], 45);
    assert_eq!(body["bpm"], 72);
    assert_eq!(body["date"], today_str());

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions",
            &format!(r#"{{"pieceId":{piece},"minutes":10,"confidence":9}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "session_invalid");

    let (status, _) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions",
            &format!(
                r#"{{"pieceId":{piece},"minutes":10,"confidence":3,"date":"{}"}}"#,
                days_ahead(3)
            ),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions/skip",
            &format!(r#"{{"pieceId":{piece}}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["note"], "skipped");

    let (status, body) = call(
        &r,
        json_req("POST", "/api/sessions/skip", r#"{"pieceId":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "piece_invalid");

    // Malformed JSON and unknown API paths keep the error shape.
    let (status, body) = call(&r, json_req("POST", "/api/sessions", "{nope")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "invalid_body");
    let (status, body) = call(&r, req("GET", "/api/nope")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["messageKey"], "err.not_found");
}

#[tokio::test]
async fn pieces_and_baseline_flow() {
    let (r, app) = test_app();
    let (_audition, piece) = seed_audition_piece(&app);

    let (status, body) = call(&r, req("GET", "/api/pieces?q=FakeComposerZZ")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["total"], 1);
    assert_eq!(body["pieces"][0]["id"], piece);
    assert_eq!(body["page"], 1);

    let (status, body) = call(&r, req("GET", &format!("/api/pieces/{piece}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["piece"]["composer"], "FakeComposerZZ");
    assert!(body["sessions"].is_array());
    assert!(body["recordings"].is_array());

    let (status, _) = call(&r, req("GET", "/api/pieces/999999")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = call(
        &r,
        json_req(
            "PUT",
            &format!("/api/pieces/{piece}/baseline"),
            r#"{"confidence":9}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["confidence"], 5);
    assert!(body["baselineTotal"].as_i64().unwrap() >= 1);

    let (status, _) = call(
        &r,
        json_req("PUT", "/api/pieces/999999/baseline", r#"{"confidence":3}"#),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn auditions_enrollment_order_readiness_flow() {
    let (r, app) = test_app();
    let (audition, _piece) = seed_audition_piece(&app);

    let (status, body) = call(&r, req("GET", "/api/auditions")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["upcoming"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row["audition"]["id"] == audition)
    );

    let (status, body) = call(&r, req("GET", &format!("/api/auditions/{audition}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["audition"]["enrolled"], true);
    assert_eq!(body["pieceCount"], 1);

    let (status, body) = call(
        &r,
        json_req(
            "PUT",
            &format!("/api/auditions/{audition}/enrollment"),
            r#"{"enrolled":false}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["audition"]["enrolled"], false);
    // Idempotent: the same state again succeeds.
    let (status, _) = call(
        &r,
        json_req(
            "PUT",
            &format!("/api/auditions/{audition}/enrollment"),
            r#"{"enrolled":false}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = call(
        &r,
        json_req(
            "PUT",
            &format!("/api/auditions/{audition}/enrollment"),
            r#"{"enrolled":true}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["audition"]["enrolled"], true);

    let (status, _) = call(
        &r,
        json_req(
            "PUT",
            "/api/auditions/999999/enrollment",
            r#"{"enrolled":true}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = call(
        &r,
        json_req(
            "PUT",
            "/api/auditions/order",
            &format!(r#"{{"order":[{audition},999999]}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["upcoming"].is_array());

    let (status, body) = call(
        &r,
        req("GET", &format!("/api/auditions/{audition}/readiness")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["audition"]["id"], audition);
    assert!(body["daysLeft"].as_i64().unwrap() > 0);

    let (status, body) = call(
        &r,
        req("GET", &format!("/api/auditions/{audition}/mock-setup")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["rounds"].is_array());

    for path in [
        "/api/auditions/999999",
        "/api/auditions/999999/readiness",
        "/api/auditions/999999/mock-setup",
    ] {
        let (status, _) = call(&r, req("GET", path)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
}

#[tokio::test]
async fn mock_flow() {
    let (r, app) = test_app();
    let (audition, piece) = seed_audition_piece(&app);

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            &format!("/api/auditions/{audition}/mocks"),
            r#"{"roundId":999999}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "bad_round");

    let (status, body) = call(
        &r,
        json_req("POST", &format!("/api/auditions/{audition}/mocks"), "{}"),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let mock_id = body["mock"]["id"].as_i64().unwrap();
    assert_eq!(body["current"]["pieceId"], piece);
    let item_id = body["current"]["id"].as_i64().unwrap();

    let (status, body) = call(&r, req("GET", &format!("/api/mocks/{mock_id}"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["audition"]["id"], audition);

    // An unrated mock is not homepage history yet.
    let (status, body) = call(&r, req("GET", "/api/today")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["mocks"].as_array().unwrap().is_empty());

    let (status, body) = call(
        &r,
        json_req(
            "POST",
            &format!("/api/mocks/{mock_id}/rate"),
            &format!(r#"{{"itemId":{item_id},"confidence":4,"note":"fake"}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["done"], true);
    assert_eq!(body["mean"], 4.0);

    // Once rated, today's mock joins the homepage done
    // section with the diary-day entry.
    let (status, body) = call(&r, req("GET", "/api/today")).await;
    assert_eq!(status, StatusCode::OK);
    let mocks = body["mocks"].as_array().unwrap();
    assert_eq!(mocks.len(), 1);
    assert_eq!(mocks[0]["mockId"], mock_id);
    assert_eq!(mocks[0]["auditionId"], audition);
    assert_eq!(mocks[0]["rated"], 1);
    assert_eq!(mocks[0]["mean"], 4.0);

    // Rating again is a no-op: the take is final.
    let (status, body) = call(
        &r,
        json_req(
            "POST",
            &format!("/api/mocks/{mock_id}/rate"),
            &format!(r#"{{"itemId":{item_id},"confidence":1}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mean"], 4.0);

    // Skipping a rated item clears the rating.
    let (status, body) = call(
        &r,
        json_req(
            "POST",
            &format!("/api/mocks/{mock_id}/skip"),
            &format!(r#"{{"itemId":{item_id}}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["mock"]["skipped"], 1);

    let (status, _) = call(&r, req("DELETE", &format!("/api/mocks/{mock_id}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&r, req("GET", &format!("/api/mocks/{mock_id}"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(
        &r,
        json_req(
            "POST",
            "/api/mocks/999999/rate",
            r#"{"itemId":1,"confidence":3}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // An audition with no linked pieces cannot draw a mock.
    let empty = {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
             SELECT theater_id, instrument_id, role_id, ? FROM auditions WHERE id=?",
            rusqlite::params![days_ahead(61), audition],
        )
        .unwrap();
        db.last_insert_rowid()
    };
    let (status, body) = call(
        &r,
        json_req("POST", &format!("/api/auditions/{empty}/mocks"), "{}"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "mock_no_pieces");
}

#[tokio::test]
async fn diary_flow() {
    let (r, app) = test_app();
    let (_audition, piece) = seed_audition_piece(&app);
    let skipped_piece = {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO pieces(composer, work, kind, difficulty) VALUES('FakeComposerZZ','Skipped Work','excerpt',3)",
            [],
        )
        .unwrap();
        db.last_insert_rowid()
    };
    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions",
            &format!(r#"{{"pieceId":{piece},"minutes":30,"confidence":3}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let session_id = body["id"].as_i64().unwrap();
    // A duplicate log of the same session, and a skip marker on
    // another piece: both are session rows the day page removes.
    let (status, body) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions",
            &format!(r#"{{"pieceId":{piece},"minutes":30,"confidence":3}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let duplicate_id = body["id"].as_i64().unwrap();
    let (status, _) = call(
        &r,
        json_req(
            "POST",
            "/api/sessions/skip",
            &format!(r#"{{"pieceId":{skipped_piece}}}"#),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = call(&r, req("GET", "/api/diary")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["days"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["date"] == today_str())
    );
    assert!(body["stats"]["weeks"].is_array());
    assert!(body["chips"].is_array());

    let (status, body) = call(&r, req("GET", &format!("/api/diary/day/{}", today_str()))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["minutes"], 60);
    assert_eq!(body["practiced"], 1);
    assert_eq!(body["entries"][0]["sessions"].as_array().unwrap().len(), 2);
    assert_eq!(body["skipped"].as_array().unwrap().len(), 1);
    let marker_ids = body["skipped"][0]["sessionIds"].as_array().unwrap().clone();
    assert_eq!(marker_ids.len(), 1);
    let marker_id = marker_ids[0].as_i64().unwrap();

    // Removing the duplicate and the skip marker leaves the one
    // real session, and the day totals follow.
    for id in [duplicate_id, marker_id] {
        let (status, _) = call(&r, req("DELETE", &format!("/api/sessions/{id}"))).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (status, body) = call(&r, req("GET", &format!("/api/diary/day/{}", today_str()))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["minutes"], 30);
    assert_eq!(body["practiced"], 1);
    assert_eq!(body["entries"][0]["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(body["entries"][0]["sessions"][0]["id"], session_id);
    assert!(body["skipped"].as_array().unwrap().is_empty());

    // A missing session is a clean 404, twice over.
    for id in [duplicate_id, 999999] {
        let (status, body) = call(&r, req("DELETE", &format!("/api/sessions/{id}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body["code"], "not_found");
    }

    let (status, _) = call(&r, req("GET", "/api/diary/day/2026-13-40")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn settings_and_language_flow() {
    let (r, _app) = test_app();
    let (status, body) = call(&r, req("GET", "/api/settings")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["coeffs"]["urgencyK"].as_f64().unwrap() > 0.0);
    assert!(body["auditions"].is_array());

    let (status, body) = call(
        &r,
        json_req(
            "PUT",
            "/api/settings",
            r#"{"urgencyK":3,"urgencyHorizon":45,"recencyCap":1.5,"diffHorizon":0.5,"diffBoost":0.1}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["coeffs"]["urgencyK"], 3.0);

    let (status, body) = call(
        &r,
        json_req(
            "PUT",
            "/api/settings",
            r#"{"urgencyK":-1,"urgencyHorizon":45,"recencyCap":1.5,"diffHorizon":0.5,"diffBoost":0.1}"#,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "coefficient_invalid");
    assert_eq!(body["messageArgs"][0], "urgency_k");

    let resp = r
        .clone()
        .oneshot(json_req(
            "PUT",
            "/api/settings/language",
            r#"{"language":"it"}"#,
        ))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let cookie = resp
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("lang=it"), "{cookie}");
    let body = body_json(resp).await;
    assert_eq!(body["language"], "it");
    assert_eq!(body["languageChoice"], "it");

    let (status, body) = call(
        &r,
        json_req("PUT", "/api/settings/language", r#"{"language":"xx"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "language_invalid");

    let (status, body) = call(
        &r,
        json_req("PUT", "/api/settings/language", r#"{"language":"auto"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["languageChoice"], "auto");
}

fn multipart_audio() -> (String, Vec<u8>) {
    let boundary = "fakeboundary42";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"taken_on\"\r\n\r\n{}\r\n",
            today_str()
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"duration_sec\"\r\n\r\n12\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"audio\"; filename=\"take.webm\"\r\nContent-Type: audio/webm\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(b"fake-audio-bytes");
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[tokio::test]
async fn recording_flow() {
    let (r, app) = test_app();
    let (_audition, piece) = seed_audition_piece(&app);
    let (content_type, body) = multipart_audio();

    let upload = |path: String, body: Vec<u8>, content_type: String| {
        Request::builder()
            .method("POST")
            .uri(path)
            .header(header::HOST, "localhost")
            .header(header::ORIGIN, "http://localhost")
            .header(header::COOKIE, FIXTURE_COOKIE)
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .unwrap()
    };

    let (status, _) = call(
        &r,
        upload(
            "/api/pieces/999999/recordings".to_string(),
            body.clone(),
            content_type.clone(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, rec) = call(
        &r,
        upload(
            format!("/api/pieces/{piece}/recordings"),
            body,
            content_type,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(rec["pieceId"], piece);
    assert_eq!(rec["durationSec"], 12);
    let rec_id = rec["id"].as_i64().unwrap();

    // Missing audio part is a validation error.
    let (status, body) = call(
        &r,
        upload(
            format!("/api/pieces/{piece}/recordings"),
            b"--fakeboundary42--\r\n".to_vec(),
            "multipart/form-data; boundary=fakeboundary42".to_string(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "recording_missing");

    let resp = r
        .clone()
        .oneshot(req("GET", &format!("/api/recordings/{rec_id}/audio")))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 20)
        .await
        .unwrap();
    assert_eq!(&bytes[..], b"fake-audio-bytes");

    let resp = r
        .clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/recordings/{rec_id}/audio"))
                .header(header::COOKIE, FIXTURE_COOKIE)
                .header(header::RANGE, "bytes=0-3")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);

    let (status, share) = call(&r, req("POST", &format!("/api/recordings/{rec_id}/share"))).await;
    assert_eq!(status, StatusCode::OK);
    let token = share["shareToken"].as_str().unwrap().to_string();
    assert!(!token.is_empty());
    assert_eq!(share["sharePath"], format!("/share/{token}"));
    // Sharing again keeps the token.
    let (status, share2) = call(&r, req("POST", &format!("/api/recordings/{rec_id}/share"))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(share2["shareToken"], token);

    let (status, _) = call(
        &r,
        req("DELETE", &format!("/api/recordings/{rec_id}/share")),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = call(&r, req("DELETE", &format!("/api/recordings/{rec_id}"))).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = call(&r, req("GET", &format!("/api/recordings/{rec_id}/audio"))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&r, req("POST", "/api/recordings/999999/share")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[test]
fn openapi_document_matches_committed() {
    let generated: serde_json::Value =
        serde_json::from_str(&praeludium::api::openapi_json()).unwrap();
    let committed_path = format!("{}/openapi.json", env!("CARGO_MANIFEST_DIR"));
    let committed: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(committed_path).unwrap()).unwrap();
    assert_eq!(generated, committed);
    let paths = generated["paths"].as_object().unwrap();
    let operations: usize = paths
        .values()
        .map(|methods| methods.as_object().unwrap().len())
        .sum();
    assert_eq!(operations, 43);
    assert!(generated["components"]["schemas"]["Today"].is_object());
    assert!(generated["components"]["schemas"]["ErrorBody"].is_object());
}
