mod support;

use ai_dialogs::canonical::{
    AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole, CanonicalToolCall,
};
use ai_dialogs::launcher::prepare_launch;
use ai_dialogs::models::DialogueItem;
use ai_dialogs::providers::{DialogueProvider, claude::ClaudeProvider, codex::CodexProvider};
use ai_dialogs::storage::DialogueStore;
use serde_json::json;
use std::fs;

#[test]
fn native_results_keep_orphans_in_place_and_do_not_overwrite_duplicates() {
    for kind in [AgentKind::Codex, AgentKind::Claude] {
        let fixture = support::TestDir::new("native-result-order");
        let (provider, directory): (Box<dyn DialogueProvider>, _) = if kind == AgentKind::Codex {
            (
                Box::new(CodexProvider::with_base_dir(fixture.path().into())),
                fixture.path().join("sessions"),
            )
        } else {
            (
                Box::new(ClaudeProvider::with_base_dir(fixture.path().into())),
                fixture.path().join("projects/example"),
            )
        };
        let output = |id: &str, content: &str| {
            if kind == AgentKind::Codex {
                json!({"type":"response_item","payload":{"type":"function_call_output","call_id":id,"output":content}})
            } else {
                json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":id,"content":content}]}})
            }
        };
        let user = |content: &str| {
            if kind == AgentKind::Codex {
                json!({"type":"response_item","payload":{"type":"message","role":"user","content":content}})
            } else {
                json!({"type":"user","message":{"role":"user","content":content}})
            }
        };
        let mut records = vec![
            output("missing", "Orphan first"),
            output("first", "Early result"),
            user("Prompt"),
        ];
        if kind == AgentKind::Codex {
            records.extend([
                json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":"Reading"}}),
                json!({"type":"response_item","payload":{"type":"function_call","call_id":"first","name":"read_file","arguments":"{}"}}),
                output("first", "Duplicate result"),
                json!({"type":"response_item","payload":{"type":"function_call","call_id":"second","name":"read_file","arguments":"{}"}}),
            ]);
        } else {
            records.extend([
                json!({"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Reading"},{"type":"tool_use","id":"first","name":"read_file","input":{}},{"type":"tool_use","id":"second","name":"read_file","input":{}}]}}),
                output("first", "Duplicate result"),
            ]);
        }
        records.extend([output("second", "Second result"), user("Later prompt")]);
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("native.jsonl");
        fs::write(
            &path,
            records
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let original = fs::read(&path).unwrap();
        let dialogue = provider.load_canonical("native").unwrap();
        assert_eq!(
            dialogue
                .messages
                .iter()
                .map(|m| m.content.as_str())
                .collect::<Vec<_>>(),
            [
                "Orphan first",
                "Prompt",
                "Reading",
                "Duplicate result",
                "Later prompt"
            ],
            "{kind}"
        );
        assert_eq!(dialogue.messages[0].role, CanonicalRole::ToolCall);
        assert_eq!(dialogue.messages[3].role, CanonicalRole::ToolCall);
        let calls = &dialogue.messages[2].tool_calls;
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].result.as_deref(), Some("Early result"));
        assert_eq!(calls[1].result.as_deref(), Some("Second result"));
        assert_eq!(fs::read(path).unwrap(), original);
    }
}

#[test]
fn preparing_codex_resume_preserves_fork_history_bytes() {
    let fixture = support::TestDir::new("review-lineage");
    let sessions = fixture.path().join("sessions/2026/09/14");
    fs::create_dir_all(&sessions).unwrap();
    let path = sessions.join("rollout-child.jsonl");
    let original = format!(
        "{}\n{}\n",
        json!({"type":"session_meta", "ordinal":7, "payload":{
            "id":"child", "cwd":fixture.path(), "forked_from_id":"missing-parent",
            "forked_from_ordinal_exclusive":42, "history_mode":"delta", "history_base":{"ordinal":42}
        }}),
        json!({"type":"response_item", "payload":{"type":"message", "role":"user", "content":"Child prompt"}})
    );
    fs::write(&path, &original).unwrap();
    let item = DialogueItem::new_external(
        "child".into(),
        AgentKind::Codex,
        "Fork".into(),
        None,
        1,
        0,
        0,
        Some(path.clone()),
    );
    let _ = prepare_launch(&item);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        original,
        "preparing a command must not rewrite history"
    );
}

#[test]
fn codex_roundtrip_preserves_tool_calls_and_results() {
    let fixture = support::TestDir::new("review-codex-tools");
    let provider = CodexProvider::with_base_dir(fixture.path().to_path_buf());
    let mut dialogue = CanonicalDialogue::new("source", "Tools", AgentKind::Universal);
    let mut message = CanonicalMessage::new(CanonicalRole::Assistant, "Reading file");
    message.tool_calls.push(CanonicalToolCall {
        name: "read_file".into(),
        args: r#"{"path":"main.rs"}"#.into(),
        result: Some("file contents".into()),
    });
    dialogue.messages.push(message);
    let id = provider.save_canonical(&dialogue).unwrap();
    let loaded = provider.load_canonical(&id).unwrap();
    assert_eq!(
        serde_json::to_value(&loaded.messages[0].tool_calls).unwrap(),
        serde_json::to_value(&dialogue.messages[0].tool_calls).unwrap()
    );
}

#[test]
fn claude_rejects_unsupported_system_context_before_creating_session() {
    let fixture = support::TestDir::new("review-claude-system");
    let provider = ClaudeProvider::with_base_dir(fixture.path().to_path_buf());
    let mut dialogue = CanonicalDialogue::new("source", "Context", AgentKind::Universal);
    dialogue.messages = vec![
        CanonicalMessage::new(CanonicalRole::System, "Never deploy without approval"),
        CanonicalMessage::new(CanonicalRole::User, "Continue the task"),
    ];
    let error = provider.save_canonical(&dialogue).unwrap_err();
    assert!(error.to_string().contains("system instructions"));
    assert!(
        !fixture.path().join("projects").exists(),
        "rejection must not leave a partial import"
    );
}

#[test]
fn claude_roundtrip_preserves_tool_results() {
    let fixture = support::TestDir::new("review-claude-results");
    let provider = ClaudeProvider::with_base_dir(fixture.path().to_path_buf());
    let mut dialogue = CanonicalDialogue::new("source", "Tools", AgentKind::Universal);
    let mut message = CanonicalMessage::new(CanonicalRole::Assistant, "Reading file");
    message.tool_calls.push(CanonicalToolCall {
        name: "read_file".into(),
        args: r#"{"path":"main.rs"}"#.into(),
        result: Some("file contents".into()),
    });
    dialogue.messages.push(message);
    let id = provider.save_canonical(&dialogue).unwrap();
    let loaded = provider.load_canonical(&id).unwrap();
    assert_eq!(
        loaded.messages[0].tool_calls[0].result.as_deref(),
        Some("file contents")
    );
    let item = provider.list_dialogues().unwrap().pop().unwrap();
    assert_eq!(item.user_msgs_count, 0, "tool results are not user prompts");
    let store = DialogueStore::with_base_dir(fixture.path().join("agy"));
    let steps = store.load_conversation_steps(&item);
    assert!(
        steps
            .iter()
            .flat_map(|step| &step.tool_calls)
            .any(|call| call.result.as_deref() == Some("file contents"))
    );
}

#[test]
fn codex_tool_only_rollout_is_not_eligible_for_empty_cleanup() {
    let fixture = support::TestDir::new("review-tool-only");
    let provider = CodexProvider::with_base_dir(fixture.path().to_path_buf());
    let sessions = fixture.path().join("sessions");
    fs::create_dir(&sessions).unwrap();
    let records = [
        json!({"type":"session_meta", "payload":{"id":"tool-only"}}),
        json!({"type":"response_item", "payload":{"type":"function_call", "call_id":"call-1", "name":"read_file", "arguments":"{}"}}),
        json!({"type":"response_item", "payload":{"type":"function_call_output", "call_id":"call-1", "output":"Important output"}}),
    ];
    fs::write(
        sessions.join("rollout-tool-only.jsonl"),
        records
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
    .unwrap();
    let items = provider.list_dialogues().unwrap();
    assert_eq!(items.len(), 1);
    assert!(!items[0].is_empty, "cleanup must retain tool-only history");
    let loaded = provider.load_canonical("tool-only").unwrap();
    assert_eq!(
        loaded.messages[0].tool_calls[0].result.as_deref(),
        Some("Important output")
    );
}

#[test]
fn native_tool_results_are_matched_by_id_instead_of_order_or_name() {
    for kind in [AgentKind::Codex, AgentKind::Claude] {
        let fixture = support::TestDir::new("native-tool-ids");
        let (provider, directory): (Box<dyn DialogueProvider>, _) = match kind {
            AgentKind::Codex => (
                Box::new(CodexProvider::with_base_dir(fixture.path().to_path_buf())),
                fixture.path().join("sessions"),
            ),
            _ => (
                Box::new(ClaudeProvider::with_base_dir(fixture.path().to_path_buf())),
                fixture.path().join("projects/example"),
            ),
        };
        fs::create_dir_all(&directory).unwrap();
        let records = if kind == AgentKind::Codex {
            vec![
                json!({"type":"response_item", "payload":{"type":"message", "role":"assistant", "content":[{"type":"output_text", "text":"Reading"}]}}),
                json!({"type":"response_item", "payload":{"type":"function_call", "call_id":"first", "name":"read_file", "arguments":"{\"path\":\"a\"}"}}),
                json!({"type":"response_item", "payload":{"type":"function_call", "call_id":"second", "name":"read_file", "arguments":"{\"path\":\"b\"}"}}),
                json!({"type":"response_item", "payload":{"type":"function_call_output", "call_id":"second", "output":"contents B"}}),
                json!({"type":"response_item", "payload":{"type":"function_call_output", "call_id":"first", "output":"contents A"}}),
            ]
        } else {
            vec![
                json!({"type":"assistant", "uuid":"assistant", "message":{"role":"assistant", "content":[
                    {"type":"text", "text":"Reading"},
                    {"type":"tool_use", "id":"first", "name":"read_file", "input":{"path":"a"}},
                    {"type":"tool_use", "id":"second", "name":"read_file", "input":{"path":"b"}}
                ]}}),
                json!({"type":"user", "uuid":"results", "message":{"role":"user", "content":[
                    {"type":"tool_result", "tool_use_id":"second", "content":"contents B"},
                    {"type":"tool_result", "tool_use_id":"first", "content":"contents A"}
                ]}}),
            ]
        };
        fs::write(
            directory.join("native.jsonl"),
            records
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        let loaded = provider.load_canonical("native").unwrap();
        assert_eq!(loaded.messages.len(), 1, "{kind}");
        let calls = &loaded.messages[0].tool_calls;
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].result.as_deref(), Some("contents A"));
        assert_eq!(calls[1].result.as_deref(), Some("contents B"));
    }
}

#[test]
fn codex_roundtrip_retains_tool_only_turn_between_text_turns() {
    let fixture = support::TestDir::new("tool-only-turn");
    let provider = CodexProvider::with_base_dir(fixture.path().to_path_buf());
    let mut dialogue = CanonicalDialogue::new("source", "Tools", AgentKind::Universal);
    let mut tool_turn = CanonicalMessage::new(CanonicalRole::Assistant, "");
    tool_turn.tool_calls.push(CanonicalToolCall {
        name: "read_file".into(),
        args: "{}".into(),
        result: Some("result".into()),
    });
    dialogue.messages = vec![
        CanonicalMessage::new(CanonicalRole::User, "Read it"),
        tool_turn,
        CanonicalMessage::new(CanonicalRole::Assistant, "Done"),
    ];
    let id = provider.save_canonical(&dialogue).unwrap();
    let loaded = provider.load_canonical(&id).unwrap();
    assert_eq!(loaded.messages.len(), 3);
    assert_eq!(loaded.messages[1].content, "");
    assert_eq!(
        loaded.messages[1].tool_calls[0].result.as_deref(),
        Some("result")
    );
    assert_eq!(loaded.messages[2].content, "Done");
}

#[test]
fn markdown_export_refuses_to_overwrite_existing_file() {
    let fixture = support::TestDir::new("review-markdown");
    let store = DialogueStore::with_base_dir(fixture.path().join("agy"));
    let input = fixture.path().join("session.json");
    fs::write(
        &input,
        json!({"messages":[{"role":"user", "content":"Question"}]}).to_string(),
    )
    .unwrap();
    let output = fixture.path().join("precious.md");
    fs::write(&output, "Manually edited export").unwrap();
    let item = DialogueItem::new_external(
        "session".into(),
        AgentKind::Universal,
        "Title".into(),
        None,
        1,
        0,
        0,
        Some(input),
    );
    let result = store.export_to_markdown(&item, Some(&output));
    assert_eq!(
        fs::read_to_string(&output).unwrap(),
        "Manually edited export"
    );
    assert!(result.is_err());
}
