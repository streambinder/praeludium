//! HTTP handlers: the axum router and every route of the app.
//!
//! The handlers mirror the net/http implementation they replace,
//! including its response shapes: plain-text errors with a
//! trailing newline, 303 redirects after posts, and the legacy
//! Italian paths kept as permanent redirects.

// The handler helpers return the finished error response as the
// Err of a Result, the direct translation of Go's early
// http.Error returns. The lint against large Err variants does
// not apply to that deliberate shape.
#![allow(clippy::result_large_err)]

use crate::db::{
    App, Audition, Availability, Piece, Result as DbResult, Session, days_between, today_str,
};
use crate::i18n::{FmtArg, tr};
use crate::prepmap::PREP_BIAS_DESKTOP;
use crate::score::{Coeffs, ScoreBreakdown, ScoreInput, allocate_minutes, compute_score};
use axum::body::Body;
use axum::extract::{FromRequest, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use rusqlite::params;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub type Shared = Arc<App>;

// ---------- response helpers ----------

/// A plain-text error in the shape of Go's http.Error.
pub fn text_error(status: StatusCode, msg: &str) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(format!("{msg}\n")))
        .unwrap()
}

pub fn not_found() -> Response {
    text_error(StatusCode::NOT_FOUND, "404 page not found")
}

pub fn err500(err: &dyn std::fmt::Display) -> Response {
    text_error(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string())
}

/// A redirect; GET answers carry the small link body Go writes.
pub fn redirect(status: StatusCode, to: &str, is_get: bool) -> Response {
    let body = if is_get {
        let text = status.canonical_reason().unwrap_or("");
        format!("<a href=\"{}\">{}</a>.\n", html_escape(to), text)
    } else {
        String::new()
    };
    let mut builder = Response::builder()
        .status(status)
        .header(header::LOCATION, to);
    if is_get {
        builder = builder.header(header::CONTENT_TYPE, "text/html; charset=utf-8");
    }
    builder.body(Body::from(body)).unwrap()
}

pub fn see_other(to: &str) -> Response {
    redirect(StatusCode::SEE_OTHER, to, false)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Render a page in the request language, answering 500 on failure.
pub fn render(headers: &HeaderMap, page: &str, data: impl Serialize) -> Response {
    render_status(headers, page, data, StatusCode::OK)
}

/// Render a page or fragment with an explicit status.
pub fn render_status(
    headers: &HeaderMap,
    page: &str,
    data: impl Serialize,
    status: StatusCode,
) -> Response {
    let lang = req_lang(headers);
    match crate::render::render_page(
        &lang,
        page,
        minijinja::Value::from(minijinja::value::Serde(&data)),
    ) {
        Ok(html) => Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .body(Body::from(html))
            .unwrap(),
        Err(err) => text_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("template: {err}"),
        ),
    }
}

/// True when htmx issued the request. The same handler
/// answers it with a fragment and a plain post with a
/// redirect.
pub fn is_hx(headers: &HeaderMap) -> bool {
    headers
        .get("hx-request")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v == "true")
}

/// A validation error in both modes: htmx receives an
/// alert fragment retargeted into the form, a plain post
/// receives the error page. The message is one.
pub fn form_error(headers: &HeaderMap, msg: &str) -> Response {
    let data = serde_json::json!({
        "Title": msg,
        "Nav": "",
        "Message": msg,
    });
    if is_hx(headers) {
        let mut resp = render_status(
            headers,
            "error_fragment.html",
            &data,
            StatusCode::BAD_REQUEST,
        );
        let h = resp.headers_mut();
        h.insert("hx-retarget", "find .form-error".parse().unwrap());
        h.insert("hx-reswap", "innerHTML".parse().unwrap());
        resp
    } else {
        render_status(headers, "error.html", &data, StatusCode::BAD_REQUEST)
    }
}

/// One operation failure shared by the HTML handlers and the
/// JSON API: the same validation, the same status, a stable
/// code and a localized message key for the app to render.
#[derive(Debug)]
pub struct OpError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message_key: &'static str,
    pub message: String,
    pub args: Vec<String>,
}

pub type OpResult<T> = Result<T, OpError>;

impl OpError {
    pub fn new(
        lang: &str,
        status: StatusCode,
        code: &'static str,
        message_key: &'static str,
        args: &[FmtArg],
    ) -> OpError {
        OpError {
            status,
            code,
            message_key,
            message: tr(lang, message_key, args),
            args: args
                .iter()
                .map(|a| match a {
                    FmtArg::Int(v) => v.to_string(),
                    FmtArg::Str(v) => v.clone(),
                })
                .collect(),
        }
    }

    pub fn bad_request(lang: &str, code: &'static str, message_key: &'static str) -> OpError {
        OpError::new(lang, StatusCode::BAD_REQUEST, code, message_key, &[])
    }

    pub fn not_found(lang: &str) -> OpError {
        OpError::new(
            lang,
            StatusCode::NOT_FOUND,
            "not_found",
            "err.not_found",
            &[],
        )
    }

    /// A failure with a literal message, for the paths whose
    /// HTML shape carries the raw cause.
    pub fn literal(
        status: StatusCode,
        code: &'static str,
        message_key: &'static str,
        message: String,
    ) -> OpError {
        OpError {
            status,
            code,
            message_key,
            message,
            args: Vec::new(),
        }
    }

    pub fn internal(err: &dyn std::fmt::Display) -> OpError {
        OpError::literal(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "err.internal",
            err.to_string(),
        )
    }

    /// The HTML shape of the failure: a form error page or
    /// fragment for validation, the plain 404 and 500 shapes
    /// the handlers always wrote.
    pub fn into_html(self, headers: &HeaderMap) -> Response {
        match self.status {
            StatusCode::BAD_REQUEST => form_error(headers, &self.message),
            StatusCode::NOT_FOUND => not_found(),
            status => text_error(status, &self.message),
        }
    }
}

impl From<rusqlite::Error> for OpError {
    fn from(err: rusqlite::Error) -> OpError {
        OpError::internal(&err)
    }
}

/// Name the address a fragment swap owns, so the address
/// bar follows the region.
pub fn push_url(mut resp: Response, url: &str) -> Response {
    if let Ok(value) = url.parse() {
        resp.headers_mut().insert("hx-push-url", value);
    }
    resp
}

// ---------- request helpers ----------

/// Read one cookie value out of the Cookie header.
pub fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in raw.split(';') {
        let part = part.trim();
        if let Some((k, v)) = part.split_once('=')
            && k.trim() == name
        {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// The language of a request: cookie first, then Accept-Language.
pub fn req_lang(headers: &HeaderMap) -> String {
    crate::i18n::lang_for(
        cookie_value(headers, "lang").as_deref(),
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok()),
    )
}

/// Form values of a request: the POST body first, then the query
/// string, merged the way Go's ParseForm merges them.
#[derive(Debug, Default, Clone)]
pub struct FormData {
    pairs: Vec<(String, String)>,
}

impl FormData {
    /// Merge a urlencoded body (first) and a query string.
    pub fn merged(body: &[u8], query: &str) -> FormData {
        let mut pairs: Vec<(String, String)> = form_urlencoded::parse(body)
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        pairs.extend(
            form_urlencoded::parse(query.as_bytes()).map(|(k, v)| (k.into_owned(), v.into_owned())),
        );
        FormData { pairs }
    }

    pub fn query_only(query: &str) -> FormData {
        FormData::merged(&[], query)
    }

    /// The first value of a key, "" when absent (Go FormValue).
    pub fn get(&self, key: &str) -> &str {
        self.pairs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }

    /// Every value of a key (Go r.Form[key]).
    pub fn get_all(&self, key: &str) -> Vec<&str> {
        self.pairs
            .iter()
            .filter(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    pub fn int(&self, key: &str, def: i64) -> i64 {
        let s = self.get(key);
        if s.is_empty() {
            return def;
        }
        s.trim().parse::<i64>().unwrap_or(def)
    }

    pub fn ids(&self, key: &str) -> Vec<i64> {
        self.get_all(key)
            .iter()
            .filter_map(|s| s.parse::<i64>().ok())
            .collect()
    }
}

/// Read the whole request body and parse it as form data.
pub async fn form_of(
    req: axum::extract::Request,
) -> Result<(HeaderMap, String, FormData), Response> {
    let (parts, body) = req.into_parts();
    let query = parts.uri.query().unwrap_or("").to_string();
    let bytes = axum::body::to_bytes(body, 8 << 20)
        .await
        .map_err(|err| text_error(StatusCode::BAD_REQUEST, &err.to_string()))?;
    Ok((
        parts.headers,
        query.clone(),
        FormData::merged(&bytes, &query),
    ))
}

pub fn parse_hhmm(s: &str) -> Option<i64> {
    let mut parts = s.split(':');
    let h: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    if !(0..=23).contains(&h) || !(0..=59).contains(&m) {
        return None;
    }
    Some(h * 60 + m)
}

/// The {id} path parameter as a positive integer.
pub fn path_id(raw: &str) -> Option<i64> {
    match raw.parse::<i64>() {
        Ok(n) if n > 0 => Some(n),
        _ => None,
    }
}

impl App {
    /// Load the piece named by the URL path.
    pub fn piece_or_404(&self, raw_id: &str) -> Result<Piece, Response> {
        let Some(id) = path_id(raw_id) else {
            return Err(not_found());
        };
        self.get_piece(id).map_err(|_| not_found())
    }

    pub fn piece_or_err(&self, lang: &str, raw_id: &str) -> OpResult<Piece> {
        let Some(id) = path_id(raw_id) else {
            return Err(OpError::not_found(lang));
        };
        self.get_piece(id).map_err(|_| OpError::not_found(lang))
    }

    pub fn audition_or_err(&self, lang: &str, raw_id: &str, today: &str) -> OpResult<Audition> {
        self.audition_or_404(raw_id, today)
            .map_err(|_| OpError::not_found(lang))
    }

    /// Load the audition named by the URL path.
    pub fn audition_or_404(&self, raw_id: &str, today: &str) -> Result<Audition, Response> {
        let Some(id) = path_id(raw_id) else {
            return Err(not_found());
        };
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        db.query_row(
            "SELECT a.id, t.short_name, i.name, r.name, o.name,
			t.name, t.city, a.audition_date, COALESCE(e.weight, 0),
			a.audition_date < ?3, e.user_id IS NOT NULL
			FROM auditions a
			JOIN theaters t ON t.id = a.theater_id
			JOIN instruments i ON i.id = a.instrument_id
			JOIN roles r ON r.id = a.role_id
			LEFT JOIN roles o ON o.id = a.obligation_role_id
			LEFT JOIN enrollments e ON e.user_id = ?2 AND e.audition_id = a.id
			WHERE a.id = ?1",
            params![id, self.current_user_id, today],
            crate::db::scan_audition,
        )
        .map_err(|_| not_found())
    }

    /// The pieces that already carry a valuation: real study time,
    /// a rated confidence, or a baseline declaration.
    pub fn valued_piece_ids(&self) -> DbResult<HashSet<i64>> {
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT DISTINCT piece_id FROM sessions
			WHERE minutes>0 OR confidence>0 OR note='baseline'",
        )?;
        let rows = stmt
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<DbResult<HashSet<i64>>>()?;
        Ok(rows)
    }
}

// ---------- oggi ----------

#[derive(Debug, Clone, Default, Serialize)]
pub struct PlanItem {
    #[serde(rename = "Piece")]
    pub piece: Piece,
    #[serde(rename = "Upcoming")]
    pub upcoming: Vec<Audition>,
    #[serde(rename = "Base")]
    pub base: f64,
    #[serde(rename = "Days")]
    pub days: i64,
    #[serde(rename = "Urgency")]
    pub urgency: f64,
    #[serde(rename = "Need")]
    pub need: f64,
    #[serde(rename = "Recency")]
    pub recency: f64,
    #[serde(rename = "Rest")]
    pub rest: f64,
    #[serde(rename = "Diff")]
    pub diff: f64,
    #[serde(rename = "Score")]
    pub score: f64,
    #[serde(rename = "Conf")]
    pub conf: f64,
    #[serde(rename = "ConfRated")]
    pub conf_rated: bool,
    #[serde(rename = "Since")]
    pub since: i64,
    #[serde(rename = "SinceNever")]
    pub since_never: bool,
    /// A real session for this piece exists for today.
    #[serde(rename = "Practiced")]
    pub practiced: bool,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
    #[serde(rename = "Logged")]
    pub logged: i64,
    /// The segment scope of the item; empty means the whole
    /// piece. Upcoming holds only the auditions of this scope.
    #[serde(rename = "Segments")]
    pub segments: Vec<crate::db::Segment>,
    /// Pool members for a pool card, empty for a single piece:
    /// non-empty only when every member is pool-only and the
    /// pool counts two or more members.
    #[serde(rename = "Pool")]
    pub pool: Vec<Piece>,
    /// The pool leader chosen by the shared cluster rule, set
    /// when the member preparation singles one out. The strip
    /// card then shows the leader alone; without a leader it
    /// lists every member.
    #[serde(rename = "Leader")]
    pub leader: Option<Piece>,
    /// Pool members hidden behind the leader.
    #[serde(rename = "Hidden")]
    pub hidden: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DoneEntry {
    #[serde(rename = "P")]
    pub p: Piece,
    #[serde(rename = "Logged")]
    pub logged: i64,
}

/// A piece skipped today: by hand from its plan card, or dropped by
/// the plan itself when time ran out (auto).
#[derive(Debug, Clone, Default, Serialize)]
pub struct SkippedEntry {
    #[serde(rename = "P")]
    pub p: Piece,
    #[serde(rename = "Auto")]
    pub auto: bool,
}

/// One upcoming audition with the mean preparation of its linked
/// active pieces, as a percentage.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ReadinessRow {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "Days")]
    pub days: i64,
    #[serde(rename = "Pieces")]
    pub pieces: i64,
    #[serde(rename = "Pct")]
    pub pct: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct TodayData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "HasAvailability")]
    pub has_availability: bool,
    #[serde(rename = "Free")]
    pub free: Vec<Availability>,
    #[serde(rename = "Busy")]
    pub busy: Vec<Availability>,
    #[serde(rename = "Budget")]
    pub budget: i64,
    #[serde(rename = "Logged")]
    pub logged: i64,
    #[serde(rename = "LoggedPct")]
    pub logged_pct: i64,
    #[serde(rename = "BudgetPct")]
    pub budget_pct: i64,
    #[serde(rename = "NoBudget")]
    pub no_budget: bool,
    #[serde(rename = "Items")]
    pub items: Vec<PlanItem>,
    /// The full ranked list for the "Cosa studiare oggi"
    /// strip: every build_plan item, untruncated.
    #[serde(rename = "Ranked")]
    pub ranked: Vec<PlanItem>,
    #[serde(rename = "OpenCount")]
    pub open_count: i64,
    #[serde(rename = "DoneCount")]
    pub done_count: i64,
    #[serde(rename = "PlanTotal")]
    pub plan_total: i64,
    #[serde(rename = "ExtraDone")]
    pub extra_done: Vec<DoneEntry>,
    #[serde(rename = "Skipped")]
    pub skipped: Vec<SkippedEntry>,
    #[serde(rename = "Baseline")]
    pub baseline: Vec<Piece>,
    #[serde(rename = "BaselineDone")]
    pub baseline_done: i64,
    #[serde(rename = "BaselineTotal")]
    pub baseline_total: i64,
    #[serde(rename = "Pieces")]
    pub pieces: Vec<Piece>,
    #[serde(rename = "Readiness")]
    pub readiness: Vec<ReadinessRow>,
    /// JSON map of piece id to its segments (id and label), for
    /// the manual log form.
    #[serde(rename = "SegmentsJSON")]
    pub segments_json: String,
}

/// The piece's not-yet-held, enrolled auditions
/// with their weights, plus the days until the nearest one.
pub fn upcoming_auditions(p: &Piece, today: &str) -> DbResult<(Vec<Audition>, Vec<i64>, i64)> {
    let mut upcoming = Vec::new();
    let mut weights = Vec::new();
    let mut days: i64 = -1;
    for c in &p.auditions {
        if !c.enrolled || c.date.as_str() < today {
            continue;
        }
        upcoming.push(c.clone());
        weights.push(c.weight);
        let d = days_between(today, &c.date)?;
        if days < 0 || d < days {
            days = d;
        }
    }
    Ok((upcoming, weights, days))
}

impl App {
    /// Compute the daily plan item for one piece. None means the
    /// piece is excluded from today's plan (no upcoming audition or
    /// skipped). With ignore_skip the item is computed even when
    /// the piece is skipped today.
    pub fn score_piece(
        &self,
        p: &Piece,
        today: &str,
        coeffs: Coeffs,
        ignore_skip: bool,
    ) -> DbResult<Option<PlanItem>> {
        let (upcoming, weights, days) = upcoming_auditions(p, today)?;
        if upcoming.is_empty() {
            return Ok(None);
        }
        let mark = self.today_mark(p.id, today)?;
        if mark.skipped && !ignore_skip {
            return Ok(None);
        }
        let (mut conf, rated) = self.latest_confidence(p.id)?;
        if !rated {
            conf = 2.5;
        }
        let since_opt = self.days_since_practice(p.id, today)?;
        let since_never = since_opt.is_none();
        let since = since_opt.unwrap_or(30);
        let br = compute_score(
            &ScoreInput {
                weights,
                days,
                confidence: conf,
                since_days: since,
                difficulty: p.difficulty,
            },
            coeffs,
        );
        Ok(Some(PlanItem {
            piece: p.clone(),
            upcoming,
            base: br.base,
            days,
            urgency: br.urgency,
            need: br.need,
            recency: br.recency,
            rest: br.rest,
            diff: br.diff,
            score: br.score,
            conf,
            conf_rated: rated,
            since,
            since_never,
            practiced: mark.practiced,
            minutes: 0,
            logged: mark.logged,
            segments: Vec::new(),
            pool: Vec::new(),
            ..Default::default()
        }))
    }

    /// Score one piece once per distinct link scope of its
    /// upcoming auditions. Auditions that ask the same part of
    /// the piece merge into one item whose destinations they
    /// are; every scoring input reads only the sessions that
    /// count toward the scope. An explicit skip marker names
    /// the whole piece and suppresses every scope. Auditions
    /// listed in `exclude` as (audition, cluster) pairs are
    /// left out: the plan covers them through their pool card.
    pub fn score_piece_scopes(
        &self,
        p: &Piece,
        today: &str,
        coeffs: Coeffs,
        exclude: &[(i64, String)],
    ) -> DbResult<Vec<PlanItem>> {
        let (upcoming, _, _) = upcoming_auditions(p, today)?;
        let upcoming: Vec<Audition> = upcoming
            .into_iter()
            .filter(|c| match &c.cluster {
                Some(cluster) => !exclude.contains(&(c.id, cluster.clone())),
                None => true,
            })
            .collect();
        if upcoming.is_empty() {
            return Ok(Vec::new());
        }
        let mark = self.today_mark(p.id, today)?;
        if mark.skipped {
            return Ok(Vec::new());
        }
        let mut groups: Vec<(Vec<i64>, Vec<Audition>)> = Vec::new();
        for c in &upcoming {
            let scope = self.link_segment_ids(p.id, c.id)?;
            match groups.iter_mut().find(|(s, _)| *s == scope) {
                Some(g) => g.1.push(c.clone()),
                None => groups.push((scope, vec![c.clone()])),
            }
        }
        let sessions = self.prep_sessions(p.id)?;
        let segs_by_id: HashMap<i64, crate::db::Segment> = self
            .segments_for_piece(p.id)?
            .into_iter()
            .map(|s| (s.id, s))
            .collect();
        let mut items = Vec::new();
        for (scope, auds) in groups {
            let weights: Vec<i64> = auds.iter().map(|c| c.weight).collect();
            let mut days = i64::MAX;
            for c in &auds {
                days = days.min(days_between(today, &c.date)?);
            }
            // The latest rated observation that counts toward
            // the scope, baseline declarations and rated mock
            // items of these auditions included, mirrors the
            // whole-piece confidence rule.
            let scoped: Vec<crate::prepmap::PrepSession> = sessions
                .iter()
                .filter(|s| crate::segments::counts(s.segment_id, &scope))
                .cloned()
                .collect();
            let mut mock_obs = Vec::new();
            for c in &auds {
                mock_obs.extend(self.mock_observations(p.id, Some(c.id))?);
            }
            let observations = crate::prepmap::merge_mock_observations(&scoped, &mock_obs);
            let (mut conf, mut rated) = (2.5f64, false);
            for s in &observations {
                if s.confidence > 0 || s.note == "baseline" {
                    conf = s.confidence as f64;
                    rated = true;
                    break;
                }
            }
            let mut since = 30i64;
            let mut since_never = true;
            let (mut practiced, mut logged) = (false, 0i64);
            for s in &observations {
                if s.minutes > 0 || s.note == crate::prepmap::MOCK_NOTE {
                    if since_never {
                        since = days_between(&s.date, today)?.max(0);
                        since_never = false;
                    }
                    if s.date == today {
                        practiced = true;
                    }
                }
                if s.date == today {
                    logged += s.minutes;
                }
            }
            let br = compute_score(
                &ScoreInput {
                    weights,
                    days,
                    confidence: conf,
                    since_days: since,
                    difficulty: p.difficulty,
                },
                coeffs,
            );
            let segments: Vec<crate::db::Segment> = scope
                .iter()
                .filter_map(|id| segs_by_id.get(id).cloned())
                .collect();
            items.push(PlanItem {
                piece: p.clone(),
                upcoming: auds,
                base: br.base,
                days,
                urgency: br.urgency,
                need: br.need,
                recency: br.recency,
                rest: br.rest,
                diff: br.diff,
                score: br.score,
                conf,
                conf_rated: rated,
                since,
                since_never,
                practiced,
                minutes: 0,
                logged,
                segments,
                pool: Vec::new(),
                ..Default::default()
            });
        }
        Ok(items)
    }

    /// The qualifying pools of the daily plan: optional links
    /// that share one audition and one named choice, with two
    /// or more eligible members. A member is eligible when no
    /// other audition requires it mandatorily and it carries
    /// no skip marker for today. Members that fail either test
    /// keep their normal single items.
    pub fn plan_pools(&self, pieces: &[Piece], today: &str) -> DbResult<Vec<PoolPlan>> {
        type PoolGroup = ((i64, String), Audition, Vec<Piece>);
        let mut groups: Vec<PoolGroup> = Vec::new();
        for p in pieces {
            let (upcoming, _, _) = upcoming_auditions(p, today)?;
            for c in &upcoming {
                if !c.optional {
                    continue;
                }
                let Some(cluster) = c.cluster.clone() else {
                    continue;
                };
                let key = (c.id, cluster);
                match groups.iter_mut().find(|(k, _, _)| *k == key) {
                    Some(g) => g.2.push(p.clone()),
                    None => groups.push((key, c.clone(), vec![p.clone()])),
                }
            }
        }
        let mut pools = Vec::new();
        for (key, audition, members) in groups {
            if members.len() < 2 {
                continue;
            }
            let mut eligible = Vec::new();
            for m in members {
                let mandatory_elsewhere = m.auditions.iter().any(|c| !c.optional && c.id != key.0);
                if mandatory_elsewhere {
                    continue;
                }
                if self.today_mark(m.id, today)?.skipped {
                    continue;
                }
                eligible.push(m);
            }
            if eligible.len() >= 2 {
                pools.push(PoolPlan {
                    key,
                    audition,
                    members: eligible,
                });
            }
        }
        Ok(pools)
    }

    /// Score one pool as one plan item. The audition weight
    /// counts once, however many members the pool holds; the
    /// days run to the pool audition; confidence, recency,
    /// practiced, and logged read the union of the member
    /// sessions that count toward each member's link scope;
    /// difficulty is the highest member difficulty. The card
    /// piece is the first member, with the pooled difficulty.
    pub fn score_pool(&self, pool: &PoolPlan, today: &str, coeffs: Coeffs) -> DbResult<PlanItem> {
        let days = days_between(today, &pool.audition.date)?;
        let mut difficulty = 1i64;
        let mut conf = 2.5f64;
        let mut rated = false;
        let mut conf_date = String::new();
        let mut since = 30i64;
        let mut since_never = true;
        let (mut practiced, mut logged) = (false, 0i64);
        let mut seg_ids: Vec<i64> = Vec::new();
        for m in &pool.members {
            difficulty = difficulty.max(m.difficulty);
            let scope = self.link_segment_ids(m.id, pool.audition.id)?;
            for id in &scope {
                if !seg_ids.contains(id) {
                    seg_ids.push(*id);
                }
            }
            let scoped: Vec<crate::prepmap::PrepSession> = self
                .prep_sessions(m.id)?
                .into_iter()
                .filter(|s| crate::segments::counts(s.segment_id, &scope))
                .collect();
            let observations = crate::prepmap::merge_mock_observations(
                &scoped,
                &self.mock_observations(m.id, Some(pool.audition.id))?,
            );
            for s in &observations {
                if (s.confidence > 0 || s.note == "baseline")
                    && (s.date > conf_date || conf_date.is_empty())
                {
                    conf = s.confidence as f64;
                    rated = true;
                    conf_date = s.date.clone();
                }
                if s.minutes > 0 || s.note == crate::prepmap::MOCK_NOTE {
                    if since_never {
                        since = days_between(&s.date, today)?.max(0);
                        since_never = false;
                    } else {
                        since = since.min(days_between(&s.date, today)?.max(0));
                    }
                    if s.date == today {
                        practiced = true;
                    }
                }
                if s.date == today {
                    logged += s.minutes;
                }
            }
        }
        let br = compute_score(
            &ScoreInput {
                weights: vec![pool.audition.weight],
                days,
                confidence: conf,
                since_days: since,
                difficulty,
            },
            coeffs,
        );
        let mut segments = Vec::new();
        for m in &pool.members {
            for seg in self.segments_for_piece(m.id)? {
                if seg_ids.contains(&seg.id)
                    && !segments.iter().any(|s: &crate::db::Segment| s.id == seg.id)
                {
                    segments.push(seg);
                }
            }
        }
        segments.sort_by_key(|s| s.id);
        let mut piece = pool.members[0].clone();
        piece.difficulty = difficulty;
        Ok(PlanItem {
            piece,
            upcoming: vec![pool.audition.clone()],
            base: br.base,
            days,
            urgency: br.urgency,
            need: br.need,
            recency: br.recency,
            rest: br.rest,
            diff: br.diff,
            score: br.score,
            conf,
            conf_rated: rated,
            since,
            since_never,
            practiced,
            minutes: 0,
            logged,
            segments,
            pool: pool.members.clone(),
            ..Default::default()
        })
    }

    pub fn build_plan(&self, today: &str) -> DbResult<Vec<PlanItem>> {
        let coeffs = self.get_coeffs()?;
        let pieces = self.list_pieces(0, "", "")?;
        let pools = self.plan_pools(&pieces, today)?;
        let mut excluded: HashMap<i64, Vec<(i64, String)>> = HashMap::new();
        for pool in &pools {
            for m in &pool.members {
                excluded.entry(m.id).or_default().push(pool.key.clone());
            }
        }
        let mut items = Vec::new();
        for p in &pieces {
            let none: Vec<(i64, String)> = Vec::new();
            let excl = excluded.get(&p.id).unwrap_or(&none);
            items.extend(self.score_piece_scopes(p, today, coeffs, excl)?);
        }
        for pool in &pools {
            items.push(self.score_pool(pool, today, coeffs)?);
        }
        sort_plan_items(&mut items);
        Ok(items)
    }

    /// Average the preparation score of the readiness units of
    /// each upcoming audition: each choice cluster counts once,
    /// at its best member.
    pub fn audition_readiness(
        &self,
        today: &str,
        pieces: &[Piece],
        lang: &str,
    ) -> DbResult<Vec<ReadinessRow>> {
        let tiles = self.prep_tiles(today, PREP_BIAS_DESKTOP, lang)?;
        let mut prep: HashMap<i64, f64> = HashMap::new();
        for t in &tiles {
            prep.insert(t.piece_id, t.prep);
        }
        let auditions = self.list_auditions(today)?;
        let mut out = Vec::new();
        for c in &auditions {
            if c.date.as_str() < today || !c.enrolled {
                continue;
            }
            let units = crate::prepmap::readiness_units(pieces, c.id, &prep);
            if units.is_empty() {
                continue;
            }
            let mean = units.iter().map(|u| u.prep).sum::<f64>() / units.len() as f64;
            let linked = pieces
                .iter()
                .filter(|p| p.auditions.iter().any(|pc| pc.id == c.id))
                .count() as i64;
            let days = days_between(today, &c.date)?;
            out.push(ReadinessRow {
                id: c.id,
                name: c.name.clone(),
                date: c.date.clone(),
                days,
                pieces: linked,
                pct: crate::render::pct(mean),
            });
        }
        Ok(out)
    }
}

/// Order plan items by score, then base, then piece id, then
/// segment scope, so two scopes of one piece order stably.
pub fn sort_plan_items(items: &mut [PlanItem]) {
    items.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.base
                    .partial_cmp(&a.base)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.piece.id.cmp(&b.piece.id))
            .then_with(|| {
                let ka: Vec<i64> = a.segments.iter().map(|s| s.id).collect();
                let kb: Vec<i64> = b.segments.iter().map(|s| s.id).collect();
                ka.cmp(&kb)
            })
    });
}

// ---------- forecast ----------

/// Everything a piece's daily score depends on, so future days can
/// be scored without touching the database again.
#[derive(Debug, Clone)]
pub struct ForecastInput {
    pub id: i64,
    /// Linked, still upcoming today.
    pub auditions: Vec<Audition>,
    pub conf: f64,
    /// Piece difficulty 1..5.
    pub diff: i64,
    /// Last practiced date, "" when never practiced.
    pub last: String,
}

/// Scores every candidate piece on arbitrary future days from a
/// snapshot of today's data: if nothing changes (no new sessions,
/// same confidences), only the calendar moves.
pub struct PlanForecaster {
    pub coeffs: Coeffs,
    pub inputs: Vec<ForecastInput>,
    pub lang: String,
}

impl App {
    pub fn new_plan_forecaster(&self, today: &str) -> DbResult<PlanForecaster> {
        let coeffs = self.get_coeffs()?;
        let pieces = self.list_pieces(0, "", "")?;
        let mut f = PlanForecaster {
            coeffs,
            inputs: Vec::new(),
            lang: "en".to_string(),
        };
        for p in &pieces {
            let (upcoming, _, _) = upcoming_auditions(p, today)?;
            if upcoming.is_empty() {
                continue;
            }
            let (mut conf, rated) = self.latest_confidence(p.id)?;
            if !rated {
                conf = 2.5;
            }
            let last = self.last_practice_date(p.id)?;
            f.inputs.push(ForecastInput {
                id: p.id,
                auditions: upcoming,
                conf,
                diff: p.difficulty,
                last,
            });
        }
        Ok(f)
    }
}

impl PlanForecaster {
    /// The piece's plan score on an arbitrary day with the same
    /// rules the plan applies today. None when no audition of the
    /// piece is still upcoming on that day.
    pub fn score_on(&self, input: &ForecastInput, day: &str) -> DbResult<Option<ScoreBreakdown>> {
        let mut weights = Vec::new();
        let mut days: i64 = -1;
        for c in &input.auditions {
            if c.date.as_str() < day {
                continue;
            }
            weights.push(c.weight);
            let d = days_between(day, &c.date)?;
            if days < 0 || d < days {
                days = d;
            }
        }
        if weights.is_empty() {
            return Ok(None);
        }
        let mut since = 30;
        if !input.last.is_empty() {
            let n = days_between(&input.last, day)?;
            since = n.max(0);
        }
        Ok(Some(compute_score(
            &ScoreInput {
                weights,
                days,
                confidence: input.conf,
                since_days: since,
                difficulty: input.diff,
            },
            self.coeffs,
        )))
    }

    /// The first day after today on which the piece would rank in
    /// the plan's top 8 if nothing changed, with its score that day
    /// and a short reason. The date is "" when it never makes it
    /// before its last upcoming audition.
    pub fn entry_date(&self, target_id: i64, today: &str) -> DbResult<(String, f64, String)> {
        let Some(target) = self.inputs.iter().find(|i| i.id == target_id) else {
            return Ok((String::new(), 0.0, String::new()));
        };
        let last = target
            .auditions
            .iter()
            .map(|c| c.date.as_str())
            .max()
            .unwrap_or("")
            .to_string();
        let day = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?;
        let mut d = day + chrono::Duration::days(1);
        loop {
            let ds = d.format("%Y-%m-%d").to_string();
            if ds > last {
                break;
            }
            let (rank, t_score, ok) = self.entry_rank(&ds, target_id)?;
            if !ok {
                break;
            }
            if rank > 0 && rank <= 8 {
                let reason = self.entry_reason(target, today, &ds)?;
                return Ok((ds, t_score, reason));
            }
            d += chrono::Duration::days(1);
        }
        Ok((String::new(), 0.0, String::new()))
    }

    /// Score every input on one day and report the rank of the
    /// target and its score.
    fn entry_rank(&self, ds: &str, target_id: i64) -> DbResult<(i64, f64, bool)> {
        let mut ss: Vec<(i64, ScoreBreakdown)> = Vec::new();
        let (mut t_score, mut ok) = (0.0, false);
        for input in &self.inputs {
            if let Some(br) = self.score_on(input, ds)? {
                if input.id == target_id {
                    t_score = br.score;
                    ok = true;
                }
                ss.push((input.id, br));
            }
        }
        if !ok {
            return Ok((0, 0.0, false));
        }
        ss.sort_by(|a, b| {
            b.1.score
                .partial_cmp(&a.1.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    b.1.base
                        .partial_cmp(&a.1.base)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| a.0.cmp(&b.0))
        });
        let mut rank = 0;
        for (i, s) in ss.iter().enumerate() {
            if s.0 == target_id {
                rank = i as i64 + 1;
            }
        }
        Ok((rank, t_score, true))
    }

    /// Explain what pushes the piece into the top 8 on its entry
    /// day: a rival audition held the day before, or its own urgency.
    fn entry_reason(
        &self,
        target: &ForecastInput,
        today: &str,
        entry_day: &str,
    ) -> DbResult<String> {
        let d = chrono::NaiveDate::parse_from_str(entry_day, "%Y-%m-%d").map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?;
        let prev_day = (d - chrono::Duration::days(1))
            .format("%Y-%m-%d")
            .to_string();
        let own: HashSet<i64> = target.auditions.iter().map(|c| c.id).collect();
        for input in &self.inputs {
            for c in &input.auditions {
                if c.date == prev_day && !own.contains(&c.id) {
                    return Ok(tr(
                        &self.lang,
                        "forecast.reason_after",
                        &[FmtArg::Str(c.name.clone())],
                    ));
                }
            }
        }
        let br_today = self.score_on(target, today)?;
        let br_entry = self.score_on(target, entry_day)?;
        if let (Some(t), Some(e)) = (br_today, br_entry)
            && e.urgency > t.urgency
        {
            let (mut nearest_name, mut nearest_date) = (String::new(), String::new());
            for c in &target.auditions {
                if c.date.as_str() >= entry_day
                    && (nearest_date.is_empty() || c.date < nearest_date)
                {
                    nearest_date = c.date.clone();
                    nearest_name = c.name.clone();
                }
            }
            return Ok(tr(
                &self.lang,
                "forecast.reason_urgency",
                &[FmtArg::Str(nearest_name)],
            ));
        }
        Ok(tr(&self.lang, "forecast.reason_threshold", &[]))
    }
}

/// The buffer kept before the plan drops a piece for lack of time:
/// the student may be halfway through a piece she has not logged
/// yet, so the plan must overrun by more than this before anything
/// is stamped as skipped.
pub const AUTO_SKIP_GRACE_MIN: i64 = 30;

/// The wall clock the availability windows are written in: the
/// local time of the person studying (Europe/Rome).
pub fn now_min_rome() -> i64 {
    use chrono::Timelike;
    let now = chrono::Utc::now().with_timezone(&chrono_tz::Europe::Rome);
    (now.hour() * 60 + now.minute()) as i64
}

/// Sum the free availability still usable from now: a window that
/// has not started counts in full, one in progress counts to its
/// end, an ended one counts nothing. Minutes already logged do not
/// consume it: they are in the past, and their pieces have already
/// left the plan as practiced.
pub fn remaining_today(avail: &[Availability], now_min: i64) -> i64 {
    let mut rem = 0;
    for v in avail {
        if v.kind == "busy" || v.end_min <= now_min {
            continue;
        }
        let start = v.start_min.max(now_min);
        rem += v.end_min - start;
    }
    rem
}

impl App {
    /// Drop the plan pieces that no longer fit today's remaining
    /// time, least urgent first: unpracticed pieces whose summed
    /// suggested minutes exceed what is left, plus the grace
    /// buffer, leave the plan with an 'auto-skipped' trace in the
    /// diary. Unlike a manual skip, the marker never excludes the
    /// piece: add time later in the day and it is back.
    pub fn auto_skip_overflow(
        &self,
        mut items: Vec<PlanItem>,
        remaining: i64,
        grace: i64,
        today: &str,
    ) -> DbResult<Vec<PlanItem>> {
        let mut sum: i64 = items
            .iter()
            .filter(|it| !it.practiced)
            .map(|it| it.minutes)
            .sum();
        while sum > remaining + grace {
            let Some(victim) = items.iter().rposition(|it| !it.practiced) else {
                break;
            };
            // A pool victim drops every member: the slot is one
            // card, so a later build must not resurrect it with
            // the members that are left.
            let mut victim_ids = vec![items[victim].piece.id];
            for m in &items[victim].pool {
                if !victim_ids.contains(&m.id) {
                    victim_ids.push(m.id);
                }
            }
            for pid in victim_ids {
                let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
                db.execute(
                    "INSERT INTO sessions(date, piece_id, minutes, confidence, note)
					SELECT ?,?,0,0,'auto-skipped'
					WHERE NOT EXISTS (SELECT 1 FROM sessions
						WHERE date=? AND piece_id=? AND note='auto-skipped')",
                    params![today, pid, today, pid],
                )?;
            }
            eprintln!(
                "event session auto-skipped piece={} date={}",
                items[victim].piece.id, today
            );
            sum -= items[victim].minutes;
            items.remove(victim);
        }
        Ok(items)
    }

    /// Build today's plan when the baseline is complete and the
    /// day has a budget: size it on the time still usable, drop
    /// what overflows, and mark the day as budget-less otherwise.
    pub fn fill_today_plan(
        &self,
        data: &mut TodayData,
        avail: &[Availability],
        today: &str,
    ) -> DbResult<()> {
        if data.baseline.is_empty() && data.has_availability && data.budget > 0 {
            let mut items = self.build_plan(today)?;
            let scores: Vec<f64> = items.iter().map(|it| it.score).collect();
            // The plan is sized on the availability still usable
            // from now, not on the whole day budget: minutes
            // already logged belong to the past and must not eat a
            // window that has not even started. When no window
            // time is left today the plan is still shown, sized on
            // the day budget, but nothing is dropped: there is no
            // time left to run out of.
            let remaining = remaining_today(avail, now_min_rome());
            let alloc_budget = if remaining <= 0 {
                data.budget
            } else {
                remaining
            };
            let mins = allocate_minutes(&scores, alloc_budget, 8);
            items.truncate(mins.len());
            for (i, item) in items.iter_mut().enumerate() {
                item.minutes = mins[i];
            }
            if remaining > 0 {
                items = self.auto_skip_overflow(items, remaining, AUTO_SKIP_GRACE_MIN, today)?;
            }
            for it in &items {
                if it.practiced {
                    data.done_count += 1;
                } else {
                    data.open_count += 1;
                }
            }
            data.items = items;
        } else if data.has_availability {
            data.no_budget = true;
        }
        Ok(())
    }

    /// Stamp preparation levels on the plan pieces and the
    /// baseline pieces of the home page, and mirror the levels
    /// onto the audition chips of the plan items.
    pub fn stamp_today_levels(&self, data: &mut TodayData) -> DbResult<()> {
        let mut tmp: Vec<Piece> = Vec::new();
        for it in &data.items {
            tmp.push(it.piece.clone());
        }
        for it in &data.ranked {
            tmp.push(it.piece.clone());
        }
        for e in &data.extra_done {
            tmp.push(e.p.clone());
        }
        tmp.extend(data.baseline.iter().cloned());
        self.stamp_prep_levels(&mut tmp)?;
        let mut k = 0;
        for i in 0..data.items.len() {
            let stamped = tmp[k].clone();
            k += 1;
            data.items[i].piece = stamped.clone();
            for ui in 0..data.items[i].upcoming.len() {
                for c in &stamped.auditions {
                    if c.id == data.items[i].upcoming[ui].id {
                        data.items[i].upcoming[ui].level = c.level;
                        data.items[i].upcoming[ui].prep = c.prep;
                    }
                }
            }
        }
        for i in 0..data.ranked.len() {
            let stamped = tmp[k].clone();
            k += 1;
            data.ranked[i].piece = stamped.clone();
            for ui in 0..data.ranked[i].upcoming.len() {
                for c in &stamped.auditions {
                    if c.id == data.ranked[i].upcoming[ui].id {
                        data.ranked[i].upcoming[ui].level = c.level;
                        data.ranked[i].upcoming[ui].prep = c.prep;
                    }
                }
            }
        }
        for i in 0..data.extra_done.len() {
            data.extra_done[i].p = tmp[k].clone();
            k += 1;
        }
        for i in 0..data.baseline.len() {
            data.baseline[i] = tmp[k].clone();
            k += 1;
        }
        // Pool members carry their own levels: stamp them by id
        // and write them back onto their pool cards.
        let mut members: Vec<Piece> = Vec::new();
        for it in &data.items {
            members.extend(it.pool.iter().cloned());
        }
        for it in &data.ranked {
            members.extend(it.pool.iter().cloned());
        }
        if !members.is_empty() {
            self.stamp_prep_levels(&mut members)?;
            for it in data.items.iter_mut().chain(data.ranked.iter_mut()) {
                for m in &mut it.pool {
                    if let Some(stamped) = members.iter().find(|s| s.id == m.id) {
                        *m = stamped.clone();
                    }
                }
                let preps: Vec<f64> = it.pool.iter().map(|m| m.prep).collect();
                it.leader = crate::prepmap::cluster_leader_index(&preps)
                    .map(|index| it.pool[index].clone());
                it.hidden = if it.leader.is_some() {
                    it.pool.len() as i64 - 1
                } else {
                    0
                };
            }
        }
        Ok(())
    }

    /// Append the pieces practiced today outside the plan to the
    /// completions of the home page. Returns the pieces by ID for
    /// the sections that follow.
    pub fn today_extra_done(
        &self,
        data: &mut TodayData,
        pieces: &[Piece],
        today: &str,
    ) -> DbResult<HashMap<i64, Piece>> {
        // Pool cards stand for every member: a member practiced
        // outside the plan must not double as an extra done card.
        let mut in_plan: HashSet<i64> = data.items.iter().map(|it| it.piece.id).collect();
        for it in &data.items {
            for m in &it.pool {
                in_plan.insert(m.id);
            }
        }
        let by_id: HashMap<i64, Piece> = pieces.iter().map(|p| (p.id, p.clone())).collect();
        let rows = {
            let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
            let mut stmt = db.prepare(
                "SELECT piece_id, COALESCE(SUM(minutes), 0)
				FROM sessions WHERE date = ? AND minutes > 0
				GROUP BY piece_id ORDER BY piece_id",
            )?;

            stmt.query_map(params![today], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
            })?
            .collect::<DbResult<Vec<_>>>()?
        };
        for (pid, mins) in rows {
            if in_plan.contains(&pid) {
                continue;
            }
            let Some(p) = by_id.get(&pid) else { continue };
            data.extra_done.push(DoneEntry {
                p: p.clone(),
                logged: mins,
            });
            data.done_count += 1;
        }
        Ok(by_id)
    }

    /// Today's skip markers by piece: true for plan-generated auto
    /// skips, false for explicit ones. An explicit skip wins over
    /// the plan's marker for the same piece.
    pub fn skip_markers_today(&self, today: &str) -> DbResult<HashMap<i64, bool>> {
        let rows = {
            let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
            let mut stmt = db.prepare(
                "SELECT piece_id, note FROM sessions
				WHERE date = ? AND note IN ('skipped', 'postponed', 'auto-skipped')",
            )?;

            stmt.query_map(params![today], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<DbResult<Vec<_>>>()?
        };
        let mut auto: HashMap<i64, bool> = HashMap::new();
        for (pid, note) in rows {
            if note == crate::db::NOTE_AUTO_SKIPPED {
                auto.entry(pid).or_insert(true);
            } else {
                auto.insert(pid, false);
            }
        }
        Ok(auto)
    }

    /// Fill the skipped section of the home page: explicit skips
    /// from the plan cards and pieces the plan itself dropped when
    /// time ran out, minus anything already shown today.
    pub fn today_skipped(
        &self,
        data: &mut TodayData,
        by_id: &HashMap<i64, Piece>,
        today: &str,
    ) -> DbResult<()> {
        let mut shown: HashSet<i64> = HashSet::new();
        for it in &data.items {
            shown.insert(it.piece.id);
        }
        for e in &data.extra_done {
            shown.insert(e.p.id);
        }
        let auto = self.skip_markers_today(today)?;
        for (pid, is_auto) in &auto {
            if shown.contains(pid) {
                continue;
            }
            let Some(p) = by_id.get(pid) else { continue };
            data.skipped.push(SkippedEntry {
                p: p.clone(),
                auto: *is_auto,
            });
        }
        sort_skipped(&mut data.skipped);
        if !data.skipped.is_empty() {
            let mut tmp: Vec<Piece> = data.skipped.iter().map(|e| e.p.clone()).collect();
            self.stamp_prep_levels(&mut tmp)?;
            for (i, e) in data.skipped.iter_mut().enumerate() {
                e.p = tmp[i].clone();
            }
        }
        Ok(())
    }
}

/// One mutually exclusive pool of the daily plan: the audition
/// that asks the choice, and the pool-only members that form
/// its single plan card.
pub struct PoolPlan {
    pub key: (i64, String),
    pub audition: Audition,
    pub members: Vec<Piece>,
}

/// Order skipped entries: explicit skips first, then by composer
/// and work.
pub fn sort_skipped(entries: &mut [SkippedEntry]) {
    entries.sort_by(|a, b| {
        a.auto
            .cmp(&b.auto)
            .then_with(|| a.p.composer.cmp(&b.p.composer))
            .then_with(|| a.p.work.cmp(&b.p.work))
    });
}

/// Split the active pieces into the ones that carry a confidence
/// rating and the ones still waiting for one. Only pieces with at
/// least one enrolled, future-dated audition link belong to the
/// baseline, and a piece whose every enrolled link sits inside a
/// valued choice cluster needs no first assessment of its own:
/// the cluster already carries a valuation from another member.
/// A link without a cluster never sits inside a valued cluster,
/// so a piece with any unclustered enrolled link keeps its card.
/// The counts keep the invariant that total minus done equals
/// the cards shown.
pub fn fill_baseline(data: &mut TodayData, pieces: &[Piece], valued: &HashSet<i64>) {
    let today = today_str();
    let mut valued_clusters: HashSet<(i64, String)> = HashSet::new();
    for p in pieces {
        if !valued.contains(&p.id) {
            continue;
        }
        for c in &p.auditions {
            if c.enrolled
                && c.date >= today
                && let Some(cluster) = &c.cluster
            {
                valued_clusters.insert((c.id, cluster.clone()));
            }
        }
    }
    for p in pieces {
        if !p.has_active {
            continue;
        }
        let enrolled: Vec<&Audition> = p
            .auditions
            .iter()
            .filter(|c| c.enrolled && c.date >= today)
            .collect();
        if enrolled.is_empty() {
            continue;
        }
        let covered = enrolled.iter().all(|c| match &c.cluster {
            Some(cluster) => valued_clusters.contains(&(c.id, cluster.clone())),
            None => false,
        });
        if covered {
            continue;
        }
        data.baseline_total += 1;
        if valued.contains(&p.id) {
            data.baseline_done += 1;
        } else {
            data.baseline.push(p.clone());
        }
    }
}

// ---------- HTTP handlers: today, availability, sessions ----------

pub async fn handle_today(State(app): State<Shared>, headers: HeaderMap) -> Response {
    today_response(&app, &headers, false).await
}

/// Assemble the today view data: plan, strip, baseline,
/// availability, done and skipped cards, readiness.
pub fn today_data(app: &App, lang: &str) -> OpResult<TodayData> {
    let today = today_str();
    let avail = match app.availability_for(&today) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let mut data = TodayData {
        title: tr(lang, "nav.today", &[]),
        nav: "today".to_string(),
        date: today.clone(),
        has_availability: !avail.is_empty(),
        ..Default::default()
    };
    for v in &avail {
        if v.kind == "busy" {
            data.busy.push(v.clone());
        } else {
            data.free.push(v.clone());
            data.budget += v.end_min - v.start_min;
        }
    }
    let logged = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.query_row(
            "SELECT COALESCE(SUM(minutes), 0) FROM sessions WHERE date=?",
            params![today],
            |row| row.get::<_, i64>(0),
        )
    };
    match logged {
        Ok(v) => data.logged = v,
        Err(e) => return Err(OpError::internal(&e)),
    }
    if data.budget > 0 {
        data.logged_pct = data.logged * 100 / data.budget;
        data.budget_pct = data.logged_pct.min(100);
    }
    let pieces = match app.list_pieces(0, "", "") {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let valued = match app.valued_piece_ids() {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    fill_baseline(&mut data, &pieces, &valued);
    if let Err(e) = app.fill_today_plan(&mut data, &avail, &today) {
        return Err(OpError::internal(&e));
    }
    // The strip ranks every scored item, whether or not the
    // plan itself renders: it needs neither the baseline nor
    // the availability nor the budget.
    match app.build_plan(&today) {
        Ok(ranked) => data.ranked = ranked,
        Err(e) => return Err(OpError::internal(&e)),
    }
    // The manual log list shows only pieces that belong to at least one
    // enrolled audition; the session handler still accepts any piece.
    let mut log_pieces = Vec::new();
    for p in &pieces {
        match upcoming_auditions(p, &today) {
            Ok((upcoming, _, _)) if !upcoming.is_empty() => log_pieces.push(p.clone()),
            Ok(_) => {}
            Err(e) => return Err(OpError::internal(&e)),
        }
    }
    data.pieces = log_pieces;
    // Extra done cards are stamped below together with the plan
    // items, so they must exist before the levels are stamped.
    let by_id = match app.today_extra_done(&mut data, &pieces, &today) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    if let Err(e) = app.stamp_today_levels(&mut data) {
        return Err(OpError::internal(&e));
    }
    if let Err(e) = app.today_skipped(&mut data, &by_id, &today) {
        return Err(OpError::internal(&e));
    }
    data.plan_total = (data.items.len() + data.extra_done.len()) as i64;
    match app.audition_readiness(&today, &pieces, lang) {
        Ok(rows) => data.readiness = rows,
        Err(e) => return Err(OpError::internal(&e)),
    }
    {
        let mut seg_map = serde_json::Map::new();
        for p in &pieces {
            match app.segments_for_piece(p.id) {
                Ok(segs) if !segs.is_empty() => {
                    let list: Vec<serde_json::Value> = segs
                        .iter()
                        .map(|s| serde_json::json!({"id": s.id, "label": s.label}))
                        .collect();
                    seg_map.insert(p.id.to_string(), serde_json::Value::Array(list));
                }
                Ok(_) => {}
                Err(e) => return Err(OpError::internal(&e)),
            }
        }
        data.segments_json = serde_json::Value::Object(seg_map).to_string();
    }
    Ok(data)
}

/// The today page, or its content fragment for htmx.
pub async fn today_response(app: &App, headers: &HeaderMap, fragment: bool) -> Response {
    match today_data(app, &req_lang(headers)) {
        Ok(data) => {
            if fragment {
                render(headers, "today_content.html", &data)
            } else {
                render(headers, "today.html", &data)
            }
        }
        Err(e) => e.into_html(headers),
    }
}

/// After a today action: the fragment for htmx, the
/// redirect home for a plain post.
pub async fn today_action(app: &App, headers: &HeaderMap) -> Response {
    if is_hx(headers) {
        today_response(app, headers, true).await
    } else {
        see_other("/")
    }
}

/// Add one free availability window. An empty date means
/// today; the times must parse and end after they start.
pub fn add_availability(
    app: &App,
    lang: &str,
    date: &str,
    start: &str,
    end: &str,
    label: &str,
) -> OpResult<Availability> {
    let date = if date.is_empty() {
        today_str()
    } else {
        date.to_string()
    };
    let (Some(start_min), Some(end_min)) = (parse_hhmm(start), parse_hhmm(end)) else {
        return Err(OpError::bad_request(
            lang,
            "time_invalid",
            "err.time_invalid",
        ));
    };
    if end_min <= start_min {
        return Err(OpError::bad_request(
            lang,
            "time_invalid",
            "err.time_invalid",
        ));
    }
    let id = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO availability(date, start_min, end_min, label, kind)
			VALUES(?,?,?,?,'free')",
            params![date, start_min, end_min, label],
        )?;
        db.last_insert_rowid()
    };
    eprintln!("event availability added date={date} start={start_min} end={end_min}");
    Ok(Availability {
        id,
        date,
        start_min,
        end_min,
        label: label.to_string(),
        kind: "free".to_string(),
    })
}

pub async fn handle_add_availability(
    State(app): State<Shared>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    match add_availability(
        &app,
        &req_lang(&headers),
        form.get("date"),
        form.get("start"),
        form.get("end"),
        form.get("label"),
    ) {
        Ok(_) => today_action(&app, &headers).await,
        Err(e) => e.into_html(&headers),
    }
}

/// Delete one availability window; true when a row went.
pub fn delete_availability(app: &App, id: i64) -> OpResult<bool> {
    if id <= 0 {
        return Ok(false);
    }
    let changed = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute("DELETE FROM availability WHERE id=?", params![id])?
    };
    if changed > 0 {
        eprintln!("event availability deleted id={id}");
    }
    Ok(changed > 0)
}

pub async fn handle_del_availability(
    State(app): State<Shared>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    match delete_availability(&app, form.int("id", 0)) {
        Ok(_) => today_action(&app, &headers).await,
        Err(e) => e.into_html(&headers),
    }
}

/// One session log request, the shape both interfaces send.
pub struct SessionInput {
    pub piece_id: i64,
    pub minutes: i64,
    pub confidence: i64,
    /// Empty means today; a malformed or future date is invalid.
    pub date: String,
    pub note: String,
    pub bpm: Option<i64>,
    pub segment_id: Option<i64>,
}

/// Log one study session. A named segment counts only when
/// it belongs to the piece; a BPM outside 1..=400 is dropped;
/// logging real minutes clears any skip marker of that day.
pub fn log_session(app: &App, lang: &str, input: &SessionInput) -> OpResult<Session> {
    let (piece_id, minutes, conf) = (input.piece_id, input.minutes, input.confidence);
    if piece_id <= 0 || minutes < 0 || !(1..=5).contains(&conf) {
        return Err(OpError::bad_request(
            lang,
            "session_invalid",
            "err.session_invalid",
        ));
    }
    let today = today_str();
    let date = match input.date.trim() {
        "" => today.clone(),
        raw => match chrono::NaiveDate::parse_from_str(raw, "%Y-%m-%d") {
            Ok(parsed) => {
                let iso = parsed.format("%Y-%m-%d").to_string();
                if iso > today {
                    return Err(OpError::bad_request(
                        lang,
                        "session_invalid",
                        "err.session_invalid",
                    ));
                }
                iso
            }
            Err(_) => {
                return Err(OpError::bad_request(
                    lang,
                    "session_invalid",
                    "err.session_invalid",
                ));
            }
        },
    };
    let bpm = input.bpm.filter(|b| *b > 0 && *b <= 400);
    let segment_id = match input.segment_id {
        Some(raw) if raw > 0 => match app.segments_for_piece(piece_id) {
            Ok(segs) if segs.iter().any(|seg| seg.id == raw) => Some(raw),
            _ => None,
        },
        _ => None,
    };
    let saved_id = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO sessions(date, piece_id, minutes, confidence, note, bpm, segment_id)
			VALUES(?,?,?,?,?,?,?)",
            params![date, piece_id, minutes, conf, input.note, bpm, segment_id],
        )?;
        db.last_insert_rowid()
    };
    // A piece that was practiced after all is not skipped: logging
    // real minutes on it clears any skip marker it carries that day.
    if minutes > 0 {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "DELETE FROM sessions
				WHERE date=? AND piece_id=? AND id<>? AND note IN ('skipped','postponed','auto-skipped')",
            params![date, piece_id, saved_id],
        )?;
    }
    eprintln!(
        "event session saved piece={piece_id} date={date} minutes={minutes} confidence={conf}"
    );
    Ok(Session {
        id: saved_id,
        date,
        piece_id,
        minutes,
        confidence: conf,
        note: input.note.clone(),
        bpm,
        segment_id,
    })
}

pub async fn handle_session(State(app): State<Shared>, req: axum::extract::Request) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let bpm_raw = form.get("bpm").trim();
    let input = SessionInput {
        piece_id: form.int("piece_id", 0),
        minutes: form.int("minutes", 0),
        confidence: form.int("confidence", 0),
        date: form.get("date").to_string(),
        note: form.get("note").to_string(),
        bpm: if bpm_raw.is_empty() {
            None
        } else {
            bpm_raw.parse::<i64>().ok()
        },
        segment_id: {
            let raw = form.int("segment_id", 0);
            if raw > 0 { Some(raw) } else { None }
        },
    };
    match log_session(&app, &req_lang(&headers), &input) {
        Ok(_) => today_action(&app, &headers).await,
        Err(e) => e.into_html(&headers),
    }
}

/// Mark one piece with a zero-minute note session for today,
/// the skip marker shape.
pub fn mark_session(app: &App, lang: &str, piece_id: i64, note: &str) -> OpResult<Session> {
    if piece_id <= 0 {
        return Err(OpError::bad_request(
            lang,
            "piece_invalid",
            "err.piece_invalid",
        ));
    }
    let today = today_str();
    let id = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO sessions(date, piece_id, minutes, confidence, note)
			VALUES(?,?,0,0,?)",
            params![today, piece_id, note],
        )?;
        db.last_insert_rowid()
    };
    eprintln!("event session marked piece={piece_id} date={today} note={note}");
    Ok(Session {
        id,
        date: today,
        piece_id,
        minutes: 0,
        confidence: 0,
        note: note.to_string(),
        bpm: None,
        segment_id: None,
    })
}

pub async fn handle_skip_session(
    State(app): State<Shared>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    match mark_session(
        &app,
        &req_lang(&headers),
        form.int("piece_id", 0),
        "skipped",
    ) {
        Ok(_) => today_action(&app, &headers).await,
        Err(e) => e.into_html(&headers),
    }
}

// ---------- pieces ----------

#[derive(Debug, Default, Serialize)]
pub struct PiecesData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Pieces")]
    pub pieces: Vec<Piece>,
    #[serde(rename = "Auditions")]
    pub auditions: Vec<Audition>,
    #[serde(rename = "FilterAudition")]
    pub filter_audition: i64,
    #[serde(rename = "FilterKind")]
    pub filter_kind: String,
    #[serde(rename = "Search")]
    pub search: String,
    /// Raw query of the current list view, for return redirects.
    #[serde(rename = "Query")]
    pub query: String,
    #[serde(rename = "Total")]
    pub total: i64,
    #[serde(rename = "Page")]
    pub page: i64,
    #[serde(rename = "Pages")]
    pub pages: i64,
    #[serde(rename = "PageLinks")]
    pub page_links: Vec<PageLink>,
    #[serde(rename = "PrevHref")]
    pub prev_href: String,
    #[serde(rename = "NextHref")]
    pub next_href: String,
}

#[derive(Debug, Default, Serialize)]
pub struct PageLink {
    #[serde(rename = "Num")]
    pub num: i64,
    #[serde(rename = "Href")]
    pub href: String,
    #[serde(rename = "Current")]
    pub current: bool,
}

/// Pieces per page on the pieces list.
pub const PIECES_PER_PAGE: i64 = 24;

/// Percent-encode one query value.
fn query_escape(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The pieces list address for one page, filters preserved.
fn pieces_page_href(search: &str, audition_id: i64, kind: &str, page: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !search.is_empty() {
        parts.push(format!("q={}", query_escape(search)));
    }
    if audition_id != 0 {
        parts.push(format!("audition={audition_id}"));
    }
    if !kind.is_empty() {
        parts.push(format!("kind={}", query_escape(kind)));
    }
    if page > 1 {
        parts.push(format!("page={page}"));
    }
    if parts.is_empty() {
        "/pieces".to_string()
    } else {
        format!("/pieces?{}", parts.join("&"))
    }
}

/// Clamp a requested page into the range the total allows.
fn clamp_page(requested: i64, total: i64, per_page: i64) -> (i64, i64) {
    let pages = ((total + per_page - 1) / per_page).max(1);
    (requested.clamp(1, pages), pages)
}

/// Assemble the pieces list view data for one filter set.
pub fn pieces_data(
    app: &App,
    lang: &str,
    audition_id: i64,
    kind: String,
    search: String,
    page_req: i64,
    query_raw: String,
) -> OpResult<PiecesData> {
    let mut pieces = match app.list_pieces(audition_id, &kind, &search) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let total = pieces.len() as i64;
    let (page, pages) = clamp_page(page_req, total, PIECES_PER_PAGE);
    let start = ((page - 1) * PIECES_PER_PAGE) as usize;
    let end = (start + PIECES_PER_PAGE as usize).min(pieces.len());
    let mut pieces: Vec<Piece> = pieces.drain(start..end).collect();
    if let Err(e) = app.stamp_prep_levels(&mut pieces) {
        return Err(OpError::internal(&e));
    }
    let page_links: Vec<PageLink> = (1..=pages)
        .map(|num| PageLink {
            num,
            href: pieces_page_href(&search, audition_id, &kind, num),
            current: num == page,
        })
        .collect();
    let prev_href = if page > 1 {
        pieces_page_href(&search, audition_id, &kind, page - 1)
    } else {
        String::new()
    };
    let next_href = if page < pages {
        pieces_page_href(&search, audition_id, &kind, page + 1)
    } else {
        String::new()
    };
    let auditions = match app.list_auditions(&today_str()) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    Ok(PiecesData {
        title: tr(lang, "nav.pieces", &[]),
        nav: "pieces".to_string(),
        pieces,
        auditions,
        filter_audition: audition_id,
        filter_kind: kind,
        search,
        query: query_raw,
        total,
        page,
        pages,
        page_links,
        prev_href,
        next_href,
    })
}

pub async fn handle_pieces(
    State(app): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    uri: axum::http::Uri,
) -> Response {
    let form = FormData::query_only(uri.query().unwrap_or(""));
    let data = pieces_data(
        &app,
        &req_lang(&headers),
        form.int("audition", 0),
        query.get("kind").cloned().unwrap_or_default(),
        query.get("q").cloned().unwrap_or_default(),
        form.int("page", 1),
        uri.query().unwrap_or("").to_string(),
    );
    match data {
        Ok(data) => {
            let template = if is_hx(&headers) {
                "pieces_list.html"
            } else {
                "pieces.html"
            };
            render(&headers, template, &data)
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Record a baseline declaration as a zero-minute session carrying
/// only its confidence (0 = never touched, 1..5 = usual scale).
/// Zero-minute sessions steer confidence and preparation but never
/// count as studied.
/// The baseline state after one declaration: the piece, the
/// clamped confidence, and the baseline progress counts.
pub struct BaselineOutcome {
    pub piece: Piece,
    pub confidence: i64,
    pub done: i64,
    pub total: i64,
    pub remaining: i64,
}

/// Record a baseline declaration as a zero-minute session
/// carrying only its confidence, clamped to 0..=5.
pub fn set_baseline(
    app: &App,
    lang: &str,
    raw_id: &str,
    confidence: i64,
) -> OpResult<BaselineOutcome> {
    let p = app.piece_or_err(lang, raw_id)?;
    let conf = confidence.clamp(0, 5);
    let today = today_str();
    {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO sessions(date, piece_id, minutes, confidence, note)
			VALUES(?,?,0,?,'baseline')",
            params![today, p.id, conf],
        )?;
    }
    eprintln!("event piece baseline id={} confidence={conf}", p.id);
    let pieces = app.list_pieces(0, "", "")?;
    let valued = app.valued_piece_ids()?;
    let mut data = TodayData::default();
    fill_baseline(&mut data, &pieces, &valued);
    Ok(BaselineOutcome {
        piece: p,
        confidence: conf,
        done: data.baseline_done,
        total: data.baseline_total,
        remaining: data.baseline.len() as i64,
    })
}

pub async fn handle_set_baseline(
    State(app): State<Shared>,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    // The piece resolves before the body is read, as before:
    // an unknown piece answers 404 whatever the body holds.
    let lang = req_lang(req.headers());
    if let Err(e) = app.piece_or_err(&lang, &id) {
        return e.into_html(req.headers());
    }
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    match set_baseline(&app, &req_lang(&headers), &id, form.int("confidence", 0)) {
        Ok(outcome) => {
            if !is_hx(&headers) {
                return see_other("/");
            }
            // The saved card swaps in place and the
            // progress count rides out of band. The last
            // declaration swaps the whole today region,
            // so the plan appears with no reload.
            if outcome.remaining == 0 {
                let mut resp = today_response(&app, &headers, true).await;
                let h = resp.headers_mut();
                h.insert("hx-retarget", "#main".parse().unwrap());
                h.insert("hx-reswap", "innerMorph".parse().unwrap());
                resp
            } else {
                render(
                    &headers,
                    "baseline_saved.html",
                    serde_json::json!({
                        "Piece": outcome.piece,
                        "Confidence": outcome.confidence,
                        "Done": outcome.done,
                        "Total": outcome.total,
                    }),
                )
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AuditionRow {
    #[serde(flatten)]
    pub audition: Audition,
    #[serde(rename = "Pieces")]
    pub pieces: i64,
    #[serde(rename = "Links")]
    pub links: i64,
}

#[derive(Debug, Default, Serialize)]
pub struct AuditionsData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Upcoming")]
    pub upcoming: Vec<AuditionRow>,
    #[serde(rename = "PastRows")]
    pub past_rows: Vec<AuditionRow>,
    #[serde(rename = "Today")]
    pub today: String,
}

/// Assemble the auditions list view data, upcoming in
/// priority order and past apart.
pub fn auditions_data(app: &App, lang: &str) -> OpResult<AuditionsData> {
    let today = today_str();
    let cs = match app.list_auditions(&today) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let mut rows = Vec::new();
    for c in &cs {
        let counts = {
            let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
            let n: DbResult<i64> = db.query_row(
                "SELECT COUNT(*) FROM piece_audition WHERE audition_id=?",
                params![c.id],
                |row| row.get(0),
            );
            let nl: DbResult<i64> = db.query_row(
                "SELECT COUNT(*) FROM audition_links WHERE audition_id=?",
                params![c.id],
                |row| row.get(0),
            );
            match (n, nl) {
                (Ok(n), Ok(nl)) => Ok((n, nl)),
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        };
        let (n, nl) = match counts {
            Ok(v) => v,
            Err(e) => return Err(OpError::internal(&e)),
        };
        rows.push(AuditionRow {
            pieces: n,
            links: nl,
            audition: c.clone(),
        });
    }
    let (levels, means) = match app.audition_prep_stats() {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    for row in &mut rows {
        row.audition.level = levels.get(&row.audition.id).copied().unwrap_or(0);
        row.audition.prep = means.get(&row.audition.id).copied().unwrap_or(0.0);
    }
    let (mut upcoming, past_rows): (Vec<AuditionRow>, Vec<AuditionRow>) =
        rows.into_iter().partition(|r| !r.audition.past);
    sort_upcoming(&mut upcoming);
    Ok(AuditionsData {
        title: tr(lang, "nav.auditions", &[]),
        nav: "auditions".to_string(),
        upcoming,
        past_rows,
        today,
    })
}

pub async fn handle_auditions(State(app): State<Shared>, headers: HeaderMap) -> Response {
    match auditions_data(&app, &req_lang(&headers)) {
        Ok(data) => {
            let template = if is_hx(&headers) {
                "auditions_content.html"
            } else {
                "auditions.html"
            };
            render(&headers, template, &data)
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Upcoming auditions read in priority order: weight
/// descending, then nearest date first.
fn sort_upcoming(rows: &mut [AuditionRow]) {
    rows.sort_by(|a, b| {
        b.audition
            .weight
            .cmp(&a.audition.weight)
            .then_with(|| a.audition.date.cmp(&b.audition.date))
            .then_with(|| a.audition.id.cmp(&b.audition.id))
    });
}

/// The priority weight for one position in the ordered
/// upcoming list, on the existing 1-5 scale: first place
/// is 5 and each next place steps down by one, floored
/// at 1 from the fifth place on.
fn priority_weight(position: usize, _total: usize) -> i64 {
    (5 - position as i64).clamp(1, 5)
}

/// Persist one upcoming order: derive each weight from
/// its position and store it in the current user enrollment.
/// Only enrolled upcoming auditions carry a priority. Past,
/// unenrolled, and unknown ids are ignored.
pub fn apply_audition_order(app: &App, order: &[i64], today: &str) -> DbResult<()> {
    let upcoming: Vec<i64> = app
        .list_auditions(today)?
        .into_iter()
        .filter(|c| !c.past && c.enrolled)
        .map(|c| c.id)
        .collect();
    let mut ordered: Vec<i64> = Vec::new();
    for id in order {
        if upcoming.contains(id) && !ordered.contains(id) {
            ordered.push(*id);
        }
    }
    for id in &upcoming {
        if !ordered.contains(id) {
            ordered.push(*id);
        }
    }
    let total = ordered.len();
    let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
    for (position, id) in ordered.iter().enumerate() {
        db.execute(
            "UPDATE enrollments SET weight=? WHERE user_id=? AND audition_id=?",
            params![priority_weight(position, total), app.current_user_id, id],
        )?;
    }
    Ok(())
}

/// Reorder the upcoming auditions from the drag list.
pub async fn handle_reorder_auditions(
    State(app): State<Shared>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let order: Vec<i64> = form
        .get("order")
        .split(',')
        .filter_map(|v| v.trim().parse::<i64>().ok())
        .collect();
    if let Err(e) = apply_audition_order(&app, &order, &today_str()) {
        return err500(&e);
    }
    if is_hx(&headers) {
        handle_auditions(State(app), headers).await
    } else {
        see_other("/auditions")
    }
}

/// Set the enrollment of the current user in one audition:
/// enroll inserts the enrollments row, unenroll deletes it.
/// Setting the state it already holds is a no-op success.
pub fn set_enrollment(app: &App, lang: &str, raw_id: &str, enrolled: bool) -> OpResult<Audition> {
    let mut c = app.audition_or_err(lang, raw_id, &today_str())?;
    if c.enrolled != enrolled {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        if enrolled {
            // A fresh database holds no users row; the toggle ensures
            // it before the enrollment insert, which references it.
            db.execute(
                "INSERT OR IGNORE INTO users(id, name) VALUES(?, '')",
                params![app.current_user_id],
            )?;
            db.execute(
                "INSERT INTO enrollments(user_id, audition_id) VALUES(?, ?)",
                params![app.current_user_id, c.id],
            )?;
        } else {
            db.execute(
                "DELETE FROM enrollments WHERE user_id=? AND audition_id=?",
                params![app.current_user_id, c.id],
            )?;
        }
        eprintln!("event enrollment set audition={} enrolled={enrolled}", c.id);
        c.enrolled = enrolled;
        if !enrolled {
            c.weight = 0;
        }
    }
    Ok(c)
}

/// Flip the enrollment of the current user in one audition.
/// The toggle redirects back to the audition detail page.
pub async fn handle_toggle_enrollment(
    State(app): State<Shared>,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, _form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let lang = req_lang(&headers);
    let current = match app.audition_or_err(&lang, &id, &today_str()) {
        Ok(c) => c,
        Err(e) => return e.into_html(&headers),
    };
    match set_enrollment(&app, &lang, &id, !current.enrolled) {
        Ok(c) => {
            if is_hx(&headers) {
                audition_detail_response(&app, &headers, &c.id.to_string(), true).await
            } else {
                see_other(&format!("/auditions/{}", c.id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

#[derive(Debug, Default, Serialize)]
pub struct AuditionDetailData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Audition")]
    pub audition: Audition,
    #[serde(rename = "Past")]
    pub past: bool,
    #[serde(rename = "Links")]
    pub links: Vec<crate::db::AuditionLink>,
    #[serde(rename = "Pieces")]
    pub pieces: Vec<Piece>,
    /// Linked pieces before pool grouping: pool cards count
    /// their members here, not as one card.
    #[serde(rename = "PieceCount")]
    pub piece_count: usize,
    #[serde(rename = "PrepMap")]
    pub prep_map: Vec<crate::prepmap::PrepTile>,
    #[serde(rename = "PrepMapMobile")]
    pub prep_map_mobile: Vec<crate::prepmap::PrepTile>,
    #[serde(rename = "Mocks")]
    pub mocks: Vec<crate::mocks::Mock>,
}

pub async fn handle_audition_detail(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    audition_detail_response(&app, &headers, &id, false).await
}

/// Assemble the audition detail view data.
pub fn audition_detail_data(app: &App, lang: &str, id: &str) -> OpResult<AuditionDetailData> {
    let mut c = app.audition_or_err(lang, id, &today_str())?;
    let links = match app.audition_links(c.id) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let mut pieces = match app.list_pieces(c.id, "", "") {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    if let Err(e) = app.stamp_prep_levels(&mut pieces) {
        return Err(OpError::internal(&e));
    }
    // Pool grouping for the piece list: optional links that
    // share this audition and one named choice collapse into
    // one card, carried by the first member in list order. The
    // count keeps the linked pieces, not the cards.
    let piece_count = pieces.len();
    let audition_id = c.id;
    let mut pool_groups: HashMap<(i64, String), Vec<Piece>> = HashMap::new();
    for p in &pieces {
        if let Some(link) = p
            .auditions
            .iter()
            .find(|link| link.id == audition_id && link.optional)
            && let Some(cluster) = &link.cluster
        {
            pool_groups
                .entry((audition_id, cluster.clone()))
                .or_default()
                .push(p.clone());
        }
    }
    let mut emitted: HashSet<(i64, String)> = HashSet::new();
    let mut grouped: Vec<Piece> = Vec::new();
    for mut p in pieces {
        if let Some(link) = p
            .auditions
            .iter()
            .find(|link| link.id == audition_id && link.optional)
            && let Some(cluster) = &link.cluster
        {
            let key = (audition_id, cluster.clone());
            if pool_groups.get(&key).map(|g| g.len()).unwrap_or(0) >= 2 {
                if emitted.insert(key.clone()) {
                    p.pool = pool_groups[&key].clone();
                    grouped.push(p);
                }
                continue;
            }
        }
        grouped.push(p);
    }
    let pieces = grouped;
    match app.audition_prep_stats() {
        Ok((levels, means)) => {
            c.level = levels.get(&c.id).copied().unwrap_or(0);
            c.prep = means.get(&c.id).copied().unwrap_or(0.0);
        }
        Err(e) => return Err(OpError::internal(&e)),
    }
    let filter: HashSet<i64> = [c.id].into_iter().collect();
    let today = today_str();
    let prep = match app.prep_tiles_for(
        &today,
        PREP_BIAS_DESKTOP,
        crate::prepmap::PrepFilter::Selected(&filter),
        lang,
    ) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let prep_mobile = match app.prep_tiles_for(
        &today,
        crate::prepmap::PREP_BIAS_MOBILE,
        crate::prepmap::PrepFilter::Selected(&filter),
        lang,
    ) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let mut mocks = match app.audition_mocks(c.id) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    crate::mocks::stamp_mock_means(&mut mocks, lang);
    let past = c.past;
    Ok(AuditionDetailData {
        title: c.name.clone(),
        nav: "auditions".to_string(),
        audition: c,
        past,
        links,
        pieces,
        piece_count,
        prep_map: prep,
        prep_map_mobile: prep_mobile,
        mocks,
    })
}

/// The audition detail page, or its content fragment.
pub async fn audition_detail_response(
    app: &App,
    headers: &HeaderMap,
    id: &str,
    fragment: bool,
) -> Response {
    match audition_detail_data(app, &req_lang(headers), id) {
        Ok(data) => {
            let page = if fragment {
                "audition_detail_content.html"
            } else {
                "audition_detail.html"
            };
            render(headers, page, &data)
        }
        Err(e) => e.into_html(headers),
    }
}

// ---------- diary ----------

#[derive(Debug, Clone, Default, Serialize)]
pub struct DayRow {
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
    #[serde(rename = "Pieces")]
    pub pieces: i64,
    /// Rated mocks held that day.
    #[serde(rename = "Mocks")]
    pub mocks: i64,
    /// Localized mean rating of the day mocks.
    #[serde(rename = "MockMean")]
    pub mock_mean: String,
    /// Mean rating of the day mocks, 0 when none rated.
    #[serde(rename = "MockMeanValue")]
    pub mock_mean_value: f64,
}

/// One toggle chip above the preparation map.
#[derive(Debug, Clone, Default, Serialize)]
pub struct AuditionChip {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Past")]
    pub past: bool,
    #[serde(rename = "Selected")]
    pub selected: bool,
    #[serde(rename = "Href")]
    pub href: String,
    /// Mean preparation level 0..4 of the audition.
    #[serde(rename = "Level")]
    pub level: i64,
    /// Mean preparation score 0..1 of the audition.
    #[serde(rename = "Prep")]
    pub prep: f64,
}

/// Read the ?c=1,2 map-filter selection.
pub fn parse_audition_filter(raw: &str) -> HashSet<i64> {
    raw.split(',')
        .filter_map(|part| part.trim().parse::<i64>().ok())
        .filter(|id| *id > 0)
        .collect()
}

/// Render a selection as its /diary URL; an empty selection is
/// the plain all view.
pub fn audition_filter_href(sel: &HashSet<i64>) -> String {
    if sel.is_empty() {
        return "/diary".to_string();
    }
    let mut ids: Vec<i64> = sel.iter().copied().collect();
    ids.sort();
    let parts: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
    format!("/diary?c={}", parts.join(","))
}

/// Days shown on one page of the /diary days list.
pub const DIARY_DAYS_PER_PAGE: i64 = 10;

/// Render a /diary URL for one page of the days list. The
/// selection rides along; page 1 keeps the plain URL of the
/// selection.
pub fn diary_page_href(sel: &HashSet<i64>, page: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !sel.is_empty() {
        let mut ids: Vec<i64> = sel.iter().copied().collect();
        ids.sort();
        let joined: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
        parts.push(format!("c={}", joined.join(",")));
    }
    if page > 1 {
        parts.push(format!("page={page}"));
    }
    if parts.is_empty() {
        "/diary".to_string()
    } else {
        format!("/diary?{}", parts.join("&"))
    }
}

#[derive(Debug, Default, Serialize)]
pub struct DiaryData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Days")]
    pub days: Vec<DayRow>,
    #[serde(rename = "Page")]
    pub page: i64,
    #[serde(rename = "Pages")]
    pub pages: i64,
    #[serde(rename = "HasPager")]
    pub has_pager: bool,
    #[serde(rename = "PrevHref")]
    pub prev_href: String,
    #[serde(rename = "NextHref")]
    pub next_href: String,
    #[serde(rename = "PrepMap")]
    pub prep_map: Vec<crate::prepmap::PrepTile>,
    #[serde(rename = "PrepMapMobile")]
    pub prep_map_mobile: Vec<crate::prepmap::PrepTile>,
    #[serde(rename = "Chips")]
    pub chips: Vec<AuditionChip>,
    #[serde(rename = "TuttiOn")]
    pub tutti_on: bool,
    #[serde(rename = "Filtered")]
    pub filtered: bool,
    #[serde(rename = "Stats")]
    pub stats: crate::stats::DiaryStats,
    /// Raw aggregates behind the statistics charts, for
    /// clients that draw their own charts.
    #[serde(rename = "RawStats")]
    pub raw_stats: crate::stats::RawDiaryStats,
}

/// Assemble the diary view data for one page and one
/// preparation-map audition selection.
pub fn diary_data(app: &App, lang: &str, wanted_page: i64, sel_raw: &str) -> OpResult<DiaryData> {
    let wanted_page = wanted_page.max(1);
    let total_days: i64 = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        match db.query_row(
            "SELECT COUNT(*) FROM (
				SELECT date FROM sessions GROUP BY date HAVING MAX(minutes) > 0
				UNION
				SELECT m.date FROM mocks m
				JOIN mock_items mi ON mi.mock_id = m.id AND mi.confidence > 0
			)",
            [],
            |row| row.get(0),
        ) {
            Ok(v) => v,
            Err(e) => return Err(OpError::internal(&e)),
        }
    };
    let total_pages = ((total_days + DIARY_DAYS_PER_PAGE - 1) / DIARY_DAYS_PER_PAGE).max(1);
    let page = wanted_page.min(total_pages);
    let days = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let prepared = db.prepare(
            "SELECT date, COALESCE(SUM(minutes),0), COALESCE(SUM(pieces),0),
			COALESCE(SUM(mocks),0), COALESCE(SUM(mock_rated),0),
			COALESCE(SUM(mock_conf),0)
			FROM (
				SELECT date, SUM(minutes) AS minutes,
				COUNT(DISTINCT CASE WHEN minutes > 0 THEN piece_id END) AS pieces,
				0 AS mocks, 0 AS mock_rated, 0 AS mock_conf
				FROM sessions GROUP BY date HAVING MAX(minutes) > 0
				UNION ALL
				SELECT m.date, 0, 0, COUNT(DISTINCT m.id), COUNT(mi.id),
				SUM(mi.confidence)
				FROM mocks m
				JOIN mock_items mi ON mi.mock_id = m.id AND mi.confidence > 0
				GROUP BY m.date
			) GROUP BY date ORDER BY date DESC LIMIT ? OFFSET ?",
        );
        match prepared {
            Ok(mut stmt) => match stmt
                .query_map(
                    rusqlite::params![DIARY_DAYS_PER_PAGE, (page - 1) * DIARY_DAYS_PER_PAGE],
                    |row| {
                        let rated: i64 = row.get(4)?;
                        let conf: i64 = row.get(5)?;
                        Ok(DayRow {
                            date: row.get(0)?,
                            minutes: row.get(1)?,
                            pieces: row.get(2)?,
                            mocks: row.get(3)?,
                            mock_mean: if rated > 0 {
                                crate::i18n::decimal(lang, conf as f64 / rated as f64)
                            } else {
                                String::new()
                            },
                            mock_mean_value: if rated > 0 {
                                conf as f64 / rated as f64
                            } else {
                                0.0
                            },
                        })
                    },
                )
                .and_then(|rows| rows.collect::<DbResult<Vec<_>>>())
            {
                Ok(v) => v,
                Err(e) => return Err(OpError::internal(&e)),
            },
            Err(e) => return Err(OpError::internal(&e)),
        }
    };
    let auditions = match app.list_auditions(&today_str()) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let sel = parse_audition_filter(sel_raw);
    let mut valid: HashSet<i64> = HashSet::new();
    for c in &auditions {
        if sel.contains(&c.id) {
            valid.insert(c.id);
        }
    }
    let (chip_levels, chip_means) = match app.audition_prep_stats() {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let mut chips = Vec::new();
    for c in &auditions {
        let mut next = valid.clone();
        if !next.remove(&c.id) {
            next.insert(c.id);
        }
        chips.push(AuditionChip {
            id: c.id,
            name: c.name.clone(),
            past: c.past,
            selected: valid.contains(&c.id),
            href: audition_filter_href(&next),
            level: chip_levels.get(&c.id).copied().unwrap_or(0),
            prep: chip_means.get(&c.id).copied().unwrap_or(0.0),
        });
    }
    // The all view shows upcoming auditions only: pieces of
    // past auditions appear when their chip is selected. The
    // filter feeds the map alone; statistics and days keep
    // their full history.
    let upcoming: HashSet<i64> = auditions.iter().filter(|c| !c.past).map(|c| c.id).collect();
    let filter = if valid.is_empty() {
        crate::prepmap::PrepFilter::Upcoming(&upcoming)
    } else {
        crate::prepmap::PrepFilter::Selected(&valid)
    };
    let today = today_str();
    let prep = match app.prep_tiles_for(&today, PREP_BIAS_DESKTOP, filter, lang) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let prep_mobile =
        match app.prep_tiles_for(&today, crate::prepmap::PREP_BIAS_MOBILE, filter, lang) {
            Ok(v) => v,
            Err(e) => return Err(OpError::internal(&e)),
        };
    let stats = match app.diary_stats(lang) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let prev_href = if page > 1 {
        diary_page_href(&valid, page - 1)
    } else {
        String::new()
    };
    let next_href = if page < total_pages {
        diary_page_href(&valid, page + 1)
    } else {
        String::new()
    };
    let raw_stats = app.raw_diary_stats()?;
    Ok(DiaryData {
        title: tr(lang, "nav.diary", &[]),
        nav: "diary".to_string(),
        days,
        page,
        pages: total_pages,
        has_pager: total_pages > 1,
        prev_href,
        next_href,
        prep_map: prep,
        prep_map_mobile: prep_mobile,
        chips,
        tutti_on: valid.is_empty(),
        filtered: !valid.is_empty(),
        stats,
        raw_stats,
    })
}

pub async fn handle_diary(
    State(app): State<Shared>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let form = FormData::query_only(uri.query().unwrap_or(""));
    let page = form.get("page").parse::<i64>().unwrap_or(1);
    match diary_data(&app, &req_lang(&headers), page, form.get("c")) {
        Ok(data) => render(&headers, "diary.html", &data),
        Err(e) => e.into_html(&headers),
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DayPiece {
    #[serde(rename = "PieceID")]
    pub piece_id: i64,
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Movement")]
    pub movement: String,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
    /// Preparation level 0..4 of the piece.
    #[serde(rename = "Level")]
    pub level: i64,
    /// Preparation score 0..1 of the piece.
    #[serde(rename = "Prep")]
    pub prep: f64,
    #[serde(rename = "Sessions")]
    pub sessions: Vec<Session>,
    /// Segment id to label for this piece, for session lines.
    #[serde(rename = "SegmentLabels")]
    pub segment_labels: HashMap<String, String>,
}

#[derive(Debug, Default, Serialize)]
pub struct DayData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
    /// Pieces with a real session that day (skips excluded).
    #[serde(rename = "Practiced")]
    pub practiced: i64,
    #[serde(rename = "Entries")]
    pub entries: Vec<DayPiece>,
    #[serde(rename = "Skipped")]
    pub skipped: Vec<SkippedEntry>,
    /// Rated mocks held that day.
    #[serde(rename = "Mocks")]
    pub mocks: Vec<DayMock>,
}

/// One mock held on a diary day, linking to its summary.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DayMock {
    #[serde(rename = "AuditionID")]
    pub audition_id: i64,
    #[serde(rename = "MockID")]
    pub mock_id: i64,
    #[serde(rename = "AuditionName")]
    pub audition_name: String,
    #[serde(rename = "RoundName")]
    pub round_name: String,
    #[serde(rename = "Rated")]
    pub rated: i64,
    /// Items that are not skipped.
    #[serde(rename = "Total")]
    pub total: i64,
    #[serde(rename = "Skipped")]
    pub skipped: i64,
    /// Localized mean rating.
    #[serde(rename = "Mean")]
    pub mean: String,
    /// Mean rating value.
    #[serde(rename = "MeanValue")]
    pub mean_value: f64,
}

/// One row of the diary-day query: a session joined with its piece.
pub struct DiaryDayRow {
    session: Session,
    composer: String,
    work: String,
    movement: String,
}

/// Group the session rows of one day by piece and classify each
/// piece: practiced, explicitly skipped, auto skipped, or present
/// with real sessions.
#[allow(clippy::too_many_arguments)]
pub fn scan_diary_day(
    rows: Vec<DiaryDayRow>,
    piece_level: &HashMap<i64, i64>,
    piece_prep: &HashMap<i64, f64>,
) -> (Vec<DayPiece>, i64, i64, HashMap<i64, bool>, HashSet<i64>) {
    let mut entries: Vec<DayPiece> = Vec::new();
    let mut by_key: HashMap<i64, usize> = HashMap::new();
    let mut counted: HashSet<i64> = HashSet::new();
    let mut skip_auto: HashMap<i64, bool> = HashMap::new();
    let mut has_real: HashSet<i64> = HashSet::new();
    let (mut minutes, mut practiced) = (0i64, 0i64);
    for row in rows {
        let s = row.session;
        let idx = match by_key.get(&s.piece_id) {
            Some(i) => *i,
            None => {
                entries.push(DayPiece {
                    piece_id: s.piece_id,
                    title: format!("{} — {}", row.composer, row.work),
                    movement: row.movement.clone(),
                    level: piece_level.get(&s.piece_id).copied().unwrap_or(0),
                    prep: piece_prep.get(&s.piece_id).copied().unwrap_or(0.0),
                    ..Default::default()
                });
                let i = entries.len() - 1;
                by_key.insert(s.piece_id, i);
                i
            }
        };
        if s.minutes > 0 && !counted.contains(&s.piece_id) {
            counted.insert(s.piece_id);
            practiced += 1;
        }
        match s.note.as_str() {
            "skipped" | "postponed" => {
                skip_auto.insert(s.piece_id, false);
            }
            crate::db::NOTE_AUTO_SKIPPED => {
                skip_auto.entry(s.piece_id).or_insert(true);
            }
            _ => {
                has_real.insert(s.piece_id);
            }
        }
        entries[idx].minutes += s.minutes;
        minutes += s.minutes;
        entries[idx].sessions.push(s);
    }
    (entries, minutes, practiced, skip_auto, has_real)
}

impl App {
    /// Move the pieces whose only trace that day is a skip marker
    /// out of the entries and into the skipped cards, the same
    /// cards the homepage skipped section uses.
    pub fn attach_skipped_cards(
        &self,
        data: &mut DayData,
        skipped_ids: &HashMap<i64, bool>,
    ) -> DbResult<()> {
        if skipped_ids.is_empty() {
            return Ok(());
        }
        let pieces = self.list_pieces(0, "", "")?;
        let by_id: HashMap<i64, Piece> = pieces.iter().map(|p| (p.id, p.clone())).collect();
        for (pid, is_auto) in skipped_ids {
            let Some(p) = by_id.get(pid) else { continue };
            data.skipped.push(SkippedEntry {
                p: p.clone(),
                auto: *is_auto,
            });
        }
        let landed: HashSet<i64> = data.skipped.iter().map(|e| e.p.id).collect();
        data.entries.retain(|e| !landed.contains(&e.piece_id));
        sort_skipped(&mut data.skipped);
        if !data.skipped.is_empty() {
            let mut tmp: Vec<Piece> = data.skipped.iter().map(|e| e.p.clone()).collect();
            self.stamp_prep_levels(&mut tmp)?;
            for (i, e) in data.skipped.iter_mut().enumerate() {
                e.p = tmp[i].clone();
            }
        }
        Ok(())
    }
}

/// Assemble one diary day view data.
pub fn diary_day_data(app: &App, lang: &str, date: &str) -> OpResult<DayData> {
    if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_err() {
        return Err(OpError::not_found(lang));
    }
    let date = date.to_string();
    let tiles = match app.prep_tiles(&today_str(), PREP_BIAS_DESKTOP, lang) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let mut piece_level = HashMap::new();
    let mut piece_prep = HashMap::new();
    for t in &tiles {
        piece_level.insert(t.piece_id, t.level);
        piece_prep.insert(t.piece_id, t.prep);
    }
    let rows = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let prepared = db.prepare(
            "SELECT s.id, s.date, s.piece_id, s.minutes, s.confidence, s.note, s.bpm,
			p.id, p.composer, p.work, p.movement, s.segment_id
			FROM sessions s JOIN pieces p ON p.id = s.piece_id
			WHERE s.date = ? ORDER BY p.composer, p.work, s.id",
        );
        match prepared {
            Ok(mut stmt) => match stmt
                .query_map(params![date], |row| {
                    Ok(DiaryDayRow {
                        session: Session {
                            id: row.get(0)?,
                            date: row.get(1)?,
                            piece_id: row.get(2)?,
                            minutes: row.get(3)?,
                            confidence: row.get(4)?,
                            note: row.get(5)?,
                            bpm: row.get(6)?,
                            segment_id: row.get(11)?,
                        },
                        composer: row.get(8)?,
                        work: row.get(9)?,
                        movement: row.get(10)?,
                    })
                })
                .and_then(|rows| rows.collect::<DbResult<Vec<_>>>())
            {
                Ok(v) => v,
                Err(e) => return Err(OpError::internal(&e)),
            },
            Err(e) => return Err(OpError::internal(&e)),
        }
    };
    let (mut entries, minutes, practiced, skip_auto, has_real) =
        scan_diary_day(rows, &piece_level, &piece_prep);
    for e in &mut entries {
        if e.sessions.iter().any(|s| s.segment_id.is_some()) {
            match app.segments_for_piece(e.piece_id) {
                Ok(segs) => {
                    e.segment_labels = segs
                        .into_iter()
                        .map(|s| (s.id.to_string(), s.label))
                        .collect();
                }
                Err(err) => return Err(OpError::internal(&err)),
            }
        }
    }
    let mut data = DayData {
        title: tr(lang, "nav.diary", &[]),
        nav: "diary".to_string(),
        date: date.clone(),
        minutes,
        practiced,
        entries,
        ..Default::default()
    };
    // An auto-skip marker on a piece that was practiced after all
    // is stale: the plan dropped it, then it came back and got its
    // minutes. Showing it next to the session reads as a
    // contradiction, so practiced entries drop the marker line. A
    // manual skip stays: that was a deliberate act, and the diary
    // keeps it.
    for e in &mut data.entries {
        if e.minutes == 0 {
            continue;
        }
        e.sessions
            .retain(|s| s.note != crate::db::NOTE_AUTO_SKIPPED);
    }
    // Pieces whose only trace that day is a skip marker leave the
    // diary entries and get the same card the homepage uses.
    let mut skipped_ids: HashMap<i64, bool> = HashMap::new();
    for (pid, is_auto) in &skip_auto {
        if !has_real.contains(pid) {
            skipped_ids.insert(*pid, *is_auto);
        }
    }
    if let Err(e) = app.attach_skipped_cards(&mut data, &skipped_ids) {
        return Err(OpError::internal(&e));
    }
    // Mocks held that day, rated ones only: an unplayed draw is
    // not diary history yet.
    data.mocks = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let prepared = db.prepare(
            "SELECT m.audition_id, m.id, t.short_name, i.name, r.name, o.name,
			COALESCE(rd.name, ''),
			COUNT(CASE WHEN mi.confidence > 0 THEN 1 END),
			COUNT(CASE WHEN mi.note <> 'skipped' THEN 1 END),
			COUNT(CASE WHEN mi.note = 'skipped' THEN 1 END),
			COALESCE(SUM(CASE WHEN mi.confidence > 0 THEN mi.confidence END), 0)
			FROM mocks m
			JOIN auditions au ON au.id = m.audition_id
			JOIN theaters t ON t.id = au.theater_id
			JOIN instruments i ON i.id = au.instrument_id
			JOIN roles r ON r.id = au.role_id
			LEFT JOIN roles o ON o.id = au.obligation_role_id
			LEFT JOIN audition_rounds rd ON rd.id = m.round_id
			JOIN mock_items mi ON mi.mock_id = m.id
			WHERE m.date = ?
			GROUP BY m.id HAVING COUNT(CASE WHEN mi.confidence > 0 THEN 1 END) > 0
			ORDER BY m.id",
        );
        match prepared {
            Ok(mut stmt) => match stmt
                .query_map(params![date], |row| {
                    let rated: i64 = row.get(7)?;
                    let conf: i64 = row.get(10)?;
                    let obligation: Option<String> = row.get(5)?;
                    Ok(DayMock {
                        audition_id: row.get(0)?,
                        mock_id: row.get(1)?,
                        audition_name: crate::db::derived_audition_name(
                            &row.get::<_, String>(2)?,
                            &row.get::<_, String>(3)?,
                            &row.get::<_, String>(4)?,
                            obligation.as_deref(),
                        ),
                        round_name: row.get(6)?,
                        rated,
                        total: row.get(8)?,
                        skipped: row.get(9)?,
                        mean: crate::i18n::decimal(lang, conf as f64 / rated as f64),
                        mean_value: conf as f64 / rated as f64,
                    })
                })
                .and_then(|rows| rows.collect::<DbResult<Vec<_>>>())
            {
                Ok(v) => v,
                Err(e) => return Err(OpError::internal(&e)),
            },
            Err(e) => return Err(OpError::internal(&e)),
        }
    };
    Ok(data)
}

pub async fn handle_diary_day(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(date): Path<String>,
) -> Response {
    match diary_day_data(&app, &req_lang(&headers), &date) {
        Ok(data) => render(&headers, "day.html", &data),
        Err(e) => e.into_html(&headers),
    }
}

// ---------- piece detail ----------

#[derive(Debug, Clone, Default, Serialize)]
pub struct SparkPoint {
    #[serde(rename = "X")]
    pub x: String,
    #[serde(rename = "Y")]
    pub y: String,
    #[serde(rename = "Conf")]
    pub conf: i64,
    #[serde(rename = "Date")]
    pub date: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SparkGrid {
    #[serde(rename = "Y")]
    pub y: String,
    #[serde(rename = "Label")]
    pub label: i64,
}

/// Precomputed SVG coordinates for the confidence sparkline.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Sparkline {
    #[serde(rename = "Points")]
    pub points: Vec<SparkPoint>,
    #[serde(rename = "Grid")]
    pub grid: Vec<SparkGrid>,
    #[serde(rename = "First")]
    pub first: String,
    #[serde(rename = "Last")]
    pub last: String,
    #[serde(rename = "FirstX")]
    pub first_x: String,
    #[serde(rename = "LastX")]
    pub last_x: String,
    /// A single point: one date label is enough.
    #[serde(rename = "Single")]
    pub single: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ConfPoint {
    pub date: String,
    pub conf: i64,
}

pub const SPARK_X0: f64 = 26.0;
pub const SPARK_X1: f64 = 712.0;
pub const SPARK_Y1: f64 = 86.0;
pub const SPARK_Y5: f64 = 10.0;

pub fn spark_y(conf: i64) -> f64 {
    SPARK_Y1 - (conf - 1) as f64 * (SPARK_Y1 - SPARK_Y5) / 4.0
}

pub fn f1_plain(f: f64) -> String {
    format!("{f:.1}")
}

pub fn build_sparkline(pts: &[ConfPoint]) -> Sparkline {
    let mut s = Sparkline::default();
    for c in 1..=5 {
        s.grid.push(SparkGrid {
            y: f1_plain(spark_y(c)),
            label: c,
        });
    }
    let n = pts.len();
    for (i, pt) in pts.iter().enumerate() {
        let x = if n == 1 {
            (SPARK_X0 + SPARK_X1) / 2.0
        } else {
            SPARK_X0 + i as f64 * (SPARK_X1 - SPARK_X0) / (n - 1) as f64
        };
        s.points.push(SparkPoint {
            x: f1_plain(x),
            y: f1_plain(spark_y(pt.conf)),
            conf: pt.conf,
            date: pt.date.clone(),
        });
    }
    if n > 0 {
        s.first = pts[0].date.clone();
        s.last = pts[n - 1].date.clone();
        s.first_x = s.points[0].x.clone();
        s.last_x = s.points[n - 1].x.clone();
        s.single = n == 1;
    }
    s
}

/// The piece's standing in today's plan scoring, shown on the
/// piece detail page with the same breakdown as the plan cards.
#[derive(Debug, Clone, Default, Serialize)]
pub struct PezzoScore {
    #[serde(flatten)]
    pub item: PlanItem,
    #[serde(rename = "HasUpcoming")]
    pub has_upcoming: bool,
    #[serde(rename = "Skipped")]
    pub skipped: bool,
    /// 1-based position among today's candidates, 0 when out.
    #[serde(rename = "Rank")]
    pub rank: i64,
    #[serde(rename = "Candidates")]
    pub candidates: i64,
    /// Within the first 8, the ones the plan proposes.
    #[serde(rename = "InTop")]
    pub in_top: bool,
    /// First future day in the top 8 if nothing changes.
    #[serde(rename = "ForecastDate")]
    pub forecast_date: String,
    #[serde(rename = "ForecastScore")]
    pub forecast_score: f64,
    #[serde(rename = "ForecastWhy")]
    pub forecast_why: String,
}

impl App {
    /// Assemble the score panel of a piece page: today's plan
    /// entry, the skip state, the rank among today's candidates,
    /// and the entry forecast when the piece is out of the top 8.
    pub fn piece_score(
        &self,
        headers: &HeaderMap,
        p: &Piece,
        item: &PlanItem,
        has_score: bool,
        today: &str,
    ) -> OpResult<PezzoScore> {
        let mut score = PezzoScore {
            has_upcoming: has_score,
            ..Default::default()
        };
        if has_score {
            score.item = item.clone();
            let mark = self.today_mark(p.id, today)?;
            score.skipped = mark.skipped;
            if !mark.skipped {
                let items = self.build_plan(today)?;
                score.candidates = items.len() as i64;
                for (i, it) in items.iter().enumerate() {
                    if it.piece.id == p.id {
                        score.rank = i as i64 + 1;
                        score.in_top = score.rank <= 8;
                        break;
                    }
                }
            }
            if !score.in_top {
                let mut fc = self.new_plan_forecaster(today)?;
                fc.lang = req_lang(headers);
                let (f_date, f_score, f_why) = fc.entry_date(p.id, today)?;
                score.forecast_date = f_date;
                score.forecast_score = f_score;
                score.forecast_why = f_why;
            }
        }
        Ok(score)
    }
}

#[derive(Debug, Default, Serialize)]
pub struct PieceDetailData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Piece")]
    pub piece: Piece,
    #[serde(rename = "Sessions")]
    pub sessions: Vec<Session>,
    #[serde(rename = "Spark")]
    pub spark: Sparkline,
    #[serde(rename = "Score")]
    pub score: PezzoScore,
    #[serde(rename = "Recordings")]
    pub recordings: Vec<crate::recordings::RecordingRow>,
    #[serde(rename = "RecorderDate")]
    pub recorder_date: String,
    #[serde(rename = "RecorderMockItem")]
    pub recorder_mock_item: i64,
    #[serde(rename = "Tempo")]
    pub tempo: crate::readiness::TempoChart,
    #[serde(rename = "HasTempo")]
    pub has_tempo: bool,
    #[serde(rename = "TempoLatest")]
    pub tempo_latest: i64,
    /// Session id to segment label, for sessions on a segment.
    #[serde(rename = "SessionSegments")]
    pub session_segments: HashMap<String, String>,
}

pub async fn handle_piece_detail(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
    uri: axum::http::Uri,
) -> Response {
    piece_detail_response(&app, &headers, &id, uri.query().unwrap_or(""), false).await
}

/// Assemble the piece detail view data.
pub fn piece_detail_data(
    app: &App,
    headers: &HeaderMap,
    id: &str,
    query: &str,
) -> OpResult<PieceDetailData> {
    let lang = req_lang(headers);
    let mut p = app.piece_or_err(&lang, id)?;
    let sessions = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        let prepared = db.prepare(
            "SELECT id, date, piece_id, minutes, confidence, note, bpm, segment_id FROM sessions
			WHERE piece_id=? ORDER BY date DESC, id DESC",
        );
        match prepared {
            Ok(mut stmt) => match stmt
                .query_map(params![p.id], |row| {
                    Ok(Session {
                        id: row.get(0)?,
                        date: row.get(1)?,
                        piece_id: row.get(2)?,
                        minutes: row.get(3)?,
                        confidence: row.get(4)?,
                        note: row.get(5)?,
                        bpm: row.get(6)?,
                        segment_id: row.get(7)?,
                    })
                })
                .and_then(|rows| rows.collect::<DbResult<Vec<_>>>())
            {
                Ok(v) => v,
                Err(e) => return Err(OpError::internal(&e)),
            },
            Err(e) => return Err(OpError::internal(&e)),
        }
    };
    let mut cps: Vec<ConfPoint> = Vec::new();
    for s in &sessions {
        if s.confidence > 0 {
            cps.insert(
                0,
                ConfPoint {
                    date: s.date.clone(),
                    conf: s.confidence,
                },
            );
        }
    }
    {
        let mut stamped = vec![p.clone()];
        if let Err(e) = app.stamp_prep_levels(&mut stamped) {
            return Err(OpError::internal(&e));
        }
        p = stamped.into_iter().next().unwrap();
    }
    let today = today_str();
    let coeffs = match app.get_coeffs() {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let (item, has_score) = match app.score_piece(&p, &today, coeffs, true) {
        Ok(Some(item)) => (item, true),
        Ok(None) => (PlanItem::default(), false),
        Err(e) => return Err(OpError::internal(&e)),
    };
    let score = app.piece_score(headers, &p, &item, has_score, &today)?;
    let recs = match app.piece_recordings(p.id) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    let form = FormData::query_only(query);
    let mut recorder_date = form.get("date").to_string();
    if chrono::NaiveDate::parse_from_str(&recorder_date, "%Y-%m-%d").is_err() {
        recorder_date = today.clone();
    }
    let mut session_segments: HashMap<String, String> = HashMap::new();
    if sessions.iter().any(|s| s.segment_id.is_some()) {
        match app.segments_for_piece(p.id) {
            Ok(segs) => {
                let by_id: HashMap<i64, String> =
                    segs.into_iter().map(|s| (s.id, s.label)).collect();
                for s in &sessions {
                    if let Some(seg_id) = s.segment_id
                        && let Some(label) = by_id.get(&seg_id)
                    {
                        session_segments.insert(s.id.to_string(), label.clone());
                    }
                }
            }
            Err(e) => return Err(OpError::internal(&e)),
        }
    }
    // The tempo signal exists only when sessions carry a BPM; the
    // target line joins only when the piece has a target tempo.
    let tps = crate::readiness::tempo_points(&sessions);
    let (mut tempo, mut tempo_latest) = (crate::readiness::TempoChart::default(), 0i64);
    if !tps.is_empty() {
        tempo = crate::readiness::build_tempo_chart(
            &tps,
            p.target_bpm.unwrap_or(0),
            p.target_bpm.is_some(),
        );
        tempo_latest = tps[tps.len() - 1].bpm;
    }
    Ok(PieceDetailData {
        title: format!("{} \u{2014} {}", p.composer, p.work),
        nav: "pieces".to_string(),
        piece: p,
        sessions,
        spark: build_sparkline(&cps),
        score,
        recordings: crate::recordings::recording_rows(&recs),
        recorder_date,
        recorder_mock_item: 0,
        tempo,
        has_tempo: !tps.is_empty(),
        tempo_latest,
        session_segments,
    })
}

/// The piece detail page, or its content fragment.
pub async fn piece_detail_response(
    app: &App,
    headers: &HeaderMap,
    id: &str,
    query: &str,
    fragment: bool,
) -> Response {
    match piece_detail_data(app, headers, id, query) {
        Ok(data) => {
            let page = if fragment {
                "piece_detail_content.html"
            } else {
                "piece_detail.html"
            };
            render(headers, page, &data)
        }
        Err(e) => e.into_html(headers),
    }
}

// ---------- settings ----------

#[derive(Debug, Default, Serialize)]
pub struct SettingsData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Coeffs")]
    pub coeffs: Coeffs,
    #[serde(rename = "Auditions")]
    pub auditions: Vec<Audition>,
    #[serde(rename = "LangChoice")]
    pub lang_choice: String,
    #[serde(rename = "LangName")]
    pub lang_name: String,
    #[serde(rename = "RecInfo")]
    pub rec_info: String,
    #[serde(rename = "RecCount")]
    pub rec_count: i64,
    #[serde(rename = "RecSize")]
    pub rec_size: i64,
}

/// The settings priorities list: enrolled auditions whose
/// date has not passed yet.
fn settings_priorities(auditions: Vec<Audition>) -> Vec<Audition> {
    auditions
        .into_iter()
        .filter(|c| c.enrolled && !c.past)
        .collect()
}

pub async fn handle_settings(State(app): State<Shared>, headers: HeaderMap) -> Response {
    settings_response(&app, &headers, false).await
}

/// Assemble the settings view data in one language, with
/// the stored language choice named apart from the resolved
/// language.
pub fn settings_data(app: &App, lang: &str, lang_choice: String) -> OpResult<SettingsData> {
    let coeffs = app.get_coeffs()?;
    let auditions = settings_priorities(app.list_auditions(&today_str())?);
    let mut rec_info = String::new();
    let (mut rec_count, mut rec_size) = (0i64, 0i64);
    if let Ok((count, size)) = app.recordings_usage() {
        rec_count = count;
        rec_size = size;
    }
    if rec_count > 0 {
        let (count, size) = (rec_count, rec_size);
        rec_info = crate::i18n::tr_plural(
            lang,
            "rec.total",
            count,
            &[FmtArg::Str(crate::recordings::human_bytes(lang, size))],
        );
    }
    Ok(SettingsData {
        title: tr(lang, "nav.settings", &[]),
        nav: "settings".to_string(),
        coeffs,
        auditions,
        lang_choice,
        lang_name: crate::i18n::lang_name(lang).to_string(),
        rec_info,
        rec_count,
        rec_size,
    })
}

/// The settings page, or its content fragment. The body
/// fragment carries header and footer too, so a language
/// change swaps the whole interface at once.
pub async fn settings_response(app: &App, headers: &HeaderMap, fragment: bool) -> Response {
    let lang = req_lang(headers);
    let choice = crate::i18n::lang_choice(cookie_value(headers, "lang").as_deref());
    match settings_data(app, &lang, choice) {
        Ok(data) => {
            let page = if fragment {
                "settings_content.html"
            } else {
                "settings.html"
            };
            render(headers, page, &data)
        }
        Err(e) => e.into_html(headers),
    }
}

/// Save the score coefficients in order. Every value must
/// be positive; the first invalid one stops the save and
/// names itself, values before it already stored.
pub fn save_settings(app: &App, lang: &str, values: &[(&str, Option<f64>)]) -> OpResult<()> {
    for (key, parsed) in values {
        match parsed {
            Some(f) if *f > 0.0 => app.set_coeff(key, *f)?,
            _ => {
                return Err(OpError::new(
                    lang,
                    StatusCode::BAD_REQUEST,
                    "coefficient_invalid",
                    "err.coefficient",
                    &[FmtArg::Str(key.to_string())],
                ));
            }
        }
    }
    eprintln!("event settings saved");
    Ok(())
}

pub async fn handle_save_settings(
    State(app): State<Shared>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let keys = [
        "urgency_k",
        "urgency_horizon",
        "recency_cap",
        "diff_horizon",
        "diff_boost",
    ];
    let values: Vec<(&str, Option<f64>)> = keys
        .iter()
        .map(|key| (*key, form.get(key).parse::<f64>().ok()))
        .collect();
    match save_settings(&app, &req_lang(&headers), &values) {
        Ok(()) => {
            if is_hx(&headers) {
                settings_response(&app, &headers, true).await
            } else {
                see_other("/settings")
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Validate one language choice and build its cookie:
/// "auto" clears the stored choice and returns to detection.
pub fn language_cookie(lang: &str, choice: &str) -> OpResult<String> {
    if choice == "auto" {
        Ok("lang=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax".to_string())
    } else if crate::i18n::lang_supported(choice) {
        Ok(format!(
            "lang={choice}; Path=/; Max-Age=31536000; HttpOnly; Secure; SameSite=Lax"
        ))
    } else {
        Err(OpError::bad_request(
            lang,
            "language_invalid",
            "err.language",
        ))
    }
}

pub async fn handle_set_language(
    State(app): State<Shared>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let choice = form.get("lang").to_string();
    let cookie = match language_cookie(&req_lang(&headers), &choice) {
        Ok(v) => v,
        Err(e) => return e.into_html(&headers),
    };
    eprintln!("event language set value={choice}");
    if is_hx(&headers) {
        // Render in the new language: the cookie rides on
        // the response, and the fragment reads as if the
        // browser had already stored it.
        let mut next = headers.clone();
        if choice == "auto" {
            next.remove(header::COOKIE);
        } else if let Ok(value) = format!("lang={choice}").parse() {
            next.insert(header::COOKIE, value);
        }
        let lang = req_lang(&next);
        match settings_data(&app, &lang, choice.clone()) {
            Ok(data) => {
                let mut resp = render(&next, "settings_body.html", &data);
                if let Ok(value) = cookie.parse() {
                    resp.headers_mut().insert(header::SET_COOKIE, value);
                }
                resp
            }
            Err(e) => e.into_html(&headers),
        }
    } else {
        Response::builder()
            .status(StatusCode::SEE_OTHER)
            .header(header::LOCATION, "/settings")
            .header(header::SET_COOKIE, cookie)
            .body(Body::empty())
            .unwrap()
    }
}

// ---------- readiness ----------

#[derive(Debug, Default, Serialize)]
pub struct ReadinessData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Audition")]
    pub audition: Audition,
    #[serde(rename = "DaysLeft")]
    pub days_left: i64,
    #[serde(rename = "Past")]
    pub past: bool,
    #[serde(rename = "IsToday")]
    pub is_today: bool,
    #[serde(rename = "Coverage")]
    pub coverage: crate::stats::StatRow,
    #[serde(rename = "TotalMinutes")]
    pub total_minutes: i64,
    #[serde(rename = "Last7Minutes")]
    pub last7_minutes: i64,
    #[serde(rename = "TotalLabel")]
    pub total_label: String,
    #[serde(rename = "Last7Label")]
    pub last7_label: String,
    #[serde(rename = "Conf")]
    pub conf: crate::stats::WeekChart,
    #[serde(rename = "HasConf")]
    pub has_conf: bool,
    /// Pieces of the audition that carry a target tempo.
    #[serde(rename = "TempoCount")]
    pub tempo_count: i64,
    /// Of those, pieces whose latest BPM reaches the target.
    #[serde(rename = "TempoAt")]
    pub tempo_at: i64,
    #[serde(rename = "Mocks")]
    pub mocks: Vec<crate::mocks::Mock>,
    #[serde(rename = "LastMockMean")]
    pub last_mock_mean: String,
    #[serde(rename = "Weakest")]
    pub weakest: Vec<crate::readiness::WeakRow>,
    /// Raw weekly confidence means behind the chart, for
    /// clients that draw their own charts.
    #[serde(rename = "ConfWeeks")]
    pub conf_weeks: Vec<crate::stats::ConfWeek>,
}

/// Assemble the readiness view data of one audition.
pub fn readiness_data(app: &App, lang: &str, id: &str) -> OpResult<ReadinessData> {
    let c = app.audition_or_err(lang, id, &today_str())?;
    let today_s = today_str();
    let today = chrono::NaiveDate::parse_from_str(&today_s, "%Y-%m-%d").unwrap_or_default();
    let aud_day = chrono::NaiveDate::parse_from_str(&c.date, "%Y-%m-%d").unwrap_or_default();
    let days_left = (aud_day - today).num_days();
    let mut data = ReadinessData {
        title: tr(lang, "ready.title", &[]),
        nav: "auditions".to_string(),
        days_left,
        past: c.past,
        is_today: days_left == 0,
        audition: c.clone(),
        ..Default::default()
    };
    // Coverage in the last 14 days, sessions or mocks as touches.
    let since = (today - chrono::Duration::days(13))
        .format("%Y-%m-%d")
        .to_string();
    match app.readiness_coverage(&c, &since) {
        Ok(v) => data.coverage = v,
        Err(e) => return Err(OpError::internal(&e)),
    }
    // Study time for this audition, total and last 7 days.
    let week_ago = (today - chrono::Duration::days(6))
        .format("%Y-%m-%d")
        .to_string();
    match app.readiness_study_time(c.id, &week_ago) {
        Ok((total, last7)) => {
            data.total_minutes = total;
            data.last7_minutes = last7;
        }
        Err(e) => return Err(OpError::internal(&e)),
    }
    data.total_label = crate::render::dur(data.total_minutes);
    data.last7_label = crate::render::dur(data.last7_minutes);
    // Mean confidence trend of this audition's studied sessions.
    match app.audition_conf_rows(c.id) {
        Ok(rows) => {
            let weeks = crate::stats::aggregate_conf_weeks(&rows);
            data.conf_weeks = weeks.clone();
            if !weeks.is_empty() {
                data.conf = crate::stats::build_conf_chart(&weeks, lang);
                data.has_conf = true;
            }
        }
        Err(e) => return Err(OpError::internal(&e)),
    }
    let pieces = match app.list_pieces(c.id, "", "") {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    match app.readiness_tempo(&pieces) {
        Ok((count, at)) => {
            data.tempo_count = count;
            data.tempo_at = at;
        }
        Err(e) => return Err(OpError::internal(&e)),
    }
    // Mocks of this audition.
    let mut mocks = match app.audition_mocks(c.id) {
        Ok(v) => v,
        Err(e) => return Err(OpError::internal(&e)),
    };
    crate::mocks::stamp_mock_means(&mut mocks, lang);
    if !mocks.is_empty() && mocks[0].rated > 0 {
        data.last_mock_mean = crate::i18n::decimal(lang, mocks[0].mean);
    }
    data.mocks = mocks;
    // Weakest pieces first: the attack list.
    match app.readiness_weakest(c.id, &pieces) {
        Ok(v) => data.weakest = v,
        Err(e) => return Err(OpError::internal(&e)),
    }
    Ok(data)
}

pub async fn handle_readiness(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match readiness_data(&app, &req_lang(&headers), &id) {
        Ok(data) => render(&headers, "readiness.html", &data),
        Err(e) => e.into_html(&headers),
    }
}

// ---------- mocks ----------

#[derive(Debug, Default, Serialize)]
pub struct MockSetupData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Audition")]
    pub audition: Audition,
    #[serde(rename = "Rounds")]
    pub rounds: Vec<crate::db::Round>,
}

/// Assemble the mock setup view data of one audition.
pub fn mock_setup_data(app: &App, lang: &str, id: &str) -> OpResult<MockSetupData> {
    let c = app.audition_or_err(lang, id, &today_str())?;
    let rounds = app.audition_rounds(c.id)?;
    Ok(MockSetupData {
        title: tr(lang, "mock.title", &[]),
        nav: "auditions".to_string(),
        audition: c,
        rounds,
    })
}

pub async fn handle_mock_setup(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match mock_setup_data(&app, &req_lang(&headers), &id) {
        Ok(data) => render(&headers, "mock_setup.html", &data),
        Err(e) => e.into_html(&headers),
    }
}

/// Validate the optional round of a new mock. The round
/// must belong to the audition.
pub fn validate_round(
    app: &App,
    lang: &str,
    round_id: Option<i64>,
    audition_id: i64,
) -> OpResult<Option<i64>> {
    let Some(id) = round_id else {
        return Ok(None);
    };
    let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
    let owner: Option<i64> = db
        .query_row(
            "SELECT audition_id FROM audition_rounds WHERE id=?",
            params![id],
            |row| row.get(0),
        )
        .ok();
    if owner != Some(audition_id) {
        return Err(OpError::bad_request(lang, "bad_round", "err.bad_round"));
    }
    Ok(Some(id))
}

/// Parse and validate the optional round of a new mock form.
pub fn mock_round_id(
    app: &App,
    lang: &str,
    form: &FormData,
    audition_id: i64,
) -> OpResult<Option<i64>> {
    let raw = form.get("round_id").trim();
    if raw.is_empty() {
        return Ok(None);
    }
    let Ok(id) = raw.parse::<i64>() else {
        return Err(OpError::bad_request(lang, "bad_round", "err.bad_round"));
    };
    validate_round(app, lang, Some(id), audition_id)
}

/// One mock creation request, the shape both interfaces send.
pub struct MockInput {
    pub round_id: Option<i64>,
    pub best_only: bool,
    /// Sample mode draws `count` pieces, clamped to the pool;
    /// otherwise every pool piece plays.
    pub sample: bool,
    pub count: Option<i64>,
    pub record: bool,
}

/// Create one mock for an audition and return its id. The
/// pool order shuffles; the draw is the audition order.
pub fn create_mock(
    app: &App,
    lang: &str,
    raw_audition_id: &str,
    input: &MockInput,
) -> OpResult<(Audition, i64)> {
    let c = app.audition_or_err(lang, raw_audition_id, &today_str())?;
    let round_id = validate_round(app, lang, input.round_id, c.id)?;
    let mut pool = app.mock_pool(c.id, round_id, input.best_only)?;
    if pool.is_empty() {
        return Err(OpError::bad_request(
            lang,
            "mock_no_pieces",
            "mock.no_pieces",
        ));
    }
    let mut count = pool.len() as i64;
    if input.sample {
        count = input.count.unwrap_or(1).clamp(1, pool.len() as i64);
    }
    {
        use rand::seq::SliceRandom;
        pool.shuffle(&mut rand::rng());
    }
    pool.truncate(count as usize);
    let record: i64 = if input.record { 1 } else { 0 };
    let mock_id = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO mocks(audition_id, round_id, date, record_take) VALUES(?,?,?,?)",
            params![c.id, round_id, today_str(), record],
        )?;
        db.last_insert_rowid()
    };
    for (i, pid) in pool.iter().enumerate() {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO mock_items(mock_id, piece_id, position) VALUES(?,?,?)",
            params![mock_id, pid, i as i64 + 1],
        )?;
    }
    eprintln!(
        "event mock created id={mock_id} audition={} pieces={count}",
        c.id
    );
    Ok((c, mock_id))
}

pub async fn handle_mock_create(
    State(app): State<Shared>,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    // The audition resolves before the body is read, as
    // before, then the round.
    let lang = req_lang(req.headers());
    if let Err(e) = app.audition_or_err(&lang, &id, &today_str()) {
        return e.into_html(req.headers());
    }
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let c = match app.audition_or_err(&lang, &id, &today_str()) {
        Ok(c) => c,
        Err(e) => return e.into_html(&headers),
    };
    let round_id = match mock_round_id(&app, &lang, &form, c.id) {
        Ok(v) => v,
        Err(e) => return e.into_html(&headers),
    };
    let input = MockInput {
        round_id,
        best_only: !form.get("best_only").is_empty(),
        sample: form.get("mode") == "sample",
        count: form.get("count").trim().parse::<i64>().ok(),
        record: !form.get("record").is_empty(),
    };
    match create_mock(&app, &lang, &id, &input) {
        Ok((c, mock_id)) => {
            if is_hx(&headers) {
                let resp = mock_run_response(
                    &app,
                    &headers,
                    &c.id.to_string(),
                    &mock_id.to_string(),
                    true,
                )
                .await;
                push_url(resp, &format!("/auditions/{}/mock/{}", c.id, mock_id))
            } else {
                see_other(&format!("/auditions/{}/mock/{}", c.id, mock_id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

#[derive(Debug, Default, Serialize)]
pub struct MockRunData {
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Nav")]
    pub nav: String,
    #[serde(rename = "Audition")]
    pub audition: Audition,
    #[serde(rename = "Mock")]
    pub mock: crate::mocks::Mock,
    #[serde(rename = "Current")]
    pub current: Option<crate::mocks::MockItem>,
    /// The rated items, in execution order: the compressed
    /// history under the current piece.
    #[serde(rename = "Past")]
    pub past: Vec<crate::mocks::MockItem>,
    /// The current piece, feeds the recorder partial.
    #[serde(rename = "Piece")]
    pub piece: Piece,
    #[serde(rename = "RecorderDate")]
    pub recorder_date: String,
    #[serde(rename = "RecorderMockItem")]
    pub recorder_mock_item: i64,
    #[serde(rename = "ItemRecordings")]
    pub item_recordings: HashMap<String, Vec<crate::recordings::RecordingRow>>,
    #[serde(rename = "Done")]
    pub done: bool,
    #[serde(rename = "LastStep")]
    pub last_step: bool,
    #[serde(rename = "MeanLabel")]
    pub mean_label: String,
}

pub async fn handle_mock_run(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path((id, mock_id_raw)): Path<(String, String)>,
) -> Response {
    mock_run_response(&app, &headers, &id, &mock_id_raw, false).await
}

/// Assemble the mock run view data. With an audition id
/// the mock must belong to it; without one the audition
/// derives from the mock.
pub fn mock_run_data(
    app: &App,
    lang: &str,
    audition_id: Option<&str>,
    mock_id_raw: &str,
) -> OpResult<MockRunData> {
    let Ok(mock_id) = mock_id_raw.parse::<i64>() else {
        return Err(OpError::not_found(lang));
    };
    let m = app
        .mock_by_id(mock_id)
        .map_err(|_| OpError::not_found(lang))?;
    let c = match audition_id {
        Some(raw) => {
            let c = app.audition_or_err(lang, raw, &today_str())?;
            if m.audition_id != c.id {
                return Err(OpError::not_found(lang));
            }
            c
        }
        None => app.audition_or_err(lang, &m.audition_id.to_string(), &today_str())?,
    };
    let mut data = MockRunData {
        title: tr(lang, "mock.title", &[]),
        nav: "auditions".to_string(),
        audition: c,
        recorder_date: m.date.clone(),
        mock: m.clone(),
        ..Default::default()
    };
    data.current = m
        .items
        .iter()
        .find(|it| it.confidence == 0 && !it.skipped)
        .cloned();
    data.past = m
        .items
        .iter()
        .filter(|it| it.confidence > 0 || it.skipped)
        .cloned()
        .collect();
    data.done = data.current.is_none();
    let pending = m
        .items
        .iter()
        .filter(|it| it.confidence == 0 && !it.skipped)
        .count();
    data.last_step = pending == 1;
    data.mean_label = crate::i18n::decimal(lang, m.mean);
    if let Some(current) = &data.current {
        match app.get_piece(current.piece_id) {
            Ok(p) => {
                data.piece = p;
                data.recorder_mock_item = current.id;
            }
            Err(e) => return Err(OpError::internal(&e)),
        }
    }
    // Recordings taken during this mock, grouped by item.
    match app.mock_recordings(mock_id) {
        Ok(recs) => {
            for rec in &recs {
                let key = rec.mock_item_id.unwrap_or(0).to_string();
                data.item_recordings
                    .entry(key)
                    .or_default()
                    .extend(crate::recordings::recording_rows(std::slice::from_ref(rec)));
            }
        }
        Err(e) => return Err(OpError::internal(&e)),
    }
    Ok(data)
}

/// The mock run page, or its content fragment.
pub async fn mock_run_response(
    app: &App,
    headers: &HeaderMap,
    id: &str,
    mock_id_raw: &str,
    fragment: bool,
) -> Response {
    match mock_run_data(app, &req_lang(headers), Some(id), mock_id_raw) {
        Ok(data) => {
            let page = if fragment {
                "mock_run_content.html"
            } else {
                "mock_run.html"
            };
            render(headers, page, &data)
        }
        Err(e) => e.into_html(headers),
    }
}

/// Resolve one mock, checking the audition when named.
pub fn mock_or_err(
    app: &App,
    lang: &str,
    audition_id: Option<&str>,
    mock_id_raw: &str,
) -> OpResult<(Audition, crate::mocks::Mock)> {
    let Ok(mock_id) = mock_id_raw.parse::<i64>() else {
        return Err(OpError::not_found(lang));
    };
    let m = app
        .mock_by_id(mock_id)
        .map_err(|_| OpError::not_found(lang))?;
    let c = match audition_id {
        Some(raw) => {
            let c = app.audition_or_err(lang, raw, &today_str())?;
            if m.audition_id != c.id {
                return Err(OpError::not_found(lang));
            }
            c
        }
        None => app.audition_or_err(lang, &m.audition_id.to_string(), &today_str())?,
    };
    Ok((c, m))
}

/// Store the self rating of one item, clamped to 1..=5. A
/// rated or skipped item cannot be rated again: the take is
/// final, and the update simply matches nothing.
pub fn rate_mock_item(
    app: &App,
    lang: &str,
    audition_id: Option<&str>,
    mock_id_raw: &str,
    item_id: i64,
    confidence: i64,
    note: &str,
) -> OpResult<(Audition, i64)> {
    let (c, m) = mock_or_err(app, lang, audition_id, mock_id_raw)?;
    let conf = confidence.clamp(1, 5);
    let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
    db.execute(
        "UPDATE mock_items SET confidence=?, note=? WHERE id=? AND mock_id=? AND confidence=0 AND note <> 'skipped'",
        params![conf, note.trim(), item_id, m.id],
    )?;
    Ok((c, m.id))
}

pub async fn handle_mock_rate(
    State(app): State<Shared>,
    Path((id, mock_id_raw)): Path<(String, String)>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let lang = req_lang(&headers);
    if let Err(e) = mock_or_err(&app, &lang, Some(&id), &mock_id_raw) {
        return e.into_html(&headers);
    }
    let Ok(item_id) = form.get("item_id").parse::<i64>() else {
        return OpError::bad_request(&lang, "bad_item", "err.bad_item").into_html(&headers);
    };
    match rate_mock_item(
        &app,
        &lang,
        Some(&id),
        &mock_id_raw,
        item_id,
        form.int("confidence", 0),
        form.get("note"),
    ) {
        Ok((c, mock_id)) => {
            if is_hx(&headers) {
                mock_run_response(
                    &app,
                    &headers,
                    &c.id.to_string(),
                    &mock_id.to_string(),
                    true,
                )
                .await
            } else {
                see_other(&format!("/auditions/{}/mock/{}", c.id, mock_id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Mark one item as skipped: the note marker with no
/// rating, as study sessions mark a skip. The action serves
/// the current piece during the run and a rated piece from
/// the history or the summary; a rating and its note clear.
/// A skipped item moves no preparation, diary, coverage, or
/// mean value, because every consumer gates on a rating.
pub fn skip_mock_item(
    app: &App,
    lang: &str,
    audition_id: Option<&str>,
    mock_id_raw: &str,
    item_id: i64,
) -> OpResult<(Audition, i64)> {
    let (c, m) = mock_or_err(app, lang, audition_id, mock_id_raw)?;
    let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
    db.execute(
        "UPDATE mock_items SET confidence=0, note=? WHERE id=? AND mock_id=?",
        params![crate::db::NOTE_SKIPPED, item_id, m.id],
    )?;
    Ok((c, m.id))
}

pub async fn handle_mock_skip(
    State(app): State<Shared>,
    Path((id, mock_id_raw)): Path<(String, String)>,
    req: axum::extract::Request,
) -> Response {
    let (headers, _q, form) = match form_of(req).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let lang = req_lang(&headers);
    if let Err(e) = mock_or_err(&app, &lang, Some(&id), &mock_id_raw) {
        return e.into_html(&headers);
    }
    let Ok(item_id) = form.get("item_id").parse::<i64>() else {
        return OpError::bad_request(&lang, "bad_item", "err.bad_item").into_html(&headers);
    };
    match skip_mock_item(&app, &lang, Some(&id), &mock_id_raw, item_id) {
        Ok((c, mock_id)) => {
            if is_hx(&headers) {
                mock_run_response(
                    &app,
                    &headers,
                    &c.id.to_string(),
                    &mock_id.to_string(),
                    true,
                )
                .await
            } else {
                see_other(&format!("/auditions/{}/mock/{}", c.id, mock_id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Delete one mock. Its recordings stay, unlinked.
pub fn delete_mock(
    app: &App,
    lang: &str,
    audition_id: Option<&str>,
    mock_id_raw: &str,
) -> OpResult<Audition> {
    let (c, m) = mock_or_err(app, lang, audition_id, mock_id_raw)?;
    let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
    db.execute(
        "UPDATE recordings SET mock_item_id=NULL WHERE mock_item_id IN (SELECT id FROM mock_items WHERE mock_id=?)",
        params![m.id],
    )?;
    db.execute("DELETE FROM mocks WHERE id=?", params![m.id])?;
    eprintln!("event mock deleted id={} audition={}", m.id, c.id);
    Ok(c)
}

pub async fn handle_mock_delete(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path((id, mock_id_raw)): Path<(String, String)>,
) -> Response {
    match delete_mock(&app, &req_lang(&headers), Some(&id), &mock_id_raw) {
        Ok(c) => {
            if is_hx(&headers) {
                let resp = audition_detail_response(&app, &headers, &c.id.to_string(), true).await;
                push_url(resp, &format!("/auditions/{}", c.id))
            } else {
                see_other(&format!("/auditions/{}", c.id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

// ---------- recordings ----------

/// Resolve the mock item a take claims to belong to. The item
/// must be an item of this very piece; anything else is ignored.
pub fn upload_mock_item(app: &App, fields: &HashMap<String, String>, piece_id: i64) -> Option<i64> {
    let raw = fields.get("mock_item_id").map(|s| s.trim().to_string())?;
    if raw.is_empty() {
        return None;
    }
    let item_id: i64 = raw.parse().ok()?;
    let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
    let owner: Option<i64> = db
        .query_row(
            "SELECT piece_id FROM mock_items WHERE id=?",
            params![item_id],
            |row| row.get(0),
        )
        .ok();
    if owner == Some(piece_id) {
        Some(item_id)
    } else {
        None
    }
}

/// The parsed multipart body of one recording upload: the
/// text fields and the audio part with its content type.
pub struct UploadParts {
    pub fields: HashMap<String, String>,
    pub audio: Option<(String, Vec<u8>)>,
}

/// Read one recording upload body. The audio part caps at
/// 64 MiB, as the HTML upload always did.
pub async fn parse_upload(app: &Shared, req: axum::extract::Request) -> OpResult<UploadParts> {
    let mut multipart = axum::extract::Multipart::from_request(req, app)
        .await
        .map_err(|rejection| {
            OpError::literal(
                rejection.status(),
                "invalid_body",
                "err.invalid_body",
                rejection.body_text(),
            )
        })?;
    let mut fields: HashMap<String, String> = HashMap::new();
    let mut audio: Option<(String, Vec<u8>)> = None;
    loop {
        match multipart.next_field().await {
            Ok(Some(field)) => {
                let name = field.name().unwrap_or("").to_string();
                if name == "audio" {
                    let content_type = field.content_type().unwrap_or("").to_string();
                    match field.bytes().await {
                        Ok(bytes) => {
                            if bytes.len() > (64 << 20) {
                                return Err(OpError::literal(
                                    StatusCode::BAD_REQUEST,
                                    "invalid_body",
                                    "err.invalid_body",
                                    "http: request body too large".to_string(),
                                ));
                            }
                            audio = Some((content_type, bytes.to_vec()));
                        }
                        Err(e) => {
                            return Err(OpError::literal(
                                StatusCode::BAD_REQUEST,
                                "invalid_body",
                                "err.invalid_body",
                                e.to_string(),
                            ));
                        }
                    }
                } else {
                    match field.text().await {
                        Ok(text) => {
                            fields.insert(name, text);
                        }
                        Err(e) => {
                            return Err(OpError::literal(
                                StatusCode::BAD_REQUEST,
                                "invalid_body",
                                "err.invalid_body",
                                e.to_string(),
                            ));
                        }
                    }
                }
            }
            Ok(None) => break,
            Err(e) => {
                return Err(OpError::literal(
                    StatusCode::BAD_REQUEST,
                    "invalid_body",
                    "err.invalid_body",
                    e.to_string(),
                ));
            }
        }
    }
    Ok(UploadParts { fields, audio })
}

/// Store one take for a piece from its parsed upload parts.
/// The browser recorder posts the audio blob, the date, and
/// the measured duration.
pub fn store_recording(
    app: &App,
    lang: &str,
    piece: &Piece,
    parts: UploadParts,
) -> OpResult<crate::recordings::Recording> {
    let Some((content_type, bytes)) = parts.audio else {
        return Err(OpError::bad_request(
            lang,
            "recording_missing",
            "err.recording_missing",
        ));
    };
    let mut taken_on = parts
        .fields
        .get("taken_on")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if chrono::NaiveDate::parse_from_str(&taken_on, "%Y-%m-%d").is_err() {
        taken_on = today_str();
    }
    let mut duration: i64 = parts
        .fields
        .get("duration_sec")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if duration < 0 {
        duration = 0;
    }
    let mock_item = upload_mock_item(app, &parts.fields, piece.id);
    let filename =
        crate::recordings::random_hex(12) + crate::recordings::recording_ext(&content_type);
    let dir = app.recordings_dir().map_err(|e| OpError::internal(&e))?;
    let path = dir.join(&filename);
    if std::fs::write(&path, &bytes).is_err() {
        return Err(OpError::literal(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "err.internal",
            "upload failed".to_string(),
        ));
    }
    let size = bytes.len() as i64;
    let inserted = {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "INSERT INTO recordings(piece_id, mock_item_id, taken_on, filename, duration_sec, size_bytes)
			VALUES(?,?,?,?,?,?)",
            params![piece.id, mock_item, taken_on, filename, duration, size],
        )
        .map(|_| db.last_insert_rowid())
    };
    match inserted {
        Ok(rec_id) => {
            eprintln!(
                "event recording saved id={rec_id} piece={} bytes={size}",
                piece.id
            );
            app.recording_by_id(rec_id)
                .map_err(|e| OpError::internal(&e))
        }
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            Err(OpError::internal(&e))
        }
    }
}

pub async fn handle_upload_recording(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    // The piece is resolved before the multipart body is read,
    // so an unknown piece answers 404 even on a malformed upload.
    let lang = req_lang(&headers);
    let p = match app.piece_or_err(&lang, &id) {
        Ok(p) => p,
        Err(e) => return e.into_html(&headers),
    };
    let parts = match parse_upload(&app, req).await {
        Ok(v) => v,
        Err(e) => return text_error(e.status, &e.message),
    };
    match store_recording(&app, &lang, &p, parts) {
        Ok(rec) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(format!("{{\"id\":{}}}", rec.id)))
            .unwrap(),
        Err(e) => text_error(e.status, &e.message),
    }
}

/// Stream one recording with range support, so the player can seek.
pub fn serve_recording_file(
    app: &App,
    headers: &HeaderMap,
    rec: &crate::recordings::Recording,
) -> Response {
    let dir = match app.recordings_dir() {
        Ok(d) => d,
        Err(e) => return err500(&e),
    };
    let path = dir.join(&rec.filename);
    let Ok(bytes) = std::fs::read(&path) else {
        return not_found();
    };
    let total = bytes.len() as u64;
    let content_type = crate::recordings::recording_content_type(&rec.filename);
    if let Some(range) = headers.get(header::RANGE).and_then(|v| v.to_str().ok())
        && let Some(spec) = range.strip_prefix("bytes=")
    {
        let (start_s, end_s) = spec.split_once('-').unwrap_or((spec, ""));
        let (start, end) = if start_s.is_empty() {
            let suffix: u64 = end_s.parse().unwrap_or(0);
            (total.saturating_sub(suffix), total - 1)
        } else {
            let start: u64 = start_s.parse().unwrap_or(0);
            let end: u64 = if end_s.is_empty() {
                total - 1
            } else {
                end_s.parse().unwrap_or(total - 1).min(total - 1)
            };
            (start, end)
        };
        if start < total && end >= start {
            let slice = bytes[start as usize..=(end as usize)].to_vec();
            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_TYPE, content_type)
                .header(header::ACCEPT_RANGES, "bytes")
                .header("content-range", format!("bytes {start}-{end}/{total}"))
                .header(header::CONTENT_LENGTH, slice.len().to_string())
                .body(Body::from(slice))
                .unwrap();
        }
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, total.to_string())
        .body(Body::from(bytes))
        .unwrap()
}

pub async fn handle_recording_audio(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let Ok(rec_id) = id.parse::<i64>() else {
        return not_found();
    };
    match app.recording_by_id(rec_id) {
        Ok(rec) => serve_recording_file(&app, &headers, &rec),
        Err(_) => not_found(),
    }
}

/// Resolve one recording by its path id.
pub fn recording_or_err(
    app: &App,
    lang: &str,
    raw_id: &str,
) -> OpResult<crate::recordings::Recording> {
    let Ok(rec_id) = raw_id.parse::<i64>() else {
        return Err(OpError::not_found(lang));
    };
    app.recording_by_id(rec_id)
        .map_err(|_| OpError::not_found(lang))
}

/// Delete one recording, file and row.
pub fn delete_recording(
    app: &App,
    lang: &str,
    raw_id: &str,
) -> OpResult<crate::recordings::Recording> {
    let rec = recording_or_err(app, lang, raw_id)?;
    if let Ok(dir) = app.recordings_dir() {
        let _ = std::fs::remove_file(dir.join(&rec.filename));
    }
    {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute("DELETE FROM recordings WHERE id=?", params![rec.id])?;
    }
    eprintln!(
        "event recording deleted id={} piece={}",
        rec.id, rec.piece_id
    );
    Ok(rec)
}

pub async fn handle_delete_recording(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match delete_recording(&app, &req_lang(&headers), &id) {
        Ok(rec) => {
            if is_hx(&headers) {
                piece_detail_response(&app, &headers, &rec.piece_id.to_string(), "", true).await
            } else {
                see_other(&format!("/diary/piece/{}", rec.piece_id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Share one recording: mint its token when it has none,
/// keep the existing one otherwise.
pub fn share_recording(
    app: &App,
    lang: &str,
    raw_id: &str,
) -> OpResult<crate::recordings::Recording> {
    let mut rec = recording_or_err(app, lang, raw_id)?;
    if rec.share_token.is_empty() {
        let token = crate::recordings::random_hex(24);
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "UPDATE recordings SET share_token=? WHERE id=?",
            params![token, rec.id],
        )?;
        eprintln!("event recording shared id={}", rec.id);
        rec.share_token = token;
    }
    Ok(rec)
}

pub async fn handle_share_recording(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match share_recording(&app, &req_lang(&headers), &id) {
        Ok(rec) => {
            if is_hx(&headers) {
                piece_detail_response(&app, &headers, &rec.piece_id.to_string(), "", true).await
            } else {
                see_other(&format!("/diary/piece/{}", rec.piece_id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

/// Revoke the share token of one recording.
pub fn revoke_share(app: &App, lang: &str, raw_id: &str) -> OpResult<crate::recordings::Recording> {
    let mut rec = recording_or_err(app, lang, raw_id)?;
    {
        let db = app.db.lock().unwrap_or_else(|p| p.into_inner());
        db.execute(
            "UPDATE recordings SET share_token='' WHERE id=?",
            params![rec.id],
        )?;
    }
    eprintln!("event recording share revoked id={}", rec.id);
    rec.share_token = String::new();
    Ok(rec)
}

pub async fn handle_revoke_share(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match revoke_share(&app, &req_lang(&headers), &id) {
        Ok(rec) => {
            if is_hx(&headers) {
                piece_detail_response(&app, &headers, &rec.piece_id.to_string(), "", true).await
            } else {
                see_other(&format!("/diary/piece/{}", rec.piece_id))
            }
        }
        Err(e) => e.into_html(&headers),
    }
}

/// The public player page behind a share token. The token is the
/// credential; revoking it closes the page.
pub async fn handle_shared_page(State(app): State<Shared>, Path(token): Path<String>) -> Response {
    let rec = match app.recording_by_token(&token) {
        Ok(r) => r,
        Err(_) => return not_found(),
    };
    let p = match app.get_piece(rec.piece_id) {
        Ok(p) => p,
        Err(_) => return not_found(),
    };
    let mut title = format!("{} — {}", p.composer, p.work);
    if !p.movement.is_empty() {
        title += &format!(" · {}", p.movement);
    }
    let html =
        crate::recordings::share_page_html(&title, &crate::render::date_dmy(&rec.taken_on), &token);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from(html))
        .unwrap()
}

pub async fn handle_shared_audio(
    State(app): State<Shared>,
    headers: HeaderMap,
    Path(token): Path<String>,
) -> Response {
    match app.recording_by_token(&token) {
        Ok(rec) => serve_recording_file(&app, &headers, &rec),
        Err(_) => not_found(),
    }
}

// ---------- static files ----------

pub async fn handle_static(Path(path): Path<String>) -> Response {
    let clean = path.trim_start_matches('/');
    let Some(file) = crate::render::StaticFiles::get(clean) else {
        return not_found();
    };
    let content_type = match clean.rsplit('.').next() {
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(file.data.into_owned()))
        .unwrap()
}

/// Directory holding the React app build, served on the root
/// paths since the cutover phase. The image carries the build
/// at /app-dist; local runs point the variable at app/dist.
pub fn app_dir() -> std::path::PathBuf {
    let dir = std::env::var("PRAELUDIUM_APP_DIR").unwrap_or_default();
    if dir.is_empty() {
        std::path::PathBuf::from("/app-dist")
    } else {
        std::path::PathBuf::from(dir)
    }
}

/// Resolve one asset path inside the build directory. Only a
/// real file resolves: a missing asset and a traversal attempt
/// resolve to nothing, never to the entry document.
pub fn app_asset_file(dir: &std::path::Path, path: &str) -> Option<std::path::PathBuf> {
    let clean = path.trim_matches('/');
    if clean.is_empty() || clean.split('/').any(|part| part == ".." || part == ".") {
        return None;
    }
    let candidate = dir.join(clean);
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub fn app_content_type(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("webmanifest") => "application/manifest+json",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        _ => "application/octet-stream",
    }
}

fn serve_app_file(file: &std::path::Path) -> Response {
    let Ok(bytes) = std::fs::read(file) else {
        return not_found();
    };
    let immutable = file
        .parent()
        .and_then(|p| p.file_name())
        .is_some_and(|name| name == "assets");
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, app_content_type(file))
        .header(
            header::CACHE_CONTROL,
            if immutable {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            },
        )
        .body(Body::from(bytes))
        .unwrap()
}

/// The app entry document, on every client route.
pub async fn handle_app_entry(State(dir): State<Arc<std::path::PathBuf>>) -> Response {
    let index = dir.join("index.html");
    if index.is_file() {
        serve_app_file(&index)
    } else {
        not_found()
    }
}

/// One build asset or root file (manifest, icons, favicon).
/// A missing file is a 404, never the entry document.
pub async fn handle_app_asset(
    State(dir): State<Arc<std::path::PathBuf>>,
    uri: axum::http::Uri,
) -> Response {
    match app_asset_file(&dir, uri.path()) {
        Some(file) => serve_app_file(&file),
        None => not_found(),
    }
}

/// The parallel /app/ surface of the previous phase redirects
/// permanently to the equivalent root path, query kept.
pub async fn handle_app_redirect(Path(path): Path<String>, uri: axum::http::Uri) -> Response {
    let clean = path.trim_matches('/');
    let mut to = if clean.is_empty() {
        "/".to_string()
    } else {
        format!("/{clean}")
    };
    if let Some(query) = uri.query() {
        to += "?";
        to += query;
    }
    redirect(StatusCode::MOVED_PERMANENTLY, &to, true)
}

pub async fn handle_app_redirect_root(uri: axum::http::Uri) -> Response {
    handle_app_redirect(Path(String::new()), uri).await
}

// ---------- router ----------

/// Substitute the {param} placeholders of a redirect target with
/// the values captured by the legacy pattern, and keep the query.
pub fn fill_path(to: &str, params: &HashMap<String, String>, raw_query: &str) -> String {
    let mut out = to.to_string();
    for name in ["id", "date", "linkID"] {
        if let Some(value) = params.get(name) {
            out = out.replace(&format!("{{{name}}}"), value);
        }
    }
    if !raw_query.is_empty() {
        out += "?";
        out += raw_query;
    }
    out
}

fn legacy_get(to: &'static str) -> axum::routing::MethodRouter<Shared> {
    axum::routing::get(
        move |Path(params): Path<HashMap<String, String>>, uri: axum::http::Uri| async move {
            redirect(
                StatusCode::MOVED_PERMANENTLY,
                &fill_path(to, &params, uri.query().unwrap_or("")),
                true,
            )
        },
    )
}

fn legacy_post(to: &'static str) -> axum::routing::MethodRouter<Shared> {
    axum::routing::post(
        move |Path(params): Path<HashMap<String, String>>, uri: axum::http::Uri| async move {
            redirect(
                StatusCode::PERMANENT_REDIRECT,
                &fill_path(to, &params, uri.query().unwrap_or("")),
                false,
            )
        },
    )
}

/// Legacy Italian GET paths, kept as permanent redirects so old
/// bookmarks keep working. The POST forwards dropped at the
/// cutover (spec Q-8): no form posts to them after the port.
const LEGACY_GET: [(&str, &str); 9] = [
    ("/pezzi", "/pieces"),
    ("/pezzi/{id}/modifica", "/pieces/{id}/edit"),
    ("/concorsi", "/auditions"),
    ("/concorsi/{id}", "/auditions/{id}"),
    ("/concorsi/{id}/modifica", "/auditions/{id}/edit"),
    ("/diario", "/diary"),
    ("/diario/giorno/{date}", "/diary/day/{date}"),
    ("/diario/pezzo/{id}", "/diary/piece/{id}"),
    ("/impostazioni", "/settings"),
];

fn fallback_404(headers: HeaderMap, uri: axum::http::Uri) -> Response {
    if uri.path() == "/api" || uri.path().starts_with("/api/") {
        crate::api::error_response(OpError::not_found(&req_lang(&headers)))
    } else {
        not_found()
    }
}

/// Build the production route table after the cutover: the
/// React app on the root paths, the JSON API, the public share
/// routes, the legacy GET redirects, and the /app/ redirects.
/// The HTML interface no longer serves; its handlers stay in
/// the tree, unmounted, until the retire phase removes them
/// with the templates. The embedded /static/ files stay until
/// then too, so an installed manifest instance keeps its icons
/// while it updates to the app manifest at the root.
pub fn router(app: Shared) -> axum::Router {
    router_with_app_dir(app, app_dir())
}

pub fn router_with_app_dir(app: Shared, dir: std::path::PathBuf) -> axum::Router {
    use axum::routing::get;
    let spa = axum::Router::new()
        .route("/", get(handle_app_entry))
        .route("/pieces", get(handle_app_entry))
        .route("/auditions", get(handle_app_entry))
        .route("/auditions/{id}", get(handle_app_entry))
        .route("/auditions/{id}/readiness", get(handle_app_entry))
        .route("/auditions/{id}/mock", get(handle_app_entry))
        .route("/auditions/{id}/mock/{mockID}", get(handle_app_entry))
        .route("/diary", get(handle_app_entry))
        .route("/diary/day/{date}", get(handle_app_entry))
        .route("/diary/piece/{id}", get(handle_app_entry))
        .route("/settings", get(handle_app_entry))
        .route("/assets/{*path}", get(handle_app_asset))
        .route("/favicon.svg", get(handle_app_asset))
        .route("/manifest.webmanifest", get(handle_app_asset))
        .route("/icon-192.png", get(handle_app_asset))
        .route("/icon-512.png", get(handle_app_asset))
        .route("/icon-maskable-512.png", get(handle_app_asset))
        .route("/icon-monochrome-512.png", get(handle_app_asset))
        .with_state(Arc::new(dir));
    let mut r = axum::Router::new()
        .route("/static/{*path}", get(handle_static))
        .route("/app", get(handle_app_redirect_root))
        .route("/app/", get(handle_app_redirect_root))
        .route("/app/{*path}", get(handle_app_redirect))
        .route("/share/{token}", get(handle_shared_page))
        .route("/share/{token}/audio", get(handle_shared_audio));
    for (pattern, to) in LEGACY_GET {
        r = r.route(pattern, legacy_get(to));
    }
    r.with_state(app.clone())
        .merge(spa)
        .merge(crate::api::router(app))
        .fallback(
            |headers: HeaderMap, uri: axum::http::Uri| async move { fallback_404(headers, uri) },
        )
}

/// The pre-cutover HTML route table, pages, form posts, and
/// legacy POST forwards included. Production no longer mounts
/// it; the route tests keep it exercised until the retire
/// phase deletes the HTML handlers and their tests together.
pub fn html_router(app: Shared) -> axum::Router {
    use axum::routing::{get, post};
    let mut r = axum::Router::new()
        .route("/static/{*path}", get(handle_static))
        .route("/", get(handle_today))
        .route("/availability", post(handle_add_availability))
        .route("/availability/delete", post(handle_del_availability))
        .route("/session", post(handle_session))
        .route("/session/skip", post(handle_skip_session))
        .route("/pieces", get(handle_pieces))
        .route("/pieces/{id}/baseline", post(handle_set_baseline))
        .route("/pieces/{id}/recordings", post(handle_upload_recording))
        .route("/auditions", get(handle_auditions))
        .route("/auditions/reorder", post(handle_reorder_auditions))
        .route("/auditions/{id}", get(handle_audition_detail))
        .route("/auditions/{id}/enrollment", post(handle_toggle_enrollment))
        .route(
            "/auditions/{id}/mock",
            get(handle_mock_setup).post(handle_mock_create),
        )
        .route("/auditions/{id}/mock/{mockID}", get(handle_mock_run))
        .route("/auditions/{id}/mock/{mockID}/rate", post(handle_mock_rate))
        .route("/auditions/{id}/mock/{mockID}/skip", post(handle_mock_skip))
        .route(
            "/auditions/{id}/mock/{mockID}/delete",
            post(handle_mock_delete),
        )
        .route("/auditions/{id}/readiness", get(handle_readiness))
        .route("/diary", get(handle_diary))
        .route("/diary/day/{date}", get(handle_diary_day))
        .route("/diary/piece/{id}", get(handle_piece_detail))
        .route("/settings", get(handle_settings).post(handle_save_settings))
        .route("/settings/language", post(handle_set_language))
        .route("/recordings/{id}/audio", get(handle_recording_audio))
        .route("/recordings/{id}/delete", post(handle_delete_recording))
        .route("/recordings/{id}/share", post(handle_share_recording))
        .route("/recordings/{id}/share/revoke", post(handle_revoke_share))
        .route("/share/{token}", get(handle_shared_page))
        .route("/share/{token}/audio", get(handle_shared_audio));
    for (pattern, to) in LEGACY_GET {
        r = r.route(pattern, legacy_get(to));
    }
    let legacy_post_forwards: [(&str, &str); 16] = [
        ("/pezzi", "/pieces"),
        ("/pezzi/{id}/modifica", "/pieces/{id}/edit"),
        ("/pezzi/{id}/valutazione", "/pieces/{id}/baseline"),
        ("/pezzi/{id}/archivia", "/pieces/{id}/archive"),
        ("/pezzi/{id}/ripristina", "/pieces/{id}/restore"),
        ("/concorsi", "/auditions"),
        ("/concorsi/{id}", "/auditions/{id}"),
        ("/concorsi/{id}/link", "/auditions/{id}/links"),
        (
            "/concorsi/{id}/link/{linkID}/elimina",
            "/auditions/{id}/links/{linkID}/delete",
        ),
        ("/concorsi/{id}/archivia", "/auditions/{id}/archive"),
        ("/concorsi/{id}/ripristina", "/auditions/{id}/restore"),
        ("/disponibilita", "/availability"),
        ("/disponibilita/elimina", "/availability/delete"),
        ("/sessione", "/session"),
        ("/sessione/salta", "/session/skip"),
        ("/impostazioni", "/settings"),
    ];
    for (pattern, to) in legacy_post_forwards {
        r = r.route(pattern, legacy_post(to));
    }
    r.with_state(app.clone())
        .merge(crate::api::router(app))
        .fallback(
            |headers: HeaderMap, uri: axum::http::Uri| async move { fallback_404(headers, uri) },
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_asset_file_resolution() {
        let dir = std::env::temp_dir().join(format!("praeludium-app-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "entry").unwrap();
        std::fs::write(dir.join("assets/index-abc.js"), "js").unwrap();
        assert_eq!(
            app_asset_file(&dir, "/assets/index-abc.js"),
            Some(dir.join("assets/index-abc.js"))
        );
        assert_eq!(
            app_asset_file(&dir, "/index.html"),
            Some(dir.join("index.html"))
        );
        // A client route is not a file: the entry serves only on
        // the named app routes, never as an asset fallback.
        assert_eq!(app_asset_file(&dir, "/auditions/3"), None);
        assert_eq!(app_asset_file(&dir, "/assets/missing.js"), None);
        assert_eq!(app_asset_file(&dir, "/../secret"), None);
        assert_eq!(app_asset_file(&dir, "/"), None);
        assert_eq!(
            app_content_type(&dir.join("index.html")),
            "text/html; charset=utf-8"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hhmm_parsing_bounds() {
        assert_eq!(parse_hhmm("09:30"), Some(570));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("9:60"), None);
        assert_eq!(parse_hhmm("abc"), None);
        assert_eq!(parse_hhmm("1:2:3"), None);
    }

    #[test]
    fn form_merging_body_wins() {
        let form = FormData::merged(b"a=body&b=1", "a=query&c=2");
        assert_eq!(form.get("a"), "body");
        assert_eq!(form.get("b"), "1");
        assert_eq!(form.get("c"), "2");
        assert_eq!(form.int("missing", 7), 7);
        assert_eq!(form.int("b", 0), 1);
    }

    #[test]
    fn fill_path_substitutes_and_keeps_query() {
        let mut params = HashMap::new();
        params.insert("id".to_string(), "7".to_string());
        assert_eq!(
            fill_path("/pieces/{id}/edit", &params, "x=1"),
            "/pieces/7/edit?x=1"
        );
        assert_eq!(fill_path("/diary", &params, ""), "/diary");
    }

    #[test]
    fn remaining_today_windows() {
        let avail = vec![
            Availability {
                start_min: 600,
                end_min: 660,
                kind: "free".into(),
                ..Default::default()
            },
            Availability {
                start_min: 700,
                end_min: 800,
                kind: "free".into(),
                ..Default::default()
            },
            Availability {
                start_min: 800,
                end_min: 900,
                kind: "busy".into(),
                ..Default::default()
            },
        ];
        // At 10:30 (630): first window counts 30, second counts 100.
        assert_eq!(remaining_today(&avail, 630), 130);
        assert_eq!(remaining_today(&avail, 900), 0);
    }

    #[test]
    fn sparkline_geometry() {
        let pts = vec![
            ConfPoint {
                date: "2026-10-01".into(),
                conf: 1,
            },
            ConfPoint {
                date: "2026-10-02".into(),
                conf: 5,
            },
        ];
        let spark = build_sparkline(&pts);
        assert_eq!(spark.points.len(), 2);
        assert_eq!(spark.points[0].y, "86.0");
        assert_eq!(spark.points[1].y, "10.0");
        assert_eq!(spark.grid.len(), 5);
        assert!(!spark.single);
    }

    #[test]
    fn filter_parsing_and_href() {
        let sel = parse_audition_filter("1, 3,xx,0");
        assert_eq!(sel.len(), 2);
        assert_eq!(audition_filter_href(&sel), "/diary?c=1,3");
        assert_eq!(audition_filter_href(&HashSet::new()), "/diary");
    }

    #[test]
    fn diary_page_href_keeps_selection() {
        let empty: HashSet<i64> = HashSet::new();
        assert_eq!(diary_page_href(&empty, 1), "/diary");
        assert_eq!(diary_page_href(&empty, 2), "/diary?page=2");
        let sel = parse_audition_filter("3,1");
        assert_eq!(diary_page_href(&sel, 1), "/diary?c=1,3");
        assert_eq!(diary_page_href(&sel, 2), "/diary?c=1,3&page=2");
    }

    // ---------- coverage batch: helpers ----------

    fn test_app() -> App {
        App {
            db: std::sync::Mutex::new(crate::db::open_memory().unwrap()),
            data_dir: std::path::PathBuf::from("/tmp"),
            current_user_id: crate::db::SEEDED_USER_ID,
        }
    }

    fn seed_audition(app: &App, date: &str, weight: i64) -> i64 {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT OR IGNORE INTO theaters (name, short_name, city)
            VALUES ('Aud', 'Aud', '')",
            [],
        )
        .unwrap();
        let theater_id: i64 = db
            .query_row(
                "SELECT id FROM theaters WHERE short_name = 'Aud'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        db.execute(
            "INSERT INTO auditions (theater_id, instrument_id, role_id, audition_date)
            VALUES (?, 3, 4, ?)",
            params![theater_id, date],
        )
        .unwrap();
        let id = db.last_insert_rowid();
        // The seed models an audition the user is enrolled in,
        // with the given priority weight.
        crate::db::ensure_test_user(&db).unwrap();
        db.execute(
            "INSERT INTO enrollments (user_id, audition_id, weight) VALUES (?, ?, ?)",
            params![crate::db::SEEDED_USER_ID, id, weight],
        )
        .unwrap();
        id
    }

    fn seed_piece(app: &App, difficulty: i64) -> i64 {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO pieces (composer, work, difficulty) VALUES ('Comp', 'Work', ?)",
            params![difficulty],
        )
        .unwrap();
        db.last_insert_rowid()
    }

    fn link(app: &App, piece: i64, audition: i64) {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO piece_audition (piece_id, audition_id) VALUES (?, ?)",
            params![piece, audition],
        )
        .unwrap();
    }

    fn link_optional(app: &App, piece: i64, audition: i64) {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO piece_audition (piece_id, audition_id, optional, cluster) VALUES (?, ?, 1, 'concerto')",
            params![piece, audition],
        )
        .unwrap();
    }

    fn seed_session(app: &App, date: &str, piece: i64, minutes: i64, conf: i64, note: &str) {
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO sessions (date, piece_id, minutes, confidence, note) VALUES (?, ?, ?, ?, ?)",
            params![date, piece, minutes, conf, note],
        )
        .unwrap();
    }

    #[test]
    fn error_and_render_helpers() {
        let resp = err500(&"boom");
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let headers = HeaderMap::new();
        let resp = render(&headers, "no-such-page.html", serde_json::json!({}));
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let resp = render(&headers, "layout.html", serde_json::json!({}));
        assert_eq!(resp.status(), StatusCode::OK);
    }

    #[test]
    fn cookie_and_lang_edges() {
        let mut headers = HeaderMap::new();
        assert_eq!(cookie_value(&headers, "lang"), None);
        headers.insert(
            header::COOKIE,
            axum::http::HeaderValue::from_static("a=1; lang=it; b=2"),
        );
        assert_eq!(cookie_value(&headers, "lang"), Some("it".to_string()));
        assert_eq!(cookie_value(&headers, "missing"), None);
        assert_eq!(req_lang(&headers), "it");
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            axum::http::HeaderValue::from_static("bare; lang = de "),
        );
        assert_eq!(cookie_value(&headers, "lang"), Some("de".to_string()));
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT_LANGUAGE,
            axum::http::HeaderValue::from_static("fr;q=0.9"),
        );
        assert_eq!(req_lang(&headers), "fr");
        let mut headers = HeaderMap::new();
        headers.insert(
            header::COOKIE,
            axum::http::HeaderValue::from_bytes(&[0xff, 0xfe]).unwrap(),
        );
        assert_eq!(cookie_value(&headers, "lang"), None);
        assert_eq!(req_lang(&headers), "en");
    }

    #[test]
    fn form_value_edges() {
        let form = FormData::query_only("n=abc&m=&ids=1&ids=x&ids=3&ids=2");
        assert_eq!(form.int("n", 9), 9);
        assert_eq!(form.int("m", 9), 9);
        assert_eq!(form.ids("ids"), vec![1, 3, 2]);
        assert_eq!(form.get_all("ids"), vec!["1", "x", "3", "2"]);
        assert_eq!(path_id("0"), None);
        assert_eq!(path_id("-3"), None);
        assert_eq!(path_id("7"), Some(7));
        assert_eq!(parse_hhmm(""), None);
        assert_eq!(parse_hhmm("09:05"), Some(545));
    }

    #[test]
    fn or_404_and_valued_ids() {
        let app = test_app();
        let a1 = seed_audition(&app, "2027-01-08", 3);
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 3);
        assert!(app.piece_or_404(&p1.to_string()).is_ok());
        assert!(app.piece_or_404("abc").is_err());
        assert!(app.piece_or_404("999").is_err());
        assert!(app.audition_or_404(&a1.to_string(), "2026-10-20").is_ok());
        assert!(app.audition_or_404("0", "2026-10-20").is_err());
        assert!(app.audition_or_404("999", "2026-10-20").is_err());
        assert!(app.valued_piece_ids().unwrap().is_empty());
        seed_session(&app, "2026-10-19", p1, 0, 0, "baseline");
        seed_session(&app, "2026-10-19", p2, 10, 0, "");
        let valued = app.valued_piece_ids().unwrap();
        assert!(valued.contains(&p1));
        assert!(valued.contains(&p2));
    }

    // ---------- coverage batch: plan machinery ----------

    fn audition(id: i64, date: &str, weight: i64) -> Audition {
        Audition {
            id,
            name: format!("Aud{id}"),
            date: date.to_string(),
            weight,
            enrolled: true,
            ..Default::default()
        }
    }

    #[test]
    fn upcoming_filters_and_nearest() {
        let p = Piece {
            auditions: vec![
                audition(1, "2026-01-01", 3),
                audition(2, "2026-10-19", 3),
                Audition {
                    enrolled: false,
                    ..audition(5, "2026-10-21", 5)
                },
                audition(3, "2026-10-25", 4),
                audition(4, "2026-10-22", 5),
            ],
            ..Default::default()
        };
        let (upcoming, weights, days) = upcoming_auditions(&p, "2026-10-20").unwrap();
        assert_eq!(upcoming.len(), 2);
        assert_eq!(weights, vec![4, 5]);
        assert_eq!(days, 2);
        let p = Piece::default();
        let (upcoming, _, days) = upcoming_auditions(&p, "2026-10-20").unwrap();
        assert!(upcoming.is_empty());
        assert_eq!(days, -1);
    }

    #[test]
    fn sort_plan_items_tie_breaks() {
        let item = |id: i64, score: f64, base: f64| PlanItem {
            piece: Piece {
                id,
                ..Default::default()
            },
            score,
            base,
            ..Default::default()
        };
        let mut items = vec![item(1, 1.0, 1.0), item(2, 3.0, 1.0), item(3, 3.0, 2.0)];
        sort_plan_items(&mut items);
        assert_eq!(items[0].piece.id, 3);
        assert_eq!(items[1].piece.id, 2);
        let mut items = vec![item(5, 2.0, 2.0), item(2, 2.0, 2.0)];
        sort_plan_items(&mut items);
        assert_eq!(items[0].piece.id, 2);
        let mut items = vec![item(1, f64::NAN, 1.0), item(2, 1.0, 0.5)];
        sort_plan_items(&mut items);
        assert_eq!(items[0].piece.id, 1);
    }

    #[test]
    fn score_piece_and_build_plan() {
        let app = test_app();
        let a1 = seed_audition(&app, "2026-11-01", 4);
        let a2 = seed_audition(&app, "2026-01-01", 4);
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 2);
        link(&app, p1, a1);
        link(&app, p2, a2);
        let coeffs = app.get_coeffs().unwrap();
        let plan = app.build_plan("2026-10-20").unwrap();
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].piece.id, p1);
        assert!(!plan[0].conf_rated);
        assert_eq!(plan[0].conf, 2.5);
        assert!(plan[0].since_never);
        let p = app.get_piece(p1).unwrap();
        seed_session(&app, "2026-10-18", p1, 25, 4, "");
        let item = app
            .score_piece(&p, "2026-10-20", coeffs, false)
            .unwrap()
            .unwrap();
        assert!(item.conf_rated);
        assert_eq!(item.conf, 4.0);
        assert_eq!(item.since, 2);
        seed_session(&app, "2026-10-20", p1, 0, 0, "skipped");
        assert!(
            app.score_piece(&p, "2026-10-20", coeffs, false)
                .unwrap()
                .is_none()
        );
        let item = app
            .score_piece(&p, "2026-10-20", coeffs, true)
            .unwrap()
            .unwrap();
        assert!(!item.practiced);
        seed_session(&app, "2026-10-20", p1, 15, 0, "");
        let item = app
            .score_piece(&p, "2026-10-20", coeffs, true)
            .unwrap()
            .unwrap();
        assert!(item.practiced);
        assert_eq!(item.logged, 15);
    }

    #[test]
    fn practiced_piece_ranks_lower_in_build_plan() {
        let app = test_app();
        let a1 = seed_audition(&app, "2027-01-08", 4);
        let p1 = seed_piece(&app, 1);
        let p2 = seed_piece(&app, 1);
        link(&app, p1, a1);
        link(&app, p2, a1);
        // Both rated 3: p1 last practiced three days ago,
        // p2 never practiced, so p2 ranks first.
        seed_session(&app, "2026-10-19", p1, 0, 3, "baseline");
        seed_session(&app, "2026-10-19", p2, 0, 3, "baseline");
        seed_session(&app, "2026-10-17", p1, 20, 3, "");
        let plan = app.build_plan("2026-10-20").unwrap();
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].piece.id, p2);
        assert_eq!(plan[1].piece.id, p1);
        let before = plan[0].score;
        // A session today resets the recency of p2 to its
        // minimum, so p2 drops below p1.
        seed_session(&app, "2026-10-20", p2, 20, 3, "");
        let plan = app.build_plan("2026-10-20").unwrap();
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0].piece.id, p1);
        assert_eq!(plan[1].piece.id, p2);
        assert!(plan[1].score < before);
    }

    #[test]
    fn build_plan_groups_by_segment_scope() {
        let app = test_app();
        let a1 = seed_audition(&app, "2026-11-01", 4);
        let a2 = seed_audition(&app, "2026-11-15", 3);
        let a3 = seed_audition(&app, "2026-12-01", 2);
        let p1 = seed_piece(&app, 3);
        link(&app, p1, a1);
        link(&app, p1, a2);
        link(&app, p1, a3);
        {
            let db = app.db.lock().unwrap();
            db.execute(
                "INSERT INTO segments (id, piece_id, alias) VALUES (30, ?, 'Cadenza'), (31, ?, 'Finale')",
                params![p1, p1],
            )
            .unwrap();
            db.execute(
                "INSERT INTO link_segments (piece_id, audition_id, segment_id) VALUES (?, ?, 30), (?, ?, 30), (?, ?, 31)",
                params![p1, a1, p1, a2, p1, a3],
            )
            .unwrap();
            db.execute(
                "INSERT INTO sessions (date, piece_id, minutes, confidence, note, segment_id) VALUES \
                 ('2026-10-18', ?, 20, 5, '', 30), ('2026-10-19', ?, 10, 1, '', 31), ('2026-10-10', ?, 5, 3, '', NULL)",
                params![p1, p1, p1],
            )
            .unwrap();
        }
        let plan = app.build_plan("2026-10-20").unwrap();
        // Two scopes of one piece: {10} for auditions 1 and 2,
        // {11} for audition 3. Equal scopes merge into one item.
        assert_eq!(plan.len(), 2);
        let a = plan
            .iter()
            .find(|it| it.segments.len() == 1 && it.segments[0].id == 30)
            .unwrap();
        assert_eq!(a.upcoming.len(), 2);
        assert_eq!(a.base, 7.0);
        assert_eq!(a.segments[0].label, "Cadenza");
        // Scope inputs: the segment session is the newest that
        // counts toward {10}; the {11} session does not leak in.
        assert_eq!(a.conf, 5.0);
        assert_eq!(a.since, 2);
        let b = plan
            .iter()
            .find(|it| it.segments.len() == 1 && it.segments[0].id == 31)
            .unwrap();
        assert_eq!(b.upcoming.len(), 1);
        assert_eq!(b.base, 2.0);
        assert_eq!(b.conf, 1.0);
        assert_eq!(b.since, 1);
        // A whole-piece session counts toward every scope: it
        // is older than both segment sessions here, so it moves
        // neither confidence. Logging one today practices both.
        seed_session(&app, "2026-10-20", p1, 15, 0, "");
        let plan = app.build_plan("2026-10-20").unwrap();
        assert!(plan.iter().all(|it| it.practiced && it.logged == 15));
    }

    #[test]
    fn audition_readiness_rows() {
        let app = test_app();
        seed_audition(&app, "2026-01-01", 3);
        let a2 = seed_audition(&app, "2027-01-08", 3);
        seed_audition(&app, "2027-02-01", 3);
        let p1 = seed_piece(&app, 3);
        link(&app, p1, a2);
        let pieces = vec![Piece {
            id: p1,
            auditions: vec![audition(a2, "2027-01-08", 3)],
            ..Default::default()
        }];
        let rows = app.audition_readiness("2026-10-20", &pieces, "en").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, a2);
        assert_eq!(rows[0].pieces, 1);
    }

    #[test]
    fn audition_readiness_counts_a_cluster_once_at_its_best() {
        let app = test_app();
        let a2 = seed_audition(&app, "2027-01-08", 3);
        let p1 = seed_piece(&app, 1);
        let p2 = seed_piece(&app, 1);
        let p3 = seed_piece(&app, 1);
        let p4 = seed_piece(&app, 1);
        let p5 = seed_piece(&app, 1);
        link_optional(&app, p1, a2);
        link_optional(&app, p2, a2);
        link_optional(&app, p3, a2);
        link(&app, p4, a2);
        link(&app, p5, a2);
        // Zero-minute ratings carry confidence only: 0.6, 0.3.
        seed_session(&app, "2026-10-19", p1, 0, 5, "");
        seed_session(&app, "2026-10-19", p2, 0, 3, "");
        // 36 minutes at confidence 5 is 0.8; 12 minutes at
        // confidence 3 is 0.4. Both sit one day before today,
        // so neither decays nor leaves the recent window.
        seed_session(&app, "2026-10-19", p4, 36, 5, "");
        seed_session(&app, "2026-10-19", p5, 12, 3, "");
        let pieces = app.list_pieces(0, "", "").unwrap();
        let rows = app.audition_readiness("2026-10-20", &pieces, "en").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, a2);
        assert_eq!(rows[0].pieces, 5);
        assert_eq!(rows[0].pct, 60, "mean over units: (0.6 + 0.8 + 0.4) / 3");
    }

    #[test]
    fn audition_readiness_rounds_the_mean() {
        let app = test_app();
        let a2 = seed_audition(&app, "2027-01-08", 3);
        let p1 = seed_piece(&app, 1);
        let p2 = seed_piece(&app, 1);
        let p3 = seed_piece(&app, 1);
        link(&app, p1, a2);
        link(&app, p2, a2);
        link(&app, p3, a2);
        // 0.6, 0.6 and 0.8 average to 2/3: rounded 67, truncated 66.
        seed_session(&app, "2026-10-19", p1, 0, 5, "");
        seed_session(&app, "2026-10-19", p2, 0, 5, "");
        seed_session(&app, "2026-10-19", p3, 36, 5, "");
        let pieces = app.list_pieces(0, "", "").unwrap();
        let rows = app.audition_readiness("2026-10-20", &pieces, "en").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].pct, 67, "mean 2/3 rounds to 67, like the pins");
    }

    // ---------- coverage batch: forecaster ----------

    fn forecast_input(id: i64, auds: Vec<Audition>, conf: f64, last: &str) -> ForecastInput {
        forecast_input_diff(id, auds, conf, last, 3)
    }

    fn forecast_input_diff(
        id: i64,
        auds: Vec<Audition>,
        conf: f64,
        last: &str,
        diff: i64,
    ) -> ForecastInput {
        ForecastInput {
            id,
            auditions: auds,
            conf,
            diff,
            last: last.to_string(),
        }
    }

    fn forecaster(inputs: Vec<ForecastInput>) -> PlanForecaster {
        PlanForecaster {
            coeffs: test_app().get_coeffs().unwrap(),
            inputs,
            lang: "en".to_string(),
        }
    }

    #[test]
    fn score_on_windows() {
        let f = forecaster(vec![]);
        let past = forecast_input(1, vec![audition(1, "2026-01-01", 3)], 3.0, "");
        assert!(f.score_on(&past, "2026-10-20").unwrap().is_none());
        let future = forecast_input(1, vec![audition(1, "2026-11-01", 3)], 3.0, "");
        assert!(f.score_on(&future, "2026-10-20").unwrap().is_some());
        let ahead = forecast_input(1, vec![audition(1, "2026-11-01", 3)], 3.0, "2026-12-01");
        assert!(f.score_on(&ahead, "2026-10-20").unwrap().is_some());
        let two = forecast_input(
            1,
            vec![audition(1, "2026-12-01", 3), audition(2, "2026-10-25", 3)],
            3.0,
            "2026-10-10",
        );
        assert!(f.score_on(&two, "2026-10-20").unwrap().is_some());
    }

    #[test]
    fn entry_date_paths() {
        let target = forecast_input(7, vec![audition(1, "2026-10-30", 5)], 2.0, "");
        let f = forecaster(vec![target.clone()]);
        let (day, _, reason) = f.entry_date(7, "2026-10-20").unwrap();
        assert_eq!(day, "2026-10-21");
        assert!(reason.contains("Aud1"));
        let (day, score, reason) = f.entry_date(99, "2026-10-20").unwrap();
        assert_eq!(day, "");
        assert_eq!(score, 0.0);
        assert_eq!(reason, "");
        // Rivals hold their audition tomorrow; once it passes, the
        // target enters and the reason names the rival event.
        let weak = forecast_input_diff(7, vec![audition(1, "2026-10-30", 5)], 5.0, "2026-10-20", 1);
        let mut inputs: Vec<ForecastInput> = (11..=18)
            .map(|i| forecast_input_diff(i, vec![audition(100 + i, "2026-10-21", 5)], 1.0, "", 5))
            .collect();
        inputs.push(weak);
        let f = forecaster(inputs);
        let (day, _, reason) = f.entry_date(7, "2026-10-20").unwrap();
        assert_eq!(day, "2026-10-22");
        assert!(reason.contains("Aud111"));
        // Nine stronger rivals share the target's audition day: the
        // target never enters in time.
        let weak = forecast_input_diff(7, vec![audition(1, "2026-10-30", 5)], 5.0, "2026-10-20", 1);
        let mut inputs: Vec<ForecastInput> = (21..=29)
            .map(|i| forecast_input_diff(i, vec![audition(200 + i, "2026-10-30", 5)], 1.0, "", 5))
            .collect();
        inputs.push(weak);
        let f = forecaster(inputs);
        let (day, _, _) = f.entry_date(7, "2026-10-20").unwrap();
        assert_eq!(day, "");
    }

    #[test]
    fn entry_date_stops_when_the_piece_expires() {
        let target =
            forecast_input_diff(7, vec![audition(1, "2026-10-21", 5)], 5.0, "2026-10-20", 1);
        let mut inputs: Vec<ForecastInput> = (21..=29)
            .map(|i| forecast_input_diff(i, vec![audition(300 + i, "2026-10-25", 5)], 1.0, "", 5))
            .collect();
        inputs.push(target);
        let f = forecaster(inputs);
        let (day, _, _) = f.entry_date(7, "2026-10-20").unwrap();
        assert_eq!(day, "");
    }

    #[test]
    fn forecaster_snapshots_inputs() {
        let app = test_app();
        let a1 = seed_audition(&app, "2026-11-01", 4);
        let a2 = seed_audition(&app, "2026-01-01", 4);
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 2);
        let p3 = seed_piece(&app, 1);
        link(&app, p1, a1);
        link(&app, p2, a2);
        link(&app, p3, a1);
        seed_session(&app, "2026-10-18", p1, 25, 4, "");
        seed_session(&app, "2026-10-19", p1, 10, 0, "");
        let f = app.new_plan_forecaster("2026-10-20").unwrap();
        assert_eq!(f.inputs.len(), 2);
        let one = f.inputs.iter().find(|i| i.id == p1).unwrap();
        assert_eq!(one.conf, 4.0);
        assert_eq!(one.last, "2026-10-19");
        let three = f.inputs.iter().find(|i| i.id == p3).unwrap();
        assert_eq!(three.conf, 2.5);
        assert_eq!(three.last, "");
    }

    #[test]
    fn upload_mock_item_ownership() {
        let app = test_app();
        let a1 = seed_audition(&app, "2027-01-08", 3);
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 3);
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO mocks (id, audition_id, date) VALUES (1, ?, '2026-10-20')",
            params![a1],
        )
        .unwrap();
        db.execute(
            "INSERT INTO mock_items (id, mock_id, piece_id, position) VALUES (1, 1, ?, 1), (2, 1, ?, 2)",
            params![p1, p2],
        )
        .unwrap();
        drop(db);
        let fields = |v: &str| {
            let mut m = HashMap::new();
            m.insert("mock_item_id".to_string(), v.to_string());
            m
        };
        assert_eq!(upload_mock_item(&app, &fields(" 1 "), p1), Some(1));
        assert_eq!(upload_mock_item(&app, &fields("2"), p1), None);
        assert_eq!(upload_mock_item(&app, &fields("x"), p1), None);
        assert_eq!(upload_mock_item(&app, &fields(""), p1), None);
        assert_eq!(upload_mock_item(&app, &fields("99"), p1), None);
        assert_eq!(upload_mock_item(&app, &HashMap::new(), p1), None);
    }

    // ---------- coverage batch: today plan sections ----------

    fn plan_item(id: i64, minutes: i64, practiced: bool) -> PlanItem {
        PlanItem {
            piece: Piece {
                id,
                composer: format!("C{id}"),
                work: format!("W{id}"),
                ..Default::default()
            },
            minutes,
            practiced,
            ..Default::default()
        }
    }

    #[test]
    fn auto_skip_drops_the_tail() {
        let app = test_app();
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 3);
        let p3 = seed_piece(&app, 3);
        let items = vec![
            plan_item(p1, 60, false),
            plan_item(p2, 60, false),
            plan_item(p3, 60, false),
        ];
        let kept = app
            .auto_skip_overflow(items, 60, AUTO_SKIP_GRACE_MIN, "2026-10-20")
            .unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].piece.id, p1);
        let marks = app.skip_markers_today("2026-10-20").unwrap();
        assert_eq!(marks.get(&p3), Some(&true));
        assert_eq!(marks.get(&p2), Some(&true));
        let items = vec![plan_item(p1, 60, true), plan_item(p2, 60, false)];
        let kept = app
            .auto_skip_overflow(items, 0, AUTO_SKIP_GRACE_MIN, "2026-10-20")
            .unwrap();
        assert_eq!(kept.len(), 1);
        assert!(kept[0].practiced);
    }

    #[test]
    fn fill_today_plan_branches() {
        let app = test_app();
        let mut data = TodayData {
            baseline: vec![Piece::default()],
            has_availability: true,
            budget: 120,
            ..Default::default()
        };
        app.fill_today_plan(&mut data, &[], "2026-10-20").unwrap();
        assert!(data.no_budget);
        assert!(data.items.is_empty());
        let mut data = TodayData {
            has_availability: true,
            budget: 0,
            ..Default::default()
        };
        app.fill_today_plan(&mut data, &[], "2026-10-20").unwrap();
        assert!(data.no_budget);
        let a1 = seed_audition(&app, "2026-11-01", 4);
        let p1 = seed_piece(&app, 3);
        link(&app, p1, a1);
        let avail = vec![Availability {
            start_min: 0,
            end_min: 1439,
            kind: "free".into(),
            ..Default::default()
        }];
        let mut data = TodayData {
            has_availability: true,
            budget: 120,
            ..Default::default()
        };
        app.fill_today_plan(&mut data, &avail, "2026-10-20")
            .unwrap();
        assert_eq!(data.items.len(), 1);
        assert_eq!(data.open_count, 1);
        assert!(data.items[0].minutes > 0);
    }

    #[test]
    fn today_sections_fill() {
        let app = test_app();
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 3);
        let p3 = seed_piece(&app, 3);
        let p4 = seed_piece(&app, 3);
        seed_session(&app, "2026-10-20", p1, 0, 0, "skipped");
        seed_session(&app, "2026-10-20", p2, 0, 0, "auto-skipped");
        seed_session(&app, "2026-10-20", p3, 0, 0, "skipped");
        seed_session(&app, "2026-10-20", p3, 0, 0, "auto-skipped");
        seed_session(&app, "2026-10-20", p4, 45, 3, "");
        let marks = app.skip_markers_today("2026-10-20").unwrap();
        assert_eq!(marks.get(&p1), Some(&false));
        assert_eq!(marks.get(&p2), Some(&true));
        assert_eq!(marks.get(&p3), Some(&false));
        let pieces = vec![
            Piece {
                id: p1,
                ..Default::default()
            },
            Piece {
                id: p2,
                ..Default::default()
            },
            Piece {
                id: p3,
                ..Default::default()
            },
            Piece {
                id: p4,
                ..Default::default()
            },
        ];
        let mut data = TodayData::default();
        let by_id = app
            .today_extra_done(&mut data, &pieces, "2026-10-20")
            .unwrap();
        assert_eq!(data.extra_done.len(), 1);
        assert_eq!(data.extra_done[0].logged, 45);
        app.today_skipped(&mut data, &by_id, "2026-10-20").unwrap();
        assert_eq!(data.skipped.len(), 3);
        assert!(!data.skipped[0].auto);
        assert!(!data.skipped[1].auto);
        assert!(data.skipped[2].auto);
        assert_eq!(data.skipped[2].p.id, p2);
        app.stamp_today_levels(&mut data).unwrap();
    }

    #[test]
    fn baseline_split_and_skipped_sort() {
        let mut data = TodayData::default();
        let pieces = vec![
            Piece {
                id: 1,
                has_active: true,
                auditions: vec![aud_link(10, true, "2099-01-01", None)],
                ..Default::default()
            },
            Piece {
                id: 2,
                has_active: true,
                auditions: vec![aud_link(10, true, "2099-01-01", None)],
                ..Default::default()
            },
            Piece {
                id: 3,
                has_active: false,
                ..Default::default()
            },
        ];
        let valued: HashSet<i64> = [2].into_iter().collect();
        fill_baseline(&mut data, &pieces, &valued);
        assert_eq!(data.baseline_total, 2);
        assert_eq!(data.baseline_done, 1);
        assert_eq!(data.baseline.len(), 1);
        let mut entries = vec![
            SkippedEntry {
                p: Piece {
                    composer: "B".into(),
                    ..Default::default()
                },
                auto: true,
            },
            SkippedEntry {
                p: Piece {
                    composer: "A".into(),
                    ..Default::default()
                },
                auto: false,
            },
        ];
        sort_skipped(&mut entries);
        assert!(!entries[0].auto);
        assert!(entries[1].auto);
    }

    /// One audition link for a baseline fixture.
    fn aud_link(id: i64, enrolled: bool, date: &str, cluster: Option<&str>) -> Audition {
        Audition {
            id,
            date: date.to_string(),
            enrolled,
            cluster: cluster.map(str::to_string),
            ..Default::default()
        }
    }

    /// One active piece for a baseline fixture.
    fn baseline_piece(id: i64, links: Vec<Audition>) -> Piece {
        Piece {
            id,
            has_active: true,
            auditions: links,
            ..Default::default()
        }
    }

    #[test]
    fn baseline_enrolled_and_cluster_filter() {
        let future = "2099-01-01";
        let past = "2000-01-01";
        let pieces = vec![
            // Only non-enrolled future links: excluded.
            baseline_piece(1, vec![aud_link(10, false, future, None)]),
            // Enrolled future link, no cluster: kept.
            baseline_piece(2, vec![aud_link(10, true, future, None)]),
            // Every enrolled link in a valued cluster: excluded.
            baseline_piece(3, vec![aud_link(11, true, future, Some("k1"))]),
            // The valued member of that cluster: excluded with it.
            baseline_piece(4, vec![aud_link(11, true, future, Some("k1"))]),
            // One link in the valued cluster, one mandatory link
            // elsewhere: kept.
            baseline_piece(
                5,
                vec![
                    aud_link(11, true, future, Some("k1")),
                    aud_link(12, true, future, None),
                ],
            ),
            // No member of this cluster is valued: both appear.
            baseline_piece(6, vec![aud_link(13, true, future, Some("k2"))]),
            baseline_piece(7, vec![aud_link(13, true, future, Some("k2"))]),
            // Past enrolled link plus future non-enrolled link:
            // only future links count, so excluded.
            baseline_piece(
                8,
                vec![
                    aud_link(10, true, past, None),
                    aud_link(10, false, future, None),
                ],
            ),
            // Valued, with an unclustered enrolled link: counted done.
            baseline_piece(9, vec![aud_link(10, true, future, None)]),
        ];
        let valued: HashSet<i64> = [4, 9].into_iter().collect();
        let mut data = TodayData::default();
        fill_baseline(&mut data, &pieces, &valued);
        assert_eq!(data.baseline_total, 5);
        assert_eq!(data.baseline_done, 1);
        let ids: Vec<i64> = data.baseline.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![2, 5, 6, 7]);
    }

    #[test]
    fn pool_plan_scores_count_member_sessions() {
        let app = test_app();
        let aid = seed_audition(&app, "2026-11-10", 4);
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 3);
        let p3 = seed_piece(&app, 3);
        link_optional(&app, p1, aid);
        link_optional(&app, p2, aid);
        link_optional(&app, p3, aid);
        {
            let db = app.db.lock().unwrap();
            db.execute(
                "INSERT INTO segments (id, piece_id, alias) VALUES (30, ?, 'Cadenza')",
                params![p1],
            )
            .unwrap();
            db.execute(
                "INSERT INTO link_segments (piece_id, audition_id, segment_id) VALUES (?, ?, 30)",
                params![p1, aid],
            )
            .unwrap();
        }
        // Two study sessions for the first member: the first sets
        // the recency, the second takes the running-minimum arm,
        // and the one dated today practices the pool.
        seed_session(&app, "2026-10-18", p1, 20, 4, "");
        seed_session(&app, "2026-10-20", p1, 20, 5, "");
        // A third member skipped today leaves the pool.
        seed_session(&app, "2026-10-20", p3, 0, 0, "skipped");
        let plan = app.build_plan("2026-10-20").unwrap();
        let pool = plan
            .iter()
            .find(|it| !it.pool.is_empty())
            .expect("pool item");
        assert_eq!(pool.base, 4.0);
        assert!(pool.practiced);
        assert_eq!(pool.pool.len(), 2);
        assert!(pool.segments.iter().any(|s| s.id == 30));
    }

    #[test]
    fn auto_skip_drops_pool_members_with_the_victim() {
        let app = test_app();
        let p1 = seed_piece(&app, 3);
        let p2 = seed_piece(&app, 3);
        let p3 = seed_piece(&app, 3);
        let mut victim = plan_item(p1, 60, false);
        victim.pool = vec![Piece {
            id: p2,
            ..Default::default()
        }];
        let items = vec![plan_item(p3, 60, true), victim];
        let kept = app
            .auto_skip_overflow(items, 0, AUTO_SKIP_GRACE_MIN, "2026-10-20")
            .unwrap();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].piece.id, p3);
        let marks = app.skip_markers_today("2026-10-20").unwrap();
        assert_eq!(marks.get(&p1), Some(&true));
        assert_eq!(marks.get(&p2), Some(&true));
    }
    #[test]
    fn pieces_pagination_helpers() {
        assert_eq!(clamp_page(1, 0, 24), (1, 1));
        assert_eq!(clamp_page(99, 49, 24), (3, 3));
        assert_eq!(clamp_page(0, 49, 24), (1, 3));
        assert_eq!(pieces_page_href("", 0, "", 1), "/pieces");
        assert_eq!(
            pieces_page_href("a b", 7, "solo", 2),
            "/pieces?q=a%20b&audition=7&kind=solo&page=2"
        );
    }

    #[test]
    fn priority_weight_scales_positions() {
        assert_eq!(priority_weight(0, 1), 5);
        let three: Vec<i64> = (0..3).map(|i| priority_weight(i, 3)).collect();
        assert_eq!(three, vec![5, 4, 3]);
        let six: Vec<i64> = (0..6).map(|i| priority_weight(i, 6)).collect();
        assert_eq!(six, vec![5, 4, 3, 2, 1, 1]);
    }

    #[test]
    fn settings_priorities_filter() {
        let rows = vec![
            Audition {
                id: 1,
                enrolled: true,
                past: false,
                ..Default::default()
            },
            Audition {
                id: 2,
                enrolled: false,
                past: false,
                ..Default::default()
            },
            Audition {
                id: 3,
                enrolled: true,
                past: true,
                ..Default::default()
            },
        ];
        let kept = settings_priorities(rows);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].id, 1);
    }
}
