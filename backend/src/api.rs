//! JSON REST API under `/api/`.
//!
//! Every operation reuses the domain builders and write cores
//! in `handlers`, so validation and domain results have one
//! home. The OpenAPI
//! document generates from these handlers and types with
//! utoipa; the app client generates from the document.

use crate::auth::AuthUser;
use crate::db;
use crate::handlers::{
    AuditionDetailData, AuditionsData, BaselineOutcome, DayData, DiaryData, MockInput, MockRunData,
    MockSetupData, OpError, OpResult, PieceDetailData, PiecesData, ReadinessData, SessionInput,
    SettingsData, Shared, TodayData, add_availability, apply_audition_order, audition_detail_data,
    auditions_data, create_mock, delete_availability, delete_mock, delete_recording,
    delete_session, diary_data, diary_day_data, language_cookie, log_session, mark_session,
    mock_run_data, mock_setup_data, parse_upload, piece_detail_data, pieces_data, rate_mock_item,
    readiness_data, recording_or_err, req_lang, revoke_share, save_settings, serve_recording_file,
    set_baseline, set_enrollment, settings_data, share_recording, skip_mock_item, store_recording,
    today_data,
};
use axum::body::Body;
use axum::extract::{Extension, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::Response;
use serde::{Deserialize, Serialize};
use utoipa::{OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

// ---------- error body ----------

/// One API failure: a stable code, the localized message
/// key the app renders, the message in the request
/// language, and its interpolation arguments.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ErrorBody {
    pub code: String,
    pub message_key: String,
    pub message: String,
    pub message_args: Vec<String>,
}

impl From<&OpError> for ErrorBody {
    fn from(err: &OpError) -> ErrorBody {
        ErrorBody {
            code: err.code.to_string(),
            message_key: err.message_key.to_string(),
            message: err.message.clone(),
            message_args: err.args.clone(),
        }
    }
}

/// The JSON response of one operation failure.
pub fn error_response(err: OpError) -> Response {
    json_response(err.status, &ErrorBody::from(&err))
}

fn json_response<T: Serialize>(status: StatusCode, value: &T) -> Response {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{}".to_string());
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap()
}

fn ok<T: Serialize>(value: &T) -> Response {
    json_response(StatusCode::OK, value)
}

fn created<T: Serialize>(value: &T) -> Response {
    json_response(StatusCode::CREATED, value)
}

fn no_content() -> Response {
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .body(Body::empty())
        .unwrap()
}

/// Read and parse one JSON request body. A malformed body
/// is the same 400 validation shape as every other failure.
async fn json_body<T: serde::de::DeserializeOwned>(
    req: axum::extract::Request,
) -> OpResult<(HeaderMap, T)> {
    let (parts, body) = req.into_parts();
    let lang = req_lang(&parts.headers);
    let bytes = axum::body::to_bytes(body, 8 << 20).await.map_err(|err| {
        OpError::literal(
            StatusCode::BAD_REQUEST,
            "invalid_body",
            "err.invalid_body",
            err.to_string(),
        )
    })?;
    let value = serde_json::from_slice(&bytes)
        .map_err(|_| OpError::bad_request(&lang, "invalid_body", "err.invalid_body"))?;
    Ok((parts.headers, value))
}

// ---------- domain types ----------

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Audition {
    pub id: i64,
    pub name: String,
    pub theater_name: String,
    pub city: String,
    pub instrument: String,
    pub role: String,
    pub obligation_role: String,
    /// YYYY-MM-DD.
    pub date: String,
    pub weight: i64,
    pub past: bool,
    pub enrolled: bool,
    pub note: String,
    /// Per-link excerpt, empty outside a piece link.
    pub excerpt: String,
    pub round_id: Option<i64>,
    pub round_name: String,
    pub segment_labels: Vec<String>,
    pub optional: bool,
    pub cluster: Option<String>,
    pub level: i64,
    pub prep: f64,
}

impl From<&db::Audition> for Audition {
    fn from(c: &db::Audition) -> Audition {
        Audition {
            id: c.id,
            name: c.name.clone(),
            theater_name: c.theater_name.clone(),
            city: c.city.clone(),
            instrument: c.instrument.clone(),
            role: c.role.clone(),
            obligation_role: c.obligation_role.clone(),
            date: c.date.clone(),
            weight: c.weight,
            past: c.past,
            enrolled: c.enrolled,
            note: c.note.clone(),
            excerpt: c.excerpt.clone(),
            round_id: c.round_id,
            round_name: c.round_name.clone(),
            segment_labels: c.segment_labels.clone(),
            optional: c.optional,
            cluster: c.cluster.clone(),
            level: c.level,
            prep: c.prep,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub id: i64,
    pub composer: String,
    pub work: String,
    pub movement: String,
    /// excerpt or solo.
    pub kind: String,
    pub difficulty: i64,
    pub target_bpm: Option<i64>,
    pub auditions: Vec<Audition>,
    pub has_active: bool,
    pub level: i64,
    pub prep: f64,
    /// Choice-cluster members on a pool card, empty otherwise.
    #[schema(no_recursion)]
    pub pool: Vec<Piece>,
}

impl From<&db::Piece> for Piece {
    fn from(p: &db::Piece) -> Piece {
        Piece {
            id: p.id,
            composer: p.composer.clone(),
            work: p.work.clone(),
            movement: p.movement.clone(),
            kind: p.kind.clone(),
            difficulty: p.difficulty,
            target_bpm: p.target_bpm,
            auditions: p.auditions.iter().map(Audition::from).collect(),
            has_active: p.has_active,
            level: p.level,
            prep: p.prep,
            pool: p.pool.iter().map(Piece::from).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub id: i64,
    pub piece_id: i64,
    pub alias: String,
    pub start_kind: String,
    pub start_value: String,
    pub start_offset: i64,
    pub end_kind: String,
    pub end_value: String,
    pub end_offset: i64,
    pub label: String,
}

impl From<&db::Segment> for Segment {
    fn from(s: &db::Segment) -> Segment {
        Segment {
            id: s.id,
            piece_id: s.piece_id,
            alias: s.alias.clone(),
            start_kind: s.start_kind.clone(),
            start_value: s.start_value.clone(),
            start_offset: s.start_offset,
            end_kind: s.end_kind.clone(),
            end_value: s.end_value.clone(),
            end_offset: s.end_offset,
            label: s.label.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    pub id: i64,
    pub date: String,
    /// Minutes from midnight, Europe/Rome wall clock.
    pub start_min: i64,
    pub end_min: i64,
    pub label: String,
    /// free or busy.
    pub kind: String,
}

impl From<&db::Availability> for Availability {
    fn from(v: &db::Availability) -> Availability {
        Availability {
            id: v.id,
            date: v.date.clone(),
            start_min: v.start_min,
            end_min: v.end_min,
            label: v.label.clone(),
            kind: v.kind.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: i64,
    pub date: String,
    pub piece_id: i64,
    pub minutes: i64,
    pub confidence: i64,
    pub note: String,
    pub bpm: Option<i64>,
    pub segment_id: Option<i64>,
}

impl From<&db::Session> for Session {
    fn from(s: &db::Session) -> Session {
        Session {
            id: s.id,
            date: s.date.clone(),
            piece_id: s.piece_id,
            minutes: s.minutes,
            confidence: s.confidence,
            note: s.note.clone(),
            bpm: s.bpm,
            segment_id: s.segment_id,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Round {
    pub id: i64,
    pub audition_id: i64,
    pub position: i64,
    pub name: String,
}

impl From<&db::Round> for Round {
    fn from(r: &db::Round) -> Round {
        Round {
            id: r.id,
            audition_id: r.audition_id,
            position: r.position,
            name: r.name.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditionLink {
    pub id: i64,
    pub audition_id: i64,
    pub label: String,
    pub url: String,
}

impl From<&db::AuditionLink> for AuditionLink {
    fn from(l: &db::AuditionLink) -> AuditionLink {
        AuditionLink {
            id: l.id,
            audition_id: l.audition_id,
            label: l.label.clone(),
            url: l.url.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Coeffs {
    pub urgency_k: f64,
    pub urgency_horizon: f64,
    pub recency_cap: f64,
    pub diff_horizon: f64,
    pub diff_boost: f64,
}

impl From<&crate::score::Coeffs> for Coeffs {
    fn from(c: &crate::score::Coeffs) -> Coeffs {
        Coeffs {
            urgency_k: c.urgency_k,
            urgency_horizon: c.urgency_horizon,
            recency_cap: c.recency_cap,
            diff_horizon: c.diff_horizon,
            diff_boost: c.diff_boost,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Recording {
    pub id: i64,
    pub piece_id: i64,
    pub mock_item_id: Option<i64>,
    pub taken_on: String,
    pub duration_sec: i64,
    pub size_bytes: i64,
    /// Empty when the recording is not shared.
    pub share_token: String,
    pub created_at: String,
}

impl From<&crate::recordings::Recording> for Recording {
    fn from(r: &crate::recordings::Recording) -> Recording {
        Recording {
            id: r.id,
            piece_id: r.piece_id,
            mock_item_id: r.mock_item_id,
            taken_on: r.taken_on.clone(),
            duration_sec: r.duration_sec,
            size_bytes: r.size_bytes,
            share_token: r.share_token.clone(),
            created_at: r.created_at.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MockItem {
    pub id: i64,
    pub mock_id: i64,
    pub piece_id: i64,
    pub position: i64,
    /// 0 until rated; rating is final.
    pub confidence: i64,
    pub note: String,
    pub skipped: bool,
    pub title: String,
    pub movement: String,
    pub segment_labels: Vec<String>,
    pub link_note: String,
    pub optional: bool,
}

impl From<&crate::mocks::MockItem> for MockItem {
    fn from(it: &crate::mocks::MockItem) -> MockItem {
        MockItem {
            id: it.id,
            mock_id: it.mock_id,
            piece_id: it.piece_id,
            position: it.position,
            confidence: it.confidence,
            note: it.note.clone(),
            skipped: it.skipped,
            title: it.title.clone(),
            movement: it.movement.clone(),
            segment_labels: it.segment_labels.clone(),
            link_note: it.link_note.clone(),
            optional: it.optional,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Mock {
    pub id: i64,
    pub audition_id: i64,
    pub round_id: Option<i64>,
    pub round_name: String,
    pub date: String,
    pub record_take: bool,
    pub items: Vec<MockItem>,
    pub rated: i64,
    pub skipped: i64,
    pub mean: f64,
}

impl From<&crate::mocks::Mock> for Mock {
    fn from(m: &crate::mocks::Mock) -> Mock {
        Mock {
            id: m.id,
            audition_id: m.audition_id,
            round_id: m.round_id,
            round_name: m.round_name.clone(),
            date: m.date.clone(),
            record_take: m.record_take,
            items: m.items.iter().map(MockItem::from).collect(),
            rated: m.rated,
            skipped: m.skipped,
            mean: m.mean,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PrepTile {
    pub piece_id: i64,
    pub label: String,
    pub difficulty: i64,
    pub level: i64,
    pub sessions: i64,
    pub minutes: i64,
    pub avg_conf: f64,
    pub rated: bool,
    pub prep: f64,
    /// Treemap rectangle, percent of the map.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub optional: bool,
    pub hidden: i64,
}

impl From<&crate::prepmap::PrepTile> for PrepTile {
    fn from(t: &crate::prepmap::PrepTile) -> PrepTile {
        PrepTile {
            piece_id: t.piece_id,
            label: t.label.clone(),
            difficulty: t.difficulty,
            level: t.level,
            sessions: t.sessions,
            minutes: t.minutes,
            avg_conf: t.avg_conf,
            rated: t.rated,
            prep: t.prep,
            x: t.x,
            y: t.y,
            w: t.w,
            h: t.h,
            optional: t.optional,
            hidden: t.hidden,
        }
    }
}

fn prep_tiles(tiles: &[crate::prepmap::PrepTile]) -> Vec<PrepTile> {
    tiles.iter().map(PrepTile::from).collect()
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlanItem {
    pub piece: Piece,
    pub upcoming: Vec<Audition>,
    pub base: f64,
    pub days: i64,
    pub urgency: f64,
    pub need: f64,
    pub recency: f64,
    pub rest: f64,
    pub diff: f64,
    pub score: f64,
    pub conf: f64,
    pub conf_rated: bool,
    pub since: i64,
    pub since_never: bool,
    pub practiced: bool,
    /// Suggested minutes in the sized plan, 0 in the strip.
    pub minutes: i64,
    pub logged: i64,
    pub segments: Vec<Segment>,
    pub pool: Vec<Piece>,
    pub leader: Option<Piece>,
    pub hidden: i64,
}

impl From<&crate::handlers::PlanItem> for PlanItem {
    fn from(it: &crate::handlers::PlanItem) -> PlanItem {
        PlanItem {
            piece: Piece::from(&it.piece),
            upcoming: it.upcoming.iter().map(Audition::from).collect(),
            base: it.base,
            days: it.days,
            urgency: it.urgency,
            need: it.need,
            recency: it.recency,
            rest: it.rest,
            diff: it.diff,
            score: it.score,
            conf: it.conf,
            conf_rated: it.conf_rated,
            since: it.since,
            since_never: it.since_never,
            practiced: it.practiced,
            minutes: it.minutes,
            logged: it.logged,
            segments: it.segments.iter().map(Segment::from).collect(),
            pool: it.pool.iter().map(Piece::from).collect(),
            leader: it.leader.as_ref().map(Piece::from),
            hidden: it.hidden,
        }
    }
}

fn plan_items(items: &[crate::handlers::PlanItem]) -> Vec<PlanItem> {
    items.iter().map(PlanItem::from).collect()
}

fn pieces(pieces: &[db::Piece]) -> Vec<Piece> {
    pieces.iter().map(Piece::from).collect()
}

// ---------- view types ----------

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DoneEntry {
    pub piece: Piece,
    pub logged: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkippedEntry {
    pub piece: Piece,
    pub auto: bool,
    /// The skip marker session rows behind the card.
    pub session_ids: Vec<i64>,
}

fn skipped_entries(entries: &[crate::handlers::SkippedEntry]) -> Vec<SkippedEntry> {
    entries
        .iter()
        .map(|e| SkippedEntry {
            piece: Piece::from(&e.p),
            auto: e.auto,
            session_ids: e.session_ids.clone(),
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReadinessRow {
    pub id: i64,
    pub name: String,
    pub date: String,
    pub days: i64,
    pub pieces: i64,
    pub pct: i64,
    /// The audition itself, preparation stamped.
    pub audition: Audition,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SegmentRef {
    pub id: i64,
    pub label: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PieceSegments {
    pub piece_id: i64,
    pub segments: Vec<SegmentRef>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Today {
    pub date: String,
    pub has_availability: bool,
    pub free: Vec<Availability>,
    pub busy: Vec<Availability>,
    pub budget: i64,
    pub logged: i64,
    pub logged_pct: i64,
    pub budget_pct: i64,
    pub no_budget: bool,
    pub items: Vec<PlanItem>,
    /// The full ranked strip, untruncated.
    pub ranked: Vec<PlanItem>,
    pub open_count: i64,
    pub done_count: i64,
    pub plan_total: i64,
    pub extra_done: Vec<DoneEntry>,
    pub skipped: Vec<SkippedEntry>,
    /// Rated mocks held today, as on the diary day.
    pub mocks: Vec<DayMock>,
    pub baseline: Vec<Piece>,
    pub baseline_done: i64,
    pub baseline_total: i64,
    /// Pieces the manual log offers.
    pub pieces: Vec<Piece>,
    pub readiness: Vec<ReadinessRow>,
    pub segments: Vec<PieceSegments>,
}

impl From<&TodayData> for Today {
    fn from(d: &TodayData) -> Today {
        let mut segments: Vec<PieceSegments> = Vec::new();
        if let Ok(serde_json::Value::Object(map)) =
            serde_json::from_str::<serde_json::Value>(&d.segments_json)
        {
            for (piece_id, list) in map {
                let mut refs = Vec::new();
                if let serde_json::Value::Array(items) = list {
                    for item in items {
                        refs.push(SegmentRef {
                            id: item.get("id").and_then(|v| v.as_i64()).unwrap_or(0),
                            label: item
                                .get("label")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string(),
                        });
                    }
                }
                segments.push(PieceSegments {
                    piece_id: piece_id.parse().unwrap_or(0),
                    segments: refs,
                });
            }
        }
        segments.sort_by_key(|s| s.piece_id);
        Today {
            date: d.date.clone(),
            has_availability: d.has_availability,
            free: d.free.iter().map(Availability::from).collect(),
            busy: d.busy.iter().map(Availability::from).collect(),
            budget: d.budget,
            logged: d.logged,
            logged_pct: d.logged_pct,
            budget_pct: d.budget_pct,
            no_budget: d.no_budget,
            items: plan_items(&d.items),
            ranked: plan_items(&d.ranked),
            open_count: d.open_count,
            done_count: d.done_count,
            plan_total: d.plan_total,
            extra_done: d
                .extra_done
                .iter()
                .map(|e| DoneEntry {
                    piece: Piece::from(&e.p),
                    logged: e.logged,
                })
                .collect(),
            skipped: skipped_entries(&d.skipped),
            mocks: d.mocks.iter().map(DayMock::from).collect(),
            baseline: pieces(&d.baseline),
            baseline_done: d.baseline_done,
            baseline_total: d.baseline_total,
            pieces: pieces(&d.pieces),
            readiness: d
                .readiness
                .iter()
                .map(|r| ReadinessRow {
                    id: r.id,
                    name: r.name.clone(),
                    date: r.date.clone(),
                    days: r.days,
                    pieces: r.pieces,
                    pct: r.pct,
                    audition: Audition::from(&r.audition),
                })
                .collect(),
            segments,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PiecesPage {
    pub pieces: Vec<Piece>,
    pub auditions: Vec<Audition>,
    pub filter_audition: i64,
    pub filter_kind: String,
    pub search: String,
    pub total: i64,
    pub page: i64,
    pub pages: i64,
}

impl From<&PiecesData> for PiecesPage {
    fn from(d: &PiecesData) -> PiecesPage {
        PiecesPage {
            pieces: pieces(&d.pieces),
            auditions: d.auditions.iter().map(Audition::from).collect(),
            filter_audition: d.filter_audition,
            filter_kind: d.filter_kind.clone(),
            search: d.search.clone(),
            total: d.total,
            page: d.page,
            pages: d.pages,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditionRow {
    pub audition: Audition,
    pub pieces: i64,
    pub links: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditionsPage {
    pub upcoming: Vec<AuditionRow>,
    pub past: Vec<AuditionRow>,
    pub today: String,
}

impl From<&AuditionsData> for AuditionsPage {
    fn from(d: &AuditionsData) -> AuditionsPage {
        let rows = |rows: &[crate::handlers::AuditionRow]| {
            rows.iter()
                .map(|r| AuditionRow {
                    audition: Audition::from(&r.audition),
                    pieces: r.pieces,
                    links: r.links,
                })
                .collect()
        };
        AuditionsPage {
            upcoming: rows(&d.upcoming),
            past: rows(&d.past_rows),
            today: d.today.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditionDetail {
    pub audition: Audition,
    pub past: bool,
    pub links: Vec<AuditionLink>,
    pub pieces: Vec<Piece>,
    pub piece_count: i64,
    pub prep_map: Vec<PrepTile>,
    pub prep_map_mobile: Vec<PrepTile>,
    pub mocks: Vec<Mock>,
}

impl From<&AuditionDetailData> for AuditionDetail {
    fn from(d: &AuditionDetailData) -> AuditionDetail {
        AuditionDetail {
            audition: Audition::from(&d.audition),
            past: d.past,
            links: d.links.iter().map(AuditionLink::from).collect(),
            pieces: pieces(&d.pieces),
            piece_count: d.piece_count as i64,
            prep_map: prep_tiles(&d.prep_map),
            prep_map_mobile: prep_tiles(&d.prep_map_mobile),
            mocks: d.mocks.iter().map(Mock::from).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StatRow {
    pub name: String,
    pub pct: i64,
    /// Display-ready value, duration or fraction.
    pub val: String,
}

impl From<&crate::stats::StatRow> for StatRow {
    fn from(r: &crate::stats::StatRow) -> StatRow {
        StatRow {
            name: r.name.clone(),
            pct: r.pct,
            val: r.val.clone(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DistBand {
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeekPoint {
    pub monday: String,
    pub mean: f64,
    pub p95: f64,
    pub p05: f64,
    pub days: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfWeek {
    pub monday: String,
    pub mean: f64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeekCount {
    pub monday: String,
    pub days: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiaryStats {
    pub dist: Vec<DistBand>,
    pub dist_pieces: i64,
    pub weeks: Vec<WeekPoint>,
    pub conf_weeks: Vec<ConfWeek>,
    pub week_counts: Vec<WeekCount>,
    pub streak: i64,
    pub auditions: Vec<StatRow>,
    pub coverage: Vec<StatRow>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DayRow {
    pub date: String,
    pub minutes: i64,
    pub pieces: i64,
    pub mocks: i64,
    /// Mean mock rating, null when no mock was rated.
    pub mock_mean: Option<f64>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditionChip {
    pub id: i64,
    pub name: String,
    pub past: bool,
    pub selected: bool,
    pub level: i64,
    pub prep: f64,
    pub theater_name: String,
    pub role: String,
    pub obligation_role: String,
    pub enrolled: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Diary {
    pub days: Vec<DayRow>,
    pub page: i64,
    pub pages: i64,
    pub prep_map: Vec<PrepTile>,
    pub prep_map_mobile: Vec<PrepTile>,
    pub chips: Vec<AuditionChip>,
    pub filtered: bool,
    pub stats: DiaryStats,
}

impl From<&DiaryData> for Diary {
    fn from(d: &DiaryData) -> Diary {
        Diary {
            days: d
                .days
                .iter()
                .map(|r| DayRow {
                    date: r.date.clone(),
                    minutes: r.minutes,
                    pieces: r.pieces,
                    mocks: r.mocks,
                    mock_mean: if r.mocks > 0 {
                        Some(r.mock_mean_value)
                    } else {
                        None
                    },
                })
                .collect(),
            page: d.page,
            pages: d.pages,
            prep_map: prep_tiles(&d.prep_map),
            prep_map_mobile: prep_tiles(&d.prep_map_mobile),
            chips: d
                .chips
                .iter()
                .map(|c| AuditionChip {
                    id: c.id,
                    name: c.name.clone(),
                    past: c.past,
                    selected: c.selected,
                    level: c.level,
                    prep: c.prep,
                    theater_name: c.theater_name.clone(),
                    role: c.role.clone(),
                    obligation_role: c.obligation_role.clone(),
                    enrolled: c.enrolled,
                })
                .collect(),
            filtered: d.filtered,
            stats: DiaryStats {
                dist: d
                    .raw_stats
                    .dist
                    .iter()
                    .map(|b| DistBand {
                        label: b.label.clone(),
                        count: b.count,
                    })
                    .collect(),
                dist_pieces: d.raw_stats.dist_pieces,
                weeks: d
                    .raw_stats
                    .weeks
                    .iter()
                    .map(|w| WeekPoint {
                        monday: w.monday.clone(),
                        mean: w.mean,
                        p95: w.p95,
                        p05: w.p05,
                        days: w.days,
                    })
                    .collect(),
                conf_weeks: conf_weeks(&d.raw_stats.conf_weeks),
                week_counts: d
                    .raw_stats
                    .week_counts
                    .iter()
                    .map(|w| WeekCount {
                        monday: w.monday.clone(),
                        days: w.days,
                    })
                    .collect(),
                streak: d.raw_stats.streak,
                auditions: d.stats.auditions.iter().map(StatRow::from).collect(),
                coverage: d.stats.coverage.iter().map(StatRow::from).collect(),
            },
        }
    }
}

fn conf_weeks(weeks: &[crate::stats::ConfWeek]) -> Vec<ConfWeek> {
    weeks
        .iter()
        .map(|w| ConfWeek {
            monday: w.monday.clone(),
            mean: w.mean,
        })
        .collect()
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DayPiece {
    pub piece_id: i64,
    pub title: String,
    pub movement: String,
    pub minutes: i64,
    pub level: i64,
    pub prep: f64,
    pub sessions: Vec<Session>,
    pub segment_labels: Vec<SegmentRef>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DayMock {
    pub audition_id: i64,
    pub mock_id: i64,
    pub audition_name: String,
    pub round_name: String,
    pub rated: i64,
    pub total: i64,
    pub skipped: i64,
    pub mean: f64,
}

impl From<&crate::handlers::DayMock> for DayMock {
    fn from(m: &crate::handlers::DayMock) -> DayMock {
        DayMock {
            audition_id: m.audition_id,
            mock_id: m.mock_id,
            audition_name: m.audition_name.clone(),
            round_name: m.round_name.clone(),
            rated: m.rated,
            total: m.total,
            skipped: m.skipped,
            mean: m.mean_value,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DiaryDay {
    pub date: String,
    pub minutes: i64,
    pub practiced: i64,
    pub entries: Vec<DayPiece>,
    pub skipped: Vec<SkippedEntry>,
    pub mocks: Vec<DayMock>,
}

impl From<&DayData> for DiaryDay {
    fn from(d: &DayData) -> DiaryDay {
        DiaryDay {
            date: d.date.clone(),
            minutes: d.minutes,
            practiced: d.practiced,
            entries: d
                .entries
                .iter()
                .map(|e| {
                    let mut labels: Vec<SegmentRef> = e
                        .segment_labels
                        .iter()
                        .map(|(id, label)| SegmentRef {
                            id: id.parse().unwrap_or(0),
                            label: label.clone(),
                        })
                        .collect();
                    labels.sort_by_key(|l| l.id);
                    DayPiece {
                        piece_id: e.piece_id,
                        title: e.title.clone(),
                        movement: e.movement.clone(),
                        minutes: e.minutes,
                        level: e.level,
                        prep: e.prep,
                        sessions: e.sessions.iter().map(Session::from).collect(),
                        segment_labels: labels,
                    }
                })
                .collect(),
            skipped: skipped_entries(&d.skipped),
            mocks: d.mocks.iter().map(DayMock::from).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfPoint {
    pub date: String,
    pub confidence: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TempoPoint {
    pub date: String,
    pub bpm: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PieceScore {
    pub item: PlanItem,
    pub has_upcoming: bool,
    pub skipped: bool,
    pub rank: i64,
    pub candidates: i64,
    pub in_top: bool,
    pub forecast_date: String,
    pub forecast_score: f64,
    /// Localized forecast reason, empty when in the top 8.
    pub forecast_why: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionSegment {
    pub session_id: i64,
    pub label: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PieceDetail {
    pub piece: Piece,
    pub sessions: Vec<Session>,
    /// Rated confidence observations, oldest first.
    pub confidence_points: Vec<ConfPoint>,
    pub score: PieceScore,
    pub recordings: Vec<Recording>,
    pub recorder_date: String,
    pub tempo_points: Vec<TempoPoint>,
    pub tempo_latest: i64,
    pub session_segments: Vec<SessionSegment>,
}

impl From<&PieceDetailData> for PieceDetail {
    fn from(d: &PieceDetailData) -> PieceDetail {
        let mut confidence_points: Vec<ConfPoint> = d
            .sessions
            .iter()
            .filter(|s| s.confidence > 0)
            .map(|s| ConfPoint {
                date: s.date.clone(),
                confidence: s.confidence,
            })
            .collect();
        confidence_points.reverse();
        let mut session_segments: Vec<SessionSegment> = d
            .session_segments
            .iter()
            .map(|(id, label)| SessionSegment {
                session_id: id.parse().unwrap_or(0),
                label: label.clone(),
            })
            .collect();
        session_segments.sort_by_key(|s| s.session_id);
        PieceDetail {
            piece: Piece::from(&d.piece),
            sessions: d.sessions.iter().map(Session::from).collect(),
            confidence_points,
            score: PieceScore {
                item: PlanItem::from(&d.score.item),
                has_upcoming: d.score.has_upcoming,
                skipped: d.score.skipped,
                rank: d.score.rank,
                candidates: d.score.candidates,
                in_top: d.score.in_top,
                forecast_date: d.score.forecast_date.clone(),
                forecast_score: d.score.forecast_score,
                forecast_why: d.score.forecast_why.clone(),
            },
            recordings: d
                .recordings
                .iter()
                .map(|r| Recording::from(&r.rec))
                .collect(),
            recorder_date: d.recorder_date.clone(),
            tempo_points: crate::readiness::tempo_points(&d.sessions)
                .iter()
                .map(|p| TempoPoint {
                    date: p.date.clone(),
                    bpm: p.bpm,
                })
                .collect(),
            tempo_latest: d.tempo_latest,
            session_segments,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub coeffs: Coeffs,
    /// Enrolled upcoming auditions, the priorities list.
    pub auditions: Vec<Audition>,
    /// The stored choice: a language code or auto.
    pub language_choice: String,
    /// The resolved language of this response.
    pub language: String,
    pub recordings_count: i64,
    pub recordings_size_bytes: i64,
}

impl Settings {
    fn from_data(d: &SettingsData, language: &str) -> Settings {
        Settings {
            coeffs: Coeffs::from(&d.coeffs),
            auditions: d.auditions.iter().map(Audition::from).collect(),
            language_choice: d.lang_choice.clone(),
            language: language.to_string(),
            recordings_count: d.rec_count,
            recordings_size_bytes: d.rec_size,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WeakRow {
    pub piece_id: i64,
    pub title: String,
    pub prep: i64,
    pub level: i64,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Readiness {
    pub audition: Audition,
    pub days_left: i64,
    pub past: bool,
    pub is_today: bool,
    pub coverage: StatRow,
    pub total_minutes: i64,
    pub last7_minutes: i64,
    pub conf_weeks: Vec<ConfWeek>,
    pub tempo_count: i64,
    pub tempo_at: i64,
    pub mocks: Vec<Mock>,
    pub last_mock_mean: Option<f64>,
    pub weakest: Vec<WeakRow>,
}

impl From<&ReadinessData> for Readiness {
    fn from(d: &ReadinessData) -> Readiness {
        Readiness {
            audition: Audition::from(&d.audition),
            days_left: d.days_left,
            past: d.past,
            is_today: d.is_today,
            coverage: StatRow::from(&d.coverage),
            total_minutes: d.total_minutes,
            last7_minutes: d.last7_minutes,
            conf_weeks: conf_weeks(&d.conf_weeks),
            tempo_count: d.tempo_count,
            tempo_at: d.tempo_at,
            mocks: d.mocks.iter().map(Mock::from).collect(),
            last_mock_mean: d.mocks.first().filter(|m| m.rated > 0).map(|m| m.mean),
            weakest: d
                .weakest
                .iter()
                .map(|w| WeakRow {
                    piece_id: w.piece_id,
                    title: w.title.clone(),
                    prep: w.prep,
                    level: w.level,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MockSetup {
    pub audition: Audition,
    pub rounds: Vec<Round>,
}

impl From<&MockSetupData> for MockSetup {
    fn from(d: &MockSetupData) -> MockSetup {
        MockSetup {
            audition: Audition::from(&d.audition),
            rounds: d.rounds.iter().map(Round::from).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRecordings {
    pub mock_item_id: i64,
    pub recordings: Vec<Recording>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MockRun {
    pub audition: Audition,
    pub mock: Mock,
    pub current: Option<MockItem>,
    pub past: Vec<MockItem>,
    /// The current piece, null when the mock is done.
    pub piece: Option<Piece>,
    pub recorder_date: String,
    pub recorder_mock_item: i64,
    pub item_recordings: Vec<ItemRecordings>,
    pub done: bool,
    pub last_step: bool,
    pub mean: f64,
}

impl From<&MockRunData> for MockRun {
    fn from(d: &MockRunData) -> MockRun {
        let mut item_recordings: Vec<ItemRecordings> = d
            .item_recordings
            .iter()
            .map(|(id, rows)| ItemRecordings {
                mock_item_id: id.parse().unwrap_or(0),
                recordings: rows.iter().map(|r| Recording::from(&r.rec)).collect(),
            })
            .collect();
        item_recordings.sort_by_key(|g| g.mock_item_id);
        MockRun {
            audition: Audition::from(&d.audition),
            mock: Mock::from(&d.mock),
            current: d.current.as_ref().map(MockItem::from),
            past: d.past.iter().map(MockItem::from).collect(),
            piece: d.current.as_ref().map(|_| Piece::from(&d.piece)),
            recorder_date: d.recorder_date.clone(),
            recorder_mock_item: d.recorder_mock_item,
            item_recordings,
            done: d.done,
            last_step: d.last_step,
            mean: d.mock.mean,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BaselineResult {
    pub piece: Piece,
    pub confidence: i64,
    pub baseline_done: i64,
    pub baseline_total: i64,
    pub baseline_remaining: i64,
}

impl From<&BaselineOutcome> for BaselineResult {
    fn from(o: &BaselineOutcome) -> BaselineResult {
        BaselineResult {
            piece: Piece::from(&o.piece),
            confidence: o.confidence,
            baseline_done: o.done,
            baseline_total: o.total,
            baseline_remaining: o.remaining,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EnrollmentResult {
    pub audition: Audition,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareResult {
    pub recording_id: i64,
    pub share_token: String,
    /// The public share path of the recording.
    pub share_path: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LanguageResult {
    /// The stored choice: a language code or auto.
    pub language_choice: String,
    /// The resolved language after the change.
    pub language: String,
}

// ---------- request types ----------

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AvailabilityInput {
    /// YYYY-MM-DD, defaults to today.
    pub date: Option<String>,
    /// HH:MM wall clock.
    pub start: String,
    pub end: String,
    pub label: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionInputBody {
    pub piece_id: i64,
    pub minutes: i64,
    /// 1..=5.
    pub confidence: i64,
    /// YYYY-MM-DD, defaults to today, never future.
    pub date: Option<String>,
    pub note: Option<String>,
    /// Dropped when outside 1..=400.
    pub bpm: Option<i64>,
    /// Counts only when it belongs to the piece.
    pub segment_id: Option<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SkipInput {
    pub piece_id: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct BaselineInput {
    /// Clamped to 0..=5; 0 means never touched.
    pub confidence: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OrderInput {
    /// Enrolled upcoming audition ids in priority order.
    /// Unknown, past, and unenrolled ids are ignored;
    /// missing ones keep their place at the end.
    pub order: Vec<i64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct EnrollmentInput {
    pub enrolled: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MockCreateInput {
    pub round_id: Option<i64>,
    /// Draw only the best member of each choice cluster.
    pub best_only: Option<bool>,
    /// sample draws count pieces; anything else plays all.
    pub mode: Option<String>,
    pub count: Option<i64>,
    pub record: Option<bool>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MockRateInput {
    pub item_id: i64,
    /// Clamped to 1..=5.
    pub confidence: i64,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct MockSkipInput {
    pub item_id: i64,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInput {
    pub urgency_k: Option<f64>,
    pub urgency_horizon: Option<f64>,
    pub recency_cap: Option<f64>,
    pub diff_horizon: Option<f64>,
    pub diff_boost: Option<f64>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LanguageInput {
    /// A supported language code, or auto for detection.
    pub language: String,
}

/// The multipart fields of one recording upload.
#[derive(Debug, ToSchema)]
pub struct UploadForm {
    #[schema(value_type = String, format = Binary)]
    pub audio: String,
    pub taken_on: Option<String>,
    pub duration_sec: Option<String>,
    pub mock_item_id: Option<String>,
}

/// The stored language choice of the user: the per-user
/// setting first, then the cookie, then auto.
fn language_choice(app: &Shared, user_id: i64, headers: &HeaderMap) -> String {
    if let Ok(Some(stored)) = app.user_setting(user_id, "language")
        && (stored == "auto" || crate::i18n::lang_supported(&stored))
    {
        return stored;
    }
    crate::i18n::lang_choice(crate::handlers::cookie_value(headers, "lang").as_deref())
}

// ---------- handlers: today ----------

/// Today view: plan, strip, baseline, availability.
#[utoipa::path(get, path = "/api/today", responses(
    (status = 200, body = Today),
    (status = 500, body = ErrorBody),
))]
async fn get_today(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
) -> Response {
    match today_data(&app, user.user_id, &req_lang(&headers)) {
        Ok(data) => ok(&Today::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Add one free availability window.
#[utoipa::path(post, path = "/api/availability", request_body = AvailabilityInput, responses(
    (status = 201, body = Availability),
    (status = 400, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_availability(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, AvailabilityInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    match add_availability(
        &app,
        user.user_id,
        &req_lang(&headers),
        input.date.as_deref().unwrap_or(""),
        &input.start,
        &input.end,
        input.label.as_deref().unwrap_or(""),
    ) {
        Ok(v) => created(&Availability::from(&v)),
        Err(e) => error_response(e),
    }
}

/// Delete one availability window.
#[utoipa::path(delete, path = "/api/availability/{id}", params(("id" = i64, Path)), responses(
    (status = 204),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn delete_availability_handler(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let lang = req_lang(&headers);
    let parsed: i64 = id.parse().unwrap_or(0);
    match delete_availability(&app, user.user_id, parsed) {
        Ok(true) => no_content(),
        Ok(false) => error_response(OpError::not_found(&lang)),
        Err(e) => error_response(e),
    }
}

/// Log one study session.
#[utoipa::path(post, path = "/api/sessions", request_body = SessionInputBody, responses(
    (status = 201, body = Session),
    (status = 400, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_session(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, SessionInputBody) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let input = SessionInput {
        piece_id: input.piece_id,
        minutes: input.minutes,
        confidence: input.confidence,
        date: input.date.unwrap_or_default(),
        note: input.note.unwrap_or_default(),
        bpm: input.bpm,
        segment_id: input.segment_id,
    };
    match log_session(&app, user.user_id, &req_lang(&headers), &input) {
        Ok(v) => created(&Session::from(&v)),
        Err(e) => error_response(e),
    }
}

/// Skip one piece for today.
#[utoipa::path(post, path = "/api/sessions/skip", request_body = SkipInput, responses(
    (status = 201, body = Session),
    (status = 400, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_session_skip(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, SkipInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    match mark_session(
        &app,
        user.user_id,
        &req_lang(&headers),
        input.piece_id,
        "skipped",
    ) {
        Ok(v) => created(&Session::from(&v)),
        Err(e) => error_response(e),
    }
}

/// Delete one session, a skip marker included.
#[utoipa::path(delete, path = "/api/sessions/{id}", params(("id" = i64, Path)), responses(
    (status = 204),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn delete_session_handler(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let lang = req_lang(&headers);
    let parsed: i64 = id.parse().unwrap_or(0);
    match delete_session(&app, user.user_id, parsed) {
        Ok(true) => no_content(),
        Ok(false) => error_response(OpError::not_found(&lang)),
        Err(e) => error_response(e),
    }
}

// ---------- handlers: pieces ----------

/// Pieces list with search and filters, 24 per page.
#[utoipa::path(get, path = "/api/pieces", params(
    ("q" = Option<String>, Query),
    ("audition" = Option<i64>, Query),
    ("kind" = Option<String>, Query),
    ("page" = Option<i64>, Query),
), responses(
    (status = 200, body = PiecesPage),
    (status = 500, body = ErrorBody),
))]
async fn get_pieces(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let form = crate::handlers::QueryParams::parse(uri.query().unwrap_or(""));
    let data = pieces_data(
        &app,
        user.user_id,
        &req_lang(&headers),
        form.int("audition", 0),
        form.get("kind").to_string(),
        form.get("q").to_string(),
        form.int("page", 1),
        uri.query().unwrap_or("").to_string(),
    );
    match data {
        Ok(data) => ok(&PiecesPage::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Piece detail: sessions, score, recordings, tempo.
#[utoipa::path(get, path = "/api/pieces/{id}", params(
    ("id" = i64, Path),
    ("date" = Option<String>, Query),
), responses(
    (status = 200, body = PieceDetail),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_piece(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
    uri: axum::http::Uri,
) -> Response {
    match piece_detail_data(&app, user.user_id, &headers, &id, uri.query().unwrap_or("")) {
        Ok(data) => ok(&PieceDetail::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Declare the baseline confidence of one piece.
#[utoipa::path(put, path = "/api/pieces/{id}/baseline", params(("id" = i64, Path)),
    request_body = BaselineInput, responses(
    (status = 200, body = BaselineResult),
    (status = 400, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn put_baseline(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, BaselineInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    match set_baseline(
        &app,
        user.user_id,
        &req_lang(&headers),
        &id,
        input.confidence,
    ) {
        Ok(outcome) => ok(&BaselineResult::from(&outcome)),
        Err(e) => error_response(e),
    }
}

/// Upload one recording take for a piece, multipart.
#[utoipa::path(post, path = "/api/pieces/{id}/recordings", params(("id" = i64, Path)),
    request_body(content = UploadForm, content_type = "multipart/form-data"), responses(
    (status = 201, body = Recording),
    (status = 400, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_recording(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let lang = req_lang(&headers);
    let piece = match app.piece_or_err(user.user_id, &lang, &id) {
        Ok(p) => p,
        Err(e) => return error_response(e),
    };
    let parts = match parse_upload(&app, req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    match store_recording(&app, user.user_id, &lang, &piece, parts) {
        Ok(rec) => created(&Recording::from(&rec)),
        Err(e) => error_response(e),
    }
}

// ---------- handlers: auditions ----------

/// Auditions list, upcoming in priority order, past apart.
/// The default filters by the user instruments, enrolled
/// auditions always included; `?all=true` shows every
/// instrument.
#[utoipa::path(get, path = "/api/auditions", params(
    ("all" = Option<bool>, Query),
), responses(
    (status = 200, body = AuditionsPage),
    (status = 500, body = ErrorBody),
))]
async fn get_auditions(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let form = crate::handlers::QueryParams::parse(uri.query().unwrap_or(""));
    let all = form.get("all") == "true";
    match auditions_data(&app, user.user_id, &req_lang(&headers), all) {
        Ok(data) => ok(&AuditionsPage::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Reorder the enrolled upcoming auditions by priority.
#[utoipa::path(put, path = "/api/auditions/order", request_body = OrderInput, responses(
    (status = 200, body = AuditionsPage),
    (status = 400, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn put_auditions_order(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, OrderInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let lang = req_lang(&headers);
    if let Err(e) = apply_audition_order(&app, user.user_id, &input.order, &db::today_str()) {
        return error_response(OpError::internal(&e));
    }
    match auditions_data(&app, user.user_id, &lang, true) {
        Ok(data) => ok(&AuditionsPage::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Audition detail: links, pieces, preparation map, mocks.
#[utoipa::path(get, path = "/api/auditions/{id}", params(("id" = i64, Path)), responses(
    (status = 200, body = AuditionDetail),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_audition(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match audition_detail_data(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(data) => ok(&AuditionDetail::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Set the enrollment in one audition.
#[utoipa::path(put, path = "/api/auditions/{id}/enrollment", params(("id" = i64, Path)),
    request_body = EnrollmentInput, responses(
    (status = 200, body = EnrollmentResult),
    (status = 400, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn put_enrollment(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, EnrollmentInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    match set_enrollment(&app, user.user_id, &req_lang(&headers), &id, input.enrolled) {
        Ok(c) => ok(&EnrollmentResult {
            audition: Audition::from(&c),
        }),
        Err(e) => error_response(e),
    }
}

/// Mock setup of one audition: its rounds.
#[utoipa::path(get, path = "/api/auditions/{id}/mock-setup", params(("id" = i64, Path)), responses(
    (status = 200, body = MockSetup),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_mock_setup(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match mock_setup_data(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(data) => ok(&MockSetup::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Create one mock for an audition.
#[utoipa::path(post, path = "/api/auditions/{id}/mocks", params(("id" = i64, Path)),
    request_body = MockCreateInput, responses(
    (status = 201, body = MockRun),
    (status = 400, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_mock(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    Path(id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, MockCreateInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let lang = req_lang(&headers);
    let input = MockInput {
        round_id: input.round_id,
        best_only: input.best_only.unwrap_or(false),
        sample: input.mode.as_deref() == Some("sample"),
        count: input.count,
        record: input.record.unwrap_or(false),
    };
    match create_mock(&app, user.user_id, &lang, &id, &input) {
        Ok((_c, mock_id)) => {
            match mock_run_data(&app, user.user_id, &lang, None, &mock_id.to_string()) {
                Ok(data) => created(&MockRun::from(&data)),
                Err(e) => error_response(e),
            }
        }
        Err(e) => error_response(e),
    }
}

/// Readiness of one audition.
#[utoipa::path(get, path = "/api/auditions/{id}/readiness", params(("id" = i64, Path)), responses(
    (status = 200, body = Readiness),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_readiness(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match readiness_data(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(data) => ok(&Readiness::from(&data)),
        Err(e) => error_response(e),
    }
}

// ---------- handlers: mocks ----------

/// One mock run: current piece, history, recordings.
#[utoipa::path(get, path = "/api/mocks/{mockID}", params(("mockID" = i64, Path)), responses(
    (status = 200, body = MockRun),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_mock(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(mock_id): Path<String>,
) -> Response {
    match mock_run_data(&app, user.user_id, &req_lang(&headers), None, &mock_id) {
        Ok(data) => ok(&MockRun::from(&data)),
        Err(e) => error_response(e),
    }
}

/// Rate one mock item. The rating is final.
#[utoipa::path(post, path = "/api/mocks/{mockID}/rate", params(("mockID" = i64, Path)),
    request_body = MockRateInput, responses(
    (status = 200, body = MockRun),
    (status = 400, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_mock_rate(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    Path(mock_id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, MockRateInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let lang = req_lang(&headers);
    match rate_mock_item(
        &app,
        user.user_id,
        &lang,
        None,
        &mock_id,
        input.item_id,
        input.confidence,
        input.note.as_deref().unwrap_or(""),
    ) {
        Ok((_c, id)) => match mock_run_data(&app, user.user_id, &lang, None, &id.to_string()) {
            Ok(data) => ok(&MockRun::from(&data)),
            Err(e) => error_response(e),
        },
        Err(e) => error_response(e),
    }
}

/// Skip one mock item, clearing any rating.
#[utoipa::path(post, path = "/api/mocks/{mockID}/skip", params(("mockID" = i64, Path)),
    request_body = MockSkipInput, responses(
    (status = 200, body = MockRun),
    (status = 400, body = ErrorBody),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_mock_skip(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    Path(mock_id): Path<String>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, MockSkipInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let lang = req_lang(&headers);
    match skip_mock_item(&app, user.user_id, &lang, None, &mock_id, input.item_id) {
        Ok((_c, id)) => match mock_run_data(&app, user.user_id, &lang, None, &id.to_string()) {
            Ok(data) => ok(&MockRun::from(&data)),
            Err(e) => error_response(e),
        },
        Err(e) => error_response(e),
    }
}

/// Delete one mock. Its recordings stay, unlinked.
#[utoipa::path(delete, path = "/api/mocks/{mockID}", params(("mockID" = i64, Path)), responses(
    (status = 204),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn delete_mock_handler(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(mock_id): Path<String>,
) -> Response {
    match delete_mock(&app, user.user_id, &req_lang(&headers), None, &mock_id) {
        Ok(_) => no_content(),
        Err(e) => error_response(e),
    }
}

// ---------- handlers: diary ----------

/// Diary: preparation map, statistics, day list.
#[utoipa::path(get, path = "/api/diary", params(
    ("c" = Option<String>, Query),
    ("page" = Option<i64>, Query),
), responses(
    (status = 200, body = Diary),
    (status = 500, body = ErrorBody),
))]
async fn get_diary(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    uri: axum::http::Uri,
) -> Response {
    let form = crate::handlers::QueryParams::parse(uri.query().unwrap_or(""));
    let page = form.get("page").parse::<i64>().unwrap_or(1);
    match diary_data(&app, user.user_id, &req_lang(&headers), page, form.get("c")) {
        Ok(data) => ok(&Diary::from(&data)),
        Err(e) => error_response(e),
    }
}

/// One diary day: entries, skips, mocks.
#[utoipa::path(get, path = "/api/diary/day/{date}", params(("date" = String, Path)), responses(
    (status = 200, body = DiaryDay),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_diary_day(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(date): Path<String>,
) -> Response {
    match diary_day_data(&app, user.user_id, &req_lang(&headers), &date) {
        Ok(data) => ok(&DiaryDay::from(&data)),
        Err(e) => error_response(e),
    }
}

// ---------- handlers: settings ----------

/// Settings: coefficients, priorities, language.
#[utoipa::path(get, path = "/api/settings", responses(
    (status = 200, body = Settings),
    (status = 500, body = ErrorBody),
))]
async fn get_settings(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
) -> Response {
    let lang = req_lang(&headers);
    let choice = language_choice(&app, user.user_id, &headers);
    match settings_data(&app, user.user_id, &lang, choice) {
        Ok(data) => ok(&Settings::from_data(&data, &lang)),
        Err(e) => error_response(e),
    }
}

/// Save the score coefficients. Every value must be
/// present and positive.
#[utoipa::path(put, path = "/api/settings", request_body = SettingsInput, responses(
    (status = 200, body = Settings),
    (status = 400, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn put_settings(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, SettingsInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let lang = req_lang(&headers);
    let values: Vec<(&str, Option<f64>)> = vec![
        ("urgency_k", input.urgency_k),
        ("urgency_horizon", input.urgency_horizon),
        ("recency_cap", input.recency_cap),
        ("diff_horizon", input.diff_horizon),
        ("diff_boost", input.diff_boost),
    ];
    if let Err(e) = save_settings(&app, user.user_id, &lang, &values) {
        return error_response(e);
    }
    let choice = language_choice(&app, user.user_id, &headers);
    match settings_data(&app, user.user_id, &lang, choice) {
        Ok(data) => ok(&Settings::from_data(&data, &lang)),
        Err(e) => error_response(e),
    }
}

/// Set the language choice cookie; auto clears it.
#[utoipa::path(put, path = "/api/settings/language", request_body = LanguageInput, responses(
    (status = 200, body = LanguageResult),
    (status = 400, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn put_language(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    req: axum::extract::Request,
) -> Response {
    let (headers, input): (HeaderMap, LanguageInput) = match json_body(req).await {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    let cookie = match language_cookie(&req_lang(&headers), &input.language) {
        Ok(v) => v,
        Err(e) => return error_response(e),
    };
    if let Err(e) = app.set_user_setting(user.user_id, "language", &input.language) {
        return error_response(OpError::internal(&e));
    }
    eprintln!("event language set value={}", input.language);
    let mut next = headers.clone();
    if input.language == "auto" {
        next.remove(header::COOKIE);
    } else if let Ok(value) = format!("lang={}", input.language).parse() {
        next.insert(header::COOKIE, value);
    }
    let mut resp = ok(&LanguageResult {
        language_choice: input.language.clone(),
        language: req_lang(&next),
    });
    if let Ok(value) = cookie.parse() {
        resp.headers_mut().insert(header::SET_COOKIE, value);
    }
    resp
}

// ---------- handlers: recordings ----------

/// Stream one recording audio, with range support.
#[utoipa::path(get, path = "/api/recordings/{id}/audio", params(
    ("id" = i64, Path),
    ("range" = Option<String>, Header),
), responses(
    (status = 200, description = "Audio stream", content_type = "application/octet-stream", body = Vec<u8>),
    (status = 206, description = "Audio range", content_type = "application/octet-stream", body = Vec<u8>),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn get_recording_audio(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match recording_or_err(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(rec) => serve_recording_file(&app, &headers, &rec),
        Err(e) => error_response(e),
    }
}

/// Delete one recording, file and row.
#[utoipa::path(delete, path = "/api/recordings/{id}", params(("id" = i64, Path)), responses(
    (status = 204),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn delete_recording_handler(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match delete_recording(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(_) => no_content(),
        Err(e) => error_response(e),
    }
}

/// Share one recording, minting its token when needed.
#[utoipa::path(post, path = "/api/recordings/{id}/share", params(("id" = i64, Path)), responses(
    (status = 200, body = ShareResult),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn post_recording_share(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match share_recording(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(rec) => ok(&ShareResult {
            recording_id: rec.id,
            share_path: format!("/share/{}", rec.share_token),
            share_token: rec.share_token,
        }),
        Err(e) => error_response(e),
    }
}

/// Revoke the share token of one recording.
#[utoipa::path(delete, path = "/api/recordings/{id}/share", params(("id" = i64, Path)), responses(
    (status = 204),
    (status = 404, body = ErrorBody),
    (status = 500, body = ErrorBody),
))]
async fn delete_recording_share(
    State(app): State<Shared>,
    Extension(user): Extension<AuthUser>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    match revoke_share(&app, user.user_id, &req_lang(&headers), &id) {
        Ok(_) => no_content(),
        Err(e) => error_response(e),
    }
}

// ---------- router and document ----------

#[derive(OpenApi)]
#[openapi(info(
    title = "Praeludium API",
    description = "JSON REST API of Praeludium. The backend owns validation and every domain result."
))]
struct ApiDoc;

fn open_api_router() -> OpenApiRouter<Shared> {
    OpenApiRouter::with_openapi(ApiDoc::openapi())
        .routes(routes!(get_today))
        .routes(routes!(post_availability))
        .routes(routes!(delete_availability_handler))
        .routes(routes!(post_session))
        .routes(routes!(post_session_skip))
        .routes(routes!(delete_session_handler))
        .routes(routes!(get_pieces))
        .routes(routes!(get_piece))
        .routes(routes!(put_baseline))
        .routes(routes!(post_recording))
        .routes(routes!(get_auditions))
        .routes(routes!(put_auditions_order))
        .routes(routes!(get_audition))
        .routes(routes!(put_enrollment))
        .routes(routes!(get_mock_setup))
        .routes(routes!(post_mock))
        .routes(routes!(get_readiness))
        .routes(routes!(get_mock))
        .routes(routes!(post_mock_rate))
        .routes(routes!(post_mock_skip))
        .routes(routes!(delete_mock_handler))
        .routes(routes!(get_diary))
        .routes(routes!(get_diary_day))
        .routes(routes!(get_settings, put_settings))
        .routes(routes!(put_language))
        .routes(routes!(get_recording_audio))
        .routes(routes!(delete_recording_handler))
        .routes(routes!(post_recording_share, delete_recording_share))
        .routes(routes!(crate::auth::get_config))
        .routes(routes!(crate::auth::get_me))
        .routes(routes!(crate::auth::post_register))
        .routes(routes!(crate::auth::post_resend))
        .routes(routes!(crate::auth::post_verify))
        .routes(routes!(crate::auth::post_login))
        .routes(routes!(crate::auth::post_logout))
        .routes(routes!(crate::auth::post_password_reset))
        .routes(routes!(crate::auth::post_password_reset_confirm))
        .routes(routes!(crate::auth::post_password_change))
        .routes(routes!(crate::auth::put_profile_instruments))
        .routes(routes!(crate::auth::get_instruments))
        .routes(routes!(crate::auth::post_email_webhook))
}

/// The API routes with their state bound.
pub fn router(app: Shared) -> axum::Router {
    let (router, _doc) = open_api_router().with_state(app.clone()).split_for_parts();
    router.layer(axum::middleware::from_fn_with_state(
        app,
        crate::auth::api_guard,
    ))
}

/// The OpenAPI document generated from the handlers.
pub fn openapi() -> utoipa::openapi::OpenApi {
    let (_router, doc) = open_api_router().split_for_parts();
    doc
}

/// The OpenAPI document as pretty JSON, the committed form.
pub fn openapi_json() -> String {
    openapi()
        .to_pretty_json()
        .unwrap_or_else(|_| "{}".to_string())
}
