//! Mock auditions: a random draw of pieces from one audition,
//! played once each, in order, with a self rating per piece.

use crate::db::{App, Result};
use crate::i18n::decimal;
use rusqlite::params;
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Mock {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "AuditionID")]
    pub audition_id: i64,
    #[serde(rename = "RoundID", serialize_with = "crate::db::ser_null_i64")]
    pub round_id: Option<i64>,
    #[serde(rename = "RoundName")]
    pub round_name: String,
    #[serde(rename = "Date")]
    pub date: String,
    #[serde(rename = "RecordTake")]
    pub record_take: bool,
    #[serde(rename = "Items")]
    pub items: Vec<MockItem>,
    #[serde(rename = "Rated")]
    pub rated: i64,
    /// Items marked as skipped: no rating, no effect.
    #[serde(rename = "Skipped")]
    pub skipped: i64,
    #[serde(rename = "Mean")]
    pub mean: f64,
    /// Localized mean, stamped by handlers that render it.
    #[serde(rename = "MeanText")]
    pub mean_text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MockItem {
    #[serde(rename = "ID")]
    pub id: i64,
    #[serde(rename = "MockID")]
    pub mock_id: i64,
    #[serde(rename = "PieceID")]
    pub piece_id: i64,
    #[serde(rename = "Position")]
    pub position: i64,
    /// 0 until rated; rating is final (one take).
    #[serde(rename = "Confidence")]
    pub confidence: i64,
    #[serde(rename = "Note")]
    pub note: String,
    /// The item was skipped: note marker, confidence 0.
    #[serde(rename = "Skipped")]
    pub skipped: bool,
    /// Composer — work, stamped from the piece.
    #[serde(rename = "Title")]
    pub title: String,
    #[serde(rename = "Movement")]
    pub movement: String,
    /// The extract labels this audition asks for.
    #[serde(rename = "SegmentLabels")]
    pub segment_labels: Vec<String>,
    /// The note of the link between the piece and the audition.
    #[serde(rename = "LinkNote")]
    pub link_note: String,
    /// The link marks the piece as a choice for this audition.
    #[serde(rename = "Optional")]
    pub optional: bool,
}

impl App {
    pub fn mock_by_id(&self, user_id: i64, id: i64) -> Result<Mock> {
        let (mut mock, items) = {
            let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
            let mut m = db.query_row(
                "SELECT m.id, m.audition_id, m.round_id, COALESCE(rd.name, ''), m.date, m.record_take
				FROM mocks m LEFT JOIN audition_rounds rd ON rd.id = m.round_id WHERE m.id=? AND m.user_id=?",
                params![id, user_id],
                |row| {
                    Ok(Mock {
                        id: row.get(0)?,
                        audition_id: row.get(1)?,
                        round_id: row.get(2)?,
                        round_name: row.get(3)?,
                        date: row.get(4)?,
                        record_take: row.get::<_, i64>(5)? != 0,
                        ..Default::default()
                    })
                },
            )?;
            let mut stmt = db.prepare(
                "SELECT mi.id, mi.mock_id, mi.piece_id, mi.position, mi.confidence, mi.note,
				p.composer, p.work, p.movement, COALESCE(pc.note, ''), COALESCE(pc.optional, 0)
				FROM mock_items mi
				JOIN pieces p ON p.id = mi.piece_id
				LEFT JOIN piece_audition pc ON pc.piece_id = mi.piece_id AND pc.audition_id = ?
				WHERE mi.mock_id=? ORDER BY mi.position",
            )?;
            let items = stmt
                .query_map(params![m.audition_id, id], |row| {
                    let composer: String = row.get(6)?;
                    let work: String = row.get(7)?;
                    let note: String = row.get(5)?;
                    let skipped = note == crate::db::NOTE_SKIPPED;
                    Ok(MockItem {
                        id: row.get(0)?,
                        mock_id: row.get(1)?,
                        piece_id: row.get(2)?,
                        position: row.get(3)?,
                        confidence: row.get(4)?,
                        note: if skipped { String::new() } else { note },
                        skipped,
                        title: format!("{composer} — {work}"),
                        movement: row.get(8)?,
                        segment_labels: Vec::new(),
                        link_note: row.get(9)?,
                        optional: row.get::<_, i64>(10)? != 0,
                    })
                })?
                .collect::<Result<Vec<_>>>()?;
            m.items = items.clone();
            (m, items)
        };
        let mut items = items;
        for it in &mut items {
            let by_id: std::collections::HashMap<i64, String> = self
                .segments_for_piece(it.piece_id)?
                .into_iter()
                .map(|s| (s.id, s.label))
                .collect();
            let ids = self.link_segment_ids(it.piece_id, mock.audition_id)?;
            it.segment_labels = ids.iter().filter_map(|id| by_id.get(id).cloned()).collect();
        }
        mock.items = items.clone();
        let mut sum = 0i64;
        for it in &items {
            if it.skipped {
                mock.skipped += 1;
            }
            if it.confidence > 0 {
                mock.rated += 1;
                sum += it.confidence;
            }
        }
        if mock.rated > 0 {
            mock.mean = sum as f64 / mock.rated as f64;
        }
        Ok(mock)
    }

    /// List the mocks of one audition, newest first.
    pub fn audition_mocks(&self, user_id: i64, audition_id: i64) -> Result<Vec<Mock>> {
        let ids = {
            let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
            let mut stmt =
                db.prepare("SELECT id FROM mocks WHERE user_id=? AND audition_id=? ORDER BY date DESC, id DESC")?;

            stmt.query_map(params![user_id, audition_id], |row| row.get::<_, i64>(0))?
                .collect::<Result<Vec<_>>>()?
        };
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(self.mock_by_id(user_id, id)?);
        }
        Ok(out)
    }

    /// The pieces a mock can draw from: linked pieces of the
    /// audition, restricted to one round when a round is chosen. A
    /// piece with no round is asked in every round, so it always
    /// belongs. With best_only, each choice cluster collapses to
    /// its best-prepared member, read through the segment scope of
    /// its link, as in the readiness units; mandatory pieces and
    /// unclustered pieces always stay.
    pub fn mock_pool(
        &self,
        user_id: i64,
        audition_id: i64,
        round_id: Option<i64>,
        best_only: bool,
    ) -> Result<Vec<i64>> {
        let pool = {
            let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
            match round_id {
                Some(round) => {
                    let mut stmt = db.prepare(
                        "SELECT pc.piece_id FROM piece_audition pc JOIN pieces p ON p.id = pc.piece_id
					WHERE pc.audition_id=? AND (pc.round_id IS NULL OR pc.round_id=?)",
                    )?;
                    stmt.query_map(params![audition_id, round], |row| row.get::<_, i64>(0))?
                        .collect::<Result<Vec<_>>>()?
                }
                None => {
                    let mut stmt = db.prepare(
                        "SELECT pc.piece_id FROM piece_audition pc JOIN pieces p ON p.id = pc.piece_id
					WHERE pc.audition_id=?",
                    )?;
                    stmt.query_map(params![audition_id], |row| row.get::<_, i64>(0))?
                        .collect::<Result<Vec<_>>>()?
                }
            }
        };
        if !best_only {
            return Ok(pool);
        }
        let in_pool: std::collections::HashSet<i64> = pool.into_iter().collect();
        let pieces: Vec<crate::db::Piece> = self
            .list_pieces(user_id, audition_id, "", "")?
            .into_iter()
            .filter(|p| in_pool.contains(&p.id))
            .collect();
        let today = chrono::NaiveDate::parse_from_str(&crate::db::today_str(), "%Y-%m-%d")
            .unwrap_or_else(|_| chrono::NaiveDate::from_ymd_opt(1970, 1, 1).unwrap());
        let mut scores: std::collections::HashMap<i64, f64> = std::collections::HashMap::new();
        for p in &pieces {
            let scope = self.link_segment_ids(p.id, audition_id)?;
            let mut sessions = self.prep_sessions(user_id, p.id)?;
            if !scope.is_empty() {
                sessions.retain(|s| crate::segments::counts(s.segment_id, &scope));
            }
            let observations = crate::prepmap::merge_mock_observations(
                &sessions,
                &self.mock_observations(user_id, p.id, Some(audition_id))?,
            );
            let (score, _, _, _) = crate::prepmap::prep_score(p.difficulty, &observations, today);
            scores.insert(p.id, score);
        }
        Ok(
            crate::prepmap::readiness_units(&pieces, audition_id, &scores)
                .into_iter()
                .map(|u| u.piece_id)
                .collect(),
        )
    }

    /// The rated mock items of one piece as zero-minute
    /// confidence observations, newest first. The security
    /// rating of a take weighs in the preparation score as one
    /// session rating; it adds no study volume. With an
    /// audition, only the mocks of that audition count.
    pub fn mock_observations(
        &self,
        user_id: i64,
        piece_id: i64,
        audition_id: Option<i64>,
    ) -> Result<Vec<crate::prepmap::PrepSession>> {
        let db = self.db.lock().unwrap_or_else(|p| p.into_inner());
        let mut stmt = db.prepare(
            "SELECT m.date, mi.confidence FROM mock_items mi
			JOIN mocks m ON m.id = mi.mock_id
			WHERE m.user_id=? AND mi.piece_id=? AND mi.confidence > 0
			AND (? IS NULL OR m.audition_id = ?)
			ORDER BY m.date DESC, mi.id DESC",
        )?;
        let rows = stmt
            .query_map(
                params![user_id, piece_id, audition_id, audition_id],
                |row| {
                    Ok(crate::prepmap::PrepSession {
                        date: row.get(0)?,
                        minutes: 0,
                        confidence: row.get(1)?,
                        segment_id: None,
                        note: crate::prepmap::MOCK_NOTE.to_string(),
                    })
                },
            )?
            .collect::<Result<Vec<_>>>()?;
        Ok(rows)
    }
}

/// Fill the localized mean label used by list views.
pub fn stamp_mock_means(mocks: &mut [Mock], lang: &str) {
    for m in mocks.iter_mut() {
        m.mean_text = decimal(lang, m.mean);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture user id in a fresh test database.
    const UID: i64 = 1;

    fn test_app() -> (App, i64, i64, i64) {
        let app = {
            let app = crate::test_support::test_app();
            crate::test_support::fixture(&app);
            app
        };
        let db = app.db.lock().unwrap();
        db.execute(
            "INSERT INTO auditions(theater_id, instrument_id, role_id, audition_date)
            VALUES(1, 3, 4, '2026-12-06')",
            [],
        )
        .unwrap();
        let aid = db.last_insert_rowid();
        db.execute(
            "INSERT INTO pieces(composer, work) VALUES('Haydn', 'Concerto')",
            [],
        )
        .unwrap();
        let p1 = db.last_insert_rowid();
        db.execute(
            "INSERT INTO pieces(composer, work) VALUES('Dvorak', 'Concerto')",
            [],
        )
        .unwrap();
        let p2 = db.last_insert_rowid();
        db.execute(
            "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?, ?)",
            [p1, aid],
        )
        .unwrap();
        db.execute(
            "INSERT INTO piece_audition(piece_id, audition_id) VALUES(?, ?)",
            [p2, aid],
        )
        .unwrap();
        drop(db);
        (app, aid, p1, p2)
    }

    #[test]
    fn pool_and_mock_round_trip() {
        let (app, aid, p1, p2) = test_app();
        let pool = app.mock_pool(UID, aid, None, false).unwrap();
        assert_eq!(pool.len(), 2);
        {
            let db = app.db.lock().unwrap();
            db.execute(
                "INSERT INTO mocks(user_id, audition_id, date, record_take) VALUES(1, ?, '2026-10-14', 1)",
                [aid],
            )
            .unwrap();
            db.execute("INSERT INTO mock_items(mock_id, piece_id, position, confidence) VALUES(1, ?, 1, 4)", [p1]).unwrap();
            db.execute(
                "INSERT INTO mock_items(mock_id, piece_id, position) VALUES(1, ?, 2)",
                [p2],
            )
            .unwrap();
        }
        let mock = app.mock_by_id(UID, 1).unwrap();
        assert!(mock.record_take);
        assert_eq!(mock.items.len(), 2);
        assert_eq!(mock.items[0].title, "Haydn — Concerto");
        assert_eq!(mock.rated, 1);
        assert!((mock.mean - 4.0).abs() < f64::EPSILON);
        let mocks = app.audition_mocks(UID, aid).unwrap();
        assert_eq!(mocks.len(), 1);
    }

    #[test]
    fn skipped_item_counts_apart_and_feeds_nothing() {
        let (app, aid, p1, p2) = test_app();
        {
            let db = app.db.lock().unwrap();
            db.execute(
                "INSERT INTO mocks(user_id, audition_id, date, record_take) VALUES(1, ?, '2026-10-14', 0)",
                [aid],
            )
            .unwrap();
            db.execute(
                "INSERT INTO mock_items(mock_id, piece_id, position, confidence, note)
                 VALUES(1, ?, 1, 0, 'skipped')",
                [p1],
            )
            .unwrap();
            db.execute(
                "INSERT INTO mock_items(mock_id, piece_id, position, confidence)
                 VALUES(1, ?, 2, 4)",
                [p2],
            )
            .unwrap();
        }
        let mock = app.mock_by_id(UID, 1).unwrap();
        assert_eq!(mock.rated, 1);
        assert_eq!(mock.skipped, 1);
        assert!((mock.mean - 4.0).abs() < f64::EPSILON);
        assert!(mock.items[0].skipped);
        assert_eq!(mock.items[0].note, "", "the marker is not a note");
        assert!(!mock.items[1].skipped);
        assert!(
            app.mock_observations(UID, p1, Some(aid))
                .unwrap()
                .is_empty()
        );
        assert_eq!(app.mock_observations(UID, p2, Some(aid)).unwrap().len(), 1);
    }

    #[test]
    fn best_only_collapses_each_cluster_to_its_best_member() {
        let (app, aid, mandatory, _p2) = test_app();
        let (weak, strong, tied_a, tied_b, round_id) = {
            let db = app.db.lock().unwrap();
            let piece = |work: &str| {
                db.execute(
                    "INSERT INTO pieces(composer, work, difficulty) VALUES('Choice', ?, 3)",
                    [work],
                )
                .unwrap();
                db.last_insert_rowid()
            };
            let weak = piece("Aaa");
            let strong = piece("Bbb");
            let tied_a = piece("Ccc");
            let tied_b = piece("Ddd");
            db.execute(
                "INSERT INTO audition_rounds(audition_id, position, name) VALUES(?, 1, 'Finale')",
                [aid],
            )
            .unwrap();
            let round_id = db.last_insert_rowid();
            // The strong member sits in the finale round only, so a
            // pool for another round collapses to the weak member:
            // the round filter runs before the cluster collapse.
            db.execute(
                "INSERT INTO piece_audition(piece_id, audition_id, optional, cluster, round_id)
				 VALUES(?, ?, 1, 'choice', ?)",
                rusqlite::params![strong, aid, round_id],
            )
            .unwrap();
            for (pid, cluster) in [(weak, "choice"), (tied_a, "tied"), (tied_b, "tied")] {
                db.execute(
                    "INSERT INTO piece_audition(piece_id, audition_id, optional, cluster)
					 VALUES(?, ?, 1, ?)",
                    rusqlite::params![pid, aid, cluster],
                )
                .unwrap();
            }
            let today = crate::db::today_str();
            db.execute(
                "INSERT INTO sessions(user_id, date, piece_id, minutes, confidence) VALUES(1, ?, ?, 180, 5)",
                rusqlite::params![today, strong],
            )
            .unwrap();
            db.execute(
                "INSERT INTO sessions(user_id, date, piece_id, minutes, confidence) VALUES(1, ?, ?, 10, 1)",
                rusqlite::params![today, weak],
            )
            .unwrap();
            (weak, strong, tied_a, tied_b, round_id)
        };
        let mut pool = app.mock_pool(UID, aid, None, true).unwrap();
        pool.sort_unstable();
        let mut want = vec![mandatory, _p2, strong, tied_a];
        want.sort_unstable();
        assert_eq!(pool, want, "best member wins, a tie keeps the first");
        assert!(!pool.contains(&weak));
        assert!(!pool.contains(&tied_b));
        let all = app.mock_pool(UID, aid, None, false).unwrap();
        assert_eq!(all.len(), 6, "every member without best_only");
        // A round the strong member does not belong to: the weak
        // member is the best of the remaining cluster.
        let other_round = {
            let db = app.db.lock().unwrap();
            db.execute(
                "INSERT INTO audition_rounds(audition_id, position, name) VALUES(?, 2, 'Semi')",
                [aid],
            )
            .unwrap();
            db.last_insert_rowid()
        };
        let pool = app.mock_pool(UID, aid, Some(other_round), true).unwrap();
        assert!(pool.contains(&weak));
        assert!(!pool.contains(&strong));
        let pool = app.mock_pool(UID, aid, Some(round_id), true).unwrap();
        assert!(pool.contains(&strong));
        assert!(!pool.contains(&weak));
        // The optional flag stamps from the link of this audition.
        {
            let db = app.db.lock().unwrap();
            db.execute(
                "INSERT INTO mocks(user_id, audition_id, date, record_take) VALUES(1, ?, '2026-10-14', 0)",
                [aid],
            )
            .unwrap();
            db.execute(
                "INSERT INTO mock_items(mock_id, piece_id, position) VALUES(1, ?, 1), (1, ?, 2)",
                rusqlite::params![mandatory, strong],
            )
            .unwrap();
        }
        let mock = app.mock_by_id(UID, 1).unwrap();
        assert!(!mock.items[0].optional);
        assert!(mock.items[1].optional);
    }
}
