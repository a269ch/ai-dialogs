mod support;

use ai_dialogs::canonical::{AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole};
use ai_dialogs::providers::{DialogueProvider, claude::ClaudeProvider, codex::CodexProvider};
use serde_json::{Value, json};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Instant;

fn record(text: &str) -> Value {
    json!({"type":"response_item","payload":{"type":"message","role":"user","content":text}})
}

fn write_history(root: &Path, id: &str, records: &[Value]) -> PathBuf {
    let directory = root.join("sessions");
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join(format!("{id}.jsonl"));
    let mut file = fs::File::create(&path).unwrap();
    for record in records {
        writeln!(file, "{record}").unwrap();
    }
    path
}

#[test]
fn truncated_tail_preserves_completed_messages_without_rewriting_source() {
    let fixture = support::TestDir::new("truncated-tail");
    let provider = CodexProvider::with_base_dir(fixture.path().into());
    let path = write_history(fixture.path(), "partial", &[record("Committed prompt")]);
    OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"{\"type\":\"response_item\",\"payload\":")
        .unwrap();
    let original = fs::read(&path).unwrap();
    let loaded = provider.load_canonical("partial").unwrap();
    assert_eq!(loaded.messages.len(), 1);
    assert_eq!(loaded.messages[0].content, "Committed prompt");
    assert!(!provider.list_dialogues().unwrap()[0].is_empty);
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn reader_observes_completed_append_after_an_in_progress_record() {
    let fixture = support::TestDir::new("live-append");
    let provider = CodexProvider::with_base_dir(fixture.path().into());
    let path = write_history(fixture.path(), "live", &[record("Before")]);
    let (ready_tx, ready_rx) = mpsc::channel();
    let (continue_tx, continue_rx) = mpsc::channel();
    let writer = std::thread::spawn(move || {
        let mut file = OpenOptions::new().append(true).open(path).unwrap();
        let next = format!("{}\n", record("After"));
        let split = next.len() / 2;
        file.write_all(&next.as_bytes()[..split]).unwrap();
        ready_tx.send(()).unwrap();
        if continue_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .is_ok()
        {
            file.write_all(&next.as_bytes()[split..]).unwrap();
        }
    });
    ready_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    let partial = provider.load_canonical("live");
    continue_tx.send(()).unwrap();
    writer.join().unwrap();
    assert_eq!(partial.unwrap().messages.len(), 1);
    let complete = provider.load_canonical("live").unwrap();
    assert_eq!(
        complete
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>(),
        ["Before", "After"]
    );
}

#[test]
fn disappearing_session_is_reported_without_recreating_it() {
    let fixture = support::TestDir::new("removed-session");
    let provider = CodexProvider::with_base_dir(fixture.path().into());
    let path = write_history(fixture.path(), "gone", &[record("Before")]);
    assert_eq!(provider.list_dialogues().unwrap().len(), 1);
    fs::rename(&path, path.with_extension("moved")).unwrap();
    assert!(provider.load_canonical("gone").is_err());
    assert!(!path.exists());
    assert!(provider.list_dialogues().unwrap().is_empty());
}

#[test]
fn invalid_utf8_session_does_not_hide_healthy_sessions() {
    let fixture = support::TestDir::new("unreadable-session");
    let provider = CodexProvider::with_base_dir(fixture.path().into());
    write_history(fixture.path(), "healthy", &[record("Keep me visible")]);
    let damaged = write_history(fixture.path(), "damaged", &[]);
    fs::write(&damaged, b"\xff\xfe\n").unwrap();
    let listing = provider.list_dialogues();
    assert!(
        listing.is_ok(),
        "one unreadable history must not discard the entire provider: {listing:?}"
    );
    assert!(listing.unwrap().iter().any(|item| item.id == "healthy"));
    assert_eq!(fs::read(damaged).unwrap(), b"\xff\xfe\n");
}

#[test]
fn codex_tool_result_role_survives_roundtrip() {
    let fixture = support::TestDir::new("tool-result-role");
    let provider = CodexProvider::with_base_dir(fixture.path().into());
    let mut dialogue = CanonicalDialogue::new("orphan", "Partial history", AgentKind::Universal);
    dialogue.messages.push(CanonicalMessage::new(
        CanonicalRole::ToolCall,
        "Unpaired result",
    ));
    let id = provider.save_canonical(&dialogue).unwrap();
    let loaded = provider.load_canonical(&id).unwrap();
    assert_eq!(loaded.messages.len(), 1);
    assert_eq!(
        loaded.messages[0].role,
        CanonicalRole::ToolCall,
        "tool output must not become system instructions"
    );
    assert_eq!(loaded.messages[0].content, "Unpaired result");
}

fn assert_orphan_result_order(kind: AgentKind) {
    let fixture = support::TestDir::new("orphan-order");
    let provider: Box<dyn DialogueProvider> = match kind {
        AgentKind::Codex => {
            write_history(
                fixture.path(),
                "orphan",
                &[
                    json!({"type":"response_item","payload":{"type":"function_call_output","call_id":"missing","output":"Earlier result"}}),
                    record("Later prompt"),
                ],
            );
            Box::new(CodexProvider::with_base_dir(fixture.path().into()))
        }
        AgentKind::Claude => {
            let dir = fixture.path().join("projects/example");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("orphan.jsonl"), format!("{}\n{}\n",
                json!({"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"missing","content":"Earlier result"}]}}),
                json!({"type":"user","message":{"role":"user","content":"Later prompt"}}))).unwrap();
            Box::new(ClaudeProvider::with_base_dir(fixture.path().into()))
        }
        _ => unreachable!(),
    };
    let loaded = provider.load_canonical("orphan").unwrap();
    assert_eq!(
        loaded
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>(),
        ["Earlier result", "Later prompt"],
        "{kind}: partial history must preserve chronology"
    );
}

#[test]
fn codex_orphan_tool_result_keeps_its_chronological_position() {
    assert_orphan_result_order(AgentKind::Codex);
}

#[test]
fn claude_orphan_tool_result_keeps_its_chronological_position() {
    assert_orphan_result_order(AgentKind::Claude);
}

#[test]
fn archive_of_one_thousand_sessions_has_no_missing_or_duplicate_entries() {
    let fixture = support::TestDir::new("large-archive");
    let provider = CodexProvider::with_base_dir(fixture.path().into());
    let records: Vec<_> = (0..20)
        .map(|i| record(&format!("Prompt {i}: {}", "данные 🦀 ".repeat(32))))
        .collect();
    for index in 0..1000 {
        write_history(fixture.path(), &format!("session-{index:04}"), &records);
    }
    let started = Instant::now();
    let items = provider.list_dialogues().unwrap();
    eprintln!(
        "1000 sessions / 20000 messages: scan {:?} (diagnostic, no machine-dependent timing threshold)",
        started.elapsed()
    );
    assert_eq!(items.len(), 1000);
    let ids: std::collections::HashSet<_> = items.iter().map(|item| &item.id).collect();
    assert_eq!(ids.len(), 1000);
    assert!(
        items
            .iter()
            .all(|item| item.user_msgs_count == 20 && !item.is_empty)
    );
    let loaded = provider.load_canonical("session-0999").unwrap();
    assert_eq!(loaded.messages.len(), 20);
    assert_eq!(
        loaded.messages[19].content,
        records[19]["payload"]["content"].as_str().unwrap()
    );
}
