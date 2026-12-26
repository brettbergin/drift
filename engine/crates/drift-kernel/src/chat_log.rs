//! Per-project history storage used only by the native chat helper.
use crate::config_store;
use rusqlite::Error::InvalidQuery;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
#[cfg(unix)]
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};

const WEEK: i64 = 7 * 24 * 3600;

/// Persistent conversation log for a single checkout.
pub struct ChatLog {
    db: Connection,
    project: String,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|v| i64::try_from(v.as_secs()).ok())
        .unwrap_or_default()
}

fn changed(n: usize) -> rusqlite::Result<()> {
    if n == 1 { Ok(()) } else { Err(InvalidQuery) }
}

impl ChatLog {
    /// Open a private database in the user's application data directory.
    /// # Errors
    /// Missing home, unsafe directory or unavailable storage.
    #[cfg(windows)]
    pub fn open(project: String) -> rusqlite::Result<Self> {
        use drift_buffer::win_file::private;
        let dir = config_store::usual_path()
            .ok_or(InvalidQuery)?
            .with_file_name("chats");
        private::directory(&dir, true).map_err(|_| InvalidQuery)?;
        let path = dir.join("history.sqlite");
        for suffix in ["", "-journal", "-wal", "-shm"] {
            let file = dir.join(format!("history.sqlite{suffix}"));
            match file.symlink_metadata() {
                Ok(_) => private::file(&file).map_err(|_| InvalidQuery)?,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
                Err(_) => return Err(InvalidQuery),
            }
        }
        if !path.try_exists().map_err(|_| InvalidQuery)? {
            private::create_file(&path).map_err(|_| InvalidQuery)?;
        }
        let db = config_store::chat_database(&path)?;
        private::file(&path).map_err(|_| InvalidQuery)?;
        Self::init(db, project)
    }

    /// Open this project's private chat history.
    /// # Errors
    /// Reject unsafe paths and unavailable storage.
    #[cfg(unix)]
    pub fn open(project: String) -> rusqlite::Result<Self> {
        let dir = config_store::usual_path()
            .filter(|p| p.is_absolute())
            .ok_or(InvalidQuery)?
            .with_file_name("chats");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|_| InvalidQuery)?;
        let info = dir.symlink_metadata().map_err(|_| InvalidQuery)?;
        if !info.is_dir() || info.permissions().mode() & 0o077 != 0 {
            return Err(InvalidQuery);
        }
        let path = drift_buffer::file::real_path(dir)
            .map_err(|_| InvalidQuery)?
            .join("history.sqlite");
        if !path.exists() {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(_) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(_) => return Err(InvalidQuery),
            }
        }
        if !path.symlink_metadata().is_ok_and(|m| m.is_file()) {
            return Err(InvalidQuery);
        }
        Self::init(config_store::chat_database(&path)?, project)
    }

    fn init(db: Connection, project: String) -> rusqlite::Result<Self> {
        db.busy_timeout(std::time::Duration::from_secs(3))?;
        db.create_scalar_function(
            "drift_lower",
            1,
            rusqlite::functions::FunctionFlags::SQLITE_UTF8
                | rusqlite::functions::FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| Ok(ctx.get::<String>(0)?.to_lowercase()),
        )?;
        db.execute_batch("PRAGMA foreign_keys=ON;
            PRAGMA secure_delete=ON;
            CREATE TABLE IF NOT EXISTS sessions(
                id INTEGER PRIMARY KEY AUTOINCREMENT, project TEXT NOT NULL,
                title TEXT NOT NULL DEFAULT 'New chat', touched INTEGER NOT NULL,
                archived INTEGER NOT NULL DEFAULT 0);
            CREATE INDEX IF NOT EXISTS session_list ON sessions(project, archived, touched DESC);
            CREATE TABLE IF NOT EXISTS turns(
                seq INTEGER PRIMARY KEY, session INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
                data TEXT NOT NULL);
            CREATE INDEX IF NOT EXISTS session_turns ON turns(session, seq);")?;
        Ok(Self { db, project })
    }

    /// Create, browse, reopen, archive, restore or explicitly delete one conversation.
    /// # Errors
    /// Unknown action, wrong project, unavailable storage or ineligible deletion.
    pub fn manage(&mut self, request: &Value) -> rusqlite::Result<Value> {
        self.manage_at(request, now())
    }

    fn manage_at(&mut self, request: &Value, now: i64) -> rusqlite::Result<Value> {
        let op = request["action"].as_str().ok_or(InvalidQuery)?;
        let project = &self.project;
        if op == "list" {
            let query = request["query"].as_str().unwrap_or_default().trim();
            let selected = query
                .strip_prefix('#')
                .and_then(|id| id.parse::<i64>().ok());
            let archived = request["archived"].as_bool().unwrap_or_default();
            let offset = request["offset"].as_i64().unwrap_or_default().max(0);
            let mut stmt = self.db.prepare("SELECT s.id,s.title,s.touched,(SELECT count(*) FROM turns WHERE session=s.id)
                FROM sessions s WHERE s.project=?1 AND s.archived=?2 AND
                CASE WHEN ?5 IS NOT NULL THEN s.id=?5
                ELSE (?3='' OR instr(drift_lower(s.title),drift_lower(?3)) OR EXISTS
                (SELECT 1 FROM turns WHERE session=s.id AND
                (instr(drift_lower(json_extract(data,'$.user')),drift_lower(?3)) OR instr(drift_lower(json_extract(data,'$.assistant')),drift_lower(?3)))))
                END ORDER BY s.touched DESC,s.id DESC LIMIT 6 OFFSET ?4")?;
            let page =
                stmt.query_map(params![project, archived, query, offset, selected], |row| {
                    let touched: i64 = row.get(2)?;
                    Ok(json!({
                        "id": row.get::<_,i64>(0)?,
                        "title": row.get::<_,String>(1)?,
                        "touched": touched,
                        "count": row.get::<_,i64>(3)?,
                        "eligible": archived && touched <= now-WEEK
                    }))
                })?;
            let mut rows = page.collect::<rusqlite::Result<Vec<_>>>()?;
            let more = rows.len() > 5;
            rows.truncate(5);
            return Ok(json!({"rows":rows,"more":more}));
        }
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let id = request["id"].as_i64().unwrap_or_default();
        let mut result = json!({"id":id});
        match op {
            "new" => {
                tx.execute("INSERT INTO sessions(project,touched) VALUES(?1,?2)",params![project,now])?;
                result["id"] = json!(tx.last_insert_rowid());
            }
            "open" => {
                let archived: bool = tx.query_row(
                    "UPDATE sessions SET touched=?3 WHERE id=?1 AND project=?2 RETURNING archived",
                    params![id, project, now],
                    |row| row.get(0),
                )?;
                let mut stmt = tx.prepare("SELECT data FROM turns WHERE session=?1 ORDER BY seq")?;
                let turns = stmt.query_map([id], |row| {
                    serde_json::from_str::<Value>(&row.get::<_,String>(0)?).map_err(|_|InvalidQuery)
                })?;
                result["turns"] = Value::Array(turns.collect::<rusqlite::Result<Vec<_>>>()?);
                result["archived"] = json!(archived);
            }
            "archive" | "restore" => changed(tx.execute(
                "UPDATE sessions SET archived=?3,touched=?4 WHERE id=?1 AND project=?2 AND archived<>?3",
                params![id,project,op=="archive",now],
            )?)?,
            "delete" if request["confirmed"] == true => changed(tx.execute(
                "DELETE FROM sessions WHERE id=?1 AND project=?2 AND archived=1 AND touched<=?3",
                params![id,project,now-WEEK],
            )?)?,
            _=>return Err(InvalidQuery),
        }
        tx.commit()?;
        Ok(result)
    }

    /// Check that the current session remains writable.
    /// # Errors
    /// Archived, removed, outside this project or unavailable.
    pub fn active(&self, id: i64) -> rusqlite::Result<()> {
        self.db.query_row(
            "SELECT 1 FROM sessions WHERE project=?1 AND id=?2 AND archived=0",
            params![self.project, id],
            |_| Ok(()),
        )
    }

    /// Append only the visible question and answer with display metadata.
    /// # Errors
    /// Unavailable storage or a session archived or deleted in another window.
    pub fn append(&mut self, id: Option<i64>, turn: &Value) -> rusqlite::Result<i64> {
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let stamp = now();
        let id = if let Some(id) = id {
            id
        } else {
            tx.execute(
                "INSERT INTO sessions(project,touched) VALUES(?1,?2)",
                params![self.project, stamp],
            )?;
            tx.last_insert_rowid()
        };
        let title = turn["user"]
            .as_str()
            .ok_or(InvalidQuery)?
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        changed(tx.execute("UPDATE sessions SET touched=?3,title=CASE WHEN EXISTS(SELECT 1 FROM turns WHERE session=?1) THEN title ELSE substr(?4,1,90) END
            WHERE id=?1 AND project=?2 AND archived=0",params![id,self.project,stamp,title])?)?;
        tx.execute(
            "INSERT INTO turns(session,data) VALUES(?1,?2)",
            params![id, turn.to_string()],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Find relevant turns for a user-requested search without changing the idle clock.
    /// # Errors
    /// Unavailable or malformed history.
    pub fn search(&self, query: &str) -> rusqlite::Result<Vec<Value>> {
        // A session number narrows even a broad question to a single conversation.
        let selected = query.split_whitespace().find_map(|part| {
            let digits = part
                .strip_prefix('#')?
                .trim_end_matches(['?', '.', ',', '!', ':']);
            digits.parse::<i64>().ok()
        });
        let lower = query.to_lowercase();
        let mut terms = Vec::new();
        for word in lower.split(|ch: char| !ch.is_alphanumeric() && ch != '_') {
            if word.len() >= 2
                && !terms.contains(&word)
                && !matches!(
                    word,
                    "the"
                        | "my"
                        | "do"
                        | "in"
                        | "of"
                        | "our"
                        | "to"
                        | "from"
                        | "and"
                        | "it"
                        | "is"
                        | "we"
                        | "on"
                        | "what"
                        | "did"
                        | "about"
                        | "chat"
                        | "history"
                        | "search"
                        | "please"
                        | "for"
                        | "was"
                        | "how"
                        | "can"
                        | "you"
                        | "this"
                        | "that"
                        | "were"
                        | "there"
                        | "last"
                        | "when"
                        | "with"
                        | "me"
                        | "tell"
                        | "which"
                        | "previous"
                        | "earlier"
                        | "chats"
                )
            {
                terms.push(word);
                if terms.len() == 16 {
                    break;
                }
            }
        }
        if terms.is_empty() && selected.is_none() {
            return Ok(vec![]);
        }
        let mut stmt = self.db.prepare(
            "SELECT session,data FROM turns JOIN sessions ON id=session
             WHERE project=?1 AND (?2 IS NULL OR session=?2) ORDER BY seq DESC",
        )?;
        let mut rows = stmt.query(params![self.project, selected])?;
        let mut best = Vec::new();
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let turn: Value =
                serde_json::from_str(&row.get::<_, String>(1)?).map_err(|_| InvalidQuery)?;
            let user = turn["user"].as_str().ok_or(InvalidQuery)?;
            let answer = turn["assistant"].as_str().ok_or(InvalidQuery)?;
            let text = format!("{user}\n{answer}").to_lowercase();
            let words = text.split(|ch: char| !ch.is_alphanumeric() && ch != '_');
            let score = terms
                .iter()
                .filter(|term| words.clone().any(|word| word == **term))
                .count();
            if score == 0 && selected.is_none() {
                continue;
            }
            let excerpt = |s: &str| {
                let mut offset = 0_usize;
                let mut start = 0;
                for piece in s.split_inclusive(|ch: char| !ch.is_alphanumeric() && ch != '_') {
                    let word =
                        piece.trim_end_matches(|ch: char| !ch.is_alphanumeric() && ch != '_');
                    if terms.contains(&word.to_lowercase().as_str()) {
                        start = offset.saturating_sub(160);
                        break;
                    }
                    offset += piece.chars().count();
                }
                s.chars().skip(start).take(650).collect::<String>()
            };
            best.push((
                std::cmp::Reverse(score),
                json!({"session":id,"user":excerpt(user),"assistant":excerpt(answer)}),
            ));
            best.sort_by_key(|x| x.0);
            best.truncate(4);
        }
        Ok(best.into_iter().map(|(_, v)| v).collect())
    }

    /// Record only references that the user actually sends.
    /// # Errors
    /// A selected conversation is gone or belongs to a different project.
    pub fn touch(&mut self, ids: &[i64]) -> rusqlite::Result<()> {
        self.touch_at(ids, now())
    }
    fn touch_at(&mut self, ids: &[i64], now: i64) -> rusqlite::Result<()> {
        let tx = self.db.transaction()?;
        for id in ids {
            changed(tx.execute(
                "UPDATE sessions SET touched=?3 WHERE id=?1 AND project=?2",
                params![id, self.project, now],
            )?)?;
        }
        tx.commit()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_finds_unicode_and_anchors_excerpts_at_whole_words() {
        let db = crate::config_store::chat_database(std::path::Path::new(":memory:")).unwrap();
        let mut log = ChatLog::init(db, "one".into()).unwrap();
        let id = log.append(None, &json!({
            "user":"Übergröße 🐱", "assistant":format!("catalog {} cat ÉDITION", "あ".repeat(900)),
            "plain":false, "truncated":true
        })).unwrap();
        for query in ["ÜBERGRÖßE", "édition", "🐱"] {
            let result = log.manage(&json!({"action":"list","query":query})).unwrap();
            assert_eq!(result["rows"][0]["id"], id);
        }
        let matched = log.search("cat").unwrap();
        let excerpt = matched[0]["assistant"].as_str().unwrap();
        assert!(excerpt.contains("cat ÉDITION"));
        assert!(excerpt.chars().count() <= 650);
        let result = log.manage(&json!({"action":"open","id":id})).unwrap();
        assert_eq!(result["turns"][0]["truncated"], true);
    }

    #[test]
    fn search_by_session_number_is_exact_and_paged() {
        let db = crate::config_store::chat_database(std::path::Path::new(":memory:")).unwrap();
        let mut log = ChatLog::init(db, "one".into()).unwrap();
        for n in 1..=7 {
            log.append(
                None,
                &json!({"user":"ticket status","assistant":format!("reply {n}")}),
            )
            .unwrap();
        }
        let page = log.manage(&json!({"action":"list"})).unwrap();
        assert_eq!(page["rows"].as_array().unwrap().len(), 5);
        assert_eq!(page["more"], true);
        let next = log.manage(&json!({"action":"list","offset":5})).unwrap();
        assert_eq!(next["rows"].as_array().unwrap().len(), 2);
        assert_eq!(next["more"], false);
        log.append(
            None,
            &json!({"user":"As discussed in #3","assistant":"related"}),
        )
        .unwrap();
        let found = log.manage(&json!({"action":"list","query":"#3"})).unwrap();
        assert_eq!(found["rows"].as_array().unwrap().len(), 1);
        assert_eq!(found["rows"][0]["id"], 3);
        let results = log
            .search("What was the ticket status in chat #3?")
            .unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0]["assistant"], "reply 3");
        assert!(log.search("ticket #99").unwrap().is_empty());
        assert_eq!(log.search("#4").unwrap()[0]["assistant"], "reply 4");
        assert!(log.search("et").unwrap().is_empty());
        assert_eq!(log.search("status").unwrap().len(), 4);
    }

    #[test]
    fn archive_requires_seven_idle_days_and_fresh_confirmation() {
        let db = crate::config_store::chat_database(std::path::Path::new(":memory:")).unwrap();
        let mut log = ChatLog::init(db, "project".into()).unwrap();
        let id = log.manage_at(&json!({"action":"new"}), 1).unwrap()["id"]
            .as_i64()
            .unwrap();
        let archive = json!({"action":"archive","id":id});
        let list = json!({"action":"list","archived":true});
        let delete = json!({"action":"delete","id":id,"confirmed":true});
        assert!(log.manage_at(&delete, WEEK + 1).is_err());
        log.manage_at(&archive, 100).unwrap();
        assert!(log.manage_at(&delete, WEEK + 99).is_err());
        assert_eq!(
            log.manage_at(&list, WEEK + 100).unwrap()["rows"][0]["eligible"],
            true
        );
        assert!(
            log.manage_at(&json!({"action":"delete","id":id}), WEEK + 100)
                .is_err()
        );
        log.touch_at(&[id], WEEK + 100).unwrap();
        assert!(log.manage_at(&delete, WEEK + 101).is_err());
        log.manage_at(&json!({"action":"open","id":id}), 2 * WEEK + 100)
            .unwrap();
        assert!(log.manage_at(&delete, 3 * WEEK + 99).is_err());
        log.manage_at(&delete, 3 * WEEK + 100).unwrap();
        assert!(
            log.manage_at(&json!({"action":"open","id":id}), 3 * WEEK + 101)
                .is_err()
        );
        assert!(
            log.manage_at(&list, 3 * WEEK + 101).unwrap()["rows"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
