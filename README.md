# Universal AI Dialogue Manager (`ai-dialogs`)

[![CI](https://github.com/a269ch/ai-dialogs/actions/workflows/ci.yml/badge.svg)](https://github.com/a269ch/ai-dialogs/actions/workflows/ci.yml)
[![Rust Edition](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](https://www.rust-lang.org/)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

**Universal AI Dialogue Manager (`ai-dialogs`)** is a unified command-line utility, interactive TUI, and cross-agent migration engine for AI coding sessions and dialogues. Written in **Rust** using `Ratatui` and `Crossterm`.

It discovers, searches, renders, exports, and transfers supported dialogue data across seven providers:
- **Google Antigravity (`agy`)** (`~/.gemini/antigravity-cli`)
- **Anthropic Claude Code (`claude`)** (`~/.claude/projects/`)
- **OpenAI Codex (`codex`)** (`~/.codex/sessions/`)
- **xAI Grok (`grok`)** (`~/.grok/sessions/`)
- **Universal JSON (`universal`)** (`~/.local/share/ai-dialogs/sessions/`)
- **GitHub Copilot (`copilot`)** (`~/.copilot/session-state/` and `~/.copilot/session-store.db`)
- **OpenCode (`opencode`)** (`~/.local/share/opencode/opencode.db`)

---

## ✨ Features

- 🌐 **Universal Cross-Agent Management**:
  - Automatically detects and discovers active sessions across all installed AI agents on your system.
  - Switch provider views in the CLI (`-p/--provider`) and TUI (`a`).
- 🔄 **Cross-Agent Dialogue Migration & Transfer Engine**:
  - Convert conversation text and supported tool records between agents (e.g. Claude Code → Antigravity, Antigravity → OpenAI Codex).
  - Standalone canonical JSON import and export for sharing and archiving dialogues.
- ⚡ **Responsive startup**: External provider inventories load in the background so they do not block the initial TUI render. The local Antigravity inventory is still loaded during initialization.
- 🎨 **Rich Markdown Rendering**:
  - Basic syntax highlighting for Rust, Python, JavaScript/TypeScript, shell, JSON, YAML/TOML, Go, Java/Kotlin, C/C++, C#, Swift, Ruby, PHP, HTML/XML, and SQL.
  - Clean table formatting with accurate Unicode character width calculations.
  - Support for GitHub-style alerts (`[!NOTE]`, `[!TIP]`, `[!WARNING]`, `[!IMPORTANT]`).
  - Provider metadata and empty messages are filtered from chat views. Tool arguments and results are compact by default; `t` reveals them, with binary payloads replaced by size markers.
- 🗑️ **Safe Trash & Recovery**:
  - Two-way soft deletion into timestamped trash storage.
  - Provider-aware deletion, including external transcripts with their original restore paths.
  - Restoration refuses existing destinations and retains backups when a move fails.
  - Instant session restoration back to active dialogues (`--restore` or `U` in TUI).
  - Permanent deletion and trash emptying (`--empty-trash`).
- 🖥️ **Interactive TUI (Ratatui)**:
  - Agent switcher (`a`): filter by `ALL`, `AGY`, `CLAUDE`, `CODEX`, `GROK`, `UNIV`, `COPILOT`, or `OPENCODE`.
  - Transfer modal (`M`): migrate the selected dialogue to another provider with interactive confirmation.
  - Active dialogues and Trash (`t` / `T`); `Tab` cycles list filters.
  - Dialogue viewer with smooth vertical and horizontal scrolling.
  - Quick navigation between User (`u`) and Assistant (`m`) messages.
  - In-dialogue text search with highlighted matches (`/`, `n`, `N`).
  - Tool calls are summarized by default and expanded with `t`; tool details can be searched after expansion.
  - Multi-select sessions with `Space` and batch deletion with `D`.
  - View filters (`ALL`, `USER`, `SUBAGENT`, `EMPTY`, `MARKED`, `TRASH`) and sorting modes (`NEWEST`, `OLDEST`, `SIZE`, `MSGS`).
  - Full vim-style navigation (`j`/`k`, `g`/`G`, `h`/`l`) and standard arrow keys.
- 🤖 **Scriptable CLI Mode**:
  - Full automation and pipeline support: `--list`, `--providers`, `--provider`, `--transfer`, `--export-json`, `--import-json`, `--view`, `--delete`, `--restore`, `--export`, `--json`, and `--force`.
  - Tool data is compact when viewing; use `--show-tool-details` to display it. Markdown export supports `--export-tool-details full|compact`.

---

## 📦 Installation & Building

### Pre-built Binary (Recommended for macOS)

The latest published binary release is **v0.2.0**. Download its macOS archive from [GitHub Releases](https://github.com/a269ch/ai-dialogs/releases). The `release/0.3.0` source branch has not been published as a binary release; build from source to use its latest changes.

- **Universal macOS (Apple Silicon & Intel)**: `ai-dialogs-v0.2.0-universal-apple-darwin.tar.gz`
- **Apple Silicon (M1/M2/M3/M4)**: `ai-dialogs-v0.2.0-aarch64-apple-darwin.tar.gz`
- **Intel Mac**: `ai-dialogs-v0.2.0-x86_64-apple-darwin.tar.gz`

#### Quick Install via Terminal

1. **Download and unpack** the archive (e.g. Universal binary):
```bash
# Download latest Universal archive
curl -LO https://github.com/a269ch/ai-dialogs/releases/latest/download/ai-dialogs-v0.2.0-universal-apple-darwin.tar.gz

# Extract binary
tar -xzf ai-dialogs-v0.2.0-universal-apple-darwin.tar.gz
```

2. **Make executable and install** into your PATH:
```bash
# User installation (no sudo required)
mkdir -p ~/.local/bin
mv ai-dialogs ~/.local/bin/
chmod +x ~/.local/bin/ai-dialogs

# Or system-wide installation
sudo mv ai-dialogs /usr/local/bin/
sudo chmod +x /usr/local/bin/ai-dialogs
```

3. **Ensure `~/.local/bin` is in your PATH** (if installing to user directory):
```bash
# For Zsh (macOS default):
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
source ~/.zshrc

# For Bash:
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
source ~/.bashrc
```

> [!NOTE]
> **macOS Gatekeeper Quarantine**: If macOS blocks running the downloaded binary because it was downloaded from a browser or curl, remove the quarantine attribute:
> ```bash
> xattr -d com.apple.quarantine ~/.local/bin/ai-dialogs
> # or if installed in /usr/local/bin:
> sudo xattr -d com.apple.quarantine /usr/local/bin/ai-dialogs
> ```

4. **Verify installation**:
```bash
ai-dialogs --help
```

### Build from Source

#### Prerequisites
- Current stable Rust toolchain (Edition 2024)
- `cargo`

```bash
git clone git@github.com:a269ch/ai-dialogs.git
cd ai-dialogs
cargo build --release
```

The compiled binary will be placed at `target/release/ai-dialogs`.

#### Install to System

```bash
# Install via cargo
cargo install --path .

# Or copy binary to ~/.local/bin
cp target/release/ai-dialogs ~/.local/bin/ai-dialogs
```

---

## 🚀 CLI Usage

```bash
ai-dialogs [OPTIONS]
```

### Available Options:

| Option | Description |
|---|---|
| `--providers` | Detect and list installed AI agents and their session counts |
| `-p`, `--provider <AGENT>` | Limit listing, JSON output and dialogue operations to an agent (`agy`, `claude`, `codex`, `grok`, `universal`, `copilot`, `opencode`, `all`) |
| `-l`, `--list` | Print dialogues from all providers by default |
| `-t`, `--trash` | Display deleted dialogues currently in trash |
| `-v`, `--view <ID>` | Read and render dialogue Markdown by ID |
| `-d`, `--delete <ID>` | Move dialogue to trash (or permanently delete if in trash) |
| `-r`, `--restore <ID>` | Restore dialogue from trash back to active sessions |
| `-e`, `--export <ID>` | Export dialogue to Markdown file on Desktop |
| `--date <DATE_OR_RANGE>` | Filter Markdown/JSON export by one day or inclusive date range |
| `--output <PATH>` | Select a new Markdown export destination |
| `--transfer <ID>` | Transfer dialogue to another provider (requires `--to`; `--from` defaults to `--provider` or `agy`) |
| `--from <AGENT>` | Source provider for transfer |
| `--to <AGENT>` | Target provider (`agy`, `claude`, `codex`, `grok`, `universal`, `copilot`, `opencode`) |
| `--export-json <PATH>` | Export dialogue to a new canonical JSON file (specify ID with `--view` or `--export`) |
| `--import-json <PATH>` | Import dialogue from canonical JSON file (`--to` defaults to `agy`) |
| `--export-tool-details <MODE>` | Set Markdown export tool details to `full` (default) or `compact` |
| `--show-tool-details` | Show tool arguments/results when viewing a dialogue |
| `--clean-empty` | Find and move all empty sessions (0 messages) to trash |
| `--empty-trash` | Completely empty trash (permanently delete all files) |
| `--force` | Skip interactive confirmation prompts `[y/N]` |
| `--json` | Export active and deleted dialogues data in JSON format |
| `-h`, `--help` | Print help information |
| `-V`, `--version` | Print the binary version |

### Examples:

```bash
# Show installed AI agents and session counts
ai-dialogs --providers

# List all sessions across all AI agents
ai-dialogs --list

# List sessions from a specific agent
ai-dialogs --list --provider claude
ai-dialogs --list --provider agy

# Resume / continue an interactive session in terminal (auto-detects agent)
ai-dialogs 1ffad7c1
ai-dialogs open 1ffad7c1
ai-dialogs --resume 1ffad7c1

# View any dialogue with syntax highlighting (auto-detects agent)
ai-dialogs --view 1ffad7c1
ai-dialogs view 1ffad7c1

# Transfer a Claude Code session to Google Antigravity
ai-dialogs --transfer 1ffad7c1 --from claude --to agy

# Transfer an Antigravity session to OpenAI Codex
ai-dialogs --transfer 4991ce29 --from agy --to codex

# Transfer a session to GitHub Copilot or OpenCode
ai-dialogs --transfer 4991ce29 --from agy --to copilot
ai-dialogs --transfer 4991ce29 --from agy --to opencode

# Export dialogue to canonical JSON
ai-dialogs --view 4991ce29 --provider agy --export-json ~/Desktop/my_dialogue.json

# Import canonical JSON into Claude Code
ai-dialogs --import-json ~/Desktop/my_dialogue.json --to claude

# Export to Markdown on Desktop
ai-dialogs --export 4991ce29

# Export without verbose tool arguments and results
ai-dialogs --export 4991ce29 --export-tool-details compact

# Show tool arguments/results while viewing
ai-dialogs --view 4991ce29 --show-tool-details
```

IDs may be shortened only when the prefix resolves to a single session. When an ID
exists in multiple providers, specify `--provider`; ambiguous matches fail without
changing files. The filter also applies to `--restore`, `--clean-empty`, and
`--empty-trash`.

Transfers create a destination copy with a new ID. Universal imports never use an
imported ID as a path or overwrite an existing session. Canonical JSON exports
also refuse existing output files. Keep canonical JSON archives when exact
provider-specific metadata matters: native formats represent tools and context
differently, and imported histories are not a replacement for an agent's complete
workspace state.

Codex and Claude imports preserve supported tool calls and link results by call ID.
Claude imports reject system instructions before creating a session: this
importer does not support restoring them as system context. Keep the canonical JSON
or choose another destination for those dialogues.

Markdown exports refuse existing output files. In the TUI, batch deletion and
trash cleanup act on the visible provider/search/filter selection; confirmation
captures the exact selected dialogues. `Ctrl+C` exits without confirming an action.
Preparing a resume command never rewrites the original session history.

---

## 🎮 Interactive Mode (TUI) Keybindings

Launch TUI without arguments:
```bash
ai-dialogs
```

### Dialogue List:

Keys are case-sensitive: `A`, `D`, `C`, `G`, `N`, `R`, and `U` mean Shift + letter.
On Mac keyboards without Home/End or PageUp/PageDown, use `g`/`G` and `b`/`f`.

- `↑` / `k`, `↓` / `j` — Move cursor through dialogues.
- `PgUp` / `b`, `PgDn` / `f` — Move by one visible page, adapting to window height.
- `Home` / `g`, `End` / `G` — Jump to start / end of list.
- `Enter` / `v` — Open and read selected dialogue.
- `o` / `O` — Resume / continue dialogue directly in terminal CLI agent (`agy`, `claude`, `codex`, `grok`).
- `a` — **Agent**: cycle active provider filter (`ALL` -> `AGY` -> `CLAUDE` -> `CODEX` -> `GROK` -> `UNIV` -> `COPILOT` -> `OPENCODE`).
- `m` / `M` — Open transfer/migration modal to send dialogue to another agent.
- `Space` — Toggle selection mark.
- `A` (Shift+A) — **All**: select all / deselect all dialogues in the current filtered list. Does not switch providers.
- `t` / `T` — Toggle between Active dialogues and Trash.
- `u` / `U` — Restore selected dialogue from trash.
- `d` / `x` / `X` — Move only the cursor's dialogue to trash / permanently delete it (in trash view), even when other dialogues are marked.
- `D` (Shift+D) — Batch delete marked sessions in the current visible selection.
- `C` (Shift+C) — Delete visible trash entries (in trash view) / clean visible empty sessions (in active view). Lowercase `c` does nothing.
- `/` or `Ctrl+F` — Search by ID or dialogue topic / prompts. Enter applies; Esc cancels editing.
- `Esc` — Reset search filter; with no filter, do nothing. Never quits the list.
- `Tab` — Cycle filter mode (`ALL` -> `USER` -> `SUBAGENT` -> `EMPTY` -> `MARKED` -> `TRASH`).
- `s` / `S` — Cycle sort order (`NEWEST` -> `OLDEST` -> `SIZE` -> `MSGS`).
- `e` / `E` — Export the whole selected dialogue to Markdown using the full tool-detail format. For a date range or compact export, open the dialogue first.
- `R` / `F5` — Reload dialogues from disk.
- `?` / `F1` (also `h` / `H` in the list) — Display scrollable, context-specific help.
- `q` / `Q` — Quit application. `Ctrl+C` quits from any screen without confirming a pending action.

### Dialogue Viewer:

The pinned header shows the chat date and time even while scrolling. Message
banners show their dates when timestamps are available; missing dates are not
replaced with today's date.

- `↑` / `↓` / `←` / `→`, `h`/`j`/`k`/`l` — Free scrolling in all directions.
- `PgUp` / `b`, `PgDn` / `f` / `Space` — Scroll by one visible page.
- `Home` / `g` — Jump to the beginning, resetting horizontal scroll.
- `0` — Reset horizontal scroll to beginning of lines.
- `Shift+G` (`G`) — Jump straight to the end of the dialogue, including on Mac
  keyboards without End. `End` and `Ctrl+End` also work; horizontal scroll resets.
- `o` / `O` — Resume / continue dialogue directly in terminal CLI agent.
- `u` — Jump to next user prompt, including in trash. It never restores a dialogue.
- `a` / `A` (also `m` / `M`) — Jump to next assistant response.
- `U` (Shift+U) — Restore the open dialogue from trash; no action in an active chat.
- `t` / `T` — Toggle tool arguments and results. Binary payloads are replaced with a size marker while viewing.
- `/` or `Ctrl+F` — Search the visible dialogue text. Expand tool details with `t` to include them in search.
- `Enter` — Apply the search; submit an empty query to clear it. `Esc` cancels editing.
- `n` / `N` — Next / previous occurrence, wrapping at the ends; the footer shows
  the match counter or `No matches`.
- `e` / `E` — Choose `F`ull or `C`ompact Markdown export, then enter a day or inclusive
  date range. Leave the date field empty to export the whole dialogue. `Esc` cancels.
- `d` / `x` / `X` — Request deletion of the open dialogue; confirmation is required. `D` does nothing in the viewer.
- `?` / `F1` — Display chat-specific help.
- `q` / `Q` / `Esc` — Return to dialogue list.

### Help, input, and confirmation dialogs

- Help: `↑`/`k`, `↓`/`j` scroll; `b`/`PgUp`, `f`/`PgDn`/`Space` scroll ten lines;
  `g`/`Home`, `G`/`End` go to the start/end. `Esc`, `q`/`Q`, `?`, `F1`, or Enter close help.
  Other action keys do not affect the screen behind it.
- Search/date fields treat letters (including `q`, `D`, and `C`) as text, not actions.
  Repeating `Ctrl+F` preserves an unfinished search. Enter submits; Esc cancels.
- Deletion/cleanup confirmation: **only `y` / `Y` approves**. Enter, `n`/`N`, `q`/`Q`, or Esc cancel,
  matching the safe default `[y/N]`.
- Migration target selector: `↑`/`k`, `↓`/`j` choose a target; Enter or `y`/`Y` migrates;
  Esc, `n`/`N`, or `q`/`Q` cancels. Enter here is intentionally distinct from deletion confirmation.
- Unassigned Ctrl/Alt/Command combinations are ignored; `Ctrl+C` remains global.

---

## Export only a day or date range

In an open chat, press `E`, choose `F`ull or `C`ompact, then type `2026-09-14`
or `2026-09-12..2026-09-14` and press Enter. Leave the date empty to export the
whole dialogue. The dialog previews the number of selected messages. Markdown is
saved under `~/Desktop/antigravity_exports/`; partial-export filenames include
the chosen dates. Existing files are never replaced.

Full exports preserve tool arguments and results. Compact exports keep tool
names but omit arguments and results. While viewing, binary payloads are
replaced with size markers; full exports retain the original payloads.

CLI equivalents:

```bash
# One day, Markdown
ai-dialogs --provider claude --export SESSION_ID --date 2026-09-14 --output day.md

# Compact Markdown, omit tool arguments/results
ai-dialogs --provider claude --export SESSION_ID \
  --export-tool-details compact --output compact.md

# Inclusive range, canonical JSON
ai-dialogs --provider claude --view SESSION_ID --export-json part.json \
  --date 2026-09-12..2026-09-14
```

Dates are matched against each message's own timestamp, in its recorded timezone
(the date shown by the viewer), not the session creation date. Both endpoints
are included. Missing or invalid timestamps are excluded from partial exports;
the Markdown header / JSON metadata tags report their count. If nothing matches,
export fails without creating a file. Omitting `--date` keeps the full-export behavior.

Tool calls/results already attached to a message stay with that message and use
its date; independently recorded tool-result messages use their own timestamps.
Earlier messages are not automatically pulled into the range to reconstruct context.

## 🏗️ Storage Layouts

`ai-dialogs` seamlessly interfaces with standard storage directories:

| Agent | Storage Directory | Session Format |
|---|---|---|
| **Google Antigravity** | `~/.gemini/antigravity-cli/brain/<id>/` | JSONL (`transcript.jsonl`) & SQLite (`.db`) |
| **Anthropic Claude Code** | `~/.claude/projects/<project>/<id>.jsonl` | JSONL turns (`type`: `user` / `assistant`) |
| **OpenAI Codex** | `~/.codex/sessions/<year>/<month>/<day>/rollout-*.jsonl` | JSONL rollout sessions |
| **xAI Grok** | `~/.grok/sessions/<id>.json` | Chat JSON format |
| **Universal Format** | `~/.local/share/ai-dialogs/sessions/<id>.json` | Standardized Canonical Dialogue JSON |
| **GitHub Copilot** | `~/.copilot/session-store.db` and `~/.copilot/session-state/` | SQLite session inventory and event JSONL |
| **OpenCode** | `~/.local/share/opencode/opencode.db` | SQLite sessions, messages, and tool parts |

Universal storage uses the platform data directory: on macOS it is
`~/Library/Application Support/ai-dialogs/sessions`, on Windows
`%APPDATA%/ai-dialogs/sessions`, and on Linux `$XDG_DATA_HOME/ai-dialogs/sessions`
(defaulting to `~/.local/share`). Run `--providers` to see resolved paths.

## Development checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets --no-fail-fast
cargo build --release
```

Regression tests use temporary provider directories. CLI integration tests launch
the binary with an isolated home and data directory; they do not use installed
conversation histories. The suite covers import collisions and unsafe IDs,
restoration conflicts and failed moves, provider filters, tool records, historical
timestamps, Unicode search, and terminal viewport navigation.

On Unix, `python3` must be on `PATH` for process-level tests (standard library
only, no pip packages). These tests use isolated PTYs to check terminal cleanup,
modal Ctrl+C, resizing, and child CLI handoff. Export fault injection uses a
per-child file-size limit, not disk filling. History checks cover partial JSONL,
controlled appends, disappearing files, and a 1,000-session archive.

The regression suite passes. It covers provider parsing and migration, safe
deletion/restoration, tool records, timestamps, Unicode search, TUI interaction,
and terminal lifecycle behavior.
One optional native Codex compatibility test is ignored unless a compatible
Codex CLI is installed.

With a Codex CLI that supports `migrate-rollouts` installed, run its optional
native compatibility check (inspection only, no model requests or migration):

```bash
cargo test --test codex_native -- --ignored
```

Set `CODEX_NATIVE_TEST_BIN` if the executable is not named `codex` on `PATH`.

---

## 📄 License

Licensed under the MIT License. See [LICENSE](LICENSE) for details.
