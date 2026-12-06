mod support;

use ai_dialogs::canonical::{AgentKind, CanonicalDialogue, CanonicalMessage, CanonicalRole};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Fixture {
    root: PathBuf,
    _directory: support::TestDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = support::TestDir::new("cli");
        Self {
            root: directory.path().to_path_buf(),
            _directory: directory,
        }
    }

    fn universal_dir(&self) -> PathBuf {
        let data = if cfg!(target_os = "macos") {
            self.root.join("Library/Application Support")
        } else {
            self.root.join("data")
        };
        data.join("ai-dialogs/sessions")
    }

    fn write(&self, path: &Path, contents: impl AsRef<[u8]>) {
        assert!(path.starts_with(&self.root));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    fn seed(&self) {
        let id = "shared-session";
        self.write(&self.root.join(format!(".gemini/antigravity-cli/brain/{id}/transcript.jsonl")),
            format!("{}\n", json!({"type":"USER_INPUT","source":"USER_EXPLICIT","content":"Antigravity prompt","created_at":"2024-01-02T03:04:05Z"})));
        self.write(&self.root.join(format!(".claude/projects/project/{id}.jsonl")),
            format!("{}\n", json!({"type":"user","timestamp":"2024-01-02T03:04:05Z","message":{"role":"user","content":"Claude prompt"}})));
        self.write(&self.root.join(".codex/sessions/2024/01/02/rollout-2024-01-02T03-04-05-12345678-1234-4234-8234-123456789abc.jsonl"),
            format!("{}\n{}\n{}\n",
                json!({"type":"session_meta","timestamp":"2024-01-02T03:04:05Z","payload":{"id":"12345678-1234-4234-8234-123456789abc","timestamp":"2024-01-02T03:04:05Z","cwd":"/tmp"}}),
                json!({"type":"response_item","timestamp":"2024-01-02T03:04:06Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Codex prompt"}]}}),
                json!({"type":"response_item","timestamp":"2024-01-02T03:04:07Z","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"Codex answer"}]}})));
        self.write(&self.root.join(".grok/sessions/grok-session.json"),
            json!({"title":"Grok title","created_at":"2024-01-02T03:04:05Z","messages":[{"role":"user","content":"Grok prompt"}]}).to_string());
        let mut dialogue = CanonicalDialogue::new(id, "Universal title", AgentKind::Universal);
        dialogue.messages.push(CanonicalMessage::new(
            CanonicalRole::User,
            "Universal prompt",
        ));
        self.write(
            &self.universal_dir().join(format!("{id}.json")),
            dialogue.to_json_pretty().unwrap(),
        );
    }

    fn seed_dated_export(&self) -> PathBuf {
        use ai_dialogs::canonical::CanonicalToolCall;
        let mut dialogue =
            CanonicalDialogue::new("dated-export", "Date selection", AgentKind::Universal);
        for (text, timestamp) in [
            ("SECRET_BEFORE", Some("2026-09-13T23:59:59Z")),
            ("SELECTED_START", Some("2026-09-14T00:00:00+14:00")),
            ("SELECTED_END", Some("2026-09-14T23:59:59.999-12:00")),
            ("NEXT_DAY", Some("2026-09-15T00:00:00Z")),
            ("UNDATED_PRIVATE", None),
            ("INVALID_DATE_PRIVATE", Some("bad timestamp")),
        ] {
            let mut message = CanonicalMessage::new(CanonicalRole::User, text);
            message.timestamp = timestamp.map(str::to_string);
            dialogue.messages.push(message);
        }
        dialogue.messages[2].role = CanonicalRole::Assistant;
        dialogue.messages[2].tool_calls.push(CanonicalToolCall {
            name: "read_file".into(),
            args: "{}".into(),
            result: Some("SELECTED_TOOL_RESULT".into()),
        });
        let path = self.universal_dir().join("dated-export.json");
        self.write(&path, dialogue.to_json_pretty().unwrap());
        path
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ai-dialogs"))
            .args(args)
            .current_dir(&self.root)
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("XDG_DATA_HOME", self.root.join("data"))
            .env("XDG_CONFIG_HOME", self.root.join("config"))
            .env("APPDATA", self.root.join("data"))
            .env("LOCALAPPDATA", self.root.join("local-data"))
            .env("PATH", self.root.join("bin"))
            .output()
            .unwrap()
    }

    fn success(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(
            output.status.success(),
            "args={args:?}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }
}

#[cfg(unix)]
fn install_fake_codex(fixture: &Fixture, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = fixture.root.join("bin/codex");
    fixture.write(&path, script);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(unix)]
fn check_unix_process(scenario: &str) {
    let fixture = Fixture::new();
    let source = fixture.root.join(".codex/sessions/2024/01/02/rollout-2024-01-02T03-04-05-12345678-1234-4234-8234-123456789abc.jsonl");
    if scenario.starts_with("export-") {
        fixture.seed();
    } else {
        fixture.write(&source, format!("{}\n{}\n{}\n",
            json!({"type":"session_meta","payload":{"id":"12345678-1234-4234-8234-123456789abc","cwd":fixture.root,"timestamp":"2024-01-02T03:04:05Z"}}),
            json!({"type":"response_item","timestamp":"2024-01-02T03:04:05Z","payload":{"type":"message","role":"user","content":"Codex prompt"}}),
            json!({"type":"response_item","timestamp":"2024-01-02T03:04:06Z","payload":{"type":"message","role":"assistant","content":"Codex answer"}})));
        if scenario == "viewer-date-export" {
            use std::io::Write;
            let mut file = fs::OpenOptions::new().append(true).open(&source).unwrap();
            writeln!(file, "{}", json!({"type":"response_item","timestamp":"2024-01-01T03:04:05Z","payload":{"type":"message","role":"user","content":"PRIVATE_OLDER_MESSAGE"}})).unwrap();
        }
    }
    let original = fs::read(&source).unwrap();
    let output = Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/unix_process_checks.py"
        ))
        .arg(env!("CARGO_BIN_EXE_ai-dialogs"))
        .arg(&fixture.root)
        .arg(scenario)
        .output()
        .expect("Unix process checks require python3 (standard library only)");
    assert_eq!(
        fs::read(source).unwrap(),
        original,
        "PTY actions must preserve session bytes"
    );
    assert!(
        output.status.success(),
        "{scenario}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[test]
fn pty_enter_cancels_delete_and_help_returns_to_chat() {
    check_unix_process("safe-hotkeys");
}

#[cfg(unix)]
#[test]
fn pty_quit_restores_terminal() {
    check_unix_process("quit");
}

#[cfg(unix)]
#[test]
fn pty_ctrl_c_in_confirmation_restores_terminal_without_deleting() {
    check_unix_process("confirm-ctrl-c");
}

#[cfg(unix)]
#[test]
fn pty_ctrl_c_in_viewer_search_restores_terminal() {
    check_unix_process("viewer-search-ctrl-c");
}

#[cfg(unix)]
#[test]
fn pty_open_chat_shows_date_and_supports_search() {
    check_unix_process("viewer-search");
}

#[cfg(unix)]
#[test]
fn pty_export_accepts_date_range_and_excludes_other_days() {
    check_unix_process("viewer-date-export");
}

#[test]
fn date_export_limits_markdown_and_json_and_preserves_source() {
    let fixture = Fixture::new();
    let source = fixture.seed_dated_export();
    let original = fs::read(&source).unwrap();
    let md = fixture.root.join("day.md");
    fixture.success(&[
        "--export",
        "dated-export",
        "--provider",
        "universal",
        "--date",
        "2026-09-14",
        "--output",
        md.to_str().unwrap(),
    ]);
    let markdown = fs::read_to_string(&md).unwrap();
    assert!(markdown.contains("**User Messages:** 1"));
    assert!(markdown.contains("**Assistant Messages:** 1"));
    assert!(markdown.contains("**Skipped missing/invalid timestamps:** 2"));
    for marker in ["SELECTED_START", "SELECTED_END", "SELECTED_TOOL_RESULT"] {
        assert!(markdown.contains(marker));
    }
    for marker in [
        "SECRET_BEFORE",
        "NEXT_DAY",
        "UNDATED_PRIVATE",
        "INVALID_DATE_PRIVATE",
    ] {
        assert!(!markdown.contains(marker));
    }
    for (date, expected) in [("2026-09-14", 2), ("2026-09-14..2026-09-15", 3)] {
        let target = fixture.root.join(format!("{date}.json"));
        fixture.success(&[
            "--view",
            "dated-export",
            "--provider",
            "universal",
            "--export-json",
            target.to_str().unwrap(),
            "--date",
            date,
        ]);
        let exported: CanonicalDialogue =
            serde_json::from_slice(&fs::read(target).unwrap()).unwrap();
        assert_eq!(exported.messages.len(), expected);
        assert_eq!(exported.messages[0].content, "SELECTED_START");
        assert_eq!(exported.messages[1].content, "SELECTED_END");
        assert_eq!(
            exported.messages[1].tool_calls[0].result.as_deref(),
            Some("SELECTED_TOOL_RESULT")
        );
        assert!(
            exported
                .metadata
                .tags
                .unwrap()
                .contains(&"export-skipped-undated:2".into())
        );
    }
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn date_export_rejects_invalid_ranges_and_empty_selection_without_writes() {
    let fixture = Fixture::new();
    fixture.seed_dated_export();
    for date in [
        "2026-02-29",
        "2026-09-15..2026-09-14",
        "2026-09-14..",
        "2020-01-01",
    ] {
        for flag in ["--output", "--export-json"] {
            let target = fixture.root.join("must-not-exist").join("output");
            let result = fixture.run(&[
                "--export",
                "dated-export",
                "--provider",
                "universal",
                "--date",
                date,
                flag,
                target.to_str().unwrap(),
            ]);
            assert!(!result.status.success(), "{date} {flag}");
            assert!(!target.parent().unwrap().exists());
            if date == "2020-01-01" {
                assert!(
                    String::from_utf8_lossy(&result.stderr).contains("No messages in date range")
                );
            }
        }
    }
    assert!(!fixture.run(&["--date", "2026-09-14"]).status.success());
    assert!(
        !fixture
            .run(&[
                "--export",
                "dated-export",
                "--date",
                "2026-09-14",
                "--delete",
                "dated-export",
                "--force"
            ])
            .status
            .success()
    );
    assert!(fixture.universal_dir().join("dated-export.json").exists());
}

#[test]
fn date_export_never_overwrites_and_full_export_keeps_undated_messages() {
    let fixture = Fixture::new();
    fixture.seed_dated_export();
    for flag in ["--output", "--export-json"] {
        let target = fixture.root.join(format!("{flag}.out"));
        fs::write(&target, "precious").unwrap();
        let output = fixture.run(&[
            "--export",
            "dated-export",
            "--provider",
            "universal",
            "--date",
            "2026-09-14",
            flag,
            target.to_str().unwrap(),
        ]);
        assert!(!output.status.success());
        assert_eq!(fs::read_to_string(target).unwrap(), "precious");
    }
    let target = fixture.root.join("whole.json");
    fixture.success(&[
        "--export",
        "dated-export",
        "--provider",
        "universal",
        "--export-json",
        target.to_str().unwrap(),
    ]);
    let exported: CanonicalDialogue = serde_json::from_slice(&fs::read(target).unwrap()).unwrap();
    assert_eq!(exported.messages.len(), 6);
    assert!(
        exported
            .messages
            .iter()
            .any(|message| message.content == "UNDATED_PRIVATE")
    );
}

#[cfg(unix)]
#[test]
fn pty_resize_keeps_input_and_rendering_operational() {
    check_unix_process("resize");
}

#[cfg(unix)]
#[test]
fn pty_resume_restores_child_terminal_then_reenters_tui() {
    check_unix_process("resume");
}

#[cfg(unix)]
#[test]
fn failed_export_does_not_publish_partial_json() {
    check_unix_process("export-error");
}

#[cfg(unix)]
#[test]
fn interrupted_export_does_not_publish_partial_json() {
    check_unix_process("export-signal");
}

#[cfg(unix)]
#[test]
fn resumed_child_failure_is_propagated_to_cli_exit_code() {
    let fixture = Fixture::new();
    fixture.seed();
    install_fake_codex(&fixture, "#!/bin/sh\nexit 7\n");
    let output = fixture.run(&["resume", "12345678", "--provider", "codex"]);
    assert_eq!(output.status.code(), Some(7));
}

#[cfg(unix)]
#[test]
fn resume_resolves_prefix_before_passing_arguments_to_child() {
    let fixture = Fixture::new();
    fixture.seed();
    install_fake_codex(&fixture, "#!/bin/sh\nprintf 'ARG:%s\\n' \"$@\"\n");
    let output = fixture.success(&["resume", "12345678", "--provider", "codex"]);
    let arguments: Vec<_> = output
        .lines()
        .filter_map(|line| line.strip_prefix("ARG:"))
        .collect();
    assert_eq!(
        arguments,
        [
            "resume",
            "-C",
            "/tmp",
            "12345678-1234-4234-8234-123456789abc"
        ]
    );
}

#[cfg(unix)]
#[test]
fn resuming_trashed_session_does_not_start_child() {
    let fixture = Fixture::new();
    fixture.seed();
    install_fake_codex(
        &fixture,
        "#!/bin/sh\nprintf 'CHILD_WAS_STARTED\\n'\nexit 91\n",
    );
    fixture.success(&["--delete", "12345678", "--provider", "codex", "--force"]);
    let output = fixture.run(&["resume", "12345678", "--provider", "codex"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("trash"));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("CHILD_WAS_STARTED"));
}

#[cfg(unix)]
#[test]
fn resumed_child_signal_is_not_reported_as_success() {
    let fixture = Fixture::new();
    fixture.seed();
    install_fake_codex(&fixture, "#!/bin/sh\nkill -TERM $$\n");
    let output = fixture.run(&["resume", "12345678", "--provider", "codex"]);
    assert!(
        !output.status.success(),
        "terminated child must not produce exit code zero"
    );
}

#[test]
fn cli_inventory_and_view_cover_all_providers() {
    let fixture = Fixture::new();
    fixture.seed();
    let all: Value = serde_json::from_str(&fixture.success(&["--json"])).unwrap();
    assert_eq!(all["active"].as_array().unwrap().len(), 5);
    let table = fixture.success(&["--list"]);
    for agent in ["agy", "claude", "codex", "grok", "universal"] {
        assert!(table.contains(agent));
        let filtered: Value =
            serde_json::from_str(&fixture.success(&["--json", "--provider", agent])).unwrap();
        let items = filtered["active"].as_array().unwrap();
        assert_eq!(items.len(), 1, "{agent}");
        assert_eq!(items[0]["agent"], agent);
    }
    let view = fixture.success(&["--view", "12345678", "--provider", "codex"]);
    assert!(view.contains("Codex prompt") && view.contains("Codex answer"));
    let positional_view = fixture.success(&["view", "12345678", "--provider", "codex"]);
    assert_eq!(view, positional_view);
    let missing_open = fixture.run(&["open"]);
    assert!(!missing_open.status.success());
    let err_str = String::from_utf8_lossy(&missing_open.stderr);
    assert!(err_str.contains("Specify dialogue ID"));
    let universal = fixture.success(&["--view", "shared-session", "--provider", "universal"]);
    assert!(universal.contains("Universal prompt"));
    assert!(!universal.contains("Claude prompt") && !universal.contains("Antigravity prompt"));
}

#[test]
fn claude_message_dates_survive_loading_and_both_viewers() {
    use ai_dialogs::providers::{DialogueProvider, claude::ClaudeProvider};
    use ai_dialogs::storage::DialogueStore;
    use ai_dialogs::tui::app::{ViewerState, line_to_string};

    let fixture = Fixture::new();
    let records = [
        json!({"type":"user","timestamp":"2026-09-13T23:59:59Z","message":{"role":"user","content":"Question"}}),
        json!({"type":"assistant","timestamp":"2026-09-14T01:48:41Z","message":{"role":"assistant","content":[{"type":"text","text":"Answer"}]}}),
        json!({"type":"assistant","created_at":null,"timestamp":"2026-09-15T01:48:41Z","message":{"role":"assistant","content":"Later answer"}}),
    ];
    fixture.write(
        &fixture.root.join(".claude/projects/project/dated.jsonl"),
        records
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let provider = ClaudeProvider::with_base_dir(fixture.root.join(".claude"));
    let item = provider.list_dialogues().unwrap().pop().unwrap();
    let store = DialogueStore::with_base_dir(fixture.root.join("agy"));
    let steps = store.load_conversation_steps(&item);
    assert_eq!(steps.len(), 3);
    let viewer = ViewerState::new(item.clone(), steps, 100);
    let tui = viewer
        .rendered_lines
        .iter()
        .map(line_to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let cli = fixture.success(&["--view", "dated", "--provider", "claude"]);
    for output in [&tui, &cli] {
        assert!(
            output.contains("USER [2026-09-13 23:59:59]")
                || output.contains("User [2026-09-13 23:59:59]"),
            "{output}"
        );
        for date in ["2026-09-14", "2026-09-15"] {
            assert!(output.lines().any(|line| line.contains("🤖") && line.contains(&format!("[{date} 01:48:41]"))), "{output}");
        }
    }
    let path = fixture.root.join("dated.md");
    store.export_to_markdown(&item, Some(&path)).unwrap();
    let markdown = fs::read_to_string(path).unwrap();
    assert!(markdown.contains("2026-09-14 01:48:41"));
    assert!(markdown.contains("2026-09-15 01:48:41"));
}

#[test]
fn filtered_delete_restore_and_export_never_touch_another_provider() {
    let fixture = Fixture::new();
    fixture.seed();
    let source = fixture
        .root
        .join(".gemini/antigravity-cli/brain/shared-session/transcript.jsonl");
    let original = fs::read(&source).unwrap();
    let universal_path = fixture.universal_dir().join("shared-session.json");
    let universal_original = fs::read(&universal_path).unwrap();
    assert!(
        !fixture
            .run(&["--delete", "shared-session", "--force"])
            .status
            .success()
    );
    assert!(
        !fixture
            .run(&[
                "--delete",
                "shared-session",
                "--provider",
                "typo",
                "--force"
            ])
            .status
            .success()
    );

    let export = fixture.root.join("export.json");
    fixture.success(&[
        "--view",
        "shared-session",
        "--provider",
        "universal",
        "--export-json",
        export.to_str().unwrap(),
    ]);
    let exported: CanonicalDialogue = serde_json::from_slice(&fs::read(&export).unwrap()).unwrap();
    assert_eq!(exported.title, "Universal title");
    let output = fixture.success(&["--export", "shared-session", "--provider", "universal"]);
    let markdown_path = output
        .trim()
        .strip_prefix("Dialogue exported to: ")
        .unwrap();
    let markdown = fs::read_to_string(markdown_path).unwrap();
    assert!(markdown.contains("Universal prompt"));
    assert!(!markdown.contains("Antigravity prompt"));

    fixture.success(&[
        "--delete",
        "shared-session",
        "--provider",
        "universal",
        "--force",
    ]);
    assert!(!universal_path.exists());
    assert_eq!(fs::read(&source).unwrap(), original);
    let trash: Value =
        serde_json::from_str(&fixture.success(&["--json", "--provider", "universal"])).unwrap();
    assert_eq!(trash["active"].as_array().unwrap().len(), 0);
    assert_eq!(trash["trash"].as_array().unwrap().len(), 1);
    assert_eq!(trash["trash"][0]["agent"], "universal");
    fixture.success(&["--restore", "shared-session", "--provider", "universal"]);
    assert_eq!(fs::read(&universal_path).unwrap(), universal_original);
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn transferred_codex_id_is_immediately_resolvable_and_keeps_history_dates() {
    let fixture = Fixture::new();
    fixture.seed();
    fixture.success(&[
        "--transfer",
        "shared-session",
        "--from",
        "claude",
        "--to",
        "codex",
    ]);
    let inventory: Value =
        serde_json::from_str(&fixture.success(&["--json", "--provider", "codex"])).unwrap();
    let imported = inventory["active"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["topic"].as_str().unwrap().contains("Claude prompt"))
        .unwrap();
    let id = imported["id"].as_str().unwrap();
    assert_eq!(id.len(), 36);
    assert!(
        fixture
            .success(&["--view", id, "--provider", "codex"])
            .contains("Claude prompt")
    );
    let export = fixture.root.join("codex-export.json");
    fixture.success(&[
        "--view",
        id,
        "--provider",
        "codex",
        "--export-json",
        export.to_str().unwrap(),
    ]);
    let dialogue: CanonicalDialogue = serde_json::from_slice(&fs::read(export).unwrap()).unwrap();
    assert_eq!(dialogue.created_at.as_deref(), Some("2024-01-02T03:04:05Z"));
    assert_eq!(dialogue.messages[0].content, "Claude prompt");
}
