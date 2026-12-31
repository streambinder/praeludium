//! Database access: schema, migrations and queries.
//!
//! The connection sits behind a mutex, which mirrors the single
//! connection pool of the previous implementation: queries are
//! collected fully before any follow-up query runs.

use crate::auth::{AuthSettings, Clock, MailSender, NoopMailer, ResendMailer};
use crate::score::Coeffs;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

pub type Result<T> = rusqlite::Result<T>;

/// Serialize an optional integer as an object with Valid and
/// Int64 fields, the shape the domain data has always carried.
pub fn ser_null_i64<S: serde::Serializer>(
    v: &Option<i64>,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    #[derive(serde::Serialize)]
    struct NullI64 {
        #[serde(rename = "Valid")]
        valid: bool,
        #[serde(rename = "Int64")]
        int64: i64,
    }
    let value = NullI64 {
        valid: v.is_some(),
        int64: v.unwrap_or(0),
    };
    <NullI64 as serde::Serialize>::serialize(&value, s)
}

/// The application state shared by every handler.
pub struct App {
    pub db: Mutex<Connection>,
    pub data_dir: PathBuf,
    /// The derived authentication settings.
    pub(crate) auth: AuthSettings,
    /// The mail sender: Resend when the mail surface is
    /// open, a failing stub otherwise.
    pub(crate) mailer: Arc<dyn MailSender>,
    /// The clock. Tests inject a manual clock.
    pub(crate) clock: Clock,
    /// Bounds concurrent Argon2 computations to 4.
    pub(crate) hash_sem: Arc<tokio::sync::Semaphore>,
    /// Random per-process key for login attempt keys when
    /// no hash key is configured. Generated at
    /// construction; attempt caps keyed under it reset on
    /// restart, which is acceptable for a 15-minute cap.
    pub(crate) fallback_hash_key: String,
}

impl App {
    /// Build the application state from the process
    /// environment and print the startup log lines of the
    /// settings derivation.
    pub fn new(db: Connection, data_dir: PathBuf) -> App {
        let env: HashMap<String, String> = crate::auth::ENV_KEYS
            .iter()
            .filter_map(|key| std::env::var(key).ok().map(|v| (key.to_string(), v)))
            .collect();
        let (settings, logs) = crate::auth::settings_from_env_map(&env);
        for line in logs {
            eprintln!("{line}");
        }
        let mailer: Arc<dyn MailSender> = match settings.mail_config() {
            Some(config) => Arc::new(ResendMailer::new(config)),
            None => Arc::new(NoopMailer),
        };
        App::with_parts(db, data_dir, settings, mailer, Arc::new(chrono::Utc::now))
    }

    /// Build the application state from explicit parts.
    /// Tests inject settings, a recording mailer, and a
    /// manual clock through this constructor.
    pub(crate) fn with_parts(
        db: Connection,
        data_dir: PathBuf,
        auth: AuthSettings,
        mailer: Arc<dyn MailSender>,
        clock: Clock,
    ) -> App {
        App {
            db: Mutex::new(db),
            data_dir,
            auth,
            mailer,
            clock,
            hash_sem: Arc::new(tokio::sync::Semaphore::new(4)),
            fallback_hash_key: crate::auth::random_token(),
        }
    }

    /// The current time, from the injected clock.
    pub fn now(&self) -> chrono::DateTime<chrono::Utc> {
        (self.clock)()
    }
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Audition {
    #[serde(rename = "ID")]
    pub id: i64,
    /// Display name derived from the theater short name, the
    /// instrument, and the role, with the obligation role when
    /// the audition carries one. Never persisted.
    #[serde(rename = "Name")]
    pub name: String,
    /// Canonical theater name, from the theaters table.
    #[serde(rename = "TheaterName")]
    pub theater_name: String,
    /// Theater city, from the theaters table.
    #[serde(rename = "City")]
    pub city: String,
    /// Instrument name, from the instruments table.
    #[serde(rename = "Instrument")]
    pub instrument: String,
    /// Role name, from the roles table.
    #[serde(rename = "Role")]
    pub role: String,
    /// Obligation role name; empty when the audition carries
    /// no obligation.
    #[serde(rename = "ObligationRole")]
    pub obligation_role: String,
    #[serde(rename = "Date")]
    pub date: String, // YYYY-MM-DD
    /// Priority weight of the current user, from their
    /// enrollment. Zero when the user is not enrolled: the
    /// audition then carries no priority for them.
    #[serde(rename = "Weight")]
    pub weight: i64,
    /// True when the audition date is before today.
    #[serde(rename = "Past")]
    pub past: bool,
    /// Enrolled for the current user: the audition feeds
    /// their daily plan. Set only through the reads, from
    /// the enrollments table.
    #[serde(rename = "Enrolled")]
    pub enrolled: bool,
    /// Per-link note, set only when read through piece_audition.
    #[serde(rename = "Note")]
    pub note: String,
    /// Per-link excerpt text (the bars the audition asks),
    /// set only when read through piece_audition. The piece
    /// table carries an excerpt column too; the seed leaves
    /// it empty on every piece and fills the link one, so
    /// the link is the canonical excerpt.
    #[serde(rename = "Excerpt")]
    pub excerpt: String,
    /// Per-link round, set only when read through piece_audition.
    #[serde(rename = "RoundID", serialize_with = "ser_null_i64")]
    pub round_id: Option<i64>,
    /// Per-link round name, set only when read through piece_audition.
    #[serde(rename = "RoundName")]
    pub round_name: String,
    /// Per-link segment labels, set only when read through
    /// piece_audition; empty when the link asks the whole piece.
    #[serde(rename = "SegmentLabels")]
    pub segment_labels: Vec<String>,
    /// Per-link optional marker, set only when read through
    /// piece_audition: the audition asks this piece as one
    /// alternative of a candidate choice.
    #[serde(rename = "Optional")]
    pub optional: bool,
    /// Per-link choice cluster, set only when read through
    /// piece_audition: the named candidate choice this link
    /// belongs to; null when the link has no cluster.
    #[serde(rename = "Cluster")]
    pub cluster: Option<String>,
    /// Mean preparation level 0..4 of its pieces, stamped on demand.
    #[serde(rename = "Level")]
    pub level: i64,
    /// Mean preparation score 0..1 of its pieces, stamped on demand.
    #[serde(rename = "Prep")]
    pub prep: f64,
}

/// The display name of an audition, derived from its taxonomy:
/// theater short name, instrument, and role, with the obligation
/// role when the audition carries one.
pub fn derived_audition_name(
    theater_short_name: &str,
    instrument: &str,
    role: &str,
    obligation_role: Option<&str>,
) -> String {
    match obligation_role {
        Some(obligation) => {
            format!("{theater_short_name}: {instrument} ({role}, obbligo {obligation})")
        }
        None => format!("{theater_short_name}: {instrument} ({role})"),
    }
}

/// Piece kinds.
pub const KIND_EXCERPT: &str = "excerpt";
pub const KIND_SOLO: &str = "solo";

/// Session note markers for days without practice.
pub const NOTE_SKIPPED: &str = "skipped";
pub const NOTE_POSTPONED: &str = "postponed";
pub const NOTE_AUTO_SKIPPED: &str = "auto-skipped";

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Piece {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "Composer")]
    pub composer: String,
    #[serde(rename = "Work")]
    pub work: String,
    #[serde(rename = "Movement")]
    pub movement: String,
    #[serde(rename = "Kind")]
    pub kind: String, // 'excerpt' | 'solo'
    /// 1..5, user-calibrated; drives the prep-map tile size.
    #[serde(rename = "Difficulty")]
    pub difficulty: i64,
    /// Optional target tempo; None means no tempo signal.
    #[serde(rename = "TargetBPM", serialize_with = "ser_null_i64")]
    pub target_bpm: Option<i64>,
    #[serde(rename = "Auditions")]
    pub auditions: Vec<Audition>,
    /// At least one audition with date >= today.
    #[serde(rename = "HasActive")]
    pub has_active: bool,
    /// Preparation level 0..4, stamped on demand (not persisted).
    #[serde(rename = "Level")]
    pub level: i64,
    /// Preparation score 0..1, stamped on demand (not persisted).
    #[serde(rename = "Prep")]
    pub prep: f64,
    /// Pool members for a pool card, set on demand by the
    /// audition page: non-empty only on the first member of a
    /// pool, listing every member including itself.
    #[serde(rename = "Pool")]
    pub pool: Vec<Piece>,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Session {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "PieceID")]
    pub piece_id: i64,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
    #[serde(rename = "Confidence")]
    pub confidence: i64,
    #[serde(rename = "Note")]
    pub note: String,
    /// Optional metronome mark; None when unrecorded.
    #[serde(rename = "BPM", serialize_with = "ser_null_i64")]
    pub bpm: Option<i64>,
    /// Segment the session covered; None means the whole piece.
    #[serde(rename = "SegmentID", serialize_with = "ser_null_i64")]
    pub segment_id: Option<i64>,
}

/// A named or ranged part of a piece. A segment is one contiguous
/// range between two endpoints; an endpoint is an anchor kind
/// (`start`, `end`, `bar`, `mark`), an anchor value, and a signed
/// offset in bars.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Segment {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "PieceID")]
    pub piece_id: i64,
    #[serde(rename = "Alias")]
    pub alias: String,
    #[serde(rename = "StartKind")]
    pub start_kind: String,
    #[serde(rename = "StartValue")]
    pub start_value: String,
    #[serde(rename = "StartOffset")]
    pub start_offset: i64,
    #[serde(rename = "EndKind")]
    pub end_kind: String,
    #[serde(rename = "EndValue")]
    pub end_value: String,
    #[serde(rename = "EndOffset")]
    pub end_offset: i64,
    /// Display label (alias or rendered range), stamped on read.
    #[serde(rename = "Label")]
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Availability {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "StartMin")]
    pub start_min: i64,
    #[serde(rename = "EndMin")]
    pub end_min: i64,
    #[serde(rename = "Label")]
    pub label: String,
    #[serde(rename = "Kind")]
    pub kind: String, // 'free' | 'busy'
}

/// One round of an audition (preliminary, semifinal, final). A piece
/// link may name a round; no round means the piece is asked in every
/// round.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Round {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "AuditionID")]
    pub audition_id: i64,
    #[serde(rename = "Position")]
    pub position: i64,
    #[serde(rename = "Name")]
    pub name: String,
}

/// One external resource attached to an audition (official notice,
/// orchestral parts PDF, ...).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct AuditionLink {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "AuditionID")]
    pub audition_id: i64,
    #[serde(rename = "Label")]
    pub label: String,
    #[serde(rename = "URL")]
    pub url: String,
}

pub fn open_db(path: &std::path::Path) -> Result<Connection> {
    let mut db = Connection::open(path)?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    db.pragma_update(None, "foreign_keys", "ON")?;
    init_db(&mut db)?;
    Ok(db)
}

/// In-memory database for tests.
pub fn open_memory() -> Result<Connection> {
    let mut db = Connection::open_in_memory()?;
    db.pragma_update(None, "foreign_keys", "ON")?;
    init_db(&mut db)?;
    Ok(db)
}

/// Create the schema and apply the repository seed, through one
/// shared path: every database the application opens holds the
/// full seed data.
fn init_db(db: &mut Connection) -> Result<()> {
    migrate(db)?;
    crate::seed::apply_seed(db, &crate::seed_data::SEED)?;
    Ok(())
}

/// Create the schema if it is missing, and nothing else: no data
/// writes, no renames, no column changes. A fresh database is
/// complete from the CREATE statements alone; an existing one is
/// left untouched.
fn migrate(db: &Connection) -> Result<()> {
    let stmts = [
        "CREATE TABLE IF NOT EXISTS users(
			id INTEGER PRIMARY KEY,
			name TEXT NOT NULL DEFAULT '',
			email TEXT UNIQUE,
			password_hash TEXT,
			email_verified_at TEXT,
			language TEXT NOT NULL DEFAULT 'en',
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
		)",
        "CREATE TABLE IF NOT EXISTS theaters(
			id INTEGER PRIMARY KEY,
			name TEXT NOT NULL UNIQUE,
			short_name TEXT NOT NULL UNIQUE,
			city TEXT NOT NULL
		)",
        "CREATE TABLE IF NOT EXISTS instruments(
			id INTEGER PRIMARY KEY,
			name TEXT NOT NULL UNIQUE
		)",
        "CREATE TABLE IF NOT EXISTS roles(
			id INTEGER PRIMARY KEY,
			name TEXT NOT NULL UNIQUE
		)",
        "CREATE TABLE IF NOT EXISTS auditions(
			id INTEGER PRIMARY KEY,
			theater_id INTEGER NOT NULL REFERENCES theaters(id),
			instrument_id INTEGER NOT NULL REFERENCES instruments(id),
			role_id INTEGER NOT NULL REFERENCES roles(id),
			obligation_role_id INTEGER REFERENCES roles(id),
			audition_date TEXT NOT NULL,
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
			CHECK (obligation_role_id IS NULL OR obligation_role_id <> role_id)
		)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_auditions_taxonomy_date
			ON auditions(theater_id, instrument_id, role_id,
			COALESCE(obligation_role_id, 0), audition_date)",
        "CREATE TABLE IF NOT EXISTS audition_rounds(
			id INTEGER PRIMARY KEY,
			audition_id INTEGER NOT NULL REFERENCES auditions(id) ON DELETE CASCADE,
			position INTEGER NOT NULL DEFAULT 1,
			name TEXT NOT NULL DEFAULT ''
		)",
        "CREATE TABLE IF NOT EXISTS pieces(
			id INTEGER PRIMARY KEY,
			composer TEXT NOT NULL,
			work TEXT NOT NULL,
			movement TEXT NOT NULL DEFAULT '',
			excerpt TEXT NOT NULL DEFAULT '',
			kind TEXT NOT NULL DEFAULT 'excerpt',
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
			difficulty INTEGER NOT NULL DEFAULT 3,
			target_bpm INTEGER
		)",
        "CREATE TABLE IF NOT EXISTS segments(
			id INTEGER PRIMARY KEY,
			piece_id INTEGER NOT NULL REFERENCES pieces(id) ON DELETE CASCADE,
			alias TEXT NOT NULL DEFAULT '',
			start_kind TEXT NOT NULL DEFAULT 'start',
			start_value TEXT NOT NULL DEFAULT '',
			start_offset INTEGER NOT NULL DEFAULT 0,
			end_kind TEXT NOT NULL DEFAULT 'end',
			end_value TEXT NOT NULL DEFAULT '',
			end_offset INTEGER NOT NULL DEFAULT 0
		)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_segments_alias ON segments(piece_id, alias) WHERE alias <> ''",
        "CREATE TABLE IF NOT EXISTS piece_audition(
			piece_id INTEGER NOT NULL REFERENCES pieces(id) ON DELETE CASCADE,
			audition_id INTEGER NOT NULL REFERENCES auditions(id) ON DELETE CASCADE,
			excerpt TEXT NOT NULL DEFAULT '',
			note TEXT NOT NULL DEFAULT '',
			round_id INTEGER REFERENCES audition_rounds(id) ON DELETE SET NULL,
			optional INTEGER NOT NULL DEFAULT 0,
			cluster TEXT,
			PRIMARY KEY(piece_id, audition_id)
		)",
        "CREATE TABLE IF NOT EXISTS audition_links(
			id INTEGER PRIMARY KEY,
			audition_id INTEGER NOT NULL REFERENCES auditions(id) ON DELETE CASCADE,
			label TEXT NOT NULL DEFAULT '',
			url TEXT NOT NULL
		)",
        "CREATE TABLE IF NOT EXISTS link_segments(
			piece_id INTEGER NOT NULL REFERENCES pieces(id) ON DELETE CASCADE,
			audition_id INTEGER NOT NULL REFERENCES auditions(id) ON DELETE CASCADE,
			segment_id INTEGER NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
			PRIMARY KEY(piece_id, audition_id, segment_id)
		)",
        "CREATE TABLE IF NOT EXISTS sessions(
			id INTEGER PRIMARY KEY,
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			date TEXT NOT NULL,
			piece_id INTEGER NOT NULL REFERENCES pieces(id) ON DELETE CASCADE,
			minutes INTEGER NOT NULL DEFAULT 0,
			confidence INTEGER NOT NULL DEFAULT 0,
			note TEXT NOT NULL DEFAULT '',
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
			bpm INTEGER,
			segment_id INTEGER REFERENCES segments(id) ON DELETE SET NULL
		)",
        "CREATE INDEX IF NOT EXISTS idx_sessions_piece_date ON sessions(piece_id, date)",
        "CREATE INDEX IF NOT EXISTS idx_sessions_user_date ON sessions(user_id, date)",
        "CREATE TABLE IF NOT EXISTS availability(
			id INTEGER PRIMARY KEY,
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			date TEXT NOT NULL,
			start_min INTEGER NOT NULL,
			end_min INTEGER NOT NULL,
			label TEXT NOT NULL DEFAULT '',
			kind TEXT NOT NULL DEFAULT 'free',
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
		)",
        "CREATE INDEX IF NOT EXISTS idx_availability_date ON availability(date)",
        "CREATE INDEX IF NOT EXISTS idx_availability_user_date ON availability(user_id, date)",
        "CREATE TABLE IF NOT EXISTS user_settings(
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			key TEXT NOT NULL,
			value TEXT NOT NULL,
			PRIMARY KEY(user_id, key)
		)",
        "CREATE TABLE IF NOT EXISTS recordings(
			id INTEGER PRIMARY KEY,
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			piece_id INTEGER NOT NULL REFERENCES pieces(id) ON DELETE CASCADE,
			mock_item_id INTEGER,
			taken_on TEXT NOT NULL,
			filename TEXT NOT NULL,
			duration_sec INTEGER NOT NULL DEFAULT 0,
			size_bytes INTEGER NOT NULL DEFAULT 0,
			share_token TEXT,
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
		)",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_recordings_share_token ON recordings(share_token) WHERE share_token IS NOT NULL",
        "CREATE INDEX IF NOT EXISTS idx_recordings_user ON recordings(user_id)",
        "CREATE TABLE IF NOT EXISTS mocks(
			id INTEGER PRIMARY KEY,
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			audition_id INTEGER NOT NULL REFERENCES auditions(id) ON DELETE CASCADE,
			round_id INTEGER REFERENCES audition_rounds(id) ON DELETE SET NULL,
			date TEXT NOT NULL,
			record_take INTEGER NOT NULL DEFAULT 1,
			created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
		)",
        "CREATE INDEX IF NOT EXISTS idx_mocks_user ON mocks(user_id)",
        "CREATE TABLE IF NOT EXISTS mock_items(
			id INTEGER PRIMARY KEY,
			mock_id INTEGER NOT NULL REFERENCES mocks(id) ON DELETE CASCADE,
			piece_id INTEGER NOT NULL REFERENCES pieces(id) ON DELETE CASCADE,
			position INTEGER NOT NULL,
			confidence INTEGER NOT NULL DEFAULT 0,
			note TEXT NOT NULL DEFAULT ''
		)",
        "CREATE TABLE IF NOT EXISTS enrollments(
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			audition_id INTEGER NOT NULL REFERENCES auditions(id) ON DELETE CASCADE,
			weight INTEGER NOT NULL DEFAULT 3,
			PRIMARY KEY(user_id, audition_id)
		)",
        "CREATE TABLE IF NOT EXISTS user_instruments(
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			instrument_id INTEGER NOT NULL REFERENCES instruments(id) ON DELETE CASCADE,
			PRIMARY KEY(user_id, instrument_id)
		)",
        "CREATE TABLE IF NOT EXISTS pending_registrations(
			email TEXT PRIMARY KEY,
			password_hash TEXT NOT NULL,
			language TEXT NOT NULL,
			created_at TEXT NOT NULL,
			expires_at TEXT NOT NULL
		)",
        "CREATE TABLE IF NOT EXISTS email_tokens(
			id INTEGER PRIMARY KEY AUTOINCREMENT,
			email TEXT NOT NULL,
			purpose TEXT NOT NULL CHECK (purpose IN ('verify', 'reset')),
			token_hash TEXT NOT NULL UNIQUE,
			created_at TEXT NOT NULL,
			expires_at TEXT NOT NULL,
			used_at TEXT
		)",
        "CREATE INDEX IF NOT EXISTS idx_email_tokens_email ON email_tokens(email, purpose)",
        "CREATE TABLE IF NOT EXISTS login_sessions(
			token_hash TEXT PRIMARY KEY,
			user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
			created_at TEXT NOT NULL,
			expires_at TEXT NOT NULL
		)",
        "CREATE INDEX IF NOT EXISTS idx_login_sessions_user ON login_sessions(user_id)",
        "CREATE TABLE IF NOT EXISTS email_send_ledger(
			id INTEGER PRIMARY KEY,
			address_key TEXT NOT NULL,
			ip_key TEXT NOT NULL,
			sent_at TEXT NOT NULL
		)",
        "CREATE INDEX IF NOT EXISTS idx_email_send_ledger_address ON email_send_ledger(address_key, sent_at)",
        "CREATE INDEX IF NOT EXISTS idx_email_send_ledger_ip ON email_send_ledger(ip_key, sent_at)",
        "CREATE INDEX IF NOT EXISTS idx_email_send_ledger_sent ON email_send_ledger(sent_at)",
        "CREATE TABLE IF NOT EXISTS email_suppressions(
			address_key TEXT PRIMARY KEY,
			reason TEXT NOT NULL,
			created_at TEXT NOT NULL
		)",
        "CREATE TABLE IF NOT EXISTS auth_attempts(
			id INTEGER PRIMARY KEY,
			address_key TEXT NOT NULL,
			ip_key TEXT NOT NULL,
			attempted_at TEXT NOT NULL
		)",
        "CREATE INDEX IF NOT EXISTS idx_auth_attempts_pair ON auth_attempts(address_key, ip_key, attempted_at)",
    ];
    for s in stmts {
        db.execute_batch(s)?;
    }
    Ok(())
}

/// Test-only schema inspection: after the migration cleanup
/// nothing in production code reads the schema back.
#[cfg(test)]
fn table_exists(db: &Connection, name: &str) -> Result<bool> {
    let n: i64 = db.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?",
        params![name],
        |row| row.get(0),
    )?;
    Ok(n > 0)
}

#[cfg(test)]
fn table_columns(db: &Connection, table: &str) -> Result<std::collections::HashSet<String>> {
    let mut stmt = db.prepare(&format!("PRAGMA table_info({table})"))?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<Result<std::collections::HashSet<String>>>()?;
    Ok(names)
}

pub fn today_str() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// (b − a) in whole days for YYYY-MM-DD strings.
pub fn days_between(a: &str, b: &str) -> Result<i64> {
    let parse = |s: &str| {
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })
    };
    let ta = parse(a)?;
    let tb = parse(b)?;
    Ok((tb - ta).num_days())
}

/// Scan one audition row. Every audition read selects, in this
/// order: id, theater short name, instrument, role, obligation
/// role, canonical theater name, city, date, the current user
/// weight, past flag, enrolled flag. The display name derives
/// from the taxonomy columns.
pub fn scan_audition(row: &rusqlite::Row) -> Result<Audition> {
    let short_name: String = row.get(1)?;
    let instrument: String = row.get(2)?;
    let role: String = row.get(3)?;
    let obligation_role: Option<String> = row.get(4)?;
    Ok(Audition {
        id: row.get(0)?,
        name: derived_audition_name(&short_name, &instrument, &role, obligation_role.as_deref()),
        theater_name: row.get(5)?,
        city: row.get(6)?,
        instrument,
        role,
        obligation_role: obligation_role.unwrap_or_default(),
        date: row.get(7)?,
        weight: row.get(8)?,
        past: row.get::<_, i64>(9)? != 0,
        enrolled: row.get::<_, i64>(10)? != 0,
        ..Default::default()
    })
}

impl App {
    pub(crate) fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn list_auditions(&self, user_id: i64, today: &str) -> Result<Vec<Audition>> {
        let q = "SELECT a.id, t.short_name, i.name, r.name, o.name,
			t.name, t.city, a.audition_date, COALESCE(e.weight, 0),
			a.audition_date < ?2, e.user_id IS NOT NULL
			FROM auditions a
			JOIN theaters t ON t.id = a.theater_id
			JOIN instruments i ON i.id = a.instrument_id
			JOIN roles r ON r.id = a.role_id
			LEFT JOIN roles o ON o.id = a.obligation_role_id
			LEFT JOIN enrollments e ON e.user_id = ?1 AND e.audition_id = a.id
			ORDER BY a.audition_date < ?2, a.audition_date";
        let db = self.conn();
        let mut stmt = db.prepare(q)?;
        let rows = stmt
            .query_map(params![user_id, today], scan_audition)?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn piece_auditions(
        &self,
        user_id: i64,
        piece_id: i64,
        today: &str,
    ) -> Result<Vec<Audition>> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT a.id, t.short_name, i.name, r.name, o.name,
			t.name, t.city, a.audition_date, COALESCE(e.weight, 0),
			a.audition_date < ?3, e.user_id IS NOT NULL,
			pc.note, pc.round_id, COALESCE(rd.name, ''), pc.optional, pc.cluster, pc.excerpt
			FROM auditions a
			JOIN theaters t ON t.id = a.theater_id
			JOIN instruments i ON i.id = a.instrument_id
			JOIN roles r ON r.id = a.role_id
			LEFT JOIN roles o ON o.id = a.obligation_role_id
			LEFT JOIN enrollments e ON e.user_id = ?2 AND e.audition_id = a.id
			JOIN piece_audition pc ON pc.audition_id = a.id
			LEFT JOIN audition_rounds rd ON rd.id = pc.round_id
			WHERE pc.piece_id = ?1 ORDER BY a.audition_date",
        )?;
        let mut rows = stmt
            .query_map(params![piece_id, user_id, today], |row| {
                let mut audition = scan_audition(row)?;
                audition.note = row.get(11)?;
                audition.round_id = row.get(12)?;
                audition.round_name = row.get(13)?;
                audition.optional = row.get::<_, i64>(14)? != 0;
                audition.cluster = row.get(15)?;
                audition.excerpt = row.get(16)?;
                Ok(audition)
            })?
            .collect::<Result<Vec<_>>>()?;
        drop(stmt);
        drop(db);
        if !rows.is_empty() {
            let by_id: std::collections::HashMap<i64, String> = self
                .segments_for_piece(piece_id)?
                .into_iter()
                .map(|s| (s.id, s.label))
                .collect();
            for c in &mut rows {
                let ids = self.link_segment_ids(piece_id, c.id)?;
                c.segment_labels = ids.iter().filter_map(|id| by_id.get(id).cloned()).collect();
            }
        }
        Ok(rows)
    }

    pub fn audition_rounds(&self, audition_id: i64) -> Result<Vec<Round>> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT id, audition_id, position, name FROM audition_rounds
			WHERE audition_id=? ORDER BY position, id",
        )?;
        let rows = stmt
            .query_map(params![audition_id], |row| {
                Ok(Round {
                    id: row.get(0)?,
                    audition_id: row.get(1)?,
                    position: row.get(2)?,
                    name: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn audition_links(&self, audition_id: i64) -> Result<Vec<AuditionLink>> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT id, audition_id, label, url FROM audition_links
			WHERE audition_id=? ORDER BY id",
        )?;
        let rows = stmt
            .query_map(params![audition_id], |row| {
                Ok(AuditionLink {
                    id: row.get(0)?,
                    audition_id: row.get(1)?,
                    label: row.get(2)?,
                    url: row.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Return the segments of a piece, oldest first, each with
    /// its display label stamped.
    pub fn segments_for_piece(&self, piece_id: i64) -> Result<Vec<Segment>> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT id, piece_id, alias, start_kind, start_value, start_offset,
			end_kind, end_value, end_offset FROM segments
			WHERE piece_id=? ORDER BY id",
        )?;
        let mut rows = stmt
            .query_map(params![piece_id], |row| {
                Ok(Segment {
                    id: row.get(0)?,
                    piece_id: row.get(1)?,
                    alias: row.get(2)?,
                    start_kind: row.get(3)?,
                    start_value: row.get(4)?,
                    start_offset: row.get(5)?,
                    end_kind: row.get(6)?,
                    end_value: row.get(7)?,
                    end_offset: row.get(8)?,
                    label: String::new(),
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        for seg in &mut rows {
            seg.label = crate::segments::segment_label(seg);
        }
        Ok(rows)
    }

    /// Insert a segment on a piece and return its id. A non-empty
    /// alias must be unique within the piece (unique index).
    pub fn add_segment(&self, seg: &Segment) -> Result<i64> {
        let db = self.conn();
        db.execute(
            "INSERT INTO segments(piece_id, alias, start_kind, start_value, start_offset,
			end_kind, end_value, end_offset) VALUES(?,?,?,?,?,?,?,?)",
            params![
                seg.piece_id,
                seg.alias,
                seg.start_kind,
                seg.start_value,
                seg.start_offset,
                seg.end_kind,
                seg.end_value,
                seg.end_offset
            ],
        )?;
        Ok(db.last_insert_rowid())
    }

    /// Count the links that reference a segment.
    pub fn segment_link_count(&self, segment_id: i64) -> Result<i64> {
        self.conn().query_row(
            "SELECT COUNT(*) FROM link_segments WHERE segment_id=?",
            params![segment_id],
            |row| row.get(0),
        )
    }

    /// Delete a segment. A segment that any link references is
    /// kept, and the function returns false.
    pub fn delete_segment(&self, segment_id: i64) -> Result<bool> {
        if self.segment_link_count(segment_id)? > 0 {
            return Ok(false);
        }
        self.conn()
            .execute("DELETE FROM segments WHERE id=?", params![segment_id])?;
        Ok(true)
    }

    /// Return the segment ids a piece-audition link references,
    /// in definition order.
    pub fn link_segment_ids(&self, piece_id: i64, audition_id: i64) -> Result<Vec<i64>> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT segment_id FROM link_segments
			WHERE piece_id=? AND audition_id=? ORDER BY segment_id",
        )?;
        let rows = stmt
            .query_map(params![piece_id, audition_id], |row| row.get(0))?
            .collect::<Result<Vec<i64>>>()?;
        Ok(rows)
    }

    /// Remove every segment reference of a piece, across all its
    /// links. The piece form rebuild calls this before it writes
    /// the new sets.
    /// inline new segment, so a repeated save never duplicates.
    /// SET NULL).
    /// that names no segment of the piece is ignored.
    pub fn set_link_segments(
        &self,
        piece_id: i64,
        audition_id: i64,
        segment_ids: &[i64],
    ) -> Result<()> {
        let db = self.conn();
        db.execute(
            "DELETE FROM link_segments WHERE piece_id=? AND audition_id=?",
            params![piece_id, audition_id],
        )?;
        for id in segment_ids {
            db.execute(
                "INSERT INTO link_segments(piece_id, audition_id, segment_id)
				SELECT ?,?, id FROM segments WHERE id=? AND piece_id=?",
                params![piece_id, audition_id, id, piece_id],
            )?;
        }
        Ok(())
    }

    /// Return the pieces matching the filters; query is a free-text
    /// search over every text field of the piece (composer, work,
    /// movement, kind) plus its audition names and excerpts.
    pub fn list_pieces(
        &self,
        user_id: i64,
        audition_id: i64,
        kind: &str,
        query: &str,
    ) -> Result<Vec<Piece>> {
        let mut q = String::from(
            "SELECT DISTINCT p.id, p.composer, p.work, p.movement, p.kind, p.difficulty,
			p.target_bpm FROM pieces p",
        );
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        let mut where_clause = String::new();
        if audition_id > 0 {
            q += " JOIN piece_audition pc ON pc.piece_id=p.id";
            where_clause += " AND pc.audition_id=?";
            args.push(rusqlite::types::Value::Integer(audition_id));
        }
        if kind == KIND_EXCERPT || kind == KIND_SOLO {
            where_clause += " AND p.kind=?";
            args.push(rusqlite::types::Value::Text(kind.to_string()));
        }
        let query = query.trim();
        if !query.is_empty() {
            let like = format!("%{}%", query.to_lowercase());
            where_clause += " AND (LOWER(p.composer) LIKE ? OR LOWER(p.work) LIKE ? OR LOWER(p.movement) LIKE ? OR LOWER(p.kind) LIKE ?
				OR EXISTS (SELECT 1 FROM piece_audition pcq
					JOIN auditions cq ON cq.id = pcq.audition_id
					JOIN theaters tq ON tq.id = cq.theater_id
					JOIN instruments iq ON iq.id = cq.instrument_id
					JOIN roles rq ON rq.id = cq.role_id
					LEFT JOIN roles oq ON oq.id = cq.obligation_role_id
					WHERE pcq.piece_id = p.id AND (LOWER(tq.short_name) LIKE ?
					OR LOWER(tq.name) LIKE ? OR LOWER(tq.city) LIKE ?
					OR LOWER(iq.name) LIKE ? OR LOWER(rq.name) LIKE ?
					OR LOWER(COALESCE(oq.name, '')) LIKE ? OR LOWER(pcq.note) LIKE ?)))";
            for _ in 0..11 {
                args.push(rusqlite::types::Value::Text(like.clone()));
            }
        }
        q += " WHERE 1=1";
        q += &where_clause;
        q += " ORDER BY p.composer, p.work, p.movement";
        let mut pieces = {
            let db = self.conn();
            let mut stmt = db.prepare(&q)?;

            stmt.query_map(rusqlite::params_from_iter(args.iter()), scan_piece)?
                .collect::<Result<Vec<_>>>()?
        };
        let today = today_str();
        for piece in &mut pieces {
            let cs = self.piece_auditions(user_id, piece.id, &today)?;
            piece.has_active = cs.iter().any(|c| c.date >= today);
            piece.auditions = cs;
        }
        Ok(pieces)
    }

    pub fn get_piece(&self, user_id: i64, id: i64) -> Result<Piece> {
        let mut piece = {
            let db = self.conn();
            db.query_row(
                "SELECT id, composer, work, movement, kind, difficulty, target_bpm
				FROM pieces WHERE id=?",
                params![id],
                scan_piece,
            )?
        };
        piece.auditions = self.piece_auditions(user_id, id, &today_str())?;
        Ok(piece)
    }

    /// The most recent declared confidence (0..5), from a study
    /// session or a rated mock item: the security rating of a
    /// take is a valuation like any other, and on the same date
    /// it closes the day. A baseline declaration of 0 counts as
    /// rated; rated=false only when the piece has no valuation
    /// at all.
    pub fn latest_confidence(&self, user_id: i64, piece_id: i64) -> Result<(f64, bool)> {
        let found: Option<Option<i64>> = self
            .conn()
            .query_row(
                "SELECT confidence FROM (
					SELECT confidence, date, 0 AS prio, id FROM sessions
					WHERE user_id=? AND piece_id=? AND (confidence>0 OR note='baseline')
					UNION ALL
					SELECT mi.confidence, m.date, 1, mi.id FROM mock_items mi
					JOIN mocks m ON m.id = mi.mock_id
					WHERE m.user_id=? AND mi.piece_id=? AND mi.confidence>0
				) ORDER BY date DESC, prio DESC, id DESC LIMIT 1",
                params![user_id, piece_id, user_id, piece_id],
                |row| row.get(0),
            )
            .optional()?;
        match found {
            None => Ok((0.0, false)),
            Some(value) => Ok((value.unwrap_or(0) as f64, true)),
        }
    }

    /// The most recent day the piece was played: a session with
    /// real study time or a rated mock item. "" when never.
    pub fn last_practice_date(&self, user_id: i64, piece_id: i64) -> Result<String> {
        let found: Option<String> = self
            .conn()
            .query_row(
                "SELECT MAX(date) FROM (
					SELECT date FROM sessions WHERE user_id=? AND piece_id=? AND minutes>0
					UNION ALL
					SELECT m.date FROM mock_items mi
					JOIN mocks m ON m.id = mi.mock_id
					WHERE m.user_id=? AND mi.piece_id=? AND mi.confidence>0
				)",
                params![user_id, piece_id, user_id, piece_id],
                |row| row.get(0),
            )
            .optional()?
            .flatten();
        Ok(found.unwrap_or_default())
    }

    /// Days since the last session with minutes>0; None when the
    /// piece was never practiced (the caller uses the default of 30).
    pub fn days_since_practice(
        &self,
        user_id: i64,
        piece_id: i64,
        today: &str,
    ) -> Result<Option<i64>> {
        let last = self.last_practice_date(user_id, piece_id)?;
        if last.is_empty() {
            return Ok(None);
        }
        let n = days_between(&last, today)?;
        Ok(Some(n.max(0)))
    }

    /// Summarize today's sessions for a piece.
    pub fn today_mark(&self, user_id: i64, piece_id: i64, today: &str) -> Result<TodayMark> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT minutes, confidence, note FROM sessions WHERE user_id=? AND piece_id=? AND date=?",
        )?;
        let rows = stmt
            .query_map(params![user_id, piece_id, today], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut mark = TodayMark::default();
        for (minutes, _confidence, note) in rows {
            mark.logged += minutes;
            if minutes > 0 {
                mark.practiced = true;
            }
            // 'postponed' is honored only for markers written before
            // the postpone feature was removed: they skip the piece
            // for today.
            if note == NOTE_SKIPPED || note == NOTE_POSTPONED {
                mark.skipped = true;
            }
        }
        Ok(mark)
    }

    pub fn availability_for(&self, user_id: i64, date: &str) -> Result<Vec<Availability>> {
        let db = self.conn();
        let mut stmt = db.prepare(
            "SELECT id, date, start_min, end_min, label, kind FROM availability
			WHERE user_id=? AND date=? ORDER BY start_min",
        )?;
        let rows = stmt
            .query_map(params![user_id, date], |row| {
                Ok(Availability {
                    id: row.get(0)?,
                    date: row.get(1)?,
                    start_min: row.get(2)?,
                    end_min: row.get(3)?,
                    label: row.get(4)?,
                    kind: row.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_coeffs(&self, user_id: i64) -> Result<Coeffs> {
        let mut c = Coeffs::default();
        let db = self.conn();
        for (key, slot) in [
            ("urgency_k", &mut c.urgency_k),
            ("urgency_horizon", &mut c.urgency_horizon),
            ("recency_cap", &mut c.recency_cap),
            ("diff_horizon", &mut c.diff_horizon),
            ("diff_boost", &mut c.diff_boost),
        ] {
            let found: Option<String> = db
                .query_row(
                    "SELECT value FROM user_settings WHERE user_id=? AND key=?",
                    params![user_id, key],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(text) = found
                && let Ok(f) = text.trim().parse::<f64>()
                && f > 0.0
            {
                *slot = f;
            }
        }
        Ok(c)
    }

    pub fn set_coeff(&self, user_id: i64, key: &str, v: f64) -> Result<()> {
        self.set_user_setting(user_id, key, &fmt_g(v))
    }

    /// One per-user setting value, when present.
    pub fn user_setting(&self, user_id: i64, key: &str) -> Result<Option<String>> {
        self.conn()
            .query_row(
                "SELECT value FROM user_settings WHERE user_id=? AND key=?",
                params![user_id, key],
                |row| row.get(0),
            )
            .optional()
    }

    /// Write one per-user setting value.
    pub fn set_user_setting(&self, user_id: i64, key: &str, value: &str) -> Result<()> {
        self.conn().execute(
            "INSERT INTO user_settings(user_id, key, value) VALUES(?,?,?)
			ON CONFLICT(user_id, key) DO UPDATE SET value=excluded.value",
            params![user_id, key, value],
        )?;
        Ok(())
    }
}

fn scan_piece(row: &rusqlite::Row) -> Result<Piece> {
    Ok(Piece {
        id: row.get(0)?,
        composer: row.get(1)?,
        work: row.get(2)?,
        movement: row.get(3)?,
        kind: row.get(4)?,
        difficulty: row.get(5)?,
        target_bpm: row.get(6)?,
        ..Default::default()
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct TodayMark {
    pub logged: i64,
    /// A 'skipped' marker exists for today.
    pub skipped: bool,
    /// A session with real study time (minutes>0) exists for today.
    pub practiced: bool,
}

/// Format a float the way Go's %g verb does for the coefficient
/// values this application stores.
pub fn fmt_g(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture user id in a fresh test database.
    const UID: i64 = 1;

    fn test_app() -> App {
        {
            let app = crate::test_support::test_app();
            crate::test_support::fixture(&app);
            app
        }
    }

    #[test]
    fn migrate_creates_the_schema_and_is_idempotent() {
        let db = open_memory().unwrap();
        for table in [
            "theaters",
            "instruments",
            "roles",
            "auditions",
            "pieces",
            "piece_audition",
            "sessions",
            "availability",
            "user_settings",
            "recordings",
            "mocks",
            "mock_items",
            "audition_rounds",
            "audition_links",
            "segments",
            "link_segments",
            "users",
            "enrollments",
            "pending_registrations",
            "email_tokens",
            "login_sessions",
            "user_instruments",
            "email_send_ledger",
            "email_suppressions",
            "auth_attempts",
        ] {
            assert!(table_exists(&db, table).unwrap(), "missing {table}");
        }
        let cols = table_columns(&db, "pieces").unwrap();
        assert!(cols.contains("difficulty"));
        assert!(cols.contains("target_bpm"));
        assert!(!cols.contains("archived_at"));
        let cols = table_columns(&db, "auditions").unwrap();
        assert!(!cols.contains("archived_at"));
        assert!(cols.contains("theater_id"));
        assert!(cols.contains("instrument_id"));
        assert!(cols.contains("role_id"));
        assert!(cols.contains("obligation_role_id"));
        assert!(!cols.contains("name"));
        assert!(!cols.contains("city"));
        assert!(!cols.contains("weight"));
        let cols = table_columns(&db, "enrollments").unwrap();
        assert!(cols.contains("weight"));
        let cols = table_columns(&db, "piece_audition").unwrap();
        assert!(cols.contains("excerpt"));
        assert!(cols.contains("note"));
        assert!(cols.contains("round_id"));
        assert!(cols.contains("optional"));
        assert!(cols.contains("cluster"));
        let cols = table_columns(&db, "sessions").unwrap();
        assert!(cols.contains("bpm"));
        assert!(cols.contains("segment_id"));
        assert!(cols.contains("user_id"));
        for table in ["mocks", "availability", "recordings"] {
            let cols = table_columns(&db, table).unwrap();
            assert!(cols.contains("user_id"), "{table} lacks user_id");
        }
        let cols = table_columns(&db, "users").unwrap();
        for col in ["email", "password_hash", "email_verified_at", "language"] {
            assert!(cols.contains(col), "users lacks {col}");
        }
        assert!(!table_exists(&db, "settings").unwrap());
        // Migrate writes no data: a fresh database holds zero users rows.
        let users: i64 = db
            .query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))
            .unwrap();
        assert_eq!(users, 0);
        // A second migration pass changes nothing.
        migrate(&db).unwrap();
    }

    #[test]
    fn piece_auditions_reads_a_null_cluster() {
        let app = test_app();
        let pid = {
            let db = app.conn();
            db.execute(
                "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
                VALUES(1, 3, 4, '2026-12-06')",
                [],
            )
            .unwrap();
            let aid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO pieces(composer, work, kind) VALUES('Haydn', 'Concerto in Re', 'solo')",
                [],
            )
            .unwrap();
            let pid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?, ?)",
                params![pid, aid],
            )
            .unwrap();
            pid
        };
        let links = app.piece_auditions(UID, pid, "2026-11-25").unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].cluster, None);
    }

    #[test]
    fn reopening_never_enrolls() {
        let path = std::env::temp_dir().join(format!(
            "praeludium-no-auto-enroll-{}.db",
            std::process::id()
        ));
        let cleanup = |path: &std::path::Path| {
            let _ = std::fs::remove_file(path);
            let _ = std::fs::remove_file(format!("{}-wal", path.display()));
            let _ = std::fs::remove_file(format!("{}-shm", path.display()));
        };
        cleanup(&path);
        let inserted_id = {
            let db = open_db(&path).unwrap();
            db.execute(
                "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
                VALUES(5, 3, 4, '2027-02-16')",
                [],
            )
            .unwrap();
            db.last_insert_rowid()
        };
        // Reopening runs migrate again: no enrollment may appear.
        let app = crate::test_support::app_with_db(open_db(&path).unwrap(), PathBuf::from("/tmp"));
        let auditions = app.list_auditions(UID, "2026-10-20").unwrap();
        let venezia = auditions
            .iter()
            .find(|a| a.id == inserted_id)
            .expect("the inserted audition lists");
        assert_eq!(venezia.name, "La Fenice: Cello (Fila)");
        assert!(!venezia.enrolled);
        assert_eq!(venezia.weight, 0);
        // 5.6: a seeded audition starts unenrolled too, and the
        // reopen adds no enrollment for it either.
        let cecilia = auditions
            .iter()
            .find(|a| a.name == "Santa Cecilia: Cello (Fila)")
            .expect("the seeded audition lists");
        assert!(!cecilia.enrolled);
        let db = app.conn();
        let n: i64 = db
            .query_row("SELECT COUNT(*) FROM enrollments", [], |row| row.get(0))
            .unwrap();
        assert_eq!(n, 0);
        drop(db);
        drop(app);
        cleanup(&path);
    }

    #[test]
    fn taxonomy_derives_names_and_weight_is_per_user() {
        let app = test_app();
        let auditions = app.list_auditions(UID, "2026-01-01").unwrap();
        let names: Vec<&str> = auditions.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Cagliari: Cello (Secondo, obbligo Fila)",
                "Cagliari: Cello (Fila, obbligo Secondo)",
                "Opera di Roma: Cello (Secondo)",
                "San Carlo: Cello (Fila)",
                "Santa Cecilia: Cello (Fila)",
                "La Fenice: Cello (Fila)",
            ]
        );
        let cecilia = auditions.iter().find(|a| a.id == 1).unwrap();
        assert_eq!(cecilia.theater_name, "Accademia Nazionale di Santa Cecilia");
        assert_eq!(cecilia.city, "Roma");
        assert_eq!(cecilia.instrument, "Cello");
        assert_eq!(cecilia.role, "Fila");
        assert_eq!(cecilia.obligation_role, "");
        assert!(auditions.iter().all(|a| !a.enrolled && a.weight == 0));
        // Enrollment carries the default weight 3 for this user.
        {
            let db = app.conn();
            db.execute(
                "INSERT INTO enrollments(user_id, audition_id) VALUES(?, 1)",
                params![UID],
            )
            .unwrap();
            // The taxonomy and date identify an audition: the
            // same combination on the same date is refused, with
            // and without an obligation.
            assert!(
                db.execute(
                    "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
                    VALUES(1, 3, 4, '2027-01-08')",
                    [],
                )
                .is_err()
            );
            assert!(
                db.execute(
                    "INSERT INTO auditions(theater_id, instrument_id, role_id,
                    obligation_role_id, audition_date) VALUES(4, 3, 3, 4, '2026-11-16')",
                    [],
                )
                .is_err()
            );
            // An obligation never names the role itself.
            assert!(
                db.execute(
                    "INSERT INTO auditions(theater_id, instrument_id, role_id,
                    obligation_role_id, audition_date) VALUES(1, 3, 4, 4, '2027-03-01')",
                    [],
                )
                .is_err()
            );
        }
        let auditions = app.list_auditions(UID, "2026-01-01").unwrap();
        let cecilia = auditions.iter().find(|a| a.id == 1).unwrap();
        assert!(cecilia.enrolled);
        assert_eq!(cecilia.weight, 3);
        assert!(
            auditions
                .iter()
                .filter(|a| a.id != 1)
                .all(|a| !a.enrolled && a.weight == 0)
        );
    }

    #[test]
    fn segments_round_trip_links_and_delete_guard() {
        let app = test_app();
        let (aid, pid) = {
            let db = app.conn();
            db.execute(
                "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
                VALUES(1, 3, 4, '2026-12-06')",
                [],
            )
            .unwrap();
            let aid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO pieces(composer, work, kind) VALUES('Haydn', 'Concerto in Re', 'solo')",
                [],
            )
            .unwrap();
            let pid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?, ?)",
                params![pid, aid],
            )
            .unwrap();
            (aid, pid)
        };
        let cadenza = Segment {
            piece_id: pid,
            alias: "Cadenza".into(),
            start_kind: "bar".into(),
            start_value: "100".into(),
            end_kind: "bar".into(),
            end_value: "130".into(),
            ..Default::default()
        };
        let cadenza_id = app.add_segment(&cadenza).unwrap();
        let other_id = app
            .add_segment(&Segment {
                piece_id: pid,
                start_kind: "start".into(),
                end_kind: "bar".into(),
                end_value: "99".into(),
                ..Default::default()
            })
            .unwrap();
        // A duplicate alias on the same piece is refused.
        assert!(app.add_segment(&cadenza).is_err());
        // An unnamed segment may repeat.
        assert!(
            app.add_segment(&Segment {
                piece_id: pid,
                ..Default::default()
            })
            .is_ok()
        );
        let segs = app.segments_for_piece(pid).unwrap();
        assert_eq!(segs.len(), 3);
        assert_eq!(segs[0].alias, "Cadenza");

        // Link set: a foreign segment id is ignored, members stick.
        app.set_link_segments(pid, aid, &[cadenza_id, 999]).unwrap();
        assert_eq!(app.link_segment_ids(pid, aid).unwrap(), vec![cadenza_id]);
        // Deletion is refused while a link references the segment.
        assert!(!app.delete_segment(cadenza_id).unwrap());
        app.set_link_segments(pid, aid, &[]).unwrap();
        assert!(app.link_segment_ids(pid, aid).unwrap().is_empty());
        assert!(app.delete_segment(cadenza_id).unwrap());
        assert!(app.delete_segment(other_id).unwrap());
        assert_eq!(app.segments_for_piece(pid).unwrap().len(), 1);
    }

    #[test]
    fn pieces_round_trip_with_auditions() {
        let app = test_app();
        let (_aid, pid) = {
            let db = app.conn();
            db.execute(
                "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
                VALUES(1, 3, 4, '2026-12-06')",
                [],
            )
            .unwrap();
            let aid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO pieces(composer, work, kind) VALUES('Haydn', 'Concerto in Do', 'solo')",
                [],
            )
            .unwrap();
            let pid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?, ?)",
                params![pid, aid],
            )
            .unwrap();
            (aid, pid)
        };
        let pieces = app.list_pieces(UID, 0, "", "hayd").unwrap();
        let mine: Vec<_> = pieces
            .iter()
            .filter(|p| p.work == "Concerto in Do")
            .collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].composer, "Haydn");
        assert_eq!(mine[0].auditions.len(), 1);
        assert_eq!(app.list_pieces(UID, 0, "", "zzz").unwrap().len(), 0);
        let piece = app.get_piece(UID, pid).unwrap();
        assert_eq!(piece.auditions[0].name, "Santa Cecilia: Cello (Fila)");
    }

    #[test]
    fn confidence_and_practice_dates() {
        let app = test_app();
        let pid = {
            let db = app.conn();
            db.execute("INSERT INTO pieces(composer, work) VALUES('A', 'B')", [])
                .unwrap();
            let pid = db.last_insert_rowid();
            db.execute(
                "INSERT INTO sessions(user_id, date, piece_id, minutes, confidence) VALUES(1, '2026-10-10', ?, 30, 4)",
                params![pid],
            )
            .unwrap();
            pid
        };
        let (conf, rated) = app.latest_confidence(UID, pid).unwrap();
        assert!(rated && (conf - 4.0).abs() < f64::EPSILON);
        assert_eq!(app.last_practice_date(UID, pid).unwrap(), "2026-10-10");
        assert_eq!(
            app.days_since_practice(UID, pid, "2026-10-15").unwrap(),
            Some(5)
        );
        let mark = app.today_mark(UID, pid, "2026-10-10").unwrap();
        assert_eq!(mark.logged, 30);
        assert!(mark.practiced);
    }

    #[test]
    fn coeffs_default_and_override() {
        let app = test_app();
        let c = app.get_coeffs(UID).unwrap();
        assert_eq!(c, Coeffs::default());
        app.set_coeff(UID, "urgency_k", 3.5).unwrap();
        let c = app.get_coeffs(UID).unwrap();
        assert!((c.urgency_k - 3.5).abs() < f64::EPSILON);
        assert_eq!(fmt_g(2.0), "2");
        assert_eq!(fmt_g(0.075), "0.075");
    }

    #[test]
    fn days_between_counts_whole_days() {
        assert_eq!(days_between("2026-01-01", "2026-01-02").unwrap(), 1);
        assert_eq!(days_between("2026-01-02", "2026-01-01").unwrap(), -1);
        assert!(days_between("nope", "2026-01-01").is_err());
    }
}
