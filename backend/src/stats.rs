//! Diary statistics: how study time distributes across pieces, and
//! how daily study hours evolve week by week. The aggregates are
//! structured values; the app draws the charts.

use crate::db::{App, Result};
use rusqlite::params;
use serde::Serialize;

/// Distribution band edges in minutes: five bands from 0-15 up to
/// 120-240; totals above the last edge stay in the last band.
pub const DIST_EDGES: [i64; 6] = [0, 15, 30, 60, 120, 240];

pub fn dist_bucket(minutes: i64) -> usize {
    let mut b = 0;
    while b < DIST_EDGES.len() - 2 && minutes >= DIST_EDGES[b + 1] {
        b += 1;
    }
    b
}

/// The p-th percentile (0-100) of sorted values with linear
/// interpolation between closest ranks.
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let rank = p / 100.0 * (sorted.len() - 1) as f64;
    let lo = rank.floor() as usize;
    let hi = rank.ceil() as usize;
    if lo == hi {
        return sorted[lo];
    }
    let frac = rank - lo as f64;
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DayTotal {
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
}

/// One ISO week: the daily study hours of the days that have study
/// time, as mean and percentile band.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WeekPoint {
    #[serde(rename = "Monday")]
    pub monday: String, // ISO date of the week's Monday
    #[serde(rename = "Mean")]
    pub mean: f64,
    #[serde(rename = "P95")]
    pub p95: f64,
    #[serde(rename = "P05")]
    pub p05: f64,
    #[serde(rename = "Days")]
    pub days: i64,
}

fn monday_of(date: &str) -> Option<chrono::NaiveDate> {
    use chrono::Datelike;
    let t = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()?;
    Some(t - chrono::Duration::days(t.weekday().num_days_from_monday() as i64))
}

pub fn aggregate_weeks(days: &[DayTotal]) -> Vec<WeekPoint> {
    let mut by_week: std::collections::HashMap<String, Vec<f64>> = std::collections::HashMap::new();
    let mut mondays: Vec<String> = Vec::new();
    for d in days {
        if d.minutes <= 0 {
            continue;
        }
        let Some(monday) = monday_of(&d.date) else {
            continue;
        };
        let key = monday.format("%Y-%m-%d").to_string();
        if !by_week.contains_key(&key) {
            mondays.push(key.clone());
        }
        by_week
            .entry(key)
            .or_default()
            .push(d.minutes as f64 / 60.0);
    }
    mondays.sort();
    let mut weeks = Vec::with_capacity(mondays.len());
    for m in mondays {
        let mut hours = by_week.remove(&m).unwrap_or_default();
        hours.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let sum: f64 = hours.iter().sum();
        let n = hours.len();
        weeks.push(WeekPoint {
            monday: m,
            mean: sum / n as f64,
            p95: percentile(&hours, 95.0),
            p05: percentile(&hours, 5.0),
            days: n as i64,
        });
    }
    weeks
}

/// One horizontal bar row: a name, a fill percentage of
/// the busiest row, and the structured value behind the
/// label the app formats. A time row carries minutes. A
/// coverage row carries touched and total.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct StatRow {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Pct")]
    pub pct: i64,
    #[serde(rename = "Minutes")]
    pub minutes: i64,
    #[serde(rename = "Touched")]
    pub touched: i64,
    #[serde(rename = "Total")]
    pub total: i64,
}

/// One ISO week with the mean confidence of its studied, rated
/// sessions.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ConfWeek {
    #[serde(rename = "Monday")]
    pub monday: String,
    #[serde(rename = "Mean")]
    pub mean: f64,
}

#[derive(Debug, Clone, Default)]
pub struct ConfSession {
    pub date: String,
    pub conf: i64,
}

pub fn aggregate_conf_weeks(rows: &[ConfSession]) -> Vec<ConfWeek> {
    let mut by_week: std::collections::HashMap<String, Vec<i64>> = std::collections::HashMap::new();
    let mut mondays: Vec<String> = Vec::new();
    for r in rows {
        if r.conf <= 0 {
            continue;
        }
        let Some(monday) = monday_of(&r.date) else {
            continue;
        };
        let key = monday.format("%Y-%m-%d").to_string();
        if !by_week.contains_key(&key) {
            mondays.push(key.clone());
        }
        by_week.entry(key).or_default().push(r.conf);
    }
    mondays.sort();
    mondays
        .into_iter()
        .map(|m| {
            let vals = &by_week[&m];
            let sum: i64 = vals.iter().sum();
            ConfWeek {
                monday: m,
                mean: sum as f64 / vals.len() as f64,
            }
        })
        .collect()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct WeekCount {
    #[serde(rename = "Monday")]
    pub monday: String,
    #[serde(rename = "Days")]
    pub days: i64,
}

/// Fill every week between the first and the last study week, so
/// gaps in consistency stay visible as zero bars.
pub fn week_counts(days: &[DayTotal]) -> Vec<WeekCount> {
    if days.is_empty() {
        return Vec::new();
    }
    let mut seen: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    let mut first: Option<chrono::NaiveDate> = None;
    let mut last: Option<chrono::NaiveDate> = None;
    for d in days {
        if d.minutes <= 0 {
            continue;
        }
        let Some(monday) = monday_of(&d.date) else {
            continue;
        };
        *seen
            .entry(monday.format("%Y-%m-%d").to_string())
            .or_default() += 1;
        if first.is_none() || monday < first.unwrap() {
            first = Some(monday);
        }
        if last.is_none() || monday > last.unwrap() {
            last = Some(monday);
        }
    }
    let (Some(mut d), Some(last)) = (first, last) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    while d <= last {
        let key = d.format("%Y-%m-%d").to_string();
        let days_count = seen.get(&key).copied().unwrap_or(0);
        out.push(WeekCount {
            monday: key,
            days: days_count,
        });
        d += chrono::Duration::days(7);
    }
    out
}

/// Count the consecutive study days ending today, or ending
/// yesterday when today has no study yet.
pub fn current_streak(days: &[DayTotal], today: &str) -> i64 {
    let set: std::collections::HashSet<&str> = days
        .iter()
        .filter(|d| d.minutes > 0)
        .map(|d| d.date.as_str())
        .collect();
    let Ok(mut t) = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") else {
        return 0;
    };
    if !set.contains(t.format("%Y-%m-%d").to_string().as_str()) {
        t -= chrono::Duration::days(1);
    }
    let mut streak = 0;
    while set.contains(t.format("%Y-%m-%d").to_string().as_str()) {
        streak += 1;
        t -= chrono::Duration::days(1);
    }
    streak
}

/// The statistic rows of the diary page: study time and
/// coverage per audition.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DiaryStats {
    #[serde(rename = "Auditions")]
    pub auditions: Vec<StatRow>,
    #[serde(rename = "Coverage")]
    pub coverage: Vec<StatRow>,
}

/// One distribution band of piece study totals, by its
/// minute edges. The app formats the range label.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DistBand {
    #[serde(rename = "MinMinutes")]
    pub min_minutes: i64,
    #[serde(rename = "MaxMinutes")]
    pub max_minutes: i64,
    #[serde(rename = "Count")]
    pub count: i64,
}

/// The diary statistics aggregates. The app draws
/// the charts from these values.
#[derive(Debug, Clone, Default, Serialize)]
pub struct RawDiaryStats {
    #[serde(rename = "Dist")]
    pub dist: Vec<DistBand>,
    #[serde(rename = "DistPieces")]
    pub dist_pieces: i64,
    #[serde(rename = "Weeks")]
    pub weeks: Vec<WeekPoint>,
    #[serde(rename = "ConfWeeks")]
    pub conf_weeks: Vec<ConfWeek>,
    #[serde(rename = "WeekCounts")]
    pub week_counts: Vec<WeekCount>,
    #[serde(rename = "Streak")]
    pub streak: i64,
}

impl App {
    /// The total studied minutes of every piece that has any.
    pub fn piece_totals(&self, user_id: i64) -> Result<Vec<i64>> {
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT COALESCE(SUM(minutes),0) FROM sessions WHERE user_id=? GROUP BY piece_id HAVING SUM(minutes) > 0",
        )?;
        let rows = stmt
            .query_map(params![user_id], |row| row.get(0))?
            .collect::<Result<Vec<i64>>>()?;
        Ok(rows)
    }

    /// The studied minutes of every day that has any, oldest first.
    pub fn day_totals(&self, user_id: i64) -> Result<Vec<DayTotal>> {
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT date, COALESCE(SUM(minutes),0) FROM sessions WHERE user_id=? GROUP BY date HAVING SUM(minutes) > 0 ORDER BY date",
        )?;
        let rows = stmt
            .query_map(params![user_id], |row| {
                Ok(DayTotal {
                    date: row.get(0)?,
                    minutes: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Total the study time of every audition: a session counts
    /// toward every audition its piece is linked to.
    pub fn audition_time_rows(&self, user_id: i64) -> Result<Vec<StatRow>> {
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT t.short_name, i.name, r.name, o.name, SUM(s.minutes)
			FROM sessions s
			JOIN piece_audition pa ON pa.piece_id = s.piece_id
			JOIN auditions au ON au.id = pa.audition_id
			JOIN theaters t ON t.id = au.theater_id
			JOIN instruments i ON i.id = au.instrument_id
			JOIN roles r ON r.id = au.role_id
			LEFT JOIN roles o ON o.id = au.obligation_role_id
			WHERE s.user_id = ? AND s.minutes > 0 GROUP BY au.id ORDER BY SUM(s.minutes) DESC",
        )?;
        let rows = stmt
            .query_map(params![user_id], |row| {
                let obligation: Option<String> = row.get(3)?;
                Ok((
                    crate::db::derived_audition_name(
                        &row.get::<_, String>(0)?,
                        &row.get::<_, String>(1)?,
                        &row.get::<_, String>(2)?,
                        obligation.as_deref(),
                    ),
                    row.get::<_, i64>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>>>()?;
        let max_min = rows.iter().map(|r| r.1).max().unwrap_or(0);
        Ok(rows
            .into_iter()
            .map(|(name, minutes)| StatRow {
                name,
                pct: if max_min > 0 {
                    minutes * 100 / max_min
                } else {
                    0
                },
                minutes,
                ..Default::default()
            })
            .collect())
    }

    /// Measure, for each upcoming audition, how many of its pieces
    /// saw study time or a mock in the last 14 days.
    pub fn coverage_rows(&self, user_id: i64) -> Result<Vec<StatRow>> {
        let today_s = crate::db::today_str();
        let today = chrono::NaiveDate::parse_from_str(&today_s, "%Y-%m-%d").unwrap_or_default();
        let since = (today - chrono::Duration::days(13))
            .format("%Y-%m-%d")
            .to_string();
        // A piece counts as touched when it has study time in the
        // window or was played in a mock audition in the window.
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT t.short_name, i.name, r.name, o.name,
			COUNT(DISTINCT p.id),
			COUNT(DISTINCT CASE WHEN s.id IS NOT NULL OR EXISTS (
				SELECT 1 FROM mock_items mi JOIN mocks m ON m.id = mi.mock_id
				WHERE mi.piece_id = p.id AND m.user_id = ? AND m.audition_id = au.id
				AND mi.confidence > 0 AND m.date >= ?) THEN p.id END)
			FROM auditions au
			JOIN theaters t ON t.id = au.theater_id
			JOIN instruments i ON i.id = au.instrument_id
			JOIN roles r ON r.id = au.role_id
			LEFT JOIN roles o ON o.id = au.obligation_role_id
			JOIN piece_audition pa ON pa.audition_id = au.id
			JOIN pieces p ON p.id = pa.piece_id
			LEFT JOIN sessions s ON s.piece_id = p.id AND s.user_id = ? AND s.minutes > 0 AND s.date >= ?
			WHERE au.audition_date >= ?
			GROUP BY au.id ORDER BY au.audition_date",
        )?;
        let rows = stmt
            .query_map(params![user_id, since, user_id, since, today_s], |row| {
                let obligation: Option<String> = row.get(3)?;
                Ok((
                    crate::db::derived_audition_name(
                        &row.get::<_, String>(0)?,
                        &row.get::<_, String>(1)?,
                        &row.get::<_, String>(2)?,
                        obligation.as_deref(),
                    ),
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>>>()?;
        let mut coverage = Vec::new();
        for (name, total, touched) in rows {
            if total == 0 {
                continue;
            }
            let pct = touched * 100 / total;
            coverage.push(StatRow {
                name,
                pct,
                touched,
                total,
                ..Default::default()
            });
        }
        Ok(coverage)
    }

    /// Studied, rated sessions as confidence observations.
    pub fn conf_rows(&self, user_id: i64) -> Result<Vec<ConfSession>> {
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT date, confidence FROM sessions WHERE user_id=? AND minutes > 0 AND confidence > 0 ORDER BY date",
        )?;
        let rows = stmt
            .query_map(params![user_id], |row| {
                Ok(ConfSession {
                    date: row.get(0)?,
                    conf: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// The aggregates behind the diary charts, unrendered:
    /// distribution bands, weekly hours, weekly confidence,
    /// consistency counts, and the current streak.
    pub fn raw_diary_stats(&self, user_id: i64) -> Result<RawDiaryStats> {
        let totals = self.piece_totals(user_id)?;
        let mut counts = vec![0i64; DIST_EDGES.len() - 1];
        for tot in &totals {
            if *tot > 0 {
                counts[dist_bucket(*tot)] += 1;
            }
        }
        let days = self.day_totals(user_id)?;
        Ok(RawDiaryStats {
            dist: counts
                .iter()
                .enumerate()
                .map(|(bucket, count)| DistBand {
                    min_minutes: DIST_EDGES[bucket],
                    max_minutes: DIST_EDGES[bucket + 1],
                    count: *count,
                })
                .collect(),
            dist_pieces: totals.len() as i64,
            weeks: aggregate_weeks(&days),
            conf_weeks: aggregate_conf_weeks(&self.conf_rows(user_id)?),
            week_counts: week_counts(&days),
            streak: current_streak(&days, &crate::db::today_str()),
        })
    }

    pub fn diary_stats(&self, user_id: i64) -> Result<DiaryStats> {
        Ok(DiaryStats {
            auditions: self.audition_time_rows(user_id)?,
            coverage: self.coverage_rows(user_id)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture user id in a fresh test database.
    const UID: i64 = 1;

    #[test]
    fn buckets() {
        assert_eq!(dist_bucket(0), 0);
        assert_eq!(dist_bucket(14), 0);
        assert_eq!(dist_bucket(15), 1);
        assert_eq!(dist_bucket(500), 4);
    }

    #[test]
    fn percentile_interpolates() {
        assert_eq!(percentile(&[], 95.0), 0.0);
        assert_eq!(percentile(&[2.0], 95.0), 2.0);
        assert!((percentile(&[1.0, 2.0, 3.0, 4.0], 50.0) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn weeks_aggregate_by_monday() {
        let days = vec![
            DayTotal {
                date: "2026-10-12".into(),
                minutes: 60,
            }, // Monday
            DayTotal {
                date: "2026-10-14".into(),
                minutes: 120,
            }, // Wednesday
            DayTotal {
                date: "2026-10-19".into(),
                minutes: 30,
            }, // next Monday
        ];
        let weeks = aggregate_weeks(&days);
        assert_eq!(weeks.len(), 2);
        assert_eq!(weeks[0].monday, "2026-10-12");
        assert!((weeks[0].mean - 1.5).abs() < 1e-9);
        assert_eq!(weeks[0].days, 2);
    }

    #[test]
    fn streak_counts_back_from_today_or_yesterday() {
        let days = vec![
            DayTotal {
                date: "2026-10-12".into(),
                minutes: 10,
            },
            DayTotal {
                date: "2026-10-13".into(),
                minutes: 10,
            },
            DayTotal {
                date: "2026-10-14".into(),
                minutes: 10,
            },
        ];
        assert_eq!(current_streak(&days, "2026-10-14"), 3);
        assert_eq!(current_streak(&days, "2026-10-15"), 3);
        assert_eq!(current_streak(&days, "2026-10-16"), 0);
    }

    #[test]
    fn week_counts_fill_gaps() {
        let days = vec![
            DayTotal {
                date: "2026-09-28".into(),
                minutes: 10,
            },
            DayTotal {
                date: "2026-10-12".into(),
                minutes: 10,
            },
        ];
        let counts = week_counts(&days);
        assert_eq!(counts.len(), 3);
        assert_eq!(counts[1].days, 0);
    }

    // ---------- coverage batch: pure functions ----------

    #[test]
    fn percentile_exact_rank_and_bounds() {
        assert_eq!(percentile(&[1.0, 2.0, 3.0], 50.0), 2.0);
        assert_eq!(percentile(&[1.0, 2.0, 3.0], 0.0), 1.0);
        assert_eq!(percentile(&[1.0, 2.0, 3.0], 100.0), 3.0);
    }

    fn day(date: &str, minutes: i64) -> DayTotal {
        DayTotal {
            date: date.to_string(),
            minutes,
        }
    }

    #[test]
    fn aggregate_weeks_skips_bad_rows() {
        let days = vec![
            day("2026-10-12", 0),
            day("2026-10-12", -5),
            day("not-a-date", 30),
            day("2026-10-12", 60),
            day("2026-10-19", 90),
        ];
        let weeks = aggregate_weeks(&days);
        assert_eq!(weeks.len(), 2);
        assert_eq!(weeks[0].days, 1);
        assert!((weeks[1].mean - 1.5).abs() < 1e-9);
        assert!(aggregate_weeks(&[]).is_empty());
    }

    #[test]
    fn aggregate_conf_weeks_skips_and_means() {
        let rows = vec![
            ConfSession {
                date: "2026-10-12".into(),
                conf: 0,
            },
            ConfSession {
                date: "2026-10-12".into(),
                conf: -1,
            },
            ConfSession {
                date: "not-a-date".into(),
                conf: 3,
            },
            ConfSession {
                date: "2026-10-12".into(),
                conf: 4,
            },
            ConfSession {
                date: "2026-10-14".into(),
                conf: 2,
            },
            ConfSession {
                date: "2026-10-19".into(),
                conf: 5,
            },
        ];
        let weeks = aggregate_conf_weeks(&rows);
        assert_eq!(weeks.len(), 2);
        assert!((weeks[0].mean - 3.0).abs() < 1e-9);
        assert!((weeks[1].mean - 5.0).abs() < 1e-9);
        assert!(aggregate_conf_weeks(&[]).is_empty());
    }

    #[test]
    fn week_counts_ordering_and_empty() {
        // Later week first: the first and last markers move both ways.
        let days = vec![
            day("2026-10-12", 10),
            day("2026-09-28", 10),
            day("2026-10-12", 0),
            day("not-a-date", 10),
        ];
        let counts = week_counts(&days);
        assert_eq!(counts.len(), 3);
        assert_eq!(counts[0].monday, "2026-09-28");
        assert_eq!(counts[2].days, 1);
        // No usable day at all: no first, no last, no rows.
        let days = vec![day("not-a-date", 10), day("2026-10-12", 0)];
        assert!(week_counts(&days).is_empty());
        assert!(week_counts(&[]).is_empty());
    }

    #[test]
    fn streak_fallbacks() {
        let days = vec![day("2026-10-14", 10)];
        assert_eq!(current_streak(&days, "not-a-date"), 0);
        assert_eq!(current_streak(&[], "2026-10-14"), 0);
        assert_eq!(current_streak(&days, "2026-10-14"), 1);
    }

    // ---------- coverage batch: App aggregations ----------

    fn test_app() -> App {
        {
            let app = crate::test_support::test_app();
            crate::test_support::fixture(&app);
            app
        }
    }

    fn rel_day(offset: i64) -> String {
        let t = chrono::NaiveDate::parse_from_str(&crate::db::today_str(), "%Y-%m-%d").unwrap();
        (t + chrono::Duration::days(offset))
            .format("%Y-%m-%d")
            .to_string()
    }

    fn seed_stats(app: &App) {
        let db = app.db.lock().unwrap();
        for (id, name, offset) in [
            (101, "A1", 30),
            (102, "A2", 40),
            (103, "A3", 30),
            (104, "A4", -30),
        ] {
            db.execute(
                "INSERT INTO theaters (id, name, short_name, city) VALUES (?, ?, ?, '')",
                params![id, name, name],
            )
            .unwrap();
            db.execute(
                "INSERT INTO auditions (id, theater_id, instrument_id, role_id, audition_date)
                VALUES (?, ?, 3, 4, ?)",
                params![id, id, rel_day(offset)],
            )
            .unwrap();
        }
        for id in [101, 102, 103, 104] {
            db.execute(
                "INSERT INTO pieces (id, composer, work) VALUES (?, 'C', 'W')",
                params![id],
            )
            .unwrap();
        }
        for (piece, audition) in [
            (101, 101),
            (102, 101),
            (102, 102),
            (103, 101),
            (101, 103),
            (101, 104),
            (104, 102),
        ] {
            db.execute(
                "INSERT INTO piece_audition (piece_id, audition_id) VALUES (?, ?)",
                params![piece, audition],
            )
            .unwrap();
        }
        for (offset, piece, minutes, conf) in [
            (0, 101, 30, 4),
            (-20, 101, 50, 5),
            (-20, 102, 10, 3),
            (0, 103, 99, 2),
            (-20, 104, 15, 1),
        ] {
            db.execute(
                "INSERT INTO sessions (user_id, date, piece_id, minutes, confidence, note) VALUES (1, ?, ?, ?, ?, '')",
                params![rel_day(offset), piece, minutes, conf],
            )
            .unwrap();
        }
        db.execute(
            "INSERT INTO mocks (id, user_id, audition_id, date) VALUES (1, 1, 101, ?)",
            params![rel_day(-5)],
        )
        .unwrap();
        db.execute(
            "INSERT INTO mock_items (id, mock_id, piece_id, position) VALUES (1, 1, 102, 1)",
            [],
        )
        .unwrap();
    }

    #[test]
    fn aggregations_on_a_seeded_database() {
        let app = test_app();
        seed_stats(&app);
        let mut totals = app.piece_totals(UID).unwrap();
        totals.sort_unstable();
        assert_eq!(totals, vec![10, 15, 80, 99]);
        let days = app.day_totals(UID).unwrap();
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].minutes, 75);
        assert_eq!(days[1].minutes, 129);
        let rows = app.audition_time_rows(UID).unwrap();
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[0].name, "A1: Cello (Fila)");
        assert_eq!(rows[0].pct, 100);
        assert_eq!(rows[0].minutes, 189);
        let a2 = rows.iter().find(|r| r.name == "A2: Cello (Fila)").unwrap();
        assert_eq!(a2.pct, 13);
        let coverage = app.coverage_rows(UID).unwrap();
        let ours: Vec<_> = coverage
            .iter()
            .filter(|r| {
                [
                    "A1: Cello (Fila)",
                    "A2: Cello (Fila)",
                    "A3: Cello (Fila)",
                    "A4: Cello (Fila)",
                ]
                .contains(&r.name.as_str())
            })
            .collect();
        assert_eq!(ours.len(), 3);
        let a1 = ours.iter().find(|r| r.name == "A1: Cello (Fila)").unwrap();
        assert_eq!((a1.touched, a1.total, a1.pct), (2, 3, 66));
        let a2 = ours.iter().find(|r| r.name == "A2: Cello (Fila)").unwrap();
        // The unrated mock item belongs to A1: it touches
        // nothing for A2, and no A2 piece has recent study time.
        assert_eq!((a2.touched, a2.total, a2.pct), (0, 2, 0));
        let a3 = ours.iter().find(|r| r.name == "A3: Cello (Fila)").unwrap();
        assert_eq!((a3.touched, a3.total, a3.pct), (1, 1, 100));
        let stats = app.diary_stats(UID).unwrap();
        let raw = app.raw_diary_stats(UID).unwrap();
        assert_eq!(raw.dist_pieces, 4);
        assert_eq!(raw.dist.len(), 5);
        assert_eq!((raw.dist[0].min_minutes, raw.dist[0].max_minutes), (0, 15));
        assert_eq!(
            (raw.dist[4].min_minutes, raw.dist[4].max_minutes),
            (120, 240)
        );
        assert!(!raw.weeks.is_empty());
        assert!(!raw.week_counts.is_empty());
        assert_eq!(raw.streak, 1);
        assert_eq!(stats.auditions.len(), 4);
        let ours: Vec<_> = stats
            .coverage
            .iter()
            .filter(|r| {
                [
                    "A1: Cello (Fila)",
                    "A2: Cello (Fila)",
                    "A3: Cello (Fila)",
                    "A4: Cello (Fila)",
                ]
                .contains(&r.name.as_str())
            })
            .collect();
        assert_eq!(ours.len(), 3);
    }

    #[test]
    fn aggregations_on_an_empty_database() {
        let app = test_app();
        assert!(app.piece_totals(UID).unwrap().is_empty());
        assert!(app.day_totals(UID).unwrap().is_empty());
        assert!(app.audition_time_rows(UID).unwrap().is_empty());
        assert!(
            app.coverage_rows(UID)
                .unwrap()
                .iter()
                .all(|r| r.touched == 0)
        );
        let stats = app.diary_stats(UID).unwrap();
        assert!(stats.auditions.is_empty());
        let raw = app.raw_diary_stats(UID).unwrap();
        assert_eq!(raw.dist_pieces, 0);
        assert!(raw.weeks.is_empty());
        assert_eq!(raw.streak, 0);
    }
}
