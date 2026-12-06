use crate::canonical::{
    AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole, CanonicalToolCall,
};
use crate::error::{AppError, Result};
use crate::models::DialogueItem;
use crate::providers::DialogueProvider;
use rusqlite::{Connection, OpenFlags, params};
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

pub struct CopilotProvider {
    base_dir: PathBuf,
}

impl CopilotProvider {
    pub fn new() -> Self {
        let base_dir = AgentKind::Copilot
            .default_storage_dir()
            .unwrap_or_else(|| PathBuf::from("."));
        Self { base_dir }
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn store_db(&self) -> PathBuf {
        self.base_dir.join("session-store.db")
    }

    fn state_dir(&self) -> PathBuf {
        self.base_dir.join("session-state")
    }

    fn open_readonly(&self) -> Result<Connection> {
        Ok(Connection::open_with_flags(
            self.store_db(),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?)
    }

    fn timestamp(ms_or_iso: Option<&str>) -> Option<String> {
        ms_or_iso.and_then(|value| {
            if let Ok(ms) = value.parse::<i64>() {
                chrono::DateTime::from_timestamp(ms / 1000, ((ms % 1000) * 1_000_000) as u32)
                    .map(|dt| dt.to_rfc3339())
            } else if !value.is_empty() {
                Some(value.to_string())
            } else {
                None
            }
        })
    }
}

impl Default for CopilotProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl DialogueProvider for CopilotProvider {
    fn kind(&self) -> AgentKind {
        AgentKind::Copilot
    }

    fn is_available(&self) -> bool {
        self.store_db().is_file() || self.state_dir().is_dir()
    }

    fn base_dir(&self) -> Option<PathBuf> {
        Some(self.base_dir.clone())
    }

    fn count_dialogues(&self) -> usize {
        if let Ok(conn) = self.open_readonly()
            && let Ok(count) = conn.query_row("SELECT COUNT(*) FROM sessions", [], |row| {
                row.get::<_, i64>(0).map(|count| count as usize)
            })
        {
            return count;
        }
        fs::read_dir(self.state_dir())
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.path().join("events.jsonl").is_file())
                    .count()
            })
            .unwrap_or(0)
    }

    fn list_dialogues(&self) -> Result<Vec<DialogueItem>> {
        let mut items = Vec::new();
        if self.store_db().is_file()
            && let Ok(conn) = self.open_readonly()
        {
            let mut stmt = conn.prepare(
                "SELECT id, summary, cwd, repository, branch, created_at, updated_at \
                 FROM sessions",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                ))
            })?;

            for row in rows.flatten() {
                let (id, summary, cwd, repository, branch, created_at, updated_at) = row;
                let mut user_messages = Vec::new();
                let mut model_count = 0usize;
                if let Ok(mut turns) = conn.prepare(
                    "SELECT user_message, assistant_response FROM turns \
                     WHERE session_id = ?1 ORDER BY turn_index",
                ) && let Ok(turn_rows) = turns.query_map(params![&id], |turn| {
                    Ok((
                        turn.get::<_, Option<String>>(0)?,
                        turn.get::<_, Option<String>>(1)?,
                    ))
                }) {
                    for turn in turn_rows.flatten() {
                        if let Some(user) = turn.0.filter(|value| !value.trim().is_empty()) {
                            user_messages.push(user);
                        }
                        if turn.1.is_some() {
                            model_count += 1;
                        }
                    }
                }
                let topic = summary
                    .filter(|value| !value.trim().is_empty())
                    .unwrap_or_else(|| {
                        user_messages
                            .first()
                            .cloned()
                            .unwrap_or_else(|| "[Copilot session]".to_string())
                    })
                    .chars()
                    .take(90)
                    .collect();
                let state_file = self.state_dir().join(&id).join("events.jsonl");
                let size = fs::metadata(&state_file).map(|m| m.len()).unwrap_or(0);
                let mut item = DialogueItem::new_external(
                    id,
                    AgentKind::Copilot,
                    topic,
                    created_at.or(updated_at),
                    user_messages.len(),
                    model_count,
                    size,
                    state_file.is_file().then_some(state_file),
                )
                .with_user_messages(user_messages);
                item.metadata_placeholder(cwd, repository, branch);
                items.push(item);
            }
        }

        if items.is_empty()
            && let Ok(entries) = fs::read_dir(self.state_dir())
        {
            for entry in entries.flatten() {
                if !entry.path().is_dir() {
                    continue;
                }
                let id = entry.file_name().to_string_lossy().to_string();
                let events = entry.path().join("events.jsonl");
                if !events.is_file() {
                    continue;
                }
                if let Ok(dialogue) = load_copilot_events(&events, &id) {
                    let size = fs::metadata(&events).map(|m| m.len()).unwrap_or(0);
                    let user_messages = dialogue
                        .messages
                        .iter()
                        .filter(|m| m.role == CanonicalRole::User)
                        .map(|m| m.content.clone())
                        .collect();
                    let item = DialogueItem::new_external(
                        id,
                        AgentKind::Copilot,
                        dialogue.title.clone(),
                        dialogue.created_at.clone(),
                        dialogue.user_messages_count(),
                        dialogue.assistant_messages_count(),
                        size,
                        Some(events),
                    )
                    .with_user_messages(user_messages);
                    items.push(item);
                }
            }
        }

        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(items)
    }

    fn load_canonical(&self, id: &str) -> Result<CanonicalDialogue> {
        let items = self.list_dialogues()?;
        let item = crate::providers::resolve_dialogue(&items, id, Some(AgentKind::Copilot))?
            .ok_or_else(|| AppError::NotFound(id.to_string()))?;
        if let Some(path) = item.transcript_path.as_ref().filter(|p| p.is_file())
            && let Ok(dialogue) = load_copilot_events(path, &item.id)
            && !dialogue.messages.is_empty()
        {
            return Ok(dialogue);
        }
        let conn = self.open_readonly()?;
        let mut dialogue = CanonicalDialogue::new(&item.id, &item.topic, AgentKind::Copilot);
        dialogue.created_at = item.created_at.clone();
        dialogue.updated_at = item.created_at.clone();
        let mut stmt = conn.prepare(
            "SELECT turn_index, user_message, assistant_response, timestamp \
             FROM turns WHERE session_id = ?1 ORDER BY turn_index",
        )?;
        let rows = stmt.query_map(params![&item.id], |row| {
            Ok((
                row.get::<_, Option<String>>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
            ))
        })?;
        for row in rows.flatten() {
            if let Some(user) = row.0.filter(|value| !value.trim().is_empty()) {
                let mut message = CanonicalMessage::new(CanonicalRole::User, user);
                message.timestamp = Self::timestamp(row.2.as_deref());
                dialogue.messages.push(message);
            }
            if let Some(assistant) = row.1.filter(|value| !value.trim().is_empty()) {
                let mut message = CanonicalMessage::new(CanonicalRole::Assistant, assistant);
                message.timestamp = Self::timestamp(row.2.as_deref());
                dialogue.messages.push(message);
            }
        }
        Ok(dialogue)
    }

    fn save_canonical(&self, dialogue: &CanonicalDialogue) -> Result<String> {
        fs::create_dir_all(&self.base_dir)?;
        fs::create_dir_all(self.state_dir())?;
        let conn = if self.store_db().is_file() {
            Connection::open(self.store_db())?
        } else {
            let conn = Connection::open(self.store_db())?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sessions (
                    id TEXT PRIMARY KEY, cwd TEXT, repository TEXT, branch TEXT,
                    summary TEXT, created_at TEXT, updated_at TEXT
                );
                CREATE TABLE IF NOT EXISTS turns (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    session_id TEXT NOT NULL, turn_index INTEGER NOT NULL,
                    user_message TEXT, assistant_response TEXT, timestamp TEXT,
                    UNIQUE(session_id, turn_index)
                );",
            )?;
            conn
        };
        let id = uuid::Uuid::new_v4().simple().to_string();
        let now = chrono::Utc::now().to_rfc3339();
        let created = dialogue.created_at.clone().unwrap_or_else(|| now.clone());
        conn.execute(
            "INSERT INTO sessions \
             (id, cwd, repository, branch, summary, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                &id,
                dialogue.metadata.project_path,
                Option::<String>::None,
                Option::<String>::None,
                dialogue.title,
                created,
                dialogue
                    .updated_at
                    .clone()
                    .unwrap_or_else(|| created.clone()),
            ],
        )?;

        let mut turn = 0usize;
        let mut pending_user: Option<String> = None;
        for message in &dialogue.messages {
            match message.role {
                CanonicalRole::User => pending_user = Some(message.content.clone()),
                CanonicalRole::Assistant => {
                    conn.execute(
                        "INSERT INTO turns \
                         (session_id, turn_index, user_message, assistant_response, timestamp) \
                         VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![
                            &id,
                            turn as i64,
                            pending_user.take(),
                            message.content,
                            message.timestamp,
                        ],
                    )?;
                    turn += 1;
                }
                _ => {}
            }
        }
        if let Some(user) = pending_user {
            conn.execute(
                "INSERT INTO turns \
                 (session_id, turn_index, user_message, assistant_response, timestamp) \
                 VALUES (?1, ?2, ?3, NULL, NULL)",
                params![&id, turn as i64, user],
            )?;
        }

        let state_file = self.state_dir().join(&id).join("events.jsonl");
        fs::create_dir_all(state_file.parent().unwrap())?;
        let mut bytes = Vec::new();
        writeln!(
            &mut bytes,
            "{}",
            serde_json::json!({
                "type": "session.start",
                "data": {"sessionId": id, "startTime": created},
            })
        )?;
        for message in &dialogue.messages {
            let event_type = match message.role {
                CanonicalRole::User => "user.message",
                CanonicalRole::Assistant => "assistant.message",
                CanonicalRole::ToolCall => "tool.message",
                CanonicalRole::System => "system.message",
            };
            writeln!(
                &mut bytes,
                "{}",
                serde_json::json!({
                    "type": event_type,
                    "data": {
                        "content": message.content,
                        "tool_calls": message.tool_calls,
                    },
                    "timestamp": message.timestamp,
                })
            )?;
        }
        crate::atomic::write_new_file_atomic(&state_file, &bytes)?;
        Ok(id)
    }
}

trait DialogueItemMetadata {
    fn metadata_placeholder(
        &mut self,
        cwd: Option<String>,
        repository: Option<String>,
        branch: Option<String>,
    );
}

impl DialogueItemMetadata for DialogueItem {
    fn metadata_placeholder(
        &mut self,
        _cwd: Option<String>,
        _repository: Option<String>,
        _branch: Option<String>,
    ) {
    }
}

fn load_copilot_events(path: &Path, id: &str) -> Result<CanonicalDialogue> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let mut dialogue = CanonicalDialogue::new(id, "[Copilot session]", AgentKind::Copilot);
    dialogue.created_at = None;
    dialogue.updated_at = None;
    let mut first_user = None;
    let mut call_locations = HashMap::<String, (usize, usize)>::new();
    for line in reader.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let event_type = value.get("type").and_then(Value::as_str).unwrap_or("");
        if event_type == "session.start" {
            let timestamp = value
                .get("data")
                .and_then(|d| d.get("startTime"))
                .and_then(Value::as_str)
                .or_else(|| value.get("timestamp").and_then(Value::as_str));
            if let Some(timestamp) = timestamp {
                dialogue.created_at = Some(timestamp.to_string());
            }
        }
        let timestamp = value
            .get("timestamp")
            .and_then(Value::as_str)
            .map(str::to_string);
        match event_type {
            "user.message" => {
                let data = value.get("data").unwrap_or(&Value::Null);
                let raw_content = data
                    .get("content")
                    .and_then(Value::as_str)
                    .filter(|content| !content.trim().is_empty())
                    .or_else(|| {
                        data.get("transformedContent")
                            .and_then(Value::as_str)
                            .filter(|content| !content.contains("<memories>"))
                    });
                if let Some(raw_content) = raw_content {
                    let content = crate::cleaner::clean_provider_content(raw_content);
                    if !content.is_empty() {
                        let mut message =
                            CanonicalMessage::new(CanonicalRole::User, content.clone());
                        message.timestamp = timestamp.clone();
                        if first_user.is_none() {
                            first_user = Some(content.chars().take(90).collect());
                        }
                        dialogue.updated_at = timestamp.clone();
                        dialogue.messages.push(message);
                    }
                }
            }
            "assistant.message" => {
                let data = value.get("data").unwrap_or(&Value::Null);
                let raw_content = data
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .or_else(|| {
                        data.get("content")
                            .and_then(Value::as_array)
                            .map(|_| data["content"].to_string())
                    });
                if let Some(raw_content) = raw_content {
                    let content = crate::cleaner::clean_provider_content(&raw_content);
                    let mut message = CanonicalMessage::new(CanonicalRole::Assistant, content);
                    message.timestamp = timestamp.clone();
                    if let Some(tool_calls) = data
                        .get("tool_calls")
                        .and_then(|calls| serde_json::from_value(calls.clone()).ok())
                    {
                        message.tool_calls = tool_calls;
                    }
                    if let Some(requests) = data.get("toolRequests").and_then(Value::as_array) {
                        for request in requests {
                            let call_id = request
                                .get("toolCallId")
                                .or_else(|| request.get("id"))
                                .and_then(Value::as_str)
                                .map(str::to_string);
                            let name = request
                                .get("toolName")
                                .or_else(|| request.get("name"))
                                .and_then(Value::as_str)
                                .unwrap_or("tool")
                                .to_string();
                            let args = request
                                .get("arguments")
                                .map(Value::to_string)
                                .unwrap_or_default();
                            let call_index = message.tool_calls.len();
                            message.tool_calls.push(CanonicalToolCall {
                                name,
                                args,
                                result: None,
                            });
                            if let Some(call_id) = call_id {
                                call_locations
                                    .insert(call_id, (dialogue.messages.len(), call_index));
                            }
                        }
                    }
                    dialogue.updated_at = timestamp.clone();
                    dialogue.messages.push(message);
                }
            }
            "tool.execution_start" => {
                let data = value.get("data").unwrap_or(&Value::Null);
                let call_id = data
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(call_id) = call_id {
                    let name = data
                        .get("toolName")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_string();
                    let args = data
                        .get("arguments")
                        .map(Value::to_string)
                        .unwrap_or_default();
                    let message_index = if let Some(index) = dialogue
                        .messages
                        .iter()
                        .rposition(|message| message.role == CanonicalRole::Assistant)
                    {
                        index
                    } else {
                        let index = dialogue.messages.len();
                        let mut message = CanonicalMessage::new(CanonicalRole::Assistant, "");
                        message.timestamp = timestamp.clone();
                        dialogue.messages.push(message);
                        index
                    };
                    let call_index = dialogue.messages[message_index].tool_calls.len();
                    dialogue.messages[message_index]
                        .tool_calls
                        .push(CanonicalToolCall {
                            name,
                            args,
                            result: None,
                        });
                    call_locations.insert(call_id, (message_index, call_index));
                }
            }
            "tool.execution_complete" => {
                let data = value.get("data").unwrap_or(&Value::Null);
                let call_id = data
                    .get("toolCallId")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if let Some(call_id) = call_id
                    && let Some((message_index, call_index)) = call_locations.remove(&call_id)
                {
                    let result = data
                        .get("result")
                        .and_then(|result| result.get("content"))
                        .and_then(|content| {
                            content
                                .as_str()
                                .map(str::to_string)
                                .or_else(|| serde_json::to_string_pretty(content).ok())
                        })
                        .or_else(|| {
                            data.get("shellExecution")
                                .and_then(|shell| shell.get("exitCode"))
                                .map(|code| format!("exit code: {code}"))
                        });
                    if let Some(result) = result
                        && let Some(call) = dialogue
                            .messages
                            .get_mut(message_index)
                            .and_then(|message| message.tool_calls.get_mut(call_index))
                    {
                        call.result = Some(crate::cleaner::clean_provider_content(&result));
                    }
                }
            }
            "tool.message" => {
                let data = value.get("data").unwrap_or(&Value::Null);
                let content = data
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_default();
                let content = crate::cleaner::clean_provider_content(&content);
                let mut message = CanonicalMessage::new(CanonicalRole::ToolCall, content);
                message.timestamp = timestamp.clone();
                if let Some(tool_calls) = data
                    .get("tool_calls")
                    .and_then(|calls| serde_json::from_value(calls.clone()).ok())
                {
                    message.tool_calls = tool_calls;
                }
                dialogue.updated_at = timestamp.clone();
                dialogue.messages.push(message);
            }
            "system.message" => {
                let data = value.get("data").unwrap_or(&Value::Null);
                let content = data
                    .get("content")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_default();
                let content = crate::cleaner::clean_provider_content(&content);
                if !content.is_empty() {
                    let mut message = CanonicalMessage::new(CanonicalRole::System, content);
                    message.timestamp = timestamp.clone();
                    dialogue.updated_at = timestamp.clone();
                    dialogue.messages.push(message);
                }
            }
            _ => {}
        }
    }
    if let Some(title) = first_user {
        dialogue.title = title;
    }
    Ok(dialogue)
}
