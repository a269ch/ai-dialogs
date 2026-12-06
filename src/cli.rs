use clap::Parser;
use std::io::{self, Write};
use std::process;

use crate::canonical::AgentKind;
use crate::cleaner::format_bytes;
use crate::error::{AppError, Result};
use crate::markdown::ansi::render_ansi;
use crate::models::{
    ActiveItemJson, DialogueItem, DialogueStoreJson, TrashItemJson, canonical_steps,
};
use crate::providers::{ProviderRegistry, resolve_dialogue};
use crate::storage::DialogueStore;
use crate::transfer::TransferEngine;

#[derive(Parser, Debug)]
#[command(group(clap::ArgGroup::new("export_action").args(["export", "export_json"]).multiple(true)))]
#[command(
    name = "ai-dialogs",
    author,
    version,
    about = "Universal AI Dialogue Manager — inspect, transfer, and manage chat sessions across Antigravity, Claude, Codex, Grok, and Universal JSON."
)]
pub struct Cli {
    #[arg(
        short = 'l',
        long = "list",
        help = "List active dialogues in a formatted table"
    )]
    pub list: bool,

    #[arg(
        short = 't',
        long = "trash",
        help = "List deleted dialogues currently in trash"
    )]
    pub trash: bool,

    #[arg(
        short = 'v',
        long = "view",
        value_name = "ID",
        help = "Read and render dialogue Markdown by ID"
    )]
    pub view: Option<String>,

    #[arg(
        short = 'o',
        long = "open",
        value_name = "ID",
        help = "Open and resume dialogue in terminal CLI"
    )]
    pub open: Option<String>,

    #[arg(
        long = "resume",
        value_name = "ID",
        help = "Resume dialogue in terminal CLI (alias for --open)"
    )]
    pub resume: Option<String>,

    #[arg(
        short = 'd',
        long = "delete",
        value_name = "ID",
        help = "Delete dialogue (move to trash)"
    )]
    pub delete: Option<String>,

    #[arg(
        short = 'r',
        long = "restore",
        value_name = "ID",
        help = "Restore dialogue from trash to active sessions"
    )]
    pub restore: Option<String>,

    #[arg(
        short = 'e',
        long = "export",
        value_name = "ID",
        help = "Export dialogue to Markdown file"
    )]
    pub export: Option<String>,

    #[arg(
        long = "export-tool-details",
        value_parser = ["full", "compact"],
        default_value = "full",
        help = "Include full tool data in Markdown exports or omit it (full|compact)"
    )]
    pub export_tool_details: String,

    #[arg(
        long = "show-tool-details",
        help = "Show tool arguments and results when viewing a dialogue"
    )]
    pub show_tool_details: bool,

    #[arg(long = "date", value_name = "DATE_OR_RANGE", requires = "export_action",
        value_parser = parse_export_date,
        conflicts_with_all = ["list", "trash", "json", "providers", "transfer", "import_json", "delete", "restore", "empty_trash", "clean_empty", "open", "resume", "session_arg"],
        help = "Export one day YYYY-MM-DD or inclusive YYYY-MM-DD..YYYY-MM-DD, using message timestamps")]
    pub export_date: Option<crate::date_range::DateRange>,

    #[arg(
        long,
        value_name = "PATH",
        requires = "export",
        conflicts_with = "export_json",
        help = "Markdown export destination (must not already exist)"
    )]
    pub output: Option<std::path::PathBuf>,

    #[arg(long = "clean-empty", help = "Clean all empty sessions (0 messages)")]
    pub clean_empty: bool,

    #[arg(
        long = "empty-trash",
        help = "Completely empty trash (permanently delete all files)"
    )]
    pub empty_trash: bool,

    #[arg(long = "force", help = "Skip interactive confirmation prompts")]
    pub force: bool,

    #[arg(long = "json", help = "Output dialogue data in JSON format")]
    pub json: bool,

    #[arg(
        short = 'p',
        long = "provider",
        value_name = "AGENT",
        help = "Filter by AI agent provider (agy, claude, codex, grok, universal, copilot, opencode, all)"
    )]
    pub provider: Option<String>,

    #[arg(
        long = "providers",
        help = "List all detected AI agent providers and status"
    )]
    pub providers: bool,

    #[arg(
        long = "transfer",
        value_name = "ID",
        help = "Transfer dialogue to another AI agent"
    )]
    pub transfer: Option<String>,

    #[arg(
        long = "from",
        value_name = "AGENT",
        help = "Source agent for transfer (default: selected --provider or agy)"
    )]
    pub from_agent: Option<String>,

    #[arg(
        long = "to",
        value_name = "AGENT",
        help = "Target agent for transfer (agy, claude, codex, grok, universal, copilot, opencode)"
    )]
    pub to_agent: Option<String>,

    #[arg(
        long = "export-json",
        value_name = "PATH",
        help = "Export dialogue to Universal JSON file"
    )]
    pub export_json: Option<String>,

    #[arg(
        long = "import-json",
        value_name = "PATH",
        help = "Import dialogue from Universal JSON file"
    )]
    pub import_json: Option<String>,

    #[arg(
        help = "Session ID or command ('open <ID>', 'resume <ID>', or direct ID)",
        value_name = "COMMAND_OR_ID"
    )]
    pub session_arg: Option<String>,

    #[arg(
        help = "Target session ID if command was specified",
        value_name = "TARGET_ID"
    )]
    pub session_target: Option<String>,
}

impl Cli {
    pub fn is_cli_mode(&self) -> bool {
        self.list
            || self.trash
            || self.view.is_some()
            || self.open.is_some()
            || self.resume.is_some()
            || self.session_arg.is_some()
            || self.delete.is_some()
            || self.restore.is_some()
            || self.export.is_some()
            || self.clean_empty
            || self.empty_trash
            || self.json
            || self.providers
            || self.transfer.is_some()
            || self.export_json.is_some()
            || self.import_json.is_some()
    }
}

fn prompt_user(prompt: &str) -> bool {
    print!("{}", prompt);
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_ok() {
        let trimmed = input.trim().to_lowercase();
        matches!(trimmed.as_str(), "y" | "yes")
    } else {
        false
    }
}

fn parse_export_date(value: &str) -> std::result::Result<crate::date_range::DateRange, String> {
    crate::date_range::DateRange::parse(value).map_err(|error| error.to_string())
}

pub fn handle_cli(cli: &Cli, store: &mut DialogueStore) {
    if (cli.export_date.is_some() || cli.output.is_some())
        && cli.export_json.is_none()
        && cli.view.is_some()
    {
        eprintln!("For Markdown export use --export ID, not --view ID");
        process::exit(1);
    }
    let registry = ProviderRegistry::new();
    let provider_filter = cli_result(parse_provider_filter(cli.provider.as_deref()));

    let positional_view = if let Some(ref arg) = cli.session_arg {
        if arg == "view" {
            if cli.session_target.is_none() {
                eprintln!("Error: Specify dialogue ID to view.");
                process::exit(1);
            }
            cli.session_target.as_deref()
        } else {
            None
        }
    } else {
        None
    };

    let view_id = cli.view.as_deref().or(positional_view);

    let positional_resume = if let Some(ref arg) = cli.session_arg {
        if arg == "open" || arg == "resume" {
            if cli.session_target.is_none() {
                eprintln!("Error: Specify dialogue ID to open/resume.");
                process::exit(1);
            }
            cli.session_target.as_deref()
        } else if arg != "view" {
            Some(arg.as_str())
        } else {
            None
        }
    } else {
        None
    };

    let resume_id = cli
        .open
        .as_deref()
        .or(cli.resume.as_deref())
        .or(positional_resume);

    if cli.providers {
        println!();
        println!("AI Agent Providers:");
        println!("{}", "─".repeat(88));
        println!(
            "{:<18} {:<12} {:<10} {:<45}",
            "PROVIDER", "STATUS", "SESSIONS", "PATH"
        );
        println!("{}", "─".repeat(88));
        let provider_rows: Vec<_> = std::thread::scope(|scope| {
            let handles: Vec<_> = AgentKind::ALL
                .iter()
                .filter_map(|kind| registry.get(*kind).map(|provider| (*kind, provider)))
                .map(|(kind, provider)| {
                    scope.spawn(move || {
                        (
                            kind,
                            provider.display_name(),
                            provider.is_available(),
                            provider.count_dialogues(),
                            provider
                                .base_dir()
                                .map(|path| path.display().to_string())
                                .unwrap_or_else(|| "N/A".to_string()),
                        )
                    })
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|handle| handle.join().ok())
                .collect()
        });
        for (_kind, name, available, count, path_str) in provider_rows {
            println!(
                "{:<18} {:<12} {:<10} {:<45}",
                name,
                if available { "available" } else { "not found" },
                count,
                path_str
            );
        }
        println!("{}", "─".repeat(88));
        println!();
        return;
    }

    if let Some(ref tid) = cli.transfer {
        let from_str = cli
            .from_agent
            .as_deref()
            .or(provider_filter.map(|kind| kind.as_str()))
            .unwrap_or("agy");
        let to_str = match cli.to_agent.as_deref() {
            Some(t) => t,
            None => {
                eprintln!("Error: Target agent (--to <AGENT>) must be specified.");
                eprintln!(
                    "Available agents: agy, claude, codex, grok, universal, copilot, opencode"
                );
                process::exit(1);
            }
        };

        let from_kind = match AgentKind::parse_str(from_str) {
            Some(k) => k,
            None => {
                eprintln!(
                    "Invalid source agent '{}'. Available: agy, claude, codex, grok, universal, copilot, opencode",
                    from_str
                );
                process::exit(1);
            }
        };

        let to_kind = match AgentKind::parse_str(to_str) {
            Some(k) => k,
            None => {
                eprintln!(
                    "Invalid target agent '{}'. Available: agy, claude, codex, grok, universal, copilot, opencode",
                    to_str
                );
                process::exit(1);
            }
        };

        match TransferEngine::transfer(&registry, from_kind, to_kind, tid) {
            Ok(result) => {
                println!();
                println!("✅ Dialogue successfully transferred!");
                println!(
                    "- Source: {} (ID: {})",
                    result.source_agent, result.source_id
                );
                println!(
                    "- Target: {} (New ID: {})",
                    result.target_agent, result.target_id
                );
                println!("- Title:  {}", result.title);
                println!(
                    "- Messages: {} total ({} user, {} assistant)",
                    result.messages_count,
                    result.user_messages_count,
                    result.assistant_messages_count
                );
                println!();
            }
            Err(e) => {
                eprintln!("Transfer failed: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    if let Some(ref path_str) = cli.import_json {
        let to_str = cli.to_agent.as_deref().unwrap_or("agy");
        let to_kind = match AgentKind::parse_str(to_str) {
            Some(k) => k,
            None => {
                eprintln!("Invalid target agent '{}'.", to_str);
                process::exit(1);
            }
        };
        match TransferEngine::import_file(&registry, to_kind, std::path::Path::new(path_str)) {
            Ok(new_id) => {
                println!("✅ Dialogue imported from {} to {}!", path_str, to_kind);
                println!("- New session ID: {}", new_id);
            }
            Err(e) => {
                eprintln!("Import failed: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    if let Some(ref path_str) = cli.export_json {
        let source_filter = match cli.from_agent.as_deref() {
            Some(from) => Some(cli_result(AgentKind::parse_str(from).ok_or_else(|| {
                AppError::General(format!("Invalid source agent '{}'.", from))
            }))),
            None => provider_filter,
        };
        let export_id = match view_id.or(cli.export.as_deref()) {
            Some(id) => id,
            None => {
                eprintln!("Error: Specify dialogue ID to export via -v <ID> or -e <ID>");
                process::exit(1);
            }
        };
        let item = cli_result(registry.find_dialogue_in(export_id, source_filter))
            .map(|(_, item)| item)
            .unwrap_or_else(|| {
                eprintln!("Dialogue '{}' not found.", export_id);
                process::exit(1)
            });
        match TransferEngine::export_file_in_range(
            &registry,
            item.agent,
            &item.id,
            std::path::Path::new(path_str),
            cli.export_date.as_ref(),
        ) {
            Ok(()) => {
                println!(
                    "✅ Dialogue {} exported to Universal JSON: {}",
                    export_id, path_str
                );
            }
            Err(e) => {
                eprintln!("Export failed: {}", e);
                process::exit(1);
            }
        }
        return;
    }

    if cli.json {
        let inventory = cli_result(registry.list_dialogues(provider_filter));
        store.refresh_trash();
        let active_items: Vec<ActiveItemJson> = inventory
            .iter()
            .map(|it| ActiveItemJson {
                id: &it.id,
                agent: it.agent.as_str(),
                created_at: it.created_at.as_deref(),
                user_messages_count: it.user_msgs_count,
                model_messages_count: it.model_msgs_count,
                size_bytes: it.size_bytes,
                is_subagent: it.is_subagent,
                is_empty: it.is_empty,
                topic: &it.topic,
            })
            .collect();

        let trash_items: Vec<TrashItemJson> = store
            .trash_items
            .iter()
            .filter(|item| provider_filter.is_none_or(|kind| item.agent == kind))
            .map(|it| TrashItemJson {
                id: &it.id,
                agent: it.agent.as_str(),
                created_at: it.created_at.as_deref(),
                deleted_at: it.deleted_at.as_deref(),
                size_bytes: it.size_bytes,
                topic: &it.topic,
                trash_folder: it
                    .trash_folder
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string()),
            })
            .collect();

        let store_json = DialogueStoreJson {
            active: active_items,
            trash: trash_items,
        };

        match serde_json::to_string_pretty(&store_json) {
            Ok(json_str) => println!("{}", json_str),
            Err(e) => eprintln!("JSON serialization error: {}", e),
        }
        return;
    }

    if cli.trash {
        store.refresh_trash();
        let items: Vec<_> = store
            .trash_items
            .iter()
            .filter(|item| provider_filter.is_none_or(|kind| item.agent == kind))
            .cloned()
            .collect();
        cli_list_trash_items(&items);
        return;
    }

    if cli.list {
        let items = cli_result(registry.list_dialogues(provider_filter));
        cli_list_external(
            &items,
            provider_filter
                .map(|kind| kind.display_name())
                .unwrap_or("All Providers"),
        );
        return;
    }

    if let Some(id) = resume_id {
        let item = cli_result(resolve_cli_item(&registry, store, id, provider_filter));
        if item.is_in_trash {
            eprintln!("Dialogue '{}' is in trash. Restore it before resuming.", id);
            process::exit(1);
        }
        println!(
            "Resuming {} session '{}'...",
            item.agent.display_name(),
            item.id
        );
        match crate::launcher::run_interactive(&item) {
            Ok(status) => {
                process::exit(status.code().unwrap_or(1));
            }
            Err(e) => {
                eprintln!("Error resuming dialogue: {}", e);
                process::exit(1);
            }
        }
    }

    if let Some(view_id) = view_id {
        let item = cli_result(resolve_cli_item(&registry, store, view_id, provider_filter));
        cli_view_item(store, &item, item.is_in_trash, cli.show_tool_details);
        return;
    }

    if let Some(ref restore_id) = cli.restore {
        store.refresh_trash();
        let item = cli_result(resolve_dialogue(
            &store.trash_items,
            restore_id,
            provider_filter,
        ))
        .cloned();
        match item {
            Some(it) => match store.restore(&it) {
                Ok(()) => {
                    println!(
                        "✅ Dialogue {} successfully restored from trash to active sessions!",
                        it.id
                    );
                }
                Err(err) => {
                    eprintln!("Error restoring {}: {}", it.id, err);
                    process::exit(1);
                }
            },
            None => {
                eprintln!("Dialogue '{}' not found in trash.", restore_id);
                process::exit(1);
            }
        }
        return;
    }

    if cli.empty_trash {
        store.refresh_trash();
        let items: Vec<_> = store
            .trash_items
            .iter()
            .filter(|item| provider_filter.is_none_or(|kind| item.agent == kind))
            .cloned()
            .collect();
        if items.is_empty() {
            println!("Trash is already empty.");
            return;
        }
        if !cli.force {
            let msg = format!(
                "Are you sure you want to PERMANENTLY delete {} dialogues from trash? [y/N]: ",
                items.len()
            );
            if !prompt_user(&msg) {
                println!("Trash cleanup cancelled.");
                return;
            }
        }
        for item in &items {
            cli_result(store.delete_permanently(item, false));
        }
        store.refresh();
        println!("Trash emptied ({} entries removed).", items.len());
        return;
    }

    if let Some(ref export_id) = cli.export {
        let item = cli_result(resolve_cli_item(
            &registry,
            store,
            export_id,
            provider_filter,
        ));
        let steps = registry
            .get(item.agent)
            .and_then(|provider| provider.load_canonical(&item.id).ok())
            .map(|dialogue| canonical_steps(&dialogue))
            .unwrap_or_else(|| store.load_conversation_steps(&item));
        let tool_export_mode = if cli.export_tool_details == "compact" {
            crate::models::ToolExportMode::Compact
        } else {
            crate::models::ToolExportMode::Full
        };
        let path = cli_result(store.export_to_markdown_steps_in_range_with_mode(
            &item,
            cli.output.as_deref(),
            cli.export_date.as_ref(),
            steps,
            tool_export_mode,
        ));
        println!("Dialogue exported to: {}", path.display());
        return;
    }

    if let Some(ref delete_id) = cli.delete {
        let it = cli_result(resolve_cli_item(
            &registry,
            store,
            delete_id,
            provider_filter,
        ));
        if !it.is_in_trash {
            if !cli.force {
                let topic_trunc: String = it.topic.chars().take(40).collect();
                let msg = format!(
                    "Move dialogue {} ({}) to trash? [y/N]: ",
                    it.id, topic_trunc
                );
                if !prompt_user(&msg) {
                    println!("Deletion cancelled.");
                    return;
                }
            }
            match store.delete(&it, true, true) {
                Ok(()) => {
                    println!(
                        "Dialogue {} moved to trash. (Restore: ai-dialogs --restore {} --provider {})",
                        it.id,
                        it.id,
                        it.agent.as_str()
                    );
                }
                Err(e) => {
                    eprintln!("Error deleting {}: {}", it.id, e);
                    process::exit(1);
                }
            }
            return;
        }

        if it.is_in_trash {
            if !cli.force {
                let topic_trunc: String = it.topic.chars().take(40).collect();
                let msg = format!(
                    "⛔ PERMANENTLY delete dialogue {} ({})? This cannot be undone! [y/N]: ",
                    it.id, topic_trunc
                );
                if !prompt_user(&msg) {
                    println!("Permanent deletion cancelled.");
                    return;
                }
            }
            match store.delete_permanently(&it, true) {
                Ok(()) => {
                    println!("Dialogue {} permanently deleted from disk.", it.id);
                }
                Err(e) => {
                    eprintln!("Error permanently deleting {}: {}", it.id, e);
                    process::exit(1);
                }
            }
            return;
        }

        eprintln!("Dialogue '{}' not found.", delete_id);
        process::exit(1);
    }

    if cli.clean_empty {
        let empty_items: Vec<_> = cli_result(registry.list_dialogues(provider_filter))
            .into_iter()
            .filter(|item| item.is_empty)
            .collect();
        let empty_count = empty_items.len();
        if empty_count == 0 {
            println!("No empty sessions found.");
            return;
        }
        if !cli.force {
            let msg = format!("Move {} empty sessions to trash? [y/N]: ", empty_count);
            if !prompt_user(&msg) {
                println!("Cancelled.");
                return;
            }
        }
        for item in &empty_items {
            cli_result(store.delete(item, true, false));
        }
        store.refresh();
        println!("{} empty sessions moved to trash.", empty_count);
    }
}

fn parse_provider_filter(value: Option<&str>) -> Result<Option<AgentKind>> {
    match value {
        None => Ok(None),
        Some(value) if value.trim().eq_ignore_ascii_case("all") => Ok(None),
        Some(value) => AgentKind::parse_str(value).map(Some).ok_or_else(|| {
            AppError::General(format!(
                "Invalid provider '{}'. Available: agy, claude, codex, grok, universal, copilot, opencode, all",
                value
            ))
        }),
    }
}

fn cli_result<T>(result: Result<T>) -> T {
    result.unwrap_or_else(|error| {
        eprintln!("Error: {}", error);
        process::exit(1)
    })
}

fn resolve_cli_item(
    registry: &ProviderRegistry,
    store: &mut DialogueStore,
    id: &str,
    filter: Option<AgentKind>,
) -> Result<DialogueItem> {
    if let Some((_, item)) = registry.find_dialogue_in(id, filter)? {
        return Ok(item);
    }
    store.refresh_trash();
    resolve_dialogue(&store.trash_items, id, filter)?
        .cloned()
        .ok_or_else(|| AppError::NotFound(id.to_string()))
}

pub fn cli_list(store: &DialogueStore, _header: bool, _footer: bool) {
    println!(
        "\n{:<3} {:<10} {:<17} {:<10} {:<10} TOPIC",
        "#", "ID", "DATE / TIME", "MSGS", "SIZE"
    );
    println!("{}", "─".repeat(100));

    for (idx, item) in store.items.iter().enumerate() {
        let msgs = format!("{}u / {}m", item.user_msgs_count, item.model_msgs_count);
        let size = format_bytes(item.size_bytes);
        let short_id: String = item.id.chars().take(8).collect();
        let topic_short: String = item.topic.chars().take(50).collect();
        println!(
            "{:<3} {:<10} {:<17} {:<10} {:<10} {}",
            idx + 1,
            short_id,
            item.date_str(),
            msgs,
            size,
            topic_short
        );
    }
    println!("{}", "─".repeat(100));
    println!(
        "Total active dialogues: {} | In trash: {} (ai-dialogs --trash)\n",
        store.items.len(),
        store.trash_items.len()
    );
}

pub fn cli_list_external(items: &[DialogueItem], provider_name: &str) {
    println!(
        "\n{:<3} {:<10} {:<12} {:<17} {:<10} {:<10} TOPIC",
        "#", "ID", "AGENT", "DATE / TIME", "MSGS", "SIZE"
    );
    println!("{}", "─".repeat(105));

    for (i, item) in items.iter().enumerate() {
        let msgs = format!("{}u / {}m", item.user_msgs_count, item.model_msgs_count);
        let size = format_bytes(item.size_bytes);
        let short_id: String = item.id.chars().take(8).collect();
        let topic_short: String = item.topic.chars().take(45).collect();
        println!(
            "{:<3} {:<10} {:<12} {:<17} {:<10} {:<10} {}",
            i + 1,
            short_id,
            item.agent.as_str(),
            item.date_str(),
            msgs,
            size,
            topic_short
        );
    }
    println!("{}", "─".repeat(105));
    println!("Total dialogues for [{}]: {}\n", provider_name, items.len());
}

pub fn cli_list_trash(store: &DialogueStore) {
    cli_list_trash_items(&store.trash_items);
}

fn cli_list_trash_items(items: &[DialogueItem]) {
    println!(
        "\n{:<3} {:<10} {:<17} {:<10} {:<10} TOPIC IN TRASH",
        "#", "ID", "DELETED", "MSGS", "SIZE"
    );
    println!("{}", "─".repeat(100));

    if items.is_empty() {
        println!("  Trash is empty.");
    } else {
        for (i, item) in items.iter().enumerate() {
            let msgs = format!("{}u / {}m", item.user_msgs_count, item.model_msgs_count);
            let size = format_bytes(item.size_bytes);
            let del_d = item.deleted_date_str();
            let short_id: String = item.id.chars().take(8).collect();
            let topic_short: String = item.topic.chars().take(50).collect();
            println!(
                "{:<3} {:<10} {:<17} {:<10} {:<10} {}",
                i + 1,
                short_id,
                del_d,
                msgs,
                size,
                topic_short
            );
        }
    }
    println!("{}", "─".repeat(100));
    println!("Total in trash: {}", items.len());
    println!("To restore use:   ai-dialogs --restore <ID>");
    println!("To empty trash:   ai-dialogs --empty-trash\n");
}

pub fn cli_view(store: &DialogueStore, conv_id: &str) {
    let mut in_trash = false;
    let mut item = store.find(conv_id, false);
    if item.is_none() {
        item = store.find(conv_id, true);
        if item.is_some() {
            in_trash = true;
        }
    }

    let Some(item) = item else {
        let loc = if in_trash {
            "in trash"
        } else {
            "among active dialogues"
        };
        eprintln!("Dialogue with ID '{}' not found {}.", conv_id, loc);
        process::exit(1);
    };

    cli_view_item(store, item, in_trash, false);
}

pub fn cli_view_item(
    store: &DialogueStore,
    item: &DialogueItem,
    in_trash: bool,
    show_tool_details: bool,
) {
    let mut item = item.clone();
    let steps = if !in_trash && item.agent != AgentKind::Antigravity {
        ProviderRegistry::new()
            .get(item.agent)
            .and_then(|provider| provider.load_canonical(&item.id).ok())
            .map(|dialogue| canonical_steps(&dialogue))
            .unwrap_or_else(|| store.load_conversation_steps(&item))
    } else {
        store.load_conversation_steps(&item)
    };
    item.user_msgs_count = steps.iter().filter(|step| step.role == "user").count();
    item.model_msgs_count = steps
        .iter()
        .filter(|step| matches!(step.role.as_str(), "assistant" | "tool_call"))
        .count();
    item.total_steps = steps.len();
    item.is_empty = steps.is_empty();
    item.size_bytes = steps
        .iter()
        .map(|step| {
            step.content.len()
                + step
                    .tool_calls
                    .iter()
                    .map(|call| {
                        call.name.len()
                            + call.args.len()
                            + call.result.as_ref().map_or(0, |result| result.len())
                    })
                    .sum::<usize>()
        })
        .sum::<usize>() as u64;
    let term_width = terminal_size_cols().unwrap_or(85);
    let render_w = term_width.min(100);

    let status_tag = if in_trash { " [IN TRASH]" } else { "" };
    println!("\n{}", "=".repeat(80));
    println!(
        " DIALOGUE [{}]: {}{}",
        item.agent.display_name(),
        item.topic,
        status_tag
    );
    println!(
        " ID: {} | Date: {} | Size: {}",
        item.id,
        item.date_str(),
        format_bytes(item.size_bytes)
    );
    if in_trash && let Some(ref tf) = item.trash_folder {
        println!(
            " Deleted: {} | Folder: {}",
            item.deleted_date_str(),
            tf.display()
        );
    }
    println!(
        " Messages: {} user / {} assistant",
        item.user_msgs_count, item.model_msgs_count
    );
    println!("{}\n", "=".repeat(80));

    let agent_name = item.agent.display_name().to_uppercase();

    for step in &steps {
        let role = &step.role;
        let timestamp = step.display_timestamp();
        let time_str = if !timestamp.is_empty() {
            format!(" [{timestamp}]")
        } else {
            String::new()
        };

        if role == "user" {
            let banner_len = render_w.saturating_sub(time_str.len() + 25);
            let banner = format!("── 👤 USER{} {}", time_str, "─".repeat(banner_len));
            println!("\x1b[1;38;5;75m{}\x1b[0m", banner);
            println!("{}", render_ansi(&step.content, render_w));
            println!();
        } else if role == "assistant" {
            let banner_len = render_w.saturating_sub(time_str.len() + agent_name.len() + 8);
            let banner = format!(
                "── 🤖 {}{} {}",
                agent_name,
                time_str,
                "─".repeat(banner_len)
            );
            println!("\x1b[1;38;5;177m{}\x1b[0m", banner);
            println!("{}", render_ansi(&step.content, render_w));
            println!();
        } else if role == "system" {
            println!("── SYSTEM{}", time_str);
            println!("{}", render_ansi(&step.content, render_w));
            println!();
        } else if role == "tool_call" && !step.content.is_empty() {
            if show_tool_details {
                let result = crate::cleaner::format_tool_payload_for_display(&step.content);
                println!("{}", render_ansi(&result, render_w));
            } else {
                println!(
                    "── TOOL OUTPUT ({} bytes hidden; pass --show-tool-details)",
                    step.content.len()
                );
            }
            println!();
        }
        for tc in &step.tool_calls {
            let detail_hint = if show_tool_details {
                String::new()
            } else {
                " [details hidden; use --show-tool-details]".to_string()
            };
            println!(
                "\x1b[0;33m  [🛠️ Tool Call: {}]{}{}\x1b[0m",
                tc.name, time_str, detail_hint
            );
            if show_tool_details {
                if !tc.args.is_empty() {
                    println!("```json");
                    println!(
                        "{}",
                        crate::cleaner::format_tool_payload_for_display(&tc.args)
                    );
                    println!("```");
                }
                if let Some(result) = &tc.result {
                    println!("\x1b[0;36m  [Tool Result]\x1b[0m");
                    println!("```text");
                    println!(
                        "{}",
                        crate::cleaner::format_tool_payload_for_display(result)
                    );
                    println!("```");
                }
            }
            println!();
        }
    }
}

fn terminal_size_cols() -> Option<usize> {
    crossterm::terminal::size().ok().map(|(w, _)| w as usize)
}
