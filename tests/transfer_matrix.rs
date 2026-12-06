mod support;

use ai_dialogs::canonical::{AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole};
use ai_dialogs::providers::{
    ProviderRegistry, antigravity::AntigravityProvider, claude::ClaudeProvider,
    codex::CodexProvider, copilot::CopilotProvider, grok::GrokProvider, opencode::OpencodeProvider,
    universal::UniversalProvider,
};
use ai_dialogs::transfer::TransferEngine;

fn registry(fixture: &support::TestDir) -> ProviderRegistry {
    let mut registry = ProviderRegistry::empty();
    registry.register(Box::new(AntigravityProvider::with_base_dir(
        fixture.path().join("agy"),
    )));
    registry.register(Box::new(ClaudeProvider::with_base_dir(
        fixture.path().join("claude"),
    )));
    registry.register(Box::new(CodexProvider::with_base_dir(
        fixture.path().join("codex"),
    )));
    registry.register(Box::new(GrokProvider::with_base_dir(
        fixture.path().join("grok"),
    )));
    registry.register(Box::new(UniversalProvider::with_base_dir(
        fixture.path().join("universal"),
    )));
    registry.register(Box::new(CopilotProvider::with_base_dir(
        fixture.path().join("copilot"),
    )));
    registry.register(Box::new(OpencodeProvider::with_base_dir(
        fixture.path().join("opencode"),
    )));
    registry
}

#[test]
fn every_provider_pair_preserves_conversation_text_roles_and_timestamps() {
    let fixture = support::TestDir::new("matrix");
    let registry = registry(&fixture);
    let mut dialogue =
        CanonicalDialogue::new("source", "Исторический диалог", AgentKind::Universal);
    dialogue.created_at = Some("2022-01-02T03:04:05+03:00".into());
    dialogue.updated_at = Some("2022-01-02T03:05:06+03:00".into());
    let mut user = CanonicalMessage::new(
        CanonicalRole::User,
        "Исторический диалог\nПроверь İstanbul и русский текст.",
    );
    user.timestamp = dialogue.created_at.clone();
    let mut assistant = CanonicalMessage::new(
        CanonicalRole::Assistant,
        "Ответ сохранён.\n```rust\nlet x = 1;\n```",
    );
    assistant.timestamp = dialogue.updated_at.clone();
    dialogue.messages = vec![user, assistant];

    for source in AgentKind::ALL {
        let source_id = registry
            .get(source)
            .unwrap()
            .save_canonical(&dialogue)
            .unwrap();
        for target in AgentKind::ALL {
            let result = TransferEngine::transfer(&registry, source, target, &source_id).unwrap();
            assert_ne!(result.target_id, source_id, "{source} -> {target}");
            assert_eq!(result.messages_count, 2, "{source} -> {target}");
            let (_, listed) = registry
                .find_dialogue_in(&result.target_id, Some(target))
                .unwrap()
                .unwrap();
            let loaded = registry
                .get(target)
                .unwrap()
                .load_canonical(&listed.id)
                .unwrap();
            assert_eq!(
                loaded.created_at, dialogue.created_at,
                "{source} -> {target}"
            );
            assert_eq!(
                loaded.updated_at, dialogue.updated_at,
                "{source} -> {target}"
            );
            assert_eq!(
                loaded.messages.len(),
                dialogue.messages.len(),
                "{source} -> {target}"
            );
            for (actual, expected) in loaded.messages.iter().zip(&dialogue.messages) {
                assert_eq!(actual.role, expected.role, "{source} -> {target}");
                assert_eq!(actual.content, expected.content, "{source} -> {target}");
                assert_eq!(actual.timestamp, expected.timestamp, "{source} -> {target}");
            }
        }
    }
}

#[test]
fn every_provider_pair_preserves_complex_tool_history_and_source_bytes() {
    use ai_dialogs::canonical::CanonicalToolCall;
    let fixture = support::TestDir::new("tool-matrix");
    let registry = registry(&fixture);
    let call = |path: &str, result: Option<&str>| CanonicalToolCall {
        name: "read_file".into(),
        args: format!(r#"{{"path":"{path}"}}"#),
        result: result.map(str::to_string),
    };
    let mut dialogue = CanonicalDialogue::new("source", "Tool history", AgentKind::Universal);
    dialogue.messages = vec![
        CanonicalMessage::new(CanonicalRole::User, "Tool history"),
        CanonicalMessage::new(CanonicalRole::Assistant, "Reading two files"),
        CanonicalMessage::new(CanonicalRole::ToolCall, "Unpaired result 🦀"),
        CanonicalMessage::new(CanonicalRole::User, "Continue"),
        CanonicalMessage::new(CanonicalRole::Assistant, ""),
        CanonicalMessage::new(CanonicalRole::Assistant, "Done"),
    ];
    dialogue.messages[1].tool_calls = vec![call("a.rs", Some("Альфа")), call("b.rs", Some("Бета"))];
    dialogue.messages[4].tool_calls = vec![call("pending.rs", None), call("empty.rs", Some(""))];
    for (index, message) in dialogue.messages.iter_mut().enumerate() {
        message.timestamp = Some(format!("2024-01-02T03:04:{index:02}+02:00"));
    }
    dialogue.created_at = dialogue.messages[0].timestamp.clone();
    dialogue.updated_at = dialogue.messages.last().unwrap().timestamp.clone();
    for source in AgentKind::ALL {
        let source_id = registry
            .get(source)
            .unwrap()
            .save_canonical(&dialogue)
            .unwrap();
        let (_, item) = registry
            .find_dialogue_in(&source_id, Some(source))
            .unwrap()
            .unwrap();
        let path = item.transcript_path.as_ref().unwrap();
        let source_bytes = std::fs::read(path).unwrap();
        for target in AgentKind::ALL {
            let result = TransferEngine::transfer(&registry, source, target, &source_id).unwrap();
            let loaded = registry
                .get(target)
                .unwrap()
                .load_canonical(&result.target_id)
                .unwrap();
            assert_eq!(
                loaded.messages.len(),
                dialogue.messages.len(),
                "{source} -> {target}"
            );
            for (actual, expected) in loaded.messages.iter().zip(&dialogue.messages) {
                assert_eq!(actual.role, expected.role, "{source} -> {target}");
                assert_eq!(actual.content, expected.content, "{source} -> {target}");
                assert_eq!(actual.timestamp, expected.timestamp, "{source} -> {target}");
                assert_eq!(
                    actual.tool_calls.len(),
                    expected.tool_calls.len(),
                    "{source} -> {target}"
                );
                for (a, e) in actual.tool_calls.iter().zip(&expected.tool_calls) {
                    assert_eq!(a.name, e.name, "{source} -> {target}");
                    assert_eq!(a.result, e.result, "{source} -> {target}");
                    assert_eq!(
                        serde_json::from_str::<serde_json::Value>(&a.args).unwrap(),
                        serde_json::from_str::<serde_json::Value>(&e.args).unwrap(),
                        "{source} -> {target}"
                    );
                }
            }
            assert_eq!(
                std::fs::read(path).unwrap(),
                source_bytes,
                "{source} -> {target}: source changed"
            );
        }
    }
}

#[test]
fn unsupported_tool_call_roles_are_rejected_before_creating_native_sessions() {
    use ai_dialogs::canonical::CanonicalToolCall;
    for target in [AgentKind::Codex, AgentKind::Claude] {
        for role in [
            CanonicalRole::User,
            CanonicalRole::ToolCall,
            CanonicalRole::System,
        ] {
            let fixture = support::TestDir::new("invalid-tool-role");
            let registry = registry(&fixture);
            let mut dialogue =
                CanonicalDialogue::new("invalid", "Invalid role", AgentKind::Universal);
            let mut message = CanonicalMessage::new(role, "Context");
            message.tool_calls.push(CanonicalToolCall {
                name: "read_file".into(),
                args: "{}".into(),
                result: None,
            });
            dialogue.messages.push(message);
            let provider = registry.get(target).unwrap();
            assert!(
                provider.save_canonical(&dialogue).is_err(),
                "{target}: {role:?}"
            );
            assert!(
                !provider.base_dir().unwrap().exists(),
                "rejection must precede filesystem writes"
            );
        }
    }
}
