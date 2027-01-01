//! HTTP-level tests of email and password authentication:
//! generic answers, pending lifecycle, caps, webhook,
//! sessions, profile gate, and cross-user isolation.
//! Fixtures are generic; mail is a recording fake.

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode, header};
use base64ct::{Base64, Encoding};
use chrono::Duration;
use hmac::{Hmac, KeyInit, Mac};
use praeludium::auth::{
    AuthSettings, KillSwitch, address_key, ip_key, settings_from_env_map, token_hash, ts,
};
use praeludium::db::App;
use praeludium::handlers::router;
use praeludium::test_support::{
    FIXTURE_PASSWORD, FIXTURE_WEBHOOK_SECRET, FakeMailer, TestClock, fixture, fixture_user,
    mail_settings, start_time, test_app_with,
};
use sha2::Sha256;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use tower::ServiceExt;

struct Harness {
    router: axum::Router,
    app: Arc<App>,
    mailer: Arc<FakeMailer>,
    clock: TestClock,
}

fn harness(settings: AuthSettings) -> Harness {
    let mailer = FakeMailer::new();
    let clock = TestClock::new(start_time());
    let app = Arc::new(test_app_with(
        settings,
        mailer.clone(),
        clock.clock(),
        PathBuf::from("/tmp"),
    ));
    let router = router(app.clone());
    Harness {
        router,
        app,
        mailer,
        clock,
    }
}

fn mail_harness() -> Harness {
    harness(mail_settings())
}

fn closed_harness() -> Harness {
    let settings = AuthSettings {
        registrations_override: Some(true),
        ..Default::default()
    };
    harness(settings)
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Reply {
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.body).unwrap_or(serde_json::Value::Null)
    }
}

async fn call(router: &axum::Router, request: Request<Body>) -> Reply {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .unwrap();
    // Mail delivery runs in a spawned task after the
    // generic answer. Yield so an undelayed fake send
    // (and its provider-error cleanup) lands before the
    // assertions; a delayed send stays in flight, which
    // the timing test relies on.
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    Reply {
        status,
        headers,
        body: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

fn request(method: &str, path: &str, body: Option<&str>, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "http://localhost");
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    match body {
        Some(text) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(text.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    }
}

fn post(path: &str, body: &str) -> Request<Body> {
    request("POST", path, Some(body), None)
}

fn post_as(path: &str, body: &str, cookie: &str) -> Request<Body> {
    request("POST", path, Some(body), Some(cookie))
}

fn get(path: &str, cookie: Option<&str>) -> Request<Body> {
    request("GET", path, None, cookie)
}

fn register_body(email: &str, password: &str) -> String {
    serde_json::json!({"email": email, "password": password, "language": "en"}).to_string()
}

fn login_body(email: &str, password: &str) -> String {
    serde_json::json!({"email": email, "password": password}).to_string()
}

/// The token inside the last sent mail link.
fn last_token(h: &Harness) -> String {
    let sent = h.mailer.sent();
    let text = &sent.last().expect("a mail was sent").text;
    text.split("#token=")
        .nth(1)
        .expect("link carries a token")
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

fn count(app: &App, sql: &str) -> i64 {
    app.db
        .lock()
        .unwrap()
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

async fn register_and_verify(h: &Harness, email: &str, password: &str) {
    let reply = call(
        &h.router,
        post("/api/auth/register", &register_body(email, password)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    // The generic answer carries a key, never localized text.
    assert_eq!(reply.json()["messageKey"], "auth.generic_message");
    assert!(reply.json().get("message").is_none());
    let token = last_token(h);
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.json()["status"], "verified");
}

#[tokio::test]
async fn config_reports_both_gates() {
    let h = mail_harness();
    let reply = call(&h.router, get("/api/auth/config", None)).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.json(),
        serde_json::json!({"email_auth_enabled": true, "registrations_enabled": true})
    );
    assert_eq!(
        reply.headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );

    let h = closed_harness();
    let reply = call(&h.router, get("/api/auth/config", None)).await;
    assert_eq!(
        reply.json(),
        serde_json::json!({"email_auth_enabled": false, "registrations_enabled": true})
    );

    let mut settings = mail_settings();
    settings.registrations_override = Some(false);
    let h = harness(settings);
    let reply = call(&h.router, get("/api/auth/config", None)).await;
    assert_eq!(
        reply.json(),
        serde_json::json!({"email_auth_enabled": true, "registrations_enabled": false})
    );
}

#[tokio::test]
async fn register_verify_login_me_flow() {
    let h = mail_harness();
    register_and_verify(&h, "new.user@example.test", "correct horse battery").await;
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM users"), 1);
    assert_eq!(
        count(&h.app, "SELECT COUNT(*) FROM pending_registrations"),
        0
    );

    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("new.user@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let me = reply.json();
    assert_eq!(me["email"], "new.user@example.test");
    assert_eq!(me["email_verified"], true);
    assert_eq!(me["profile_complete"], false);
    assert_eq!(me["instruments"], serde_json::json!([]));
    let cookie = reply
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    for flag in [
        "HttpOnly",
        "Secure",
        "SameSite=Lax",
        "Path=/",
        "Max-Age=2592000",
    ] {
        assert!(cookie.contains(flag), "{cookie} lacks {flag}");
    }
    assert_eq!(
        reply.headers.get(header::CACHE_CONTROL).unwrap(),
        "no-store"
    );
    let session = cookie.split(';').next().unwrap().to_string();

    let reply = call(&h.router, get("/api/auth/me", Some(&session))).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json()["email"], "new.user@example.test");

    let reply = call(&h.router, get("/api/auth/me", None)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.json()["code"], "unauthorized");
}

#[tokio::test]
async fn register_answers_are_generic_across_classes() {
    let h = mail_harness();
    fixture_user(&h.app, "taken@example.test", &[3]);

    // A new address: mail goes out.
    let fresh = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("fresh@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(fresh.status, StatusCode::OK);
    assert_eq!(h.mailer.sent().len(), 1);

    // The same address again inside the cooldown: no mail.
    let pending = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("fresh@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 1);

    // An existing account, also in another case: no mail,
    // no pending row.
    let taken = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("TAKEN@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 1);
    assert_eq!(
        count(
            &h.app,
            "SELECT COUNT(*) FROM pending_registrations WHERE email = 'taken@example.test'"
        ),
        0
    );

    // A suppressed address: no mail, no pending row.
    let key = address_key(&h.app, "quiet@example.test");
    h.app
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO email_suppressions(address_key, reason, created_at) VALUES(?, 'complaint', ?)",
            rusqlite::params![key, ts(start_time())],
        )
        .unwrap();
    let suppressed = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("quiet@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 1);
    assert_eq!(
        count(
            &h.app,
            "SELECT COUNT(*) FROM pending_registrations WHERE email = 'quiet@example.test'"
        ),
        0
    );

    for reply in [&pending, &taken, &suppressed] {
        assert_eq!(reply.status, fresh.status);
        assert_eq!(reply.body, fresh.body);
    }
}

#[tokio::test]
async fn register_validation_and_gate_precedence() {
    let h = mail_harness();
    for (body, code) in [
        (
            register_body("not-an-address", "correct horse battery"),
            "invalid_email",
        ),
        (register_body("user@example.test", "short"), "weak_password"),
        (
            register_body("someone@example.test", "someone"),
            "weak_password",
        ),
    ] {
        let reply = call(&h.router, post("/api/auth/register", &body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(reply.json()["code"], code);
    }
    assert!(h.mailer.sent().is_empty());

    // Registrations closed answers 403 before validation
    // and before the mail-closed 404.
    let settings = AuthSettings {
        registrations_override: Some(false),
        ..Default::default()
    };
    let h = harness(settings);
    let reply = call(
        &h.router,
        post("/api/auth/register", &register_body("bad", "short")),
    )
    .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.json()["code"], "registrations_disabled");
    assert_eq!(reply.json()["messageKey"], "err.registrations_disabled");
    assert!(reply.json().get("message").is_none());

    // Mail closed with registrations open answers 404.
    let h = closed_harness();
    for path in [
        "/api/auth/register",
        "/api/auth/resend",
        "/api/auth/password/reset",
    ] {
        let reply = call(
            &h.router,
            post(
                path,
                &register_body("user@example.test", "correct horse battery"),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(reply.json()["code"], "mail_unavailable");
    }
}

#[tokio::test]
async fn kill_switch_on_and_invalid() {
    let mut settings = mail_settings();
    settings.kill_switch = KillSwitch::On;
    let h = harness(settings);
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("user@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(h.mailer.sent().is_empty());
    assert_eq!(
        count(&h.app, "SELECT COUNT(*) FROM pending_registrations"),
        0
    );
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_tokens"), 0);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_send_ledger"), 0);

    let mut settings = mail_settings();
    settings.kill_switch = KillSwitch::Invalid;
    let h = harness(settings);
    for path in [
        "/api/auth/register",
        "/api/auth/resend",
        "/api/auth/password/reset",
    ] {
        let reply = call(
            &h.router,
            post(
                path,
                &register_body("user@example.test", "correct horse battery"),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
    }
    // Login still works under an invalid kill switch.
    fixture(&h.app);
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn pending_replace_after_cooldown_and_token_rules() {
    let h = mail_harness();
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("user@example.test", "first-password-123"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    let first_token = last_token(&h);

    // Inside the cooldown a second registration changes
    // nothing.
    h.clock.advance(Duration::minutes(5));
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("user@example.test", "second-password-123"),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 1);

    // After the cooldown the pending registration is
    // replaced and the old link dies.
    h.clock.advance(Duration::minutes(11));
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("user@example.test", "second-password-123"),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 2);
    let second_token = last_token(&h);
    assert_ne!(first_token, second_token);

    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": first_token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "invalid_link");

    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": second_token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.json()["status"], "verified");

    // Single use.
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": second_token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);

    // The replacement password is the live one.
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", "first-password-123"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", "second-password-123"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn verify_expired_and_already_registered() {
    let h = mail_harness();
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("late@example.test", "correct horse battery"),
        ),
    )
    .await;
    let token = last_token(&h);
    h.clock.advance(Duration::days(8));
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM users"), 0);

    // A user appears between registration and verification:
    // the answer is already_registered and the pending row
    // is dropped.
    let h = mail_harness();
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("raced@example.test", "correct horse battery"),
        ),
    )
    .await;
    let token = last_token(&h);
    fixture_user(&h.app, "raced@example.test", &[3]);
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json()["status"], "already_registered");
    assert_eq!(
        count(&h.app, "SELECT COUNT(*) FROM pending_registrations"),
        0
    );
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM users"), 1);
}

#[tokio::test]
async fn resend_only_for_pending() {
    let h = mail_harness();
    fixture_user(&h.app, "member@example.test", &[3]);
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("pending@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 1);
    let first_token = last_token(&h);

    // Unknown and member addresses: generic, no mail.
    let mut bodies = Vec::new();
    for email in ["nobody@example.test", "member@example.test"] {
        let reply = call(
            &h.router,
            post(
                "/api/auth/resend",
                &serde_json::json!({"email": email}).to_string(),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        bodies.push(reply.body);
    }
    assert_eq!(h.mailer.sent().len(), 1);

    // The pending address inside the cooldown: generic, no
    // mail, same body.
    let reply = call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "pending@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.body, bodies[0]);
    assert_eq!(bodies[0], bodies[1]);
    assert_eq!(h.mailer.sent().len(), 1);

    // After the cooldown a fresh link goes out and the old
    // one dies.
    h.clock.advance(Duration::minutes(16));
    let reply = call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "pending@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.body, bodies[0]);
    assert_eq!(h.mailer.sent().len(), 2);
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": first_token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);

    // A malformed address is a 400 on resend.
    let reply = call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "bad"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "invalid_email");
}

#[tokio::test]
async fn provider_failure_keeps_pending_and_allows_retry() {
    let h = mail_harness();
    h.mailer.set_fail(true);
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("user@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        count(&h.app, "SELECT COUNT(*) FROM pending_registrations"),
        1
    );
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_tokens"), 0);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_send_ledger"), 0);

    h.mailer.set_fail(false);
    let reply = call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "user@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(h.mailer.sent().len(), 1);
}

#[tokio::test]
async fn send_caps_and_cross_purpose_cooldown() {
    let h = mail_harness();
    fixture_user(&h.app, "member@example.test", &[3]);

    // Five sends from one address-space (one IP) inside an
    // hour pass; the sixth hits the IP hour cap.
    for n in 0..5 {
        call(
            &h.router,
            post(
                "/api/auth/register",
                &register_body(&format!("user{n}@example.test"), "correct horse battery"),
            ),
        )
        .await;
    }
    assert_eq!(h.mailer.sent().len(), 5);
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("user5@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(h.mailer.sent().len(), 5);
    assert_eq!(
        count(
            &h.app,
            "SELECT COUNT(*) FROM pending_registrations WHERE email = 'user5@example.test'"
        ),
        0
    );

    // The cooldown crosses purposes: a reset right after a
    // verification mail sends nothing.
    let h = mail_harness();
    register_and_verify(&h, "member@example.test", "correct horse battery").await;
    assert_eq!(h.mailer.sent().len(), 1);
    call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "member@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 1);
    h.clock.advance(Duration::minutes(16));
    call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "member@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 2);
    assert_eq!(h.mailer.sent()[1].tag, "reset");
}

#[tokio::test]
async fn address_day_cap_and_ledger_caps() {
    let h = mail_harness();
    // Three sends to one address in a day; the fourth is
    // capped even after each cooldown.
    for round in 0..3 {
        call(
            &h.router,
            post(
                "/api/auth/register",
                &register_body("user@example.test", "correct horse battery"),
            ),
        )
        .await;
        assert_eq!(h.mailer.sent().len(), round + 1);
        h.clock.advance(Duration::minutes(16));
    }
    call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "user@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 3);
    // A day later the window has rolled.
    h.clock.advance(Duration::hours(25));
    call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "user@example.test"}).to_string(),
        ),
    )
    .await;
    // The pending registration expired after seven days is
    // false here (25 hours), so the resend goes out.
    assert_eq!(h.mailer.sent().len(), 4);

    // Ledger-seeded caps: 20 from one IP in a day and 100
    // global each block a fresh address.
    for (rows, same_ip) in [(20, true), (100, false)] {
        let h = mail_harness();
        {
            let db = h.app.db.lock().unwrap();
            for n in 0..rows {
                let ip: std::net::IpAddr = if same_ip {
                    "127.0.0.1".parse().unwrap()
                } else {
                    format!("192.0.2.{}", n % 250 + 1).parse().unwrap()
                };
                db.execute(
                    "INSERT INTO email_send_ledger(address_key, ip_key, sent_at) VALUES(?, ?, ?)",
                    rusqlite::params![
                        address_key(&h.app, &format!("seed{n}@example.test")),
                        ip_key(&h.app, ip),
                        ts(start_time() - Duration::hours(2))
                    ],
                )
                .unwrap();
            }
        }
        let reply = call(
            &h.router,
            post(
                "/api/auth/register",
                &register_body("fresh@example.test", "correct horse battery"),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK);
        assert!(h.mailer.sent().is_empty(), "rows={rows} same_ip={same_ip}");
    }
}

#[tokio::test]
async fn reset_flow_generic_and_revokes_sessions() {
    let h = mail_harness();
    let (_, cookie) = fixture_user(&h.app, "member@example.test", &[3]);

    // Generic across known, unknown, and malformed.
    let mut bodies = Vec::new();
    for email in [
        "member@example.test",
        "nobody@example.test",
        "not-an-address",
    ] {
        let reply = call(
            &h.router,
            post(
                "/api/auth/password/reset",
                &serde_json::json!({"email": email}).to_string(),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::OK, "{email}");
        bodies.push(reply.body);
    }
    assert_eq!(bodies[0], bodies[1]);
    assert_eq!(bodies[1], bodies[2]);
    assert_eq!(h.mailer.sent().len(), 1);
    let token = last_token(&h);

    // A weak password is a 400 and the token stays live.
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": token, "password": "short"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "weak_password");

    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": token, "password": "brand-new-password-1"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    // Every session is revoked and no auto-login happens.
    let reply = call(&h.router, get("/api/auth/me", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert!(reply.headers.get(header::SET_COOKIE).is_none());

    // Token single use; old password dead, new one live.
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": token, "password": "another-password-12"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "invalid_link");
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("member@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("member@example.test", "brand-new-password-1"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn verify_and_reset_confirm_are_not_mail_gated() {
    // Mail closed: a live pending registration still
    // verifies and a live reset token still confirms.
    let h = closed_harness();
    let now = start_time();
    {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO pending_registrations(email, password_hash, language, created_at, expires_at)
             VALUES('pending@example.test', ?, 'en', ?, ?)",
            rusqlite::params![
                praeludium::auth::hash_password("correct horse battery").unwrap(),
                ts(now),
                ts(now + Duration::days(7))
            ],
        )
        .unwrap();
        db.execute(
            "INSERT INTO email_tokens(email, purpose, token_hash, created_at, expires_at)
             VALUES('pending@example.test', 'verify', ?, ?, ?)",
            rusqlite::params![
                token_hash("fixture-verify-token"),
                ts(now),
                ts(now + Duration::days(7))
            ],
        )
        .unwrap();
    }
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": "fixture-verify-token"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.json()["status"], "verified");

    {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO email_tokens(email, purpose, token_hash, created_at, expires_at)
             VALUES('pending@example.test', 'reset', ?, ?, ?)",
            rusqlite::params![
                token_hash("fixture-reset-token"),
                ts(now),
                ts(now + Duration::hours(1))
            ],
        )
        .unwrap();
    }
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": "fixture-reset-token", "password": "brand-new-password-1"})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn login_failures_are_generic_and_capped() {
    let h = closed_harness();
    fixture(&h.app);
    // A pending-only address.
    {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO pending_registrations(email, password_hash, language, created_at, expires_at)
             VALUES('pending@example.test', ?, 'en', ?, ?)",
            rusqlite::params![
                praeludium::auth::hash_password("correct horse battery").unwrap(),
                ts(start_time()),
                ts(start_time() + Duration::days(7))
            ],
        )
        .unwrap();
    }
    let mut bodies = Vec::new();
    for (email, password) in [
        ("user@example.test", "wrong-password-123"),
        ("nobody@example.test", "correct horse battery"),
        ("pending@example.test", "correct horse battery"),
        ("not-an-address", "correct horse battery"),
    ] {
        let reply = call(
            &h.router,
            post("/api/auth/login", &login_body(email, password)),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{email}");
        bodies.push(reply.body);
    }
    assert!(bodies.iter().all(|body| body == &bodies[0]));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&bodies[0]).unwrap()["code"],
        "invalid_credentials"
    );

    // Login works with mail unconfigured; mail routes 404.
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);

    // Ten attempts in fifteen minutes cap the address and
    // the IP pair: the eleventh fails even when correct.
    let h = closed_harness();
    fixture(&h.app);
    for _ in 0..10 {
        let reply = call(
            &h.router,
            post(
                "/api/auth/login",
                &login_body("user@example.test", "wrong-password-123"),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    // After the window the correct password works again.
    h.clock.advance(Duration::minutes(16));
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn logout_and_session_expiry() {
    let h = mail_harness();
    let (_, cookie) = fixture(&h.app);
    let reply = call(
        &h.router,
        request("POST", "/api/auth/logout", None, Some(&cookie)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
    let cleared = reply
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
    let reply = call(&h.router, get("/api/auth/me", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM login_sessions"), 0);

    // Idempotent without a session.
    let reply = call(&h.router, request("POST", "/api/auth/logout", None, None)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);

    // Absolute expiry at thirty days.
    let h = mail_harness();
    let (_, cookie) = fixture(&h.app);
    h.clock.advance(Duration::days(29));
    let reply = call(&h.router, get("/api/auth/me", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::OK);
    h.clock.advance(Duration::days(2));
    let reply = call(&h.router, get("/api/auth/me", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM login_sessions"), 0);
}

#[tokio::test]
async fn password_change_revokes_other_sessions() {
    let h = mail_harness();
    // Profile-incomplete users may change the password.
    let (user_id, cookie) = fixture_user(&h.app, "member@example.test", &[]);
    let other = {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO login_sessions(token_hash, user_id, created_at, expires_at)
             VALUES(?, ?, ?, ?)",
            rusqlite::params![
                token_hash("other-session-token"),
                user_id,
                ts(start_time()),
                ts(start_time() + Duration::days(30))
            ],
        )
        .unwrap();
        "praeludium_session=other-session-token".to_string()
    };

    let reply = call(
        &h.router,
        post_as(
            "/api/auth/password",
            &serde_json::json!({"current_password": "wrong-password-123", "new_password": "brand-new-password-1"})
                .to_string(),
            &cookie,
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.json()["code"], "invalid_credentials");

    let reply = call(
        &h.router,
        post_as(
            "/api/auth/password",
            &serde_json::json!({"current_password": FIXTURE_PASSWORD, "new_password": "short"})
                .to_string(),
            &cookie,
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "weak_password");

    let reply = call(
        &h.router,
        post_as(
            "/api/auth/password",
            &serde_json::json!({"current_password": FIXTURE_PASSWORD, "new_password": "brand-new-password-1"})
                .to_string(),
            &cookie,
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = call(&h.router, get("/api/auth/me", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::OK);
    let reply = call(&h.router, get("/api/auth/me", Some(&other))).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);

    // No session is a 401.
    let reply = call(
        &h.router,
        post(
            "/api/auth/password",
            &serde_json::json!({"current_password": "x", "new_password": "brand-new-password-1"})
                .to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn profile_gate_and_instruments_save() {
    let h = mail_harness();
    let (_, cookie) = fixture_user(&h.app, "member@example.test", &[]);

    let reply = call(&h.router, get("/api/today", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.json()["code"], "profile_incomplete");

    let reply = call(&h.router, get("/api/today", None)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);

    let reply = call(&h.router, get("/api/instruments", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::OK);
    let instruments = reply.json();
    assert!(instruments.as_array().unwrap().len() >= 4);
    assert!(
        instruments
            .as_array()
            .unwrap()
            .iter()
            .any(|item| item["id"] == 3)
    );
    let reply = call(&h.router, get("/api/instruments", None)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);

    for ids in [serde_json::json!([]), serde_json::json!([99999])] {
        let reply = call(
            &h.router,
            request(
                "PUT",
                "/api/auth/profile/instruments",
                Some(&serde_json::json!({"instrument_ids": ids}).to_string()),
                Some(&cookie),
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST);
        assert_eq!(reply.json()["code"], "invalid_instruments");
    }

    // Duplicates collapse; the answer is the me shape.
    let reply = call(
        &h.router,
        request(
            "PUT",
            "/api/auth/profile/instruments",
            Some(&serde_json::json!({"instrument_ids": [3, 3, 1]}).to_string()),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let me = reply.json();
    assert_eq!(me["profile_complete"], true);
    assert_eq!(me["instruments"].as_array().unwrap().len(), 2);

    let reply = call(&h.router, get("/api/today", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn origin_check_on_mutations_webhook_exempt() {
    let h = mail_harness();
    fixture(&h.app);
    let body = login_body("user@example.test", FIXTURE_PASSWORD);

    // Missing Origin.
    let request = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::HOST, "localhost")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.clone()))
        .unwrap();
    let reply = call(&h.router, request).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.json()["code"], "origin_forbidden");

    // Mismatched Origin.
    let request = Request::builder()
        .method("POST")
        .uri("/api/auth/login")
        .header(header::HOST, "localhost")
        .header(header::ORIGIN, "https://evil.example.test")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.clone()))
        .unwrap();
    let reply = call(&h.router, request).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);

    // Matching Origin passes; a GET needs none.
    let reply = call(&h.router, post("/api/auth/login", &body)).await;
    assert_eq!(reply.status, StatusCode::OK);
    let request = Request::builder()
        .method("GET")
        .uri("/api/auth/config")
        .body(Body::empty())
        .unwrap();
    let reply = call(&h.router, request).await;
    assert_eq!(reply.status, StatusCode::OK);

    // The webhook carries no Origin; the signature is its
    // defense, so a bad signature answers 401, not 403.
    let request = Request::builder()
        .method("POST")
        .uri("/api/auth/email/webhook")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let reply = call(&h.router, request).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(reply.json()["code"], "invalid_signature");
}

fn svix_request(body: &str, timestamp: i64, sign: bool) -> Request<Body> {
    let id = "msg_fixture";
    let signature = if sign {
        let secret = Base64::decode_vec("Zml4dHVyZS13ZWJob29rLXNlY3JldA==").unwrap();
        let mut mac = Hmac::<Sha256>::new_from_slice(&secret).unwrap();
        mac.update(format!("{id}.{timestamp}.{body}").as_bytes());
        format!("v1,{}", Base64::encode_string(&mac.finalize().into_bytes()))
    } else {
        "v1,AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_string()
    };
    Request::builder()
        .method("POST")
        .uri("/api/auth/email/webhook")
        .header(header::CONTENT_TYPE, "application/json")
        .header("svix-id", id)
        .header("svix-timestamp", timestamp.to_string())
        .header("svix-signature", signature)
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn webhook_suppressions_and_signature_rules() {
    let h = mail_harness();
    let now = start_time().timestamp();

    // No webhook secret: the optional webhook route is
    // closed and answers a generic 404.
    let closed = closed_harness();
    let reply = call(
        &closed.router,
        svix_request("{\"type\":\"email.complained\"}", now, true),
    )
    .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(reply.json()["code"], "not_found");

    // Bad signature and stale timestamp answer 401.
    let body = serde_json::json!({
        "type": "email.complained",
        "data": {"to": ["quiet@example.test"]}
    })
    .to_string();
    let reply = call(&h.router, svix_request(&body, now, false)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = call(&h.router, svix_request(&body, now - 3600, true)).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_suppressions"), 0);

    // A complaint suppresses; registration then sends no
    // mail and writes no pending row.
    let reply = call(&h.router, svix_request(&body, now, true)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_suppressions"), 1);
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("quiet@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert!(h.mailer.sent().is_empty());
    assert_eq!(
        count(&h.app, "SELECT COUNT(*) FROM pending_registrations"),
        0
    );

    // A permanent bounce suppresses; a transient one does
    // not.
    let permanent = serde_json::json!({
        "type": "email.bounced",
        "data": {"to": ["gone@example.test"], "bounce": {"type": "Permanent"}}
    })
    .to_string();
    let reply = call(&h.router, svix_request(&permanent, now, true)).await;
    assert_eq!(reply.status, StatusCode::OK);
    let transient = serde_json::json!({
        "type": "email.bounced",
        "data": {"to": ["busy@example.test"], "bounce": {"type": "Transient"}}
    })
    .to_string();
    let reply = call(&h.router, svix_request(&transient, now, true)).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_suppressions"), 2);

    // Unknown well-formed events are a 200 no-op; malformed
    // payloads are a 400.
    let unknown = serde_json::json!({"type": "email.delivered", "data": {}}).to_string();
    let reply = call(&h.router, svix_request(&unknown, now, true)).await;
    assert_eq!(reply.status, StatusCode::OK);
    let reply = call(&h.router, svix_request("not json", now, true)).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "invalid_event");
    let reply = call(&h.router, svix_request("{\"data\":{}}", now, true)).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    let missing_recipients = serde_json::json!({
        "type": "email.complained",
        "data": {}
    })
    .to_string();
    let reply = call(&h.router, svix_request(&missing_recipients, now, true)).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn auditions_default_filter_all_and_enrolled() {
    let h = mail_harness();
    let (user_id, cookie) = fixture(&h.app);
    // One violin audition (instrument 1) and one cello
    // audition (instrument 3, the fixture instrument).
    let (violin, cello) = {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
             VALUES(1, 1, 1, '2027-06-01')",
            [],
        )
        .unwrap();
        let violin = db.last_insert_rowid();
        db.execute(
            "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
             VALUES(1, 3, 1, '2027-06-02')",
            [],
        )
        .unwrap();
        (violin, db.last_insert_rowid())
    };
    let ids = |reply: &Reply| -> Vec<i64> {
        let page = reply.json();
        ["upcoming", "past"]
            .iter()
            .flat_map(|key| page[key].as_array().cloned().unwrap_or_default())
            .filter_map(|row| row["audition"]["id"].as_i64())
            .collect()
    };
    let reply = call(&h.router, get("/api/auditions", Some(&cookie))).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(ids(&reply).contains(&cello));
    assert!(!ids(&reply).contains(&violin));

    let reply = call(&h.router, get("/api/auditions?all=true", Some(&cookie))).await;
    assert!(ids(&reply).contains(&cello));
    assert!(ids(&reply).contains(&violin));

    // An enrolled audition of another instrument stays in
    // the default list.
    h.app
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO enrollments(user_id, audition_id) VALUES(?, ?)",
            rusqlite::params![user_id, violin],
        )
        .unwrap();
    let reply = call(&h.router, get("/api/auditions", Some(&cookie))).await;
    assert!(ids(&reply).contains(&violin));
}

#[tokio::test]
async fn cross_user_isolation() {
    let h = mail_harness();
    let (a_id, a_cookie) = fixture(&h.app);
    let (b_id, b_cookie) = fixture_user(&h.app, "other@example.test", &[3]);
    let today = praeludium::db::today_str();
    let (session_id, mock_id, availability_id, recording_id) = {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO sessions(user_id, date, piece_id, minutes, confidence)
             VALUES(?, ?, 1, 45, 4)",
            rusqlite::params![a_id, today],
        )
        .unwrap();
        let session_id = db.last_insert_rowid();
        db.execute(
            "INSERT INTO mocks(user_id, audition_id, date) VALUES(?, 1, ?)",
            rusqlite::params![a_id, today],
        )
        .unwrap();
        let mock_id = db.last_insert_rowid();
        db.execute(
            "INSERT INTO availability(user_id, date, start_min, end_min) VALUES(?, ?, 540, 600)",
            rusqlite::params![a_id, today],
        )
        .unwrap();
        let availability_id = db.last_insert_rowid();
        db.execute(
            "INSERT INTO recordings(user_id, piece_id, taken_on, filename, duration_sec, size_bytes)
             VALUES(?, 1, ?, 'take.webm', 12, 100)",
            rusqlite::params![a_id, today],
        )
        .unwrap();
        (session_id, mock_id, availability_id, db.last_insert_rowid())
    };

    // Diary: B sees an empty day where A practiced.
    let reply = call(
        &h.router,
        get(&format!("/api/diary/day/{today}"), Some(&b_cookie)),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json()["minutes"], 0);
    let reply = call(
        &h.router,
        get(&format!("/api/diary/day/{today}"), Some(&a_cookie)),
    )
    .await;
    assert_eq!(reply.json()["minutes"], 45);

    // Resource reads and deletes across users are 404.
    for (method, path) in [
        ("GET", format!("/api/mocks/{mock_id}")),
        ("DELETE", format!("/api/mocks/{mock_id}")),
        ("DELETE", format!("/api/sessions/{session_id}")),
        ("DELETE", format!("/api/availability/{availability_id}")),
        ("DELETE", format!("/api/recordings/{recording_id}")),
        ("POST", format!("/api/recordings/{recording_id}/share")),
        ("GET", format!("/api/recordings/{recording_id}/audio")),
    ] {
        let reply = call(&h.router, request(method, &path, None, Some(&b_cookie))).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{method} {path}");
    }
    // The rows survive for A.
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM sessions"), 1);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM mocks"), 1);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM recordings"), 1);

    // Settings coeffs are per user.
    let reply = call(&h.router, get("/api/settings", Some(&a_cookie))).await;
    let coeffs = reply.json()["coeffs"].clone();
    let mut changed = coeffs.clone();
    changed["urgencyK"] = serde_json::json!(9.5);
    let reply = call(
        &h.router,
        request(
            "PUT",
            "/api/settings",
            Some(&changed.to_string()),
            Some(&a_cookie),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let reply = call(&h.router, get("/api/settings", Some(&b_cookie))).await;
    assert_eq!(reply.json()["coeffs"], coeffs);
    assert_eq!(reply.json()["recordingsCount"], 0);
    let reply = call(&h.router, get("/api/settings", Some(&a_cookie))).await;
    assert_eq!(reply.json()["coeffs"]["urgencyK"], 9.5);
    assert_eq!(reply.json()["recordingsCount"], 1);

    // Enrollments are per user: A enrolls, B does not see
    // the enrollment in the settings priorities.
    h.app
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO enrollments(user_id, audition_id) VALUES(?, 1)",
            rusqlite::params![a_id],
        )
        .unwrap();
    let reply = call(&h.router, get("/api/settings", Some(&b_cookie))).await;
    assert!(
        reply.json()["auditions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["id"] != 1)
    );
    let _ = b_id;
}

#[tokio::test]
async fn trusted_proxies_gate_forwarded_for() {
    let mut settings = mail_settings();
    let (with_proxies, _) = praeludium::auth::settings_from_env_map(
        &[("TRUSTED_PROXIES".to_string(), "10.0.0.0/8".to_string())]
            .into_iter()
            .collect(),
    );
    settings.trusted_proxies = with_proxies.trusted_proxies;
    let h = harness(settings);
    fixture(&h.app);

    let login_from = |peer: &str, forwarded: &str, password: &str| {
        let mut request = post(
            "/api/auth/login",
            &login_body("user@example.test", password),
        );
        request
            .headers_mut()
            .insert("x-forwarded-for", forwarded.parse().unwrap());
        let peer: SocketAddr = peer.parse().unwrap();
        request.extensions_mut().insert(ConnectInfo(peer));
        request
    };

    // Ten failures through a trusted proxy cap the
    // forwarded address; another forwarded address is a
    // different pair and still logs in.
    for _ in 0..10 {
        let reply = call(
            &h.router,
            login_from("10.0.0.1:443", "192.0.2.9", "wrong-password-123"),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    let reply = call(
        &h.router,
        login_from("10.0.0.1:443", "192.0.2.9", FIXTURE_PASSWORD),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = call(
        &h.router,
        login_from("10.0.0.1:443", "192.0.2.10", FIXTURE_PASSWORD),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);

    // An untrusted peer cannot spoof the forwarded address:
    // the cap keys on the peer itself.
    let h = harness(mail_settings());
    fixture(&h.app);
    for n in 0..10 {
        let reply = call(
            &h.router,
            login_from(
                "198.51.100.7:443",
                &format!("192.0.2.{}", n + 1),
                "wrong-password-123",
            ),
        )
        .await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    }
    let reply = call(
        &h.router,
        login_from("198.51.100.7:443", "192.0.2.99", FIXTURE_PASSWORD),
    )
    .await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn slow_provider_does_not_delay_the_generic_answer() {
    // FR-029 timing: an eligible address must not wait
    // for the provider round-trip while an ineligible
    // one answers at once. The send is held open, so an
    // answer that returns at all proves delivery runs
    // after the generic answer, in a spawned task.
    let h = mail_harness();
    h.mailer.set_hold(true);
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("slow@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert!(h.mailer.sent().is_empty(), "send still held open");
    h.mailer.set_hold(false);
    h.mailer.wait_for_sends(1).await;
    assert_eq!(h.mailer.sent()[0].to, "slow@example.test");
}

#[tokio::test]
async fn resend_extends_the_pending_expiry() {
    let h = mail_harness();
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("pending@example.test", "correct horse battery"),
        ),
    )
    .await;
    // Six days in, the pending row has one day left. The
    // resend issues a 24-hour link, so the pending
    // expiry extends to seven days from the resend.
    h.clock.advance(Duration::days(6));
    let reply = call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "pending@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(h.mailer.sent().len(), 2);
    let expires: String = h
        .app
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT expires_at FROM pending_registrations WHERE email = 'pending@example.test'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(expires, ts(start_time() + Duration::days(13)));
    // 23 hours later the original pending expiry has
    // passed and the fresh link still verifies.
    let token = last_token(&h);
    h.clock.advance(Duration::hours(23));
    let reply = call(
        &h.router,
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": token}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.json()["status"], "verified");
}

#[tokio::test]
async fn expired_pending_rows_clean_up_on_register_and_resend() {
    let h = mail_harness();
    let seed_expired = |email: &str| {
        h.app
            .db
            .lock()
            .unwrap()
            .execute(
                "INSERT INTO pending_registrations(email, password_hash, language, created_at, expires_at)
                 VALUES(?, 'fixture-hash', 'en', ?, ?)",
                rusqlite::params![
                    email,
                    ts(start_time() - Duration::days(8)),
                    ts(start_time() - Duration::days(1))
                ],
            )
            .unwrap();
    };
    seed_expired("dead-one@example.test");
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("fresh@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(
        count(
            &h.app,
            "SELECT COUNT(*) FROM pending_registrations WHERE email = 'dead-one@example.test'"
        ),
        0,
        "register cleans expired pending rows"
    );
    seed_expired("dead-two@example.test");
    call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "nobody@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(
        count(
            &h.app,
            "SELECT COUNT(*) FROM pending_registrations WHERE email = 'dead-two@example.test'"
        ),
        0,
        "resend cleans expired pending rows"
    );
    // The live pending row survives both cleanups.
    assert_eq!(
        count(
            &h.app,
            "SELECT COUNT(*) FROM pending_registrations WHERE email = 'fresh@example.test'"
        ),
        1
    );
}

#[tokio::test]
async fn login_rotates_the_session_and_stores_only_the_hash() {
    let h = mail_harness();
    let (_, old_cookie) = fixture(&h.app);
    let reply = call(
        &h.router,
        post_as(
            "/api/auth/login",
            &login_body("user@example.test", FIXTURE_PASSWORD),
            &old_cookie,
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let new_cookie = reply
        .headers
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    assert_ne!(new_cookie, old_cookie);
    // The old session row is revoked; the new one lives.
    let reply = call(&h.router, get("/api/auth/me", Some(&old_cookie))).await;
    assert_eq!(reply.status, StatusCode::UNAUTHORIZED);
    let reply = call(&h.router, get("/api/auth/me", Some(&new_cookie))).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM login_sessions"), 1);
    // Only the hash of the cookie token reaches the
    // database, never the token itself.
    let token = new_cookie.split('=').nth(1).unwrap();
    let stored: String = h
        .app
        .db
        .lock()
        .unwrap()
        .query_row("SELECT token_hash FROM login_sessions", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_ne!(stored, token);
    assert_eq!(stored, token_hash(token));
}

#[tokio::test]
async fn malformed_json_login_is_the_generic_401() {
    let h = closed_harness();
    fixture(&h.app);
    let wrong = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", "wrong-password-123"),
        ),
    )
    .await;
    for body in ["{not json", "{}", "[]", ""] {
        let reply = call(&h.router, post("/api/auth/login", body)).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{body}");
        assert_eq!(reply.body, wrong.body, "{body}");
        assert_eq!(reply.json()["code"], "invalid_credentials");
    }
}

#[tokio::test]
async fn reset_token_expires_after_sixty_minutes() {
    let h = mail_harness();
    fixture_user(&h.app, "member@example.test", &[3]);
    call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "member@example.test"}).to_string(),
        ),
    )
    .await;
    let token = last_token(&h);
    // At 59 minutes the token is live: a weak password
    // answers weak_password and does not consume it.
    h.clock.advance(Duration::minutes(59));
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": token, "password": "short"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.json()["code"], "weak_password");
    // At 61 minutes the same token is dead.
    h.clock.advance(Duration::minutes(2));
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": token, "password": "brand-new-password-1"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "invalid_link");
    // The password never changed.
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("member@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK);
}

#[tokio::test]
async fn second_reset_request_kills_the_first_link() {
    let h = mail_harness();
    fixture_user(&h.app, "member@example.test", &[3]);
    call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "member@example.test"}).to_string(),
        ),
    )
    .await;
    let first = last_token(&h);
    // After the cooldown a second request issues a new
    // link; one live link exists per purpose.
    h.clock.advance(Duration::minutes(16));
    call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "member@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(h.mailer.sent().len(), 2);
    let second = last_token(&h);
    assert_ne!(first, second);
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": first, "password": "brand-new-password-1"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.json()["code"], "invalid_link");
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": second, "password": "brand-new-password-1"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[tokio::test]
async fn webhook_suppression_lands_with_partial_mail_config() {
    // Only the webhook secret and the hash key are set:
    // the mail surface stays closed, but the webhook
    // route sits outside the mail gate and a suppression
    // still lands.
    let env: std::collections::HashMap<String, String> = [
        ("MAIL_WEBHOOK_SECRET", FIXTURE_WEBHOOK_SECRET),
        ("MAIL_HASH_KEY", "fixture-hash-key-0123456789"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let (mut settings, _) = settings_from_env_map(&env);
    assert!(!settings.email_auth_enabled());
    settings.registrations_override = Some(true);
    let h = harness(settings);

    let reply = call(&h.router, get("/api/auth/config", None)).await;
    assert_eq!(reply.json()["email_auth_enabled"], false);
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("quiet@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);

    let body = serde_json::json!({
        "type": "email.complained",
        "data": {"to": ["quiet@example.test"]}
    })
    .to_string();
    let reply = call(
        &h.router,
        svix_request(&body, start_time().timestamp(), true),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_suppressions"), 1);
}

#[tokio::test]
async fn mail_works_and_webhook_route_closed_without_webhook_secret() {
    // Complete mail configuration without the optional
    // webhook secret: registration mail sends, and the
    // webhook route answers a generic 404.
    let env: std::collections::HashMap<String, String> = [
        ("MAIL_PROVIDER", "resend"),
        ("MAIL_API_KEY", "fixture-api-key"),
        ("MAIL_FROM", "noreply@example.test"),
        ("MAIL_REPLY_TO", "support@example.test"),
        ("MAIL_HASH_KEY", "fixture-hash-key-0123456789"),
        ("FRONTEND_URL", "https://app.example.test"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let (mut settings, logs) = settings_from_env_map(&env);
    assert!(settings.email_auth_enabled());
    assert!(settings.webhook.is_none());
    assert!(logs.iter().any(|l| l.contains("webhook")));
    settings.registrations_override = Some(true);
    let h = harness(settings);

    let reply = call(&h.router, get("/api/auth/config", None)).await;
    assert_eq!(reply.json()["email_auth_enabled"], true);
    let reply = call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("new@example.test", "correct horse battery"),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.mailer.sent().len(), 1);

    // Resend and reset requests work too.
    h.clock.advance(Duration::minutes(16));
    let reply = call(
        &h.router,
        post(
            "/api/auth/resend",
            &serde_json::json!({"email": "new@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.mailer.sent().len(), 2);
    h.clock.advance(Duration::minutes(16));
    let reply = call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "new@example.test"}).to_string(),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let body = serde_json::json!({
        "type": "email.complained",
        "data": {"to": ["new@example.test"]}
    })
    .to_string();
    let reply = call(
        &h.router,
        svix_request(&body, start_time().timestamp(), true),
    )
    .await;
    assert_eq!(reply.status, StatusCode::NOT_FOUND, "{}", reply.body);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM email_suppressions"), 0);
}

#[tokio::test]
async fn instruments_save_touches_only_the_own_user() {
    let h = mail_harness();
    let (_, a_cookie) = fixture_user(&h.app, "a@example.test", &[3]);
    let (b_id, b_cookie) = fixture_user(&h.app, "b@example.test", &[1]);
    let reply = call(
        &h.router,
        request(
            "PUT",
            "/api/auth/profile/instruments",
            Some(&serde_json::json!({"instrument_ids": [2]}).to_string()),
            Some(&a_cookie),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    // B's selection is exactly what it was.
    let reply = call(&h.router, get("/api/auth/me", Some(&b_cookie))).await;
    assert_eq!(reply.status, StatusCode::OK);
    let instruments = reply.json()["instruments"].clone();
    assert_eq!(instruments.as_array().unwrap().len(), 1);
    assert_eq!(instruments[0]["id"], 1);
    assert_eq!(
        count(
            &h.app,
            &format!(
                "SELECT COUNT(*) FROM user_instruments WHERE user_id = {b_id} AND instrument_id = 1"
            )
        ),
        1
    );
}

#[tokio::test]
async fn write_failures_answer_500_and_roll_back() {
    // A trigger that aborts the write stands in for a
    // database failure: the answer is 500 internal, no
    // success, and the previous state survives.
    let fail_write = |h: &Harness, sql: &str| {
        h.app.db.lock().unwrap().execute_batch(sql).unwrap();
    };
    let drop_trigger = |h: &Harness, name: &str| {
        h.app
            .db
            .lock()
            .unwrap()
            .execute_batch(&format!("DROP TRIGGER {name}"))
            .unwrap();
    };

    // Login session insert.
    let h = mail_harness();
    fixture(&h.app);
    fail_write(
        &h,
        "CREATE TRIGGER fail_session BEFORE INSERT ON login_sessions
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
    );
    let reply = call(
        &h.router,
        post(
            "/api/auth/login",
            &login_body("user@example.test", FIXTURE_PASSWORD),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(reply.json()["code"], "internal");
    assert!(reply.headers.get(header::SET_COOKIE).is_none());

    // Profile instruments delete.
    let h = mail_harness();
    let (_, cookie) = fixture_user(&h.app, "member@example.test", &[3]);
    fail_write(
        &h,
        "CREATE TRIGGER fail_instruments BEFORE DELETE ON user_instruments
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
    );
    let reply = call(
        &h.router,
        request(
            "PUT",
            "/api/auth/profile/instruments",
            Some(&serde_json::json!({"instrument_ids": [1]}).to_string()),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(reply.json()["code"], "internal");
    let reply = call(&h.router, get("/api/auth/me", Some(&cookie))).await;
    assert_eq!(reply.json()["instruments"][0]["id"], 3);

    // Password change update: the other session and the
    // old password survive.
    let h = mail_harness();
    let (user_id, cookie) = fixture_user(&h.app, "member@example.test", &[3]);
    let other = {
        let db = h.app.db.lock().unwrap();
        db.execute(
            "INSERT INTO login_sessions(token_hash, user_id, created_at, expires_at)
             VALUES(?, ?, ?, ?)",
            rusqlite::params![
                token_hash("other-session-token"),
                user_id,
                ts(start_time()),
                ts(start_time() + Duration::days(30))
            ],
        )
        .unwrap();
        "praeludium_session=other-session-token".to_string()
    };
    fail_write(
        &h,
        "CREATE TRIGGER fail_password BEFORE UPDATE OF password_hash ON users
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
    );
    let reply = call(
        &h.router,
        post_as(
            "/api/auth/password",
            &serde_json::json!({"current_password": FIXTURE_PASSWORD, "new_password": "brand-new-password-1"})
                .to_string(),
            &cookie,
        ),
    )
    .await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    let reply = call(&h.router, get("/api/auth/me", Some(&other))).await;
    assert_eq!(reply.status, StatusCode::OK, "revocation rolled back");

    // Reset confirm update: the token stays live and
    // confirms once the failure clears.
    let h = mail_harness();
    fixture_user(&h.app, "member@example.test", &[3]);
    call(
        &h.router,
        post(
            "/api/auth/password/reset",
            &serde_json::json!({"email": "member@example.test"}).to_string(),
        ),
    )
    .await;
    let token = last_token(&h);
    fail_write(
        &h,
        "CREATE TRIGGER fail_password BEFORE UPDATE OF password_hash ON users
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
    );
    let confirm = |token: &str| {
        post(
            "/api/auth/password/reset/confirm",
            &serde_json::json!({"token": token, "password": "brand-new-password-1"}).to_string(),
        )
    };
    let reply = call(&h.router, confirm(&token)).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    drop_trigger(&h, "fail_password");
    let reply = call(&h.router, confirm(&token)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    // Verify user insert: the token stays live and
    // verifies once the failure clears.
    let h = mail_harness();
    call(
        &h.router,
        post(
            "/api/auth/register",
            &register_body("pending@example.test", "correct horse battery"),
        ),
    )
    .await;
    let token = last_token(&h);
    fail_write(
        &h,
        "CREATE TRIGGER fail_user BEFORE INSERT ON users
         BEGIN SELECT RAISE(ABORT, 'fixture failure'); END",
    );
    let verify = |token: &str| {
        post(
            "/api/auth/verify",
            &serde_json::json!({"token": token}).to_string(),
        )
    };
    let reply = call(&h.router, verify(&token)).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(count(&h.app, "SELECT COUNT(*) FROM users"), 0);
    drop_trigger(&h, "fail_user");
    let reply = call(&h.router, verify(&token)).await;
    assert_eq!(reply.json()["status"], "verified");
}
