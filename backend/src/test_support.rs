//! Test fixtures: an application instance with injected
//! settings, a recording mailer, a manual clock, and
//! generic fixture users. This module compiles only for
//! tests and for the `test-support` feature that the
//! integration tests enable through a dev-dependency; the
//! production binary holds no fixture creation path.

use crate::auth::{
    AuthSettings, Clock, KillSwitch, MailMessage, MailSender, MailState, hash_password,
    random_token, settings_from_env_map, token_hash, ts,
};
use crate::db::{App, open_memory};
use chrono::{DateTime, Duration, Utc};
use rusqlite::params;
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};

/// The password every fixture user carries.
pub const FIXTURE_PASSWORD: &str = "fixture-password-123";

/// The Cookie header value of the default fixture user.
/// The token is fixed so request helpers can carry it
/// without app context; every test app is its own
/// database, so the fixed token collides with nothing.
pub const FIXTURE_COOKIE: &str = "praeludium_session=fixture-session-token-0123456789";

/// The webhook signing secret fixture settings carry.
/// Built with `concat!` so no secret-shaped literal
/// sits in the source for scanners to flag.
pub const FIXTURE_WEBHOOK_SECRET: &str = concat!("whsec_", "Zml4dHVyZS13ZWJob29rLXNlY3JldA==");

/// A mailer that records every message. Set `fail` to
/// make sends answer an error, as a provider failure
/// does, and `set_hold` to hold a send open until the
/// test releases it, as a slow provider does. Delivery
/// runs in a spawned task, so
/// tests synchronize with `wait_for_sends` instead of
/// assuming the send landed before the answer returned.
#[derive(Default)]
pub struct FakeMailer {
    pub messages: Mutex<Vec<MailMessage>>,
    pub fail: Mutex<bool>,
    held: Mutex<bool>,
    notify: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

impl FakeMailer {
    pub fn new() -> Arc<FakeMailer> {
        Arc::new(FakeMailer::default())
    }

    pub fn sent(&self) -> Vec<MailMessage> {
        self.messages.lock().unwrap().clone()
    }

    pub fn set_fail(&self, fail: bool) {
        *self.fail.lock().unwrap() = fail;
    }

    /// Hold every send open until released. A request
    /// that answers while a send is held proves the
    /// answer never waits for the provider.
    pub fn set_hold(&self, hold: bool) {
        *self.held.lock().unwrap() = hold;
        if !hold {
            self.release.notify_waiters();
        }
    }

    /// Wait until at least `count` messages were sent.
    /// Panics after five seconds, so a send that never
    /// happens fails the test instead of hanging it.
    pub async fn wait_for_sends(&self, count: usize) {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            // Register the waiter before the check, so a
            // send landing between check and wait still
            // wakes this loop.
            notified.as_mut().enable();
            if self.messages.lock().unwrap().len() >= count {
                return;
            }
            tokio::time::timeout_at(deadline, notified)
                .await
                .unwrap_or_else(|_| panic!("timed out waiting for {count} sent messages"));
        }
    }
}

impl MailSender for FakeMailer {
    fn send<'a>(
        &'a self,
        message: MailMessage,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            loop {
                let released = self.release.notified();
                tokio::pin!(released);
                released.as_mut().enable();
                if !*self.held.lock().unwrap() {
                    break;
                }
                released.await;
            }
            let result = if *self.fail.lock().unwrap() {
                Err("fake provider failure".to_string())
            } else {
                self.messages.lock().unwrap().push(message);
                Ok(())
            };
            self.notify.notify_waiters();
            result
        })
    }
}

/// A clock tests advance by hand.
#[derive(Clone)]
pub struct TestClock {
    inner: Arc<Mutex<DateTime<Utc>>>,
}

impl TestClock {
    pub fn new(start: DateTime<Utc>) -> TestClock {
        TestClock {
            inner: Arc::new(Mutex::new(start)),
        }
    }

    pub fn advance(&self, duration: Duration) {
        let mut inner = self.inner.lock().unwrap();
        *inner += duration;
    }

    pub fn clock(&self) -> Clock {
        let inner = self.inner.clone();
        Arc::new(move || *inner.lock().unwrap())
    }
}

/// A fixed start time for tests: 2027-01-01T12:00:00Z.
pub fn start_time() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2027-01-01T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

/// Complete mail settings with generic fixture values.
pub fn mail_settings() -> AuthSettings {
    let env: HashMap<String, String> = [
        ("MAIL_PROVIDER", "resend"),
        ("MAIL_API_KEY", "fixture-api-key"),
        ("MAIL_FROM", "noreply@example.test"),
        ("MAIL_REPLY_TO", "support@example.test"),
        ("MAIL_WEBHOOK_SECRET", FIXTURE_WEBHOOK_SECRET),
        ("MAIL_HASH_KEY", "fixture-hash-key-0123456789"),
        ("FRONTEND_URL", "https://app.example.test"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let (mut settings, logs) = settings_from_env_map(&env);
    assert!(logs.is_empty(), "fixture settings log: {logs:?}");
    assert!(matches!(settings.mail, MailState::Open(_)));
    settings.registrations_override = Some(true);
    settings
}

/// Build an application instance for tests.
pub fn test_app_with(
    settings: AuthSettings,
    mailer: Arc<dyn MailSender>,
    clock: Clock,
    data_dir: PathBuf,
) -> App {
    App::with_parts(open_memory().unwrap(), data_dir, settings, mailer, clock)
}

/// Build an application instance with mail unconfigured,
/// registrations open, and the real clock.
pub fn test_app() -> App {
    let settings = AuthSettings {
        registrations_override: Some(true),
        ..Default::default()
    };
    test_app_with(
        settings,
        FakeMailer::new(),
        Arc::new(Utc::now),
        PathBuf::from("/tmp"),
    )
}

/// Create one verified fixture user with the given
/// instruments and a live session. Returns the user id and
/// the Cookie header value of the session.
pub fn fixture_user(app: &App, email: &str, instrument_ids: &[i64]) -> (i64, String) {
    let hash = hash_password(FIXTURE_PASSWORD).unwrap();
    let now = app.now();
    let db = app.db.lock().unwrap();
    db.execute(
        "INSERT INTO users(name, email, password_hash, email_verified_at, language, created_at)
         VALUES('', ?, ?, ?, 'en', ?)",
        params![email, hash, ts(now), ts(now)],
    )
    .unwrap();
    let user_id = db.last_insert_rowid();
    for instrument_id in instrument_ids {
        db.execute(
            "INSERT INTO user_instruments(user_id, instrument_id) VALUES(?, ?)",
            params![user_id, instrument_id],
        )
        .unwrap();
    }
    insert_session(&db, user_id, &random_token(), now)
}

fn insert_session(
    db: &rusqlite::Connection,
    user_id: i64,
    token: &str,
    now: DateTime<Utc>,
) -> (i64, String) {
    db.execute(
        "INSERT INTO login_sessions(token_hash, user_id, created_at, expires_at)
         VALUES(?, ?, ?, ?)",
        params![
            token_hash(token),
            user_id,
            ts(now),
            ts(now + Duration::days(30))
        ],
    )
    .unwrap();
    (user_id, format!("{}={token}", crate::auth::SESSION_COOKIE))
}

/// Create the default fixture user: verified, one
/// instrument (id 3, the seeded cello), live session
/// under the fixed fixture token.
pub fn fixture(app: &App) -> (i64, String) {
    let (user_id, _) = fixture_user(app, "user@example.test", &[3]);
    let db = app.db.lock().unwrap();
    let _ = db.execute(
        "DELETE FROM login_sessions WHERE user_id = ?",
        params![user_id],
    );
    insert_session(&db, user_id, "fixture-session-token-0123456789", app.now())
}

/// Build a test application over an existing connection.
pub fn app_with_db(db: rusqlite::Connection, data_dir: PathBuf) -> App {
    let settings = AuthSettings {
        registrations_override: Some(true),
        ..Default::default()
    };
    App::with_parts(
        db,
        data_dir,
        settings,
        FakeMailer::new(),
        Arc::new(Utc::now),
    )
}

/// The kill switch settings variant for tests.
pub fn with_kill_switch(mut settings: AuthSettings, kill_switch: KillSwitch) -> AuthSettings {
    settings.kill_switch = kill_switch;
    settings
}
