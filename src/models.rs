use crate::canonical::AgentKind;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub name: String,
    pub args: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueStep {
    pub role: String,
    pub time: String,
    #[serde(default)]
    pub timestamp: Option<String>,
    pub content: String,
    #[serde(default)]
    pub tool_calls: Vec<ToolCall>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolExportMode {
    Full,
    Compact,
}

impl DialogueStep {
    pub fn display_timestamp(&self) -> String {
        if let Some(timestamp) = self.timestamp.as_deref().filter(|s| !s.is_empty()) {
            return chrono::DateTime::parse_from_rfc3339(timestamp)
                .map(|date| date.format("%Y-%m-%d %H:%M:%S").to_string())
                .unwrap_or_else(|_| timestamp.to_string());
        }
        if self.time.is_empty() {
            String::new()
        } else {
            format!("date unknown {}", self.time)
        }
    }
}

pub fn canonical_steps(dialogue: &crate::canonical::CanonicalDialogue) -> Vec<DialogueStep> {
    dialogue
        .messages
        .iter()
        .filter_map(|message| {
            let content = crate::cleaner::clean_provider_content(&message.content);
            if matches!(message.role, crate::canonical::CanonicalRole::System) {
                return None;
            }
            if matches!(message.role, crate::canonical::CanonicalRole::User)
                && (content.starts_with("<environment_context>")
                    || content.starts_with("<memories>")
                    || content.starts_with("<system-reminder>")
                    || content.starts_with("<system_notification>"))
            {
                return None;
            }
            let tool_calls = message
                .tool_calls
                .iter()
                .map(|call| ToolCall {
                    name: call.name.clone(),
                    args: crate::cleaner::clean_provider_content(&call.args),
                    result: call
                        .result
                        .as_deref()
                        .map(crate::cleaner::clean_provider_content),
                })
                .collect::<Vec<_>>();
            if content.trim().is_empty() && tool_calls.is_empty() {
                return None;
            }
            Some(DialogueStep {
                role: message.role.as_str().to_string(),
                time: String::new(),
                timestamp: message.timestamp.clone(),
                content,
                tool_calls,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DialogueItem {
    pub id: String,
    pub agent: AgentKind,
    pub is_in_trash: bool,
    pub trash_folder: Option<PathBuf>,
    pub brain_path: PathBuf,
    pub db_path: PathBuf,
    pub annot_path: PathBuf,
    pub presence_path: PathBuf,
    pub transcript_path: Option<PathBuf>,

    pub created_at: Option<String>,
    pub deleted_at: Option<String>,
    pub user_messages: Vec<String>,
    pub user_msgs_count: usize,
    pub model_msgs_count: usize,
    pub total_steps: usize,
    pub first_user_msg: String,
    pub topic: String,
    pub is_subagent: bool,
    pub is_empty: bool,
    pub size_bytes: u64,
    pub is_marked: bool,
}

impl DialogueItem {
    pub fn with_user_messages(mut self, messages: Vec<String>) -> Self {
        self.first_user_msg = messages.first().cloned().unwrap_or_default();
        self.user_messages = messages;
        self
    }

    pub fn date_str(&self) -> String {
        crate::cleaner::format_date(self.created_at.as_deref())
    }

    pub fn deleted_date_str(&self) -> String {
        crate::cleaner::format_date(self.deleted_at.as_deref())
    }

    pub fn formatted_size(&self) -> String {
        crate::cleaner::format_bytes(self.size_bytes)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_external(
        id: String,
        agent: AgentKind,
        topic: String,
        created_at: Option<String>,
        user_msgs_count: usize,
        model_msgs_count: usize,
        size_bytes: u64,
        transcript_path: Option<PathBuf>,
    ) -> Self {
        let is_empty = user_msgs_count == 0 && model_msgs_count == 0;
        let is_subagent = topic.starts_with("[Subagent]");
        let empty_path = PathBuf::new();
        Self {
            id,
            agent,
            is_in_trash: false,
            trash_folder: None,
            brain_path: empty_path.clone(),
            db_path: empty_path.clone(),
            annot_path: empty_path.clone(),
            presence_path: empty_path,
            transcript_path,
            created_at,
            deleted_at: None,
            user_messages: Vec::new(),
            user_msgs_count,
            model_msgs_count,
            total_steps: user_msgs_count + model_msgs_count,
            first_user_msg: topic.clone(),
            topic,
            is_subagent,
            is_empty,
            size_bytes,
            is_marked: false,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct ActiveItemJson<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub created_at: Option<&'a str>,
    pub user_messages_count: usize,
    pub model_messages_count: usize,
    pub size_bytes: u64,
    pub is_subagent: bool,
    pub is_empty: bool,
    pub topic: &'a str,
}

#[derive(Debug, Serialize)]
pub struct TrashItemJson<'a> {
    pub id: &'a str,
    pub agent: &'a str,
    pub created_at: Option<&'a str>,
    pub deleted_at: Option<&'a str>,
    pub size_bytes: u64,
    pub topic: &'a str,
    pub trash_folder: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DialogueStoreJson<'a> {
    pub active: Vec<ActiveItemJson<'a>>,
    pub trash: Vec<TrashItemJson<'a>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::{CanonicalDialogue, CanonicalMessage, CanonicalRole, CanonicalToolCall};

    #[test]
    fn canonical_steps_omit_empty_messages_but_keep_tool_only_messages() {
        let mut dialogue =
            CanonicalDialogue::new("id", "topic", crate::canonical::AgentKind::Claude);
        dialogue.messages = vec![
            CanonicalMessage::new(
                CanonicalRole::User,
                "<system-reminder>noise</system-reminder>",
            ),
            CanonicalMessage::new(CanonicalRole::Assistant, " \n "),
        ];
        let mut tool_only = CanonicalMessage::new(CanonicalRole::Assistant, "");
        tool_only.tool_calls.push(CanonicalToolCall {
            name: "read_file".into(),
            args: "{\"path\":\"main.rs\"}".into(),
            result: None,
        });
        dialogue.messages.push(tool_only);

        let steps = canonical_steps(&dialogue);

        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].tool_calls[0].name, "read_file");
    }
}
