use crate::canonical::{
    AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole, CanonicalToolCall,
};
use crate::error::{AppError, Result};
use crate::models::DialogueItem;
use crate::providers::DialogueProvider;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

pub struct CodexProvider {
    base_dir: PathBuf,
}

impl Default for CodexProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl CodexProvider {
    pub fn new() -> Self {
        let base_dir = AgentKind::Codex
            .default_storage_dir()
            .unwrap_or_else(|| PathBuf::from("."));
        Self { base_dir }
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    fn sessions_dir(&self) -> PathBuf {
        self.base_dir.join("sessions")
    }

    fn collect_jsonl_files(&self) -> Vec<PathBuf> {
        let mut files = Vec::new();
        let sessions = self.sessions_dir();
        if !sessions.is_dir() {
            return files;
        }

        for entry in WalkDir::new(&sessions).into_iter().flatten() {
            let p = entry.path();
            if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                files.push(p.to_path_buf());
            }
        }
        files
    }
}

struct CodexSummary {
    id: String,
    title: String,
    created_at: Option<String>,
    user_count: usize,
    assistant_count: usize,
    total_steps: usize,
    user_messages: Vec<String>,
}

impl DialogueProvider for CodexProvider {
    fn kind(&self) -> AgentKind {
        AgentKind::Codex
    }

    fn is_available(&self) -> bool {
        self.base_dir.is_dir()
    }

    fn base_dir(&self) -> Option<PathBuf> {
        Some(self.base_dir.clone())
    }

    fn count_dialogues(&self) -> usize {
        self.collect_jsonl_files().len()
    }

    fn list_dialogues(&self) -> Result<Vec<DialogueItem>> {
        let mut items = Vec::new();
        for path in self.collect_jsonl_files() {
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            let size = metadata.len();
            if size == 0 {
                continue;
            }
            let Some(summary) = load_codex_summary(&path) else {
                continue;
            };
            let mut item = DialogueItem::new_external(
                summary.id,
                AgentKind::Codex,
                summary.title,
                summary.created_at,
                summary.user_count,
                summary.assistant_count,
                size,
                Some(path),
            )
            .with_user_messages(summary.user_messages);
            item.total_steps = summary.total_steps;
            item.is_empty = summary.total_steps == 0;
            items.push(item);
        }
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(items)
    }

    fn load_canonical(&self, id: &str) -> Result<CanonicalDialogue> {
        let items = self.list_dialogues()?;
        let item = crate::providers::resolve_dialogue(&items, id, Some(AgentKind::Codex))?
            .ok_or_else(|| AppError::NotFound(id.to_string()))?;
        let path = item
            .transcript_path
            .as_ref()
            .ok_or_else(|| AppError::NotFound(id.to_string()))?;
        load_codex_file(path)
    }

    fn save_canonical(&self, dialogue: &CanonicalDialogue) -> Result<String> {
        if dialogue.messages.iter().any(|message| {
            message.role != CanonicalRole::Assistant && !message.tool_calls.is_empty()
        }) {
            return Err(AppError::General(
                "Codex tool calls must belong to assistant messages; cannot preserve this role"
                    .into(),
            ));
        }
        let now = Utc::now();
        let new_id = crate::canonical::uuid_v4_simple();
        let year = now.format("%Y").to_string();
        let month = now.format("%m").to_string();
        let day = now.format("%d").to_string();

        let date_dir = self.sessions_dir().join(year).join(month).join(day);
        fs::create_dir_all(&date_dir)?;

        let filename = format!(
            "rollout-{}-{}.jsonl",
            now.format("%Y-%m-%dT%H-%M-%S"),
            new_id
        );
        let session_file = date_dir.join(filename);
        let mut bytes = Vec::new();
        let timestamp = dialogue
            .created_at
            .clone()
            .unwrap_or_else(|| now.to_rfc3339());
        let cwd = dialogue
            .metadata
            .project_path
            .clone()
            .unwrap_or(std::env::current_dir()?.to_string_lossy().into_owned());
        let header = json!({
            "timestamp": timestamp,
            "type": "session_meta",
            "payload": {
                "id": new_id,
                "timestamp": timestamp,
                "cwd": cwd,
                "originator": "ai-dialogs",
                "cli_version": env!("CARGO_PKG_VERSION"),
                "source": "cli",
                "model_provider": "openai",
                "title": dialogue.title,
                "updated_at": dialogue.updated_at,
            }
        });
        writeln!(&mut bytes, "{header}")?;

        for (idx, msg) in dialogue.messages.iter().enumerate() {
            let timestamp = msg.timestamp.clone().unwrap_or_else(|| now.to_rfc3339());
            if msg.role == CanonicalRole::ToolCall {
                let record = json!({
                    "timestamp":timestamp, "type":"response_item",
                    "payload":{"type":"function_call_output",
                        "call_id":format!("orphan_{}", crate::canonical::uuid_v4_simple()),
                        "output":msg.content}
                });
                writeln!(&mut bytes, "{record}")?;
                continue;
            }
            let role = match msg.role {
                CanonicalRole::User => "user",
                CanonicalRole::Assistant => "assistant",
                CanonicalRole::System => "developer",
                CanonicalRole::ToolCall => unreachable!("handled as function_call_output"),
            };

            let content_type = if role == "assistant" {
                "output_text"
            } else {
                "input_text"
            };

            let line_obj = json!({
                "timestamp": timestamp,
                "ordinal": idx + 1,
                "type": "response_item",
                "payload": {
                    "type": "message",
                    "id": format!("msg_{}", crate::canonical::uuid_v4_simple()),
                    "role": role,
                    "content": [
                        {
                            "type": content_type,
                            "text": msg.content
                        }
                    ]
                }
            });

            writeln!(&mut bytes, "{}", serde_json::to_string(&line_obj)?)?;
            for call in &msg.tool_calls {
                let call_id = format!("call_{}", crate::canonical::uuid_v4_simple());
                let record = json!({
                    "timestamp": timestamp, "type": "response_item",
                    "payload": {"type":"function_call", "call_id":call_id,
                        "name":call.name, "arguments":call.args}
                });
                writeln!(&mut bytes, "{record}")?;
                if let Some(output) = &call.result {
                    let record = json!({
                        "timestamp": timestamp, "type": "response_item",
                        "payload": {"type":"function_call_output", "call_id":call_id, "output":output}
                    });
                    writeln!(&mut bytes, "{record}")?;
                }
            }
        }
        crate::atomic::write_new_file_atomic(&session_file, &bytes)?;
        Ok(new_id)
    }
}

fn load_codex_summary(path: &Path) -> Option<CodexSummary> {
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let mut id = stem
        .get(stem.len().saturating_sub(36)..)
        .filter(|suffix| uuid::Uuid::parse_str(suffix).is_ok())
        .unwrap_or_else(|| stem.strip_prefix("rollout-").unwrap_or(stem))
        .to_string();
    let mut title = "Codex Dialogue".to_string();
    let mut created_at = None;
    let mut user_count = 0usize;
    let mut assistant_count = 0usize;
    let mut total_steps = 0usize;
    let mut user_messages = Vec::new();
    let file = File::open(path).ok()?;
    for line in BufReader::new(file).lines().take(5000) {
        let Ok(line) = line else {
            continue;
        };
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let payload = record.get("payload").unwrap_or(&record);
        if record["type"] == "session_meta" {
            if let Some(meta_id) = payload["id"].as_str() {
                id = meta_id.to_string();
            }
            if let Some(timestamp) = payload["timestamp"].as_str() {
                created_at = Some(timestamp.to_string());
            }
            if let Some(meta_title) = payload["title"].as_str()
                && !meta_title.trim().is_empty()
            {
                title = meta_title.chars().take(90).collect();
            }
            continue;
        }
        if created_at.is_none()
            && let Some(timestamp) = record["timestamp"].as_str()
        {
            created_at = Some(timestamp.to_string());
        }
        if matches!(
            payload["type"].as_str(),
            Some("function_call" | "function_call_output")
        ) {
            total_steps += 1;
        }
        match payload["role"].as_str() {
            Some("user") => {
                user_count += 1;
                total_steps += 1;
                if let Some(content) = extract_codex_text(payload) {
                    if title == "Codex Dialogue" {
                        let first_line = content.lines().next().unwrap_or_default().trim();
                        if !first_line.is_empty()
                            && !first_line.starts_with("<environment_context>")
                        {
                            title = first_line.chars().take(90).collect();
                        }
                    }
                    if user_messages.len() < 20 {
                        user_messages.push(content);
                    }
                }
            }
            Some("assistant") => {
                assistant_count += 1;
                total_steps += 1;
            }
            Some("system" | "developer") => total_steps += 1,
            _ => {}
        }
    }
    Some(CodexSummary {
        id,
        title,
        created_at,
        user_count,
        assistant_count,
        total_steps,
        user_messages,
    })
}

fn load_codex_file(path: &Path) -> Result<CanonicalDialogue> {
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let id = stem
        .get(stem.len().saturating_sub(36)..)
        .filter(|suffix| uuid::Uuid::parse_str(suffix).is_ok())
        .unwrap_or_else(|| stem.strip_prefix("rollout-").unwrap_or(stem));
    let mut dialogue = CanonicalDialogue::new(id, "Codex Dialogue", AgentKind::Codex);
    dialogue.created_at = None;
    dialogue.updated_at = None;
    let mut stored_updated_at = None;
    let mut has_title = false;
    let mut calls: HashMap<String, (usize, usize)> = HashMap::new();
    let mut outputs = Vec::new();
    let mut current_assistant = None;
    for line in BufReader::new(File::open(path)?).lines() {
        let line = line?;
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let payload = record.get("payload").unwrap_or(&record);
        let timestamp = record["timestamp"].as_str().map(str::to_string);
        if let Some(timestamp) = &timestamp {
            dialogue.created_at.get_or_insert_with(|| timestamp.clone());
            dialogue.updated_at = Some(timestamp.clone());
        }
        if record["type"] == "session_meta" {
            if let Some(id) = payload["id"].as_str() {
                dialogue.id = id.to_string();
            }
            if let Some(timestamp) = payload["timestamp"].as_str() {
                dialogue.created_at = Some(timestamp.to_string());
            }
            if let Some(title) = payload["title"].as_str() {
                dialogue.title = title.to_string();
                has_title = true;
            }
            dialogue.metadata.project_path = payload["cwd"].as_str().map(str::to_string);
            stored_updated_at = payload["updated_at"].as_str().map(str::to_string);
            continue;
        }
        if payload["type"] == "function_call" {
            if current_assistant.is_none() {
                current_assistant = Some(dialogue.messages.len());
                dialogue.messages.push(CanonicalMessage {
                    id: format!("{}-{}", dialogue.id, dialogue.messages.len() + 1),
                    role: CanonicalRole::Assistant,
                    content: String::new(),
                    timestamp: timestamp.clone(),
                    tool_calls: Vec::new(),
                    model: None,
                });
            }
            let message_index = current_assistant.expect("assistant inserted above");
            let message = &mut dialogue.messages[message_index];
            if let Some(call_id) = payload["call_id"].as_str() {
                calls.insert(
                    call_id.to_string(),
                    (message_index, message.tool_calls.len()),
                );
            }
            message.tool_calls.push(CanonicalToolCall {
                name: payload["name"].as_str().unwrap_or("tool").to_string(),
                args: payload["arguments"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                result: None,
            });
            continue;
        }
        if payload["type"] == "function_call_output" {
            let output = payload["output"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| payload["output"].to_string());
            outputs.push((
                payload["call_id"].as_str().map(str::to_string),
                dialogue.messages.len(),
            ));
            dialogue.messages.push(CanonicalMessage {
                id: format!("{}-result-{}", dialogue.id, dialogue.messages.len()),
                role: CanonicalRole::ToolCall,
                content: output,
                timestamp,
                tool_calls: Vec::new(),
                model: None,
            });
            continue;
        }
        let role = match payload["role"].as_str() {
            Some("user") => CanonicalRole::User,
            Some("assistant") => CanonicalRole::Assistant,
            Some("system" | "developer") => CanonicalRole::System,
            _ => continue,
        };
        if role == CanonicalRole::System {
            continue;
        }
        let Some(content) = extract_codex_text(payload) else {
            continue;
        };
        let cleaned = crate::cleaner::clean_provider_content(&content);
        if cleaned.is_empty()
            || cleaned.starts_with("<environment_context>")
            || cleaned.starts_with("Approved command prefix saved:")
            || cleaned.starts_with("This is an incremental tools update.")
        {
            continue;
        }
        if !has_title && role == CanonicalRole::User {
            let first_line = cleaned.lines().next().unwrap_or_default().trim();
            if !first_line.is_empty() && !first_line.starts_with("<environment_context>") {
                dialogue.title = first_line.chars().take(90).collect();
                has_title = true;
            }
        }
        current_assistant = (role == CanonicalRole::Assistant).then_some(dialogue.messages.len());
        dialogue.messages.push(CanonicalMessage {
            id: payload["id"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("{}-{}", dialogue.id, dialogue.messages.len() + 1)),
            role,
            content: cleaned,
            timestamp,
            tool_calls: Vec::new(),
            model: None,
        });
    }
    crate::canonical::attach_tool_results(&mut dialogue.messages, calls, outputs);
    dialogue.updated_at = stored_updated_at
        .or(dialogue.updated_at)
        .or_else(|| dialogue.created_at.clone());
    Ok(dialogue)
}

fn extract_codex_text(payload: &Value) -> Option<String> {
    if let Some(c) = payload.get("content") {
        if let Some(s) = c.as_str() {
            return Some(s.to_string());
        }
        if let Some(arr) = c.as_array() {
            let mut parts = Vec::new();
            for item in arr {
                if let Some(t) = item.get("text").and_then(|t| t.as_str()) {
                    parts.push(t);
                }
            }
            if !parts.is_empty() {
                return Some(parts.join("\n"));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDir;

    #[test]
    fn saved_rollout_starts_with_metadata_and_preserves_search_text_and_dates() {
        let fixture = TestDir::new("codex-metadata");
        let provider = CodexProvider::with_base_dir(fixture.path().to_path_buf());
        let mut dialogue = CanonicalDialogue::new("source", "Historical title", AgentKind::Claude);
        dialogue.created_at = Some("2020-01-02T03:04:05Z".into());
        dialogue.updated_at = Some("2020-01-02T04:04:05Z".into());
        dialogue.metadata.project_path = Some(fixture.path().to_string_lossy().into_owned());
        dialogue.messages = vec![
            CanonicalMessage::new(CanonicalRole::User, "First prompt\nMore context"),
            CanonicalMessage::new(CanonicalRole::User, "Later searchable keyword"),
            CanonicalMessage::new(CanonicalRole::Assistant, "Answer"),
        ];
        let id = provider.save_canonical(&dialogue).unwrap();
        let items = provider.list_dialogues().unwrap();
        assert_eq!(items[0].id, id);
        assert_eq!(
            items[0].user_messages,
            ["First prompt\nMore context", "Later searchable keyword"]
        );
        let records = fs::read_to_string(items[0].transcript_path.as_ref().unwrap()).unwrap();
        let header: Value = serde_json::from_str(records.lines().next().unwrap()).unwrap();
        assert_eq!(header["type"], "session_meta");
        assert_eq!(header["payload"]["id"], id);
        assert_eq!(
            header["payload"]["timestamp"],
            dialogue.created_at.as_ref().unwrap().as_str()
        );
        assert_eq!(
            header["payload"]["cwd"],
            dialogue.metadata.project_path.as_ref().unwrap().as_str()
        );
        let loaded = provider.load_canonical(&id[..8]).unwrap();
        assert_eq!(loaded.id, id);
        assert_eq!(loaded.title, dialogue.title);
        assert_eq!(loaded.created_at, dialogue.created_at);
        assert_eq!(loaded.updated_at, dialogue.updated_at);
        assert_eq!(loaded.messages.len(), 3);
    }

    #[test]
    fn metadata_id_wins_over_filename_and_legacy_rollouts_use_uuid_suffix() {
        let fixture = TestDir::new("codex-id");
        let provider = CodexProvider::with_base_dir(fixture.path().to_path_buf());
        fs::create_dir_all(provider.sessions_dir()).unwrap();
        let uuid = "12345678-1234-4234-8234-123456789abc";
        let path = provider
            .sessions_dir()
            .join(format!("rollout-2020-01-02T03-04-05-{uuid}.jsonl"));
        let message = json!({"type":"response_item", "payload":{"type":"message", "role":"user", "content":"Undated question"}});
        fs::write(&path, message.to_string()).unwrap();
        assert_eq!(provider.list_dialogues().unwrap()[0].id, uuid);
        let loaded = provider.load_canonical(uuid).unwrap();
        assert_eq!(loaded.created_at, None);
        assert_eq!(loaded.updated_at, None);
        let header = json!({"type":"session_meta", "payload":{"id":"metadata-id", "timestamp":"2020-01-02T03:04:05Z"}});
        fs::write(path, format!("{header}\n{message}\n")).unwrap();
        assert_eq!(provider.list_dialogues().unwrap()[0].id, "metadata-id");
        let loaded = provider.load_canonical("metadata-id").unwrap();
        assert_eq!(loaded.created_at.as_deref(), Some("2020-01-02T03:04:05Z"));
    }
}
