pub mod action;
pub mod app;
pub mod ui;

use std::io::{self, stdout};
use std::time::Duration;

use crossterm::cursor::Show;
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::tui::action::{
    Action, map_confirm_key, map_main_key, map_search_input_key, map_transfer_key, map_viewer_key,
    map_viewer_search_key,
};
use crate::tui::app::App;
use crate::tui::ui::draw_app;

struct TerminalGuard;

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(stdout(), LeaveAlternateScreen, Show);
    }
}

pub fn run_tui() -> Result<(), io::Error> {
    enable_raw_mode()?;
    let _guard = TerminalGuard;
    execute!(stdout(), EnterAlternateScreen)?;

    let backend = CrosstermBackend::new(stdout());
    let mut terminal = Terminal::new(backend)?;
    terminal.clear()?;

    let mut app = App::new();

    while app.running {
        app.poll_initial_scan();

        if let Some(item) = app.resume_target.take() {
            disable_raw_mode()?;
            execute!(stdout(), LeaveAlternateScreen, Show)?;

            match crate::launcher::run_interactive(&item) {
                Ok(status) => {
                    app.status_msg = format!("Session finished ({})", status);
                }
                Err(e) => {
                    app.status_msg = format!("Resume failed: {}", e);
                }
            }

            enable_raw_mode()?;
            execute!(stdout(), EnterAlternateScreen)?;
            terminal.clear()?;
            app.refresh_all();
        }

        terminal.draw(|f| draw_app(f, &mut app))?;

        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            handle_key_event(&mut app, key, terminal.size()?.width as usize);
        }
    }

    Ok(())
}

fn handle_key_event(app: &mut App, key: KeyEvent, term_width: usize) {
    if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c' | 'C'))
    {
        app.running = false;
        app.confirm = None;
        app.transfer_dialog = None;
        app.resume_target = None;
        return;
    }
    if key.modifiers == KeyModifiers::CONTROL
        && key.code == KeyCode::End
        && app.confirm.is_none()
        && app.transfer_dialog.is_none()
        && !app.show_help
        && let Some(viewer) = app.viewer.as_mut()
    {
        if !viewer.is_searching && viewer.export_input.is_none() && !viewer.export_mode_prompt {
            viewer.scroll_y = viewer.max_scroll_y(viewer.content_height);
            viewer.scroll_x = 0;
        }
        return;
    }
    if key.modifiers == KeyModifiers::CONTROL
        && matches!(key.code, KeyCode::Char('f' | 'F'))
        && app.confirm.is_none()
        && app.transfer_dialog.is_none()
        && !app.show_help
    {
        if let Some(viewer) = app.viewer.as_mut() {
            if viewer.export_input.is_none() && !viewer.export_mode_prompt && !viewer.is_searching {
                viewer.is_searching = true;
                viewer.search_input.clear();
            }
        } else if !app.is_searching {
            app.is_searching = true;
            app.search_input = app.search_query.clone();
        }
        return;
    }
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
    {
        return;
    }
    if app.confirm.is_some() {
        if let Some(action) = map_confirm_key(key) {
            match action {
                Action::ConfirmYes => app.execute_confirm(),
                Action::ConfirmNo => {
                    app.confirm = None;
                    app.status_msg = "Action cancelled.".to_string();
                }
                _ => {}
            }
        }
        return;
    }

    if app.transfer_dialog.is_some() {
        if let Some(action) = map_transfer_key(key) {
            match action {
                Action::TransferPrevTarget => {
                    if let Some(ref mut d) = app.transfer_dialog
                        && d.selected_idx > 0
                    {
                        d.selected_idx -= 1;
                    }
                }
                Action::TransferNextTarget => {
                    if let Some(ref mut d) = app.transfer_dialog
                        && !d.target_options.is_empty()
                        && d.selected_idx + 1 < d.target_options.len()
                    {
                        d.selected_idx += 1;
                    }
                }
                Action::TransferConfirm => app.execute_transfer(),
                Action::TransferCancel => {
                    app.transfer_dialog = None;
                    app.status_msg = "Transfer cancelled.".to_string();
                }
                _ => {}
            }
        }
        return;
    }

    if app.show_help {
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => app.help_scroll = app.help_scroll.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                app.help_scroll = app.help_scroll.saturating_add(1)
            }
            KeyCode::PageUp | KeyCode::Char('b') => {
                app.help_scroll = app.help_scroll.saturating_sub(10)
            }
            KeyCode::PageDown | KeyCode::Char('f' | ' ') => {
                app.help_scroll = app.help_scroll.saturating_add(10)
            }
            KeyCode::Home | KeyCode::Char('g') => app.help_scroll = 0,
            KeyCode::End | KeyCode::Char('G') => app.help_scroll = usize::MAX,
            KeyCode::Esc | KeyCode::Enter | KeyCode::F(1) | KeyCode::Char('?' | 'q' | 'Q') => {
                app.show_help = false
            }
            _ => {}
        }
        return;
    }

    if let Some(ref mut viewer) = app.viewer {
        if viewer.export_mode_prompt {
            match key.code {
                KeyCode::Esc => {
                    viewer.export_mode_prompt = false;
                    viewer.export_error = None;
                }
                KeyCode::Char('f' | 'F') => {
                    viewer.export_tool_mode = crate::models::ToolExportMode::Full;
                    viewer.export_mode_prompt = false;
                    viewer.export_input = Some(String::new());
                    viewer.export_error = None;
                }
                KeyCode::Char('c' | 'C') => {
                    viewer.export_tool_mode = crate::models::ToolExportMode::Compact;
                    viewer.export_mode_prompt = false;
                    viewer.export_input = Some(String::new());
                    viewer.export_error = None;
                }
                _ => {}
            }
            return;
        }
        if let Some(input) = viewer.export_input.as_mut() {
            match key.code {
                KeyCode::Esc => {
                    viewer.export_input = None;
                    viewer.export_error = None;
                }
                KeyCode::Backspace => {
                    input.pop();
                    viewer.export_error = None;
                }
                KeyCode::Char(ch) => {
                    input.push(ch);
                    viewer.export_error = None;
                }
                KeyCode::Enter => {
                    let range = if input.trim().is_empty() {
                        Ok(None)
                    } else {
                        crate::date_range::DateRange::parse(input).map(Some)
                    };
                    match range.and_then(|range| {
                        app.store.export_to_markdown_steps_in_range_with_mode(
                            &viewer.item,
                            None,
                            range.as_ref(),
                            viewer.steps.clone(),
                            viewer.export_tool_mode,
                        )
                    }) {
                        Ok(path) => {
                            app.status_msg = format!("Exported to: {}", path.display());
                            app.close_viewer();
                        }
                        Err(error) => {
                            viewer.export_error = Some(error.to_string());
                        }
                    }
                }
                _ => {}
            }
            return;
        }
        let content_height = viewer.content_height;
        if viewer.is_searching {
            if let Some(action) = map_viewer_search_key(key) {
                match action {
                    Action::ViewerSearchCancel => {
                        viewer.is_searching = false;
                        viewer.search_input.clear();
                    }
                    Action::ViewerSearchSubmit => {
                        viewer.submit_search();
                    }
                    Action::ViewerSearchBackspace => {
                        viewer.search_input.pop();
                    }
                    Action::ViewerSearchChar(c) => {
                        viewer.search_input.push(c);
                    }
                    _ => {}
                }
            }
            return;
        }

        let is_trash = viewer.item.is_in_trash;
        if let Some(action) = map_viewer_key(key, is_trash) {
            match action {
                Action::ViewerScrollUp(n) => viewer.scroll_up(n),
                Action::ViewerScrollDown(n) => viewer.scroll_down(n, content_height),
                Action::ViewerPageUp => viewer.scroll_up(content_height.max(1)),
                Action::Help => {
                    app.show_help = true;
                    app.help_scroll = 0;
                }
                Action::ViewerPageDown => viewer.scroll_down(content_height.max(1), content_height),
                Action::ViewerScrollLeft(n) => viewer.scroll_left(n),
                Action::ViewerScrollRight(n) => viewer.scroll_right(n),
                Action::ViewerHome => {
                    viewer.scroll_y = 0;
                    viewer.scroll_x = 0;
                }
                Action::ViewerEnd => {
                    viewer.scroll_y = viewer.max_scroll_y(content_height);
                    viewer.scroll_x = 0;
                }
                Action::Restore => {
                    let item_clone = viewer.item.clone();
                    match app.store.restore(&item_clone) {
                        Ok(()) => {
                            app.status_msg = format!("✅ Dialogue {} restored!", item_clone.id);
                            app.close_viewer();
                            app.refresh_all();
                        }
                        Err(e) => {
                            app.status_msg = format!("Error restoring {}: {}", item_clone.id, e);
                            app.close_viewer();
                        }
                    }
                }
                Action::ViewerJumpUser => viewer.jump_next_user(content_height),
                Action::ViewerJumpAssistant => viewer.jump_next_assistant(content_height),
                Action::ViewerSearchStart => {
                    viewer.is_searching = true;
                    viewer.search_input.clear();
                }
                Action::ViewerFindNext => viewer.find_next(content_height),
                Action::ViewerFindPrev => viewer.find_prev(content_height),
                Action::ToggleToolDetails => viewer.toggle_tool_details(),
                Action::Export => {
                    viewer.export_mode_prompt = true;
                    viewer.export_input = None;
                    viewer.export_error = None;
                }
                Action::ViewerDelete => {
                    let item = viewer.item.clone();
                    let short_id: String = item.id.chars().take(8).collect();
                    app.close_viewer();
                    if item.is_in_trash {
                        app.confirm = Some(crate::tui::app::ConfirmDialog {
                            message: format!(
                                "⛔ PERMANENTLY DELETE dialogue {} from trash? [y/N]",
                                short_id
                            ),
                            is_destructive: true,
                            action: crate::tui::app::ConfirmAction::DeletePermanentSingle(item),
                        });
                    } else {
                        app.confirm = Some(crate::tui::app::ConfirmDialog {
                            message: format!("⚠️ Move dialogue {} to trash? [y/N]", short_id),
                            is_destructive: false,
                            action: crate::tui::app::ConfirmAction::DeleteSingle(item),
                        });
                    }
                }
                Action::ResumeSession => {
                    let item = viewer.item.clone();
                    if item.is_in_trash {
                        app.status_msg =
                            "Cannot resume dialogue in trash. Restore it first.".to_string();
                    } else {
                        app.resume_target = Some(item);
                    }
                }
                Action::CloseViewer => app.close_viewer(),
                _ => {}
            }
        }
        return;
    }

    if app.is_searching {
        if let Some(action) = map_search_input_key(key) {
            match action {
                Action::SearchCancel => {
                    app.is_searching = false;
                    app.search_input.clear();
                }
                Action::SearchSubmit => {
                    app.search_query = app.search_input.clone();
                    app.is_searching = false;
                    app.selected_idx = 0;
                    app.status_msg = if app.search_query.is_empty() {
                        "Search cleared.".to_string()
                    } else {
                        format!("Search: \"{}\"", app.search_query)
                    };
                }
                Action::SearchBackspace => {
                    app.search_input.pop();
                }
                Action::SearchChar(c) => {
                    app.search_input.push(c);
                }
                _ => {}
            }
        }
        return;
    }

    let items_len = app.filtered_items().len();

    if let Some(action) = map_main_key(key) {
        match action {
            Action::MoveUp if app.selected_idx > 0 => {
                app.selected_idx -= 1;
            }
            Action::MoveDown if items_len > 0 && app.selected_idx + 1 < items_len => {
                app.selected_idx += 1;
            }
            Action::PageUp => {
                app.selected_idx = app.selected_idx.saturating_sub(app.list_page_size);
            }
            Action::PageDown if items_len > 0 => {
                app.selected_idx = app
                    .selected_idx
                    .saturating_add(app.list_page_size)
                    .min(items_len - 1);
            }
            Action::Home => {
                app.selected_idx = 0;
            }
            Action::End if items_len > 0 => {
                app.selected_idx = items_len - 1;
            }
            Action::ToggleMark => {
                app.toggle_mark_selected();
            }
            Action::ToggleMarkAll => {
                app.toggle_mark_all();
            }
            Action::OpenViewer => {
                let items = app.filtered_items();
                if !items.is_empty() && app.selected_idx < items.len() {
                    let item = items[app.selected_idx].clone();
                    app.open_viewer(item, term_width);
                }
            }
            Action::ResumeSession => {
                let items = app.filtered_items();
                if !items.is_empty() && app.selected_idx < items.len() {
                    let item = items[app.selected_idx].clone();
                    if item.is_in_trash {
                        app.status_msg =
                            "Cannot resume dialogue in trash. Restore it first.".to_string();
                    } else {
                        app.resume_target = Some(item);
                    }
                }
            }
            Action::Restore => {
                app.restore_selected();
            }
            Action::Delete => {
                app.prompt_delete_selected();
            }
            Action::BatchDelete => {
                app.prompt_batch_delete();
            }
            Action::CleanOrEmpty => {
                app.prompt_clean_or_empty();
            }
            Action::SearchStart => {
                app.is_searching = true;
                app.search_input = app.search_query.clone();
            }
            Action::ClearSearch if !app.search_query.is_empty() => {
                app.search_query.clear();
                app.selected_idx = 0;
                app.status_msg = "Search filter reset.".to_string();
            }
            Action::ToggleTrash => {
                app.filter_mode = if app.is_trash_view() {
                    crate::tui::app::FilterMode::All
                } else {
                    crate::tui::app::FilterMode::Trash
                };
                app.selected_idx = 0;
                app.status_msg = format!("Mode: [{}]", app.filter_mode.as_str());
            }
            Action::CycleFilter => {
                app.filter_mode = app.filter_mode.next();
                app.selected_idx = 0;
                app.status_msg = format!("Mode: [{}]", app.filter_mode.as_str());
            }
            Action::CycleSort => {
                app.sort_mode = app.sort_mode.next();
                app.status_msg = format!("Sort: [{}]", app.sort_mode.as_str());
            }
            Action::CycleProvider => {
                app.cycle_provider();
            }
            Action::TransferStart => {
                app.prompt_transfer();
            }
            Action::Export => {
                app.export_selected();
            }
            Action::Refresh => {
                app.refresh_all();
                app.status_msg = "All agent dialogues refreshed from disk.".to_string();
            }
            Action::Help => {
                app.show_help = true;
                app.help_scroll = 0;
            }
            Action::Quit => {
                app.running = false;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::AgentKind;
    use crate::models::DialogueItem;
    use crate::tui::app::{ViewerState, test_app};
    use crossterm::event::{KeyCode, KeyModifiers};
    use ratatui::backend::TestBackend;
    use ratatui::text::Line;

    fn viewer_app() -> App {
        let mut app = test_app(std::path::Path::new("unused-test-path"));
        let item = DialogueItem::new_external(
            "test".into(),
            AgentKind::Universal,
            "test".into(),
            None,
            1,
            1,
            0,
            None,
        );
        let mut viewer = ViewerState::new(item, Vec::new(), 80);
        viewer.rendered_lines = (0..59)
            .map(|idx| Line::from(format!("line {idx}")))
            .collect();
        viewer.rendered_lines.push(Line::from("last line"));
        viewer.user_jump_lines = vec![59];
        viewer.assistant_jump_lines = vec![59];
        app.viewer = Some(viewer);
        app
    }

    fn press(app: &mut App, code: KeyCode) {
        handle_key_event(app, KeyEvent::new(code, KeyModifiers::NONE), 80);
    }

    fn search(app: &mut App, query: &str) {
        press(app, KeyCode::Char('/'));
        for ch in query.chars() {
            press(app, KeyCode::Char(ch));
        }
        press(app, KeyCode::Enter);
    }

    #[test]
    fn header_agent_hint_matches_the_dispatched_key() {
        let mut app = test_app(std::path::Path::new("unused-test-path"));
        let mut terminal = Terminal::new(TestBackend::new(120, 24)).unwrap();
        for agent in ["ALL", "AGY", "CLAUDE"] {
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            let header = (0..120)
                .map(|x| terminal.backend().buffer()[(x, 1)].symbol())
                .collect::<String>();
            assert!(
                header.contains(&format!("Agent: [{agent}] (a)")),
                "{header}"
            );
            assert!(!header.contains("(P)"));
            press(&mut app, KeyCode::Char('a'));
        }
    }

    #[test]
    fn agent_and_mark_all_keys_are_distinct_and_marks_stay_in_visible_scope() {
        let mut app = viewer_app();
        let mut first = app.viewer.take().unwrap().item;
        first.agent = AgentKind::Antigravity;
        let mut second = first.clone();
        second.agent = AgentKind::Claude;
        app.store.items.push(first);
        app.external_items.push(second);

        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.provider_filter, Some(AgentKind::Antigravity));
        assert!(!app.store.items[0].is_marked);
        assert!(!app.external_items[0].is_marked);
        let shift_a = KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT);
        handle_key_event(&mut app, shift_a, 80);
        assert_eq!(app.provider_filter, Some(AgentKind::Antigravity));
        assert!(app.store.items[0].is_marked);
        assert!(!app.external_items[0].is_marked);

        press(&mut app, KeyCode::Char('a'));
        assert_eq!(app.provider_filter, Some(AgentKind::Claude));
        assert!(app.store.items[0].is_marked);
        assert!(!app.external_items[0].is_marked);
        handle_key_event(&mut app, shift_a, 80);
        assert!(app.external_items[0].is_marked);
        handle_key_event(&mut app, shift_a, 80);
        assert!(!app.external_items[0].is_marked);
        assert!(app.store.items[0].is_marked);
        for key in ['p', 'P'] {
            press(&mut app, KeyCode::Char(key));
        }
        assert_eq!(app.provider_filter, Some(AgentKind::Claude));
        assert!(app.store.items[0].is_marked);
        assert!(!app.external_items[0].is_marked);

        press(&mut app, KeyCode::Char('?'));
        let mut terminal = Terminal::new(TestBackend::new(80, 30)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        let screen = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(screen.contains("a: agent"));
        assert!(screen.contains("A: mark all"));
        assert!(!screen.contains("p/P: agent"));
    }

    #[test]
    fn list_help_hint_survives_long_status_in_narrow_terminal() {
        let mut app = test_app(std::path::Path::new("unused-test-path"));
        app.status_msg = "long status ".repeat(30);
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        let footer = (0..40)
            .map(|x| terminal.backend().buffer()[(x, 7)].symbol())
            .collect::<String>();
        assert!(footer.ends_with(" [?] Help"), "{footer}");
    }

    #[test]
    fn escape_clears_list_search_but_never_quits() {
        let mut app = test_app(std::path::Path::new("unused-test-path"));
        app.search_query = "query".into();
        press(&mut app, KeyCode::Esc);
        assert!(app.search_query.is_empty());
        press(&mut app, KeyCode::Esc);
        assert!(app.running);
        press(&mut app, KeyCode::Char('q'));
        assert!(!app.running);
    }

    #[test]
    fn ctrl_f_searches_list_and_does_not_erase_in_progress_input() {
        let ctrl_f = KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL);
        for in_viewer in [false, true] {
            let mut app = viewer_app();
            if !in_viewer {
                app.viewer = None;
            }
            handle_key_event(&mut app, ctrl_f, 80);
            for ch in "D?quCfaA".chars() {
                press(&mut app, KeyCode::Char(ch));
            }
            handle_key_event(&mut app, ctrl_f, 80);
            if let Some(viewer) = &app.viewer {
                assert!(viewer.is_searching);
                assert_eq!(viewer.search_input, "D?quCfaA");
            } else {
                assert!(app.is_searching);
                assert_eq!(app.search_input, "D?quCfaA");
            }
            assert!(app.running);
            assert!(!app.show_help);
            assert!(app.confirm.is_none());
        }
    }

    #[test]
    fn help_is_scrollable_at_minimum_size_and_blocks_background_keys() {
        for in_viewer in [false, true] {
            let mut app = viewer_app();
            if !in_viewer {
                app.viewer = None;
            }
            let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
            press(&mut app, KeyCode::Char('?'));
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            let screen = |terminal: &Terminal<TestBackend>| {
                terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
            };
            assert!(screen(&terminal).contains("Keyboard help"));
            assert!(screen(&terminal).contains("Esc/?/q: close"));
            for key in ['d', 'D', 'C', 'u', 'U', 'o'] {
                press(&mut app, KeyCode::Char(key));
            }
            handle_key_event(
                &mut app,
                KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL),
                40,
            );
            handle_key_event(
                &mut app,
                KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL),
                40,
            );
            assert!(app.show_help);
            assert!(app.confirm.is_none());
            assert!(app.resume_target.is_none());
            assert!(!app.is_searching);
            if let Some(viewer) = &app.viewer {
                assert!(!viewer.is_searching);
                assert_eq!(viewer.scroll_y, 0);
            }
            press(&mut app, KeyCode::Char('G'));
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            assert!(screen(&terminal).contains("Ctrl+C: quit from any screen"));
            assert!(app.help_scroll > 0);
            press(&mut app, KeyCode::Char('g'));
            assert_eq!(app.help_scroll, 0);
            press(&mut app, KeyCode::Esc);
            assert!(!app.show_help);
            assert!(app.running);
            assert_eq!(app.viewer.is_some(), in_viewer);
        }
    }

    #[test]
    fn list_pages_follow_viewport_and_letters_do_not_open_mutation_dialogs() {
        let mut app = viewer_app();
        let item = app.viewer.take().unwrap().item;
        app.external_items = (0..100)
            .map(|idx| {
                let mut item = item.clone();
                item.id = format!("item-{idx}");
                item.is_marked = true;
                item
            })
            .collect();
        for height in [8, 24, 40] {
            let mut terminal = Terminal::new(TestBackend::new(80, height)).unwrap();
            app.selected_idx = 0;
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            let page_size = usize::from(height - 4);
            press(&mut app, KeyCode::Char('f'));
            assert_eq!(app.selected_idx, page_size);
            press(&mut app, KeyCode::Char('b'));
            assert_eq!(app.selected_idx, 0);
            assert!(app.confirm.is_none());
            press(&mut app, KeyCode::PageDown);
            assert_eq!(app.selected_idx, page_size);
            press(&mut app, KeyCode::End);
            press(&mut app, KeyCode::Char('f'));
            assert_eq!(app.selected_idx, 99);
        }
        press(&mut app, KeyCode::Char('d'));
        assert!(matches!(
            app.confirm.take().unwrap().action,
            crate::tui::app::ConfirmAction::DeleteSingle(_)
        ));
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT),
            80,
        );
        let crate::tui::app::ConfirmAction::DeleteBatch(items) = app.confirm.take().unwrap().action
        else {
            panic!("expected batch");
        };
        assert_eq!(items.len(), 100);
    }

    #[test]
    fn enter_cancels_deletion_and_popup_explains_safe_default() {
        let mut app = viewer_app();
        press(&mut app, KeyCode::Char('d'));
        assert!(app.confirm.is_some());
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        let text = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>();
        assert!(text.contains("[y/Y] Yes"));
        assert!(text.contains("[Enter/n/Esc] No"));
        press(&mut app, KeyCode::Enter);
        assert!(app.confirm.is_none());
        assert_eq!(app.status_msg, "Action cancelled.");
        assert!(app.running);
    }

    #[test]
    fn viewer_date_and_search_hint_remain_visible_after_scrolling() {
        for width in [40, 80, 120] {
            let mut app = viewer_app();
            let viewer = app.viewer.as_mut().unwrap();
            viewer.item.created_at = Some("2024-01-02T03:04:05Z".into());
            viewer.rendered_width = usize::from(width);
            let mut terminal = Terminal::new(TestBackend::new(width, 12)).unwrap();
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            press(&mut app, KeyCode::End);
            press(&mut app, KeyCode::Right);
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            let row = |y| {
                (0..width)
                    .map(|x| terminal.backend().buffer()[(x, y)].symbol())
                    .collect::<String>()
            };
            assert!(row(0).contains("Date: 2024-01-02 03:04"), "{}", row(0));
            assert!(row(11).contains("[/] Search"), "{}", row(11));
            assert!(row(11).contains("n/N"));
            assert!(row(11).contains("[G] Last"));
        }
    }

    #[test]
    fn viewer_search_cycles_occurrences_even_on_same_line_and_last_page() {
        let mut app = viewer_app();
        let viewer = app.viewer.as_mut().unwrap();
        viewer.content_height = 22;
        viewer.rendered_lines[58] = Line::from("needle then NEEDLE");
        viewer.rendered_lines[59] = Line::from("needle");
        search(&mut app, "Needle");
        for expected in ["1/3 | ", "2/3 | ", "3/3 | ", "1/3 | "] {
            let viewer = app.viewer.as_ref().unwrap();
            assert_eq!(viewer.search_status(), expected);
            assert_eq!(viewer.scroll_y, 38);
            press(&mut app, KeyCode::Char('n'));
        }
        press(&mut app, KeyCode::Char('N'));
        assert_eq!(app.viewer.as_ref().unwrap().search_status(), "1/3 | ");
        press(&mut app, KeyCode::Char('N'));
        assert_eq!(app.viewer.as_ref().unwrap().search_status(), "3/3 | ");
    }

    #[test]
    fn viewer_search_includes_current_line_and_reveals_horizontal_match() {
        let mut app = viewer_app();
        let viewer = app.viewer.as_mut().unwrap();
        viewer.rendered_lines[0] = Line::from(format!("{}Москва", "界".repeat(50)));
        search(&mut app, "МОСКВА");
        let viewer = app.viewer.as_ref().unwrap();
        assert_eq!(viewer.scroll_y, 0);
        assert_eq!(
            viewer.scroll_x, 100,
            "horizontal offsets use terminal cells, not bytes"
        );
        assert_eq!(viewer.search_status(), "1/1 | ");
    }

    #[test]
    fn viewer_search_cancel_clear_and_no_results_do_not_close_chat() {
        let mut app = viewer_app();
        search(&mut app, "last");
        let position = app.viewer.as_ref().unwrap().scroll_y;
        press(&mut app, KeyCode::Char('/'));
        press(&mut app, KeyCode::Char('x'));
        press(&mut app, KeyCode::Esc);
        assert_eq!(app.viewer.as_ref().unwrap().search_kw, "last");
        search(&mut app, "not present");
        assert_eq!(
            app.viewer.as_ref().unwrap().search_status(),
            "No matches | "
        );
        assert_eq!(app.viewer.as_ref().unwrap().scroll_y, position);
        press(&mut app, KeyCode::Char('n'));
        press(&mut app, KeyCode::Char('N'));
        search(&mut app, "");
        assert_eq!(app.viewer.as_ref().unwrap().search_status(), "");
        assert!(app.viewer.as_ref().unwrap().search_kw.is_empty());
    }

    #[test]
    fn control_f_starts_search_in_open_chat() {
        let mut app = viewer_app();
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL),
            80,
        );
        assert!(app.viewer.as_ref().unwrap().is_searching);
        assert!(app.running);
    }

    #[test]
    fn message_dates_and_tool_outputs_are_visible_and_searchable() {
        use crate::models::{DialogueStep, ToolCall};
        let mut app = viewer_app();
        let item = app.viewer.take().unwrap().item;
        let steps = vec![DialogueStep {
            role: "assistant".into(),
            time: "03:04".into(),
            timestamp: Some("2024-01-02T03:04:05Z".into()),
            content: "Result".into(),
            tool_calls: vec![ToolCall {
                name: "read_file".into(),
                args: "{}".into(),
                result: Some("Искомый результат".into()),
            }],
        }];
        app.viewer = Some(ViewerState::new(item, steps, 80));
        app.viewer.as_mut().unwrap().toggle_tool_details();
        assert_eq!(
            app.viewer.as_ref().unwrap().date_label(),
            "2024-01-02 03:04"
        );
        assert!(
            app.viewer
                .as_ref()
                .unwrap()
                .rendered_lines
                .iter()
                .any(|line| crate::tui::app::line_to_string(line).contains("[2024-01-02 03:04:05]"))
        );
        search(&mut app, "ИСКОМЫЙ");
        assert_eq!(app.viewer.as_ref().unwrap().search_status(), "1/1 | ");
        app.viewer.as_mut().unwrap().set_viewport(40, 8);
        assert_eq!(app.viewer.as_ref().unwrap().search_status(), "1/1 | ");
        press(&mut app, KeyCode::Char('n'));
        assert_eq!(app.viewer.as_ref().unwrap().search_status(), "1/1 | ");
    }

    #[test]
    fn missing_chat_date_is_explicitly_unknown() {
        assert_eq!(viewer_app().viewer.unwrap().date_label(), "unknown");
    }

    #[test]
    fn export_date_dialog_validates_without_closing_chat_and_can_be_cancelled() {
        let mut app = viewer_app();
        press(&mut app, KeyCode::Char('e'));
        assert!(app.viewer.as_ref().unwrap().export_mode_prompt);
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(screen.contains("Full export"));
        assert!(screen.contains("Compact export"));
        press(&mut app, KeyCode::Char('f'));
        assert_eq!(
            app.viewer.as_ref().unwrap().export_input.as_deref(),
            Some("")
        );
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(screen.contains("Export dialogue"));
        assert!(screen.contains("YYYY-MM-DD..YYYY-MM-DD"));
        for ch in "2026-09-15..2026-09-14".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        press(&mut app, KeyCode::Enter);
        assert!(
            app.viewer
                .as_ref()
                .unwrap()
                .export_error
                .as_ref()
                .unwrap()
                .contains("Start date")
        );
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('f'), KeyModifiers::CONTROL),
            80,
        );
        assert!(!app.viewer.as_ref().unwrap().is_searching);
        press(&mut app, KeyCode::Esc);
        assert!(app.viewer.as_ref().unwrap().export_input.is_none());
        assert!(app.viewer.as_ref().unwrap().export_error.is_none());
        assert!(app.running);
    }

    #[test]
    fn export_mode_prompt_selects_compact_or_cancels() {
        let mut app = viewer_app();
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Char('c'));

        let viewer = app.viewer.as_ref().unwrap();
        assert!(!viewer.export_mode_prompt);
        assert_eq!(
            viewer.export_tool_mode,
            crate::models::ToolExportMode::Compact
        );
        assert_eq!(viewer.export_input.as_deref(), Some(""));

        press(&mut app, KeyCode::Esc);
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Esc);
        assert!(!app.viewer.as_ref().unwrap().export_mode_prompt);
        assert!(app.viewer.as_ref().unwrap().export_input.is_none());
    }

    #[test]
    fn export_preview_counts_selected_and_undated_messages() {
        let mut app = viewer_app();
        app.viewer.as_mut().unwrap().steps = [
            Some("2026-09-14T00:00:00Z"),
            Some("2026-09-14T23:59:59Z"),
            Some("2026-09-15T00:00:00Z"),
            None,
        ]
        .into_iter()
        .map(|date| crate::models::DialogueStep {
            role: "user".into(),
            content: "message".into(),
            time: String::new(),
            timestamp: date.map(str::to_string),
            tool_calls: Vec::new(),
        })
        .collect();
        press(&mut app, KeyCode::Char('e'));
        press(&mut app, KeyCode::Char('f'));
        for ch in "2026-09-14".chars() {
            press(&mut app, KeyCode::Char(ch));
        }
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(screen.contains("Selected: 2 | Undated: 1"));
    }

    #[test]
    fn shift_g_and_end_shortcuts_reveal_last_line_without_horizontal_offset() {
        for key in [
            KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT),
            KeyEvent::new(KeyCode::End, KeyModifiers::NONE),
            KeyEvent::new(KeyCode::End, KeyModifiers::CONTROL),
        ] {
            let mut app = viewer_app();
            let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            app.viewer.as_mut().unwrap().scroll_x = 100;
            handle_key_event(&mut app, key, 80);
            let viewer = app.viewer.as_ref().unwrap();
            assert_eq!(viewer.scroll_y, viewer.max_scroll_y(viewer.content_height));
            assert_eq!(viewer.scroll_x, 0);
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            let last_row: String = (0..80)
                .map(|x| terminal.backend().buffer()[(x, 10)].symbol())
                .collect();
            assert!(last_row.contains("last line"));
        }
    }

    #[test]
    fn viewer_keys_use_rendered_viewport_and_reach_last_line() {
        for height in [24, 40] {
            let mut app = viewer_app();
            let mut terminal = Terminal::new(TestBackend::new(80, height)).unwrap();
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            let content_height = usize::from(height) - 2;
            let max_scroll = 60 - content_height;
            assert_eq!(app.viewer.as_ref().unwrap().content_height, content_height);

            press(&mut app, KeyCode::End);
            assert_eq!(app.viewer.as_ref().unwrap().scroll_y, max_scroll);
            terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
            assert_eq!(terminal.backend().buffer()[(0, height - 2)].symbol(), "l");

            press(&mut app, KeyCode::Home);
            for _ in 0..60 {
                press(&mut app, KeyCode::Down);
            }
            assert_eq!(app.viewer.as_ref().unwrap().scroll_y, max_scroll);

            press(&mut app, KeyCode::Home);
            press(&mut app, KeyCode::PageDown);
            assert_eq!(
                app.viewer.as_ref().unwrap().scroll_y,
                content_height.min(max_scroll)
            );
            press(&mut app, KeyCode::PageUp);
            assert_eq!(app.viewer.as_ref().unwrap().scroll_y, 0);

            for code in [KeyCode::Char('u'), KeyCode::Char('m')] {
                press(&mut app, KeyCode::Home);
                press(&mut app, code);
                assert_eq!(app.viewer.as_ref().unwrap().scroll_y, max_scroll);
            }
            press(&mut app, KeyCode::Home);
            press(&mut app, KeyCode::Char('/'));
            app.viewer.as_mut().unwrap().search_input = "last".into();
            press(&mut app, KeyCode::Enter);
            assert_eq!(app.viewer.as_ref().unwrap().scroll_y, max_scroll);
            for code in [KeyCode::Char('n'), KeyCode::Char('N')] {
                press(&mut app, KeyCode::Home);
                press(&mut app, code);
                assert_eq!(app.viewer.as_ref().unwrap().scroll_y, max_scroll);
            }
        }
    }

    #[test]
    fn growing_viewport_clamps_existing_scroll_position() {
        let mut app = viewer_app();
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        press(&mut app, KeyCode::End);
        assert_eq!(app.viewer.as_ref().unwrap().scroll_y, 38);

        let mut terminal = Terminal::new(TestBackend::new(80, 40)).unwrap();
        terminal.draw(|frame| draw_app(frame, &mut app)).unwrap();
        assert_eq!(app.viewer.as_ref().unwrap().scroll_y, 22);
        assert_eq!(terminal.backend().buffer()[(0, 38)].symbol(), "l");
    }

    #[test]
    fn control_c_exits_without_opening_cleanup_confirmation() {
        let fixture = crate::test_support::TestDir::new("review-interrupt");
        let mut app = test_app(fixture.path());
        let mut empty = DialogueItem::new_external(
            "empty".into(),
            AgentKind::Universal,
            "Empty".into(),
            None,
            0,
            0,
            0,
            None,
        );
        empty.is_empty = true;
        app.external_items.push(empty);
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            80,
        );
        assert!(
            app.confirm.is_none(),
            "Ctrl+C must not dispatch the unmodified cleanup key"
        );
        assert!(!app.running);
    }

    #[test]
    fn control_c_cancels_pending_confirmation_before_exiting() {
        let mut app = viewer_app();
        app.confirm = Some(crate::tui::app::ConfirmDialog {
            message: "Delete?".into(),
            is_destructive: true,
            action: crate::tui::app::ConfirmAction::EmptyTrash(Vec::new()),
        });
        handle_key_event(
            &mut app,
            KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
            80,
        );
        assert!(!app.running);
        assert!(app.confirm.is_none());
    }

    #[test]
    fn modified_confirmation_keys_do_not_execute_destructive_actions() {
        let mut app = viewer_app();
        app.confirm = Some(crate::tui::app::ConfirmDialog {
            message: "Delete?".into(),
            is_destructive: true,
            action: crate::tui::app::ConfirmAction::EmptyTrash(Vec::new()),
        });
        for modifiers in [
            KeyModifiers::CONTROL,
            KeyModifiers::ALT,
            KeyModifiers::SUPER,
        ] {
            handle_key_event(&mut app, KeyEvent::new(KeyCode::Char('y'), modifiers), 80);
            assert!(app.confirm.is_some());
            assert!(app.running);
        }
    }
}
