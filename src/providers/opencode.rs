use crate::canonical::{
    AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole, CanonicalToolCall,
};
use crate::error::{AppError, Result};
use crate::models::DialogueItem;
use crate::providers::DialogueProvider;
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

pub struct OpencodeProvider {
    base_dir: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct OpencodeListCache {
    cache_version: u32,
    db_len: u64,
    db_modified_ms: u128,
    items: Vec<DialogueItem>,
}

#[derive(Default, Clone)]
struct OpencodeListStats {
    user_count: usize,
    model_count: usize,
    total_steps: usize,
    size_bytes: u64,
}

fn load_opencode_list_stats(conn: &Connection) -> HashMap<String, OpencodeListStats> {
    let mut stats = load_opencode_message_stats(conn)
        .unwrap_or_else(|| load_opencode_message_stats_fallback(conn));
    if let Ok(mut stmt) =
        conn.prepare("SELECT session_id, SUM(length(data)) FROM part GROUP BY session_id")
        && let Ok(rows) = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
    {
        for row in rows.flatten() {
            let (session_id, part_size) = row;
            let entry = stats.entry(session_id).or_default();
            entry.size_bytes = entry.size_bytes.saturating_add(part_size.max(0) as u64);
        }
    }
    stats
}

fn load_opencode_message_stats(conn: &Connection) -> Option<HashMap<String, OpencodeListStats>> {
    let mut stmt = conn
        .prepare(
            "SELECT session_id, \
                    CASE WHEN json_valid(data) THEN json_extract(data, '$.role') END, \
                    COUNT(*), SUM(length(data)) \
             FROM message GROUP BY session_id, 2",
        )
        .ok()?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .ok()?;
    let mut stats = HashMap::<String, OpencodeListStats>::new();
    for row in rows.flatten() {
        let (session_id, role, count, data_size) = row;
        let entry = stats.entry(session_id).or_default();
        entry.total_steps += count.max(0) as usize;
        entry.size_bytes = entry.size_bytes.saturating_add(data_size.max(0) as u64);
        match role.as_deref() {
            Some("user") => entry.user_count += count.max(0) as usize,
            Some("assistant") => entry.model_count += count.max(0) as usize,
            _ => {}
        }
    }
    Some(stats)
}

fn load_opencode_message_stats_fallback(conn: &Connection) -> HashMap<String, OpencodeListStats> {
    let mut stats = HashMap::<String, OpencodeListStats>::new();
    if let Ok(mut stmt) = conn.prepare("SELECT session_id, data, length(data) FROM message")
        && let Ok(rows) = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
    {
        for row in rows.flatten() {
            let (session_id, data, data_size) = row;
            let entry = stats.entry(session_id).or_default();
            entry.size_bytes = entry.size_bytes.saturating_add(data_size.max(0) as u64);
            entry.total_steps += 1;
            if let Ok(value) = serde_json::from_str::<Value>(&data) {
                match value.get("role").and_then(Value::as_str) {
                    Some("user") => entry.user_count += 1,
                    Some("assistant") => entry.model_count += 1,
                    _ => {}
                }
            }
        }
    }
    stats
}

impl OpencodeProvider {
    pub fn new() -> Self {
        let base_dir = AgentKind::Opencode
            .default_storage_dir()
            .unwrap_or_else(|| PathBuf::from("."));
        Self { base_dir }
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn db_path(&self) -> PathBuf {
        self.base_dir.join("opencode.db")
    }

    fn open_readonly(&self) -> Result<Connection> {
        Ok(Connection::open_with_flags(
            self.db_path(),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?)
    }

    fn cache_path(&self) -> Option<PathBuf> {
        dirs::cache_dir().map(|dir| dir.join("ai-dialogs").join("opencode-sessions.json"))
    }

    fn current_cache_signature(&self) -> Option<(u64, u128)> {
        let metadata = fs::metadata(self.db_path()).ok()?;
        let modified_ms = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        Some((metadata.len(), modified_ms))
    }

    fn read_list_cache(&self) -> Option<Vec<DialogueItem>> {
        let (db_len, db_modified_ms) = self.current_cache_signature()?;
        let cache_path = self.cache_path()?;
        let cache: OpencodeListCache =
            serde_json::from_reader(std::fs::File::open(cache_path).ok()?).ok()?;
        if cache.cache_version == 3
            && cache.db_len == db_len
            && cache.db_modified_ms == db_modified_ms
        {
            Some(cache.items)
        } else {
            None
        }
    }

    fn write_list_cache(&self, items: &[DialogueItem]) {
        let Some((db_len, db_modified_ms)) = self.current_cache_signature() else {
            return;
        };
        let Some(cache_path) = self.cache_path() else {
            return;
        };
        let Ok(_) = fs::create_dir_all(cache_path.parent().unwrap_or(&cache_path)) else {
            return;
        };
        let cache = OpencodeListCache {
            cache_version: 3,
            db_len,
            db_modified_ms,
            items: items.to_vec(),
        };
        if let Ok(file) = std::fs::File::create(cache_path) {
            let _ = serde_json::to_writer(file, &cache);
        }
    }
}

impl Default for OpencodeProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl DialogueProvider for OpencodeProvider {
    fn kind(&self) -> AgentKind {
        AgentKind::Opencode
    }

    fn is_available(&self) -> bool {
        self.db_path().is_file()
    }

    fn base_dir(&self) -> Option<PathBuf> {
        Some(self.base_dir.clone())
    }

    fn count_dialogues(&self) -> usize {
        if let Some(items) = self.read_list_cache() {
            return items.len();
        }
        let Ok(conn) = self.open_readonly() else {
            return 0;
        };
        let table = if table_exists(&conn, "session_v2").unwrap_or(false) {
            "session_v2"
        } else if table_exists(&conn, "session").unwrap_or(false) {
            "session"
        } else {
            return 0;
        };
        let archived_query = format!(
            "SELECT COUNT(*) FROM {table} \
             WHERE time_archived IS NULL OR time_archived = 0"
        );
        conn.query_row(&archived_query, [], |row| {
            row.get::<_, i64>(0).map(|count| count as usize)
        })
        .or_else(|_| {
            conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get::<_, i64>(0).map(|count| count as usize)
            })
        })
        .unwrap_or(0)
    }

    fn list_dialogues(&self) -> Result<Vec<DialogueItem>> {
        if let Some(items) = self.read_list_cache() {
            return Ok(items);
        }
        let conn = self.open_readonly()?;
        let table = if table_exists(&conn, "session_v2")? {
            "session_v2"
        } else if table_exists(&conn, "session")? {
            "session"
        } else {
            return Ok(Vec::new());
        };
        let parent_column = if column_exists(&conn, table, "parent_id")? {
            "parent_id"
        } else {
            "NULL"
        };
        let base_sql = format!(
            "SELECT id, title, directory, time_created, time_updated, model, cost, {parent_column} \
             FROM {table}"
        );
        let sql = format!("{base_sql} WHERE time_archived IS NULL OR time_archived = 0");
        let mut stmt = match conn.prepare(&sql) {
            Ok(stmt) => stmt,
            Err(_) => conn.prepare(&base_sql)?,
        };
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, Option<f64>>(6)?,
                row.get::<_, Option<String>>(7)?,
            ))
        })?;
        let mut items = Vec::new();
        let list_stats = load_opencode_list_stats(&conn);
        for row in rows.flatten() {
            let (id, title, directory, created_ms, updated_ms, _model, cost, parent_id) = row;
            let sidecar = self.base_dir.join("sessions").join(format!("{id}.json"));
            let size = if sidecar.is_file() {
                fs::metadata(&sidecar).map(|m| m.len()).unwrap_or(0)
            } else {
                list_stats
                    .get(&id)
                    .map(|stats| stats.size_bytes)
                    .unwrap_or(0)
            };
            let topic: String = title
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "[OpenCode session]".to_string())
                .chars()
                .take(90)
                .collect();
            let topic = if parent_id
                .as_deref()
                .is_some_and(|parent| !parent.is_empty())
            {
                format!("[Subagent] {topic}")
            } else {
                topic
            };
            let sidecar = self.base_dir.join("sessions").join(format!("{id}.json"));
            let transcript_path = if sidecar.is_file() {
                sidecar
            } else {
                self.db_path()
            };
            let mut item = DialogueItem::new_external(
                id.clone(),
                AgentKind::Opencode,
                topic,
                Some(rfc3339_from_ms(created_ms)),
                list_stats
                    .get(&id)
                    .map(|stats| stats.user_count)
                    .unwrap_or(0),
                list_stats
                    .get(&id)
                    .map(|stats| stats.model_count)
                    .unwrap_or(0),
                size,
                Some(transcript_path),
            )
            .with_user_messages(Vec::new());
            item.total_steps = list_stats
                .get(&item.id)
                .map(|stats| stats.total_steps)
                .unwrap_or(0);
            item.is_empty = item.total_steps == 0;
            let _ = (directory, updated_ms, cost);
            items.push(item);
        }
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        self.write_list_cache(&items);
        Ok(items)
    }

    fn load_canonical(&self, id: &str) -> Result<CanonicalDialogue> {
        let items = self.list_dialogues()?;
        let item = crate::providers::resolve_dialogue(&items, id, Some(AgentKind::Opencode))?
            .ok_or_else(|| AppError::NotFound(id.to_string()))?;
        if let Some(sidecar) = item.transcript_path.as_ref().filter(|path| {
            path.is_file()
                && path.extension().and_then(|ext| ext.to_str()) == Some("json")
                && path.as_path() != self.db_path().as_path()
        }) {
            let file = std::fs::File::open(sidecar)?;
            if let Ok(dialogue) = serde_json::from_reader::<_, CanonicalDialogue>(file) {
                return Ok(dialogue);
            }
        }
        let conn = self.open_readonly()?;
        load_opencode_dialogue(&conn, id)
    }

    fn save_canonical(&self, dialogue: &CanonicalDialogue) -> Result<String> {
        fs::create_dir_all(&self.base_dir)?;
        let conn = Connection::open(self.db_path())?;
        if !table_exists(&conn, "session_v2")? && !table_exists(&conn, "session")? {
            conn.execute_batch(
                "CREATE TABLE session_v2 (
                    id TEXT PRIMARY KEY,
                    project_id TEXT NOT NULL,
                    workspace_id TEXT,
                    parent_id TEXT,
                    fork_session_id TEXT,
                    fork_boundary TEXT,
                    slug TEXT NOT NULL,
                    directory TEXT NOT NULL,
                    path TEXT,
                    title TEXT,
                    version TEXT NOT NULL,
                    share_url TEXT,
                    summary_additions INTEGER,
                    summary_deletions INTEGER,
                    summary_files INTEGER,
                    summary_diffs TEXT,
                    metadata TEXT,
                    cost REAL DEFAULT 0,
                    tokens_input INTEGER DEFAULT 0,
                    tokens_output INTEGER DEFAULT 0,
                    tokens_reasoning INTEGER DEFAULT 0,
                    tokens_cache_read INTEGER DEFAULT 0,
                    tokens_cache_write INTEGER DEFAULT 0,
                    revert TEXT,
                    permission TEXT,
                    agent TEXT,
                    model TEXT,
                    time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL,
                    time_archived INTEGER
                );
                CREATE TABLE message (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL
                );
                CREATE TABLE part (
                    id TEXT PRIMARY KEY,
                    message_id TEXT NOT NULL,
                    session_id TEXT NOT NULL,
                    time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL,
                    data TEXT NOT NULL
                );",
            )?;
        }
        let id = format!("ses_{}", uuid::Uuid::new_v4().simple());
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        let created = dialogue
            .created_at
            .as_ref()
            .map(|s| ms_from_rfc3339(s).unwrap_or(now))
            .unwrap_or(now);
        let updated = dialogue
            .updated_at
            .as_ref()
            .map(|s| ms_from_rfc3339(s).unwrap_or(now))
            .unwrap_or(now);
        let metadata = serde_json::json!({
            "created_at": dialogue.created_at,
            "updated_at": dialogue.updated_at,
        })
        .to_string();

        if table_exists(&conn, "session_v2")? {
            if column_exists(&conn, "session_v2", "metadata")? {
                conn.execute(
                    "INSERT INTO session_v2 \
                     (id, project_id, slug, directory, title, version, model, metadata, time_created, time_updated) \
                     VALUES (?1, 'ai-dialogs', ?2, ?3, ?4, '1.0', ?5, ?6, ?7, ?8)",
                    params![&id, &id, dialogue.metadata.project_path.clone().unwrap_or_default(),
                        dialogue.title, dialogue.metadata.model.clone().unwrap_or_default(),
                        metadata, created, updated],
                )?;
            } else {
                conn.execute(
                    "INSERT INTO session_v2 \
                     (id, project_id, slug, directory, title, version, model, time_created, time_updated) \
                     VALUES (?1, 'ai-dialogs', ?2, ?3, ?4, '1.0', ?5, ?6, ?7)",
                    params![&id, &id, dialogue.metadata.project_path.clone().unwrap_or_default(),
                        dialogue.title, dialogue.metadata.model.clone().unwrap_or_default(),
                        created, updated],
                )?;
            }
        } else if table_exists(&conn, "session")? {
            if column_exists(&conn, "session", "metadata")? {
                conn.execute(
                    "INSERT INTO session \
                     (id, project_id, slug, directory, title, version, model, metadata, time_created, time_updated) \
                     VALUES (?1, 'ai-dialogs', ?2, ?3, ?4, '1.0', ?5, ?6, ?7, ?8)",
                    params![&id, &id, dialogue.metadata.project_path.clone().unwrap_or_default(),
                        dialogue.title, dialogue.metadata.model.clone().unwrap_or_default(),
                        metadata, created, updated],
                )?;
            } else {
                conn.execute(
                    "INSERT INTO session \
                     (id, project_id, slug, directory, title, version, model, time_created, time_updated) \
                     VALUES (?1, 'ai-dialogs', ?2, ?3, ?4, '1.0', ?5, ?6, ?7)",
                    params![&id, &id, dialogue.metadata.project_path.clone().unwrap_or_default(),
                        dialogue.title, dialogue.metadata.model.clone().unwrap_or_default(),
                        created, updated],
                )?;
            }
        } else {
            return Err(AppError::General(
                "OpenCode database has no supported session table".to_string(),
            ));
        }

        for (index, message) in dialogue.messages.iter().enumerate() {
            let message_id = format!("msg_{}", uuid::Uuid::new_v4().simple());
            let role = match message.role {
                CanonicalRole::User => "user",
                CanonicalRole::Assistant => "assistant",
                CanonicalRole::ToolCall => "tool",
                CanonicalRole::System => "system",
            };
            let timestamp = message
                .timestamp
                .as_ref()
                .map(|s| ms_from_rfc3339(s).unwrap_or(created + index as i64))
                .unwrap_or(created + index as i64);
            let data = serde_json::json!({
                "role": role,
                "time": {"created": timestamp},
                "timestamp": message.timestamp,
                "agent": "build",
            });
            conn.execute(
                "INSERT INTO message \
                 (id, session_id, time_created, time_updated, data) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![&message_id, &id, timestamp, timestamp, data.to_string()],
            )?;
            let part_id = format!("prt_{}", uuid::Uuid::new_v4().simple());
            let part = serde_json::json!({"type": "text", "text": message.content});
            conn.execute(
                "INSERT INTO part \
                 (id, message_id, session_id, time_created, time_updated, data) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    &part_id,
                    &message_id,
                    &id,
                    timestamp,
                    timestamp,
                    part.to_string()
                ],
            )?;
            for (call_index, call) in message.tool_calls.iter().enumerate() {
                let tool_part_id = format!("prt_{}", uuid::Uuid::new_v4().simple());
                let tool_part = serde_json::json!({
                    "type": "tool",
                    "call_index": call_index,
                    "tool": call.name,
                    "state": {
                        "input": serde_json::from_str::<Value>(&call.args)
                            .unwrap_or_else(|_| Value::String(call.args.clone())),
                        "output": call.result,
                    },
                });
                conn.execute(
                    "INSERT INTO part \
                     (id, message_id, session_id, time_created, time_updated, data) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        &tool_part_id,
                        &message_id,
                        &id,
                        timestamp,
                        timestamp,
                        tool_part.to_string()
                    ],
                )?;
            }
        }
        let sessions_dir = self.base_dir.join("sessions");
        fs::create_dir_all(&sessions_dir)?;
        let sidecar = sessions_dir.join(format!("{id}.json"));
        let mut saved = dialogue.clone();
        saved.id = id.clone();
        saved.source_agent = AgentKind::Opencode;
        let bytes = serde_json::to_vec_pretty(&saved)?;
        crate::atomic::write_new_file_atomic(&sidecar, &bytes)?;
        Ok(id)
    }
}

fn table_exists(conn: &Connection, table: &str) -> Result<bool> {
    let exists = conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
        params![table],
        |_| Ok(true),
    );
    Ok(matches!(exists, Ok(true)))
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn rfc3339_from_ms(ms: i64) -> String {
    chrono::DateTime::from_timestamp(ms / 1000, ((ms % 1000) * 1_000_000) as u32)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

fn ms_from_rfc3339(value: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(value)
        .ok()
        .map(|dt| dt.timestamp_millis())
}

fn load_opencode_dialogue(conn: &Connection, id: &str) -> Result<CanonicalDialogue> {
    let table = if table_exists(conn, "session_v2")? {
        "session_v2"
    } else {
        "session"
    };
    let has_metadata = column_exists(conn, table, "metadata")?;
    let sql = if has_metadata {
        format!(
            "SELECT title, directory, time_created, time_updated, model, metadata FROM {table} WHERE id = ?1"
        )
    } else {
        format!(
            "SELECT title, directory, time_created, time_updated, model FROM {table} WHERE id = ?1"
        )
    };
    let (title, directory, created_ms, updated_ms, model, metadata) =
        conn.query_row(&sql, params![id], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, Option<String>>(4)?,
                if has_metadata {
                    row.get::<_, Option<String>>(5)?
                } else {
                    None
                },
            ))
        })?;
    let mut dialogue = CanonicalDialogue::new(
        id,
        title.unwrap_or_else(|| "[OpenCode session]".to_string()),
        AgentKind::Opencode,
    );
    if let Some(metadata) = metadata.and_then(|m| serde_json::from_str::<Value>(&m).ok()) {
        dialogue.created_at = metadata
            .get("created_at")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| Some(rfc3339_from_ms(created_ms)));
        dialogue.updated_at = metadata
            .get("updated_at")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| Some(rfc3339_from_ms(updated_ms)));
    } else {
        dialogue.created_at = Some(rfc3339_from_ms(created_ms));
        dialogue.updated_at = Some(rfc3339_from_ms(updated_ms));
    }
    dialogue.metadata.project_path = directory;
    dialogue.metadata.model = model;

    let mut msg_stmt = conn.prepare(
        "SELECT id, data, time_created FROM message \
         WHERE session_id = ?1 ORDER BY time_created, id",
    )?;
    let message_rows = msg_stmt.query_map(params![id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for message_row in message_rows.flatten() {
        let (message_id, data, timestamp) = message_row;
        let Ok(data) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        let role = match data.get("role").and_then(Value::as_str) {
            Some("user") => CanonicalRole::User,
            Some("assistant") => CanonicalRole::Assistant,
            Some("tool") => CanonicalRole::ToolCall,
            Some("system") => CanonicalRole::System,
            _ => continue,
        };
        let mut content_parts = Vec::new();
        let mut tool_calls = Vec::<(usize, CanonicalToolCall)>::new();
        let mut part_stmt =
            conn.prepare("SELECT data FROM part WHERE message_id = ?1 ORDER BY time_created, id")?;
        let part_rows = part_stmt.query_map(params![&message_id], |row| row.get::<_, String>(0))?;
        for part_row in part_rows.flatten() {
            let Ok(part) = serde_json::from_str::<Value>(&part_row) else {
                continue;
            };
            match part.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(text) = part.get("text").and_then(Value::as_str) {
                        content_parts.push(text.to_string());
                    }
                }
                Some("tool") => {
                    let state = part.get("state").and_then(Value::as_object);
                    let name = part
                        .get("tool")
                        .and_then(Value::as_str)
                        .or_else(|| state.and_then(|s| s.get("name")).and_then(Value::as_str))
                        .unwrap_or("tool")
                        .to_string();
                    let args = state
                        .and_then(|s| s.get("input"))
                        .map(Value::to_string)
                        .unwrap_or_default();
                    let result = state
                        .and_then(|s| s.get("output"))
                        .filter(|value| !value.is_null())
                        .map(|value| {
                            value
                                .as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| value.to_string())
                        });
                    let call_index = part
                        .get("call_index")
                        .and_then(Value::as_u64)
                        .unwrap_or(usize::MAX as u64) as usize;
                    tool_calls.push((call_index, CanonicalToolCall { name, args, result }));
                }
                _ => {}
            }
        }
        let mut message = CanonicalMessage::new(role, content_parts.join("\n"));
        message.timestamp = data
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| Some(rfc3339_from_ms(timestamp)));
        tool_calls.sort_by_key(|(index, _)| *index);
        message.tool_calls = tool_calls.into_iter().map(|(_, call)| call).collect();
        dialogue.messages.push(message);
    }
    Ok(dialogue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_inventory_aggregates_counts_and_sizes_in_sql() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE message (session_id TEXT, data TEXT);
             CREATE TABLE part (session_id TEXT, data TEXT);
             INSERT INTO message VALUES ('session', '{\"role\":\"user\"}');
             INSERT INTO message VALUES ('session', '{\"role\":\"assistant\"}');
             INSERT INTO message VALUES ('session', '{\"role\":\"tool\"}');
             INSERT INTO part VALUES ('session', '{\"text\":\"hello\"}');",
        )
        .unwrap();

        let stats = load_opencode_list_stats(&conn);
        let session = stats.get("session").unwrap();
        assert_eq!(session.user_count, 1);
        assert_eq!(session.model_count, 1);
        assert_eq!(session.total_steps, 3);
        assert_eq!(
            session.size_bytes,
            "{\"role\":\"user\"}".len() as u64
                + "{\"role\":\"assistant\"}".len() as u64
                + "{\"role\":\"tool\"}".len() as u64
                + "{\"text\":\"hello\"}".len() as u64
        );
    }
}
