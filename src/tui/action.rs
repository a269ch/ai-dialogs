use crossterm::event::{KeyCode, KeyEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    ConfirmYes,
    ConfirmNo,
    CloseHelp,
    SearchChar(char),
    SearchBackspace,
    SearchSubmit,
    SearchCancel,
    ViewerSearchChar(char),
    ViewerSearchBackspace,
    ViewerSearchSubmit,
    ViewerSearchCancel,
    ViewerScrollUp(usize),
    ViewerScrollDown(usize),
    ViewerPageUp,
    ViewerPageDown,
    ViewerScrollLeft(usize),
    ViewerScrollRight(usize),
    ViewerHome,
    ViewerEnd,
    ViewerJumpUser,
    ViewerJumpAssistant,
    ViewerSearchStart,
    ViewerFindNext,
    ViewerFindPrev,
    ToggleToolDetails,
    ViewerDelete,
    CloseViewer,
    MoveUp,
    MoveDown,
    PageUp,
    PageDown,
    Home,
    End,
    ToggleMark,
    ToggleMarkAll,
    OpenViewer,
    ResumeSession,
    Restore,
    Delete,
    BatchDelete,
    CleanOrEmpty,
    SearchStart,
    ClearSearch,
    ToggleTrash,
    CycleFilter,
    CycleSort,
    CycleProvider,
    TransferStart,
    TransferNextTarget,
    TransferPrevTarget,
    TransferConfirm,
    TransferCancel,
    Export,
    Refresh,
    Help,
    Quit,
}

pub fn map_confirm_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Char('y' | 'Y') => Some(Action::ConfirmYes),
        KeyCode::Char('n' | 'N' | 'q' | 'Q') | KeyCode::Esc | KeyCode::Enter => {
            Some(Action::ConfirmNo)
        }
        _ => None,
    }
}

pub fn map_transfer_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(Action::TransferPrevTarget),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::TransferNextTarget),
        KeyCode::Enter | KeyCode::Char('y' | 'Y') => Some(Action::TransferConfirm),
        KeyCode::Esc | KeyCode::Char('n' | 'N' | 'q' | 'Q') => Some(Action::TransferCancel),
        _ => None,
    }
}

pub fn map_viewer_search_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Esc => Some(Action::ViewerSearchCancel),
        KeyCode::Enter => Some(Action::ViewerSearchSubmit),
        KeyCode::Backspace => Some(Action::ViewerSearchBackspace),
        KeyCode::Char(c) => Some(Action::ViewerSearchChar(c)),
        _ => None,
    }
}

pub fn map_viewer_key(key: KeyEvent, is_trash: bool) -> Option<Action> {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(Action::ViewerScrollUp(1)),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::ViewerScrollDown(1)),
        KeyCode::Left | KeyCode::Char('h') => Some(Action::ViewerScrollLeft(4)),
        KeyCode::Right | KeyCode::Char('l') => Some(Action::ViewerScrollRight(4)),
        KeyCode::PageUp | KeyCode::Char('b') => Some(Action::ViewerPageUp),
        KeyCode::PageDown | KeyCode::Char('f' | ' ') => Some(Action::ViewerPageDown),
        KeyCode::Home | KeyCode::Char('g') => Some(Action::ViewerHome),
        KeyCode::End | KeyCode::Char('G') => Some(Action::ViewerEnd),
        KeyCode::Char('0') => Some(Action::ViewerScrollLeft(usize::MAX)),
        KeyCode::Char('U') if is_trash => Some(Action::Restore),
        KeyCode::Char('u') => Some(Action::ViewerJumpUser),
        KeyCode::Char('m' | 'M' | 'a' | 'A') => Some(Action::ViewerJumpAssistant),
        KeyCode::Char('/') => Some(Action::ViewerSearchStart),
        KeyCode::Char('n') => Some(Action::ViewerFindNext),
        KeyCode::Char('N') => Some(Action::ViewerFindPrev),
        KeyCode::Char('t' | 'T') => Some(Action::ToggleToolDetails),
        KeyCode::Char('e' | 'E') => Some(Action::Export),
        KeyCode::Char('d' | 'x' | 'X') => Some(Action::ViewerDelete),
        KeyCode::Char('?') | KeyCode::F(1) => Some(Action::Help),
        KeyCode::Char('o' | 'O') => Some(Action::ResumeSession),
        KeyCode::Char('q' | 'Q') | KeyCode::Esc => Some(Action::CloseViewer),
        _ => None,
    }
}

pub fn map_search_input_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Esc => Some(Action::SearchCancel),
        KeyCode::Enter => Some(Action::SearchSubmit),
        KeyCode::Backspace => Some(Action::SearchBackspace),
        KeyCode::Char(c) => Some(Action::SearchChar(c)),
        _ => None,
    }
}

pub fn map_main_key(key: KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
        KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
        KeyCode::PageUp | KeyCode::Char('b') => Some(Action::PageUp),
        KeyCode::PageDown | KeyCode::Char('f') => Some(Action::PageDown),
        KeyCode::Home | KeyCode::Char('g') => Some(Action::Home),
        KeyCode::End | KeyCode::Char('G') => Some(Action::End),
        KeyCode::Char(' ') => Some(Action::ToggleMark),
        KeyCode::Char('A') => Some(Action::ToggleMarkAll),
        KeyCode::Enter | KeyCode::Char('v' | 'V') => Some(Action::OpenViewer),
        KeyCode::Char('u' | 'U') => Some(Action::Restore),
        KeyCode::Char('d' | 'x' | 'X') => Some(Action::Delete),
        KeyCode::Char('D') => Some(Action::BatchDelete),
        KeyCode::Char('C') => Some(Action::CleanOrEmpty),
        KeyCode::Char('/') => Some(Action::SearchStart),
        KeyCode::Char('s' | 'S') => Some(Action::CycleSort),
        KeyCode::Esc => Some(Action::ClearSearch),
        KeyCode::Char('t' | 'T') => Some(Action::ToggleTrash),
        KeyCode::Tab => Some(Action::CycleFilter),
        KeyCode::Char('o' | 'O') => Some(Action::ResumeSession),
        KeyCode::Char('a') => Some(Action::CycleProvider),
        KeyCode::Char('m' | 'M') => Some(Action::TransferStart),
        KeyCode::Char('e' | 'E') => Some(Action::Export),
        KeyCode::Char('R') | KeyCode::F(5) => Some(Action::Refresh),
        KeyCode::Char('h' | 'H' | '?') | KeyCode::F(1) => Some(Action::Help),
        KeyCode::Char('q' | 'Q') => Some(Action::Quit),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEventKind, KeyEventState, KeyModifiers};

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        }
    }

    #[test]
    fn navigation_and_destructive_shortcuts_are_distinct() {
        for (key, list, viewer) in [
            ('b', Action::PageUp, Action::ViewerPageUp),
            ('f', Action::PageDown, Action::ViewerPageDown),
            ('g', Action::Home, Action::ViewerHome),
            ('G', Action::End, Action::ViewerEnd),
            ('d', Action::Delete, Action::ViewerDelete),
        ] {
            assert_eq!(map_main_key(press(KeyCode::Char(key))), Some(list));
            for trash in [false, true] {
                assert_eq!(
                    map_viewer_key(press(KeyCode::Char(key)), trash),
                    Some(viewer)
                );
            }
        }
        assert_eq!(
            map_main_key(press(KeyCode::Char('D'))),
            Some(Action::BatchDelete)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('C'))),
            Some(Action::CleanOrEmpty)
        );
        for key in ['B', 'c', 'F'] {
            assert_eq!(map_main_key(press(KeyCode::Char(key))), None);
        }
        assert_eq!(map_main_key(press(KeyCode::Tab)), Some(Action::CycleFilter));
        for trash in [false, true] {
            assert_eq!(map_viewer_key(press(KeyCode::Char('D')), trash), None);
            assert_eq!(
                map_viewer_key(press(KeyCode::Char('u')), trash),
                Some(Action::ViewerJumpUser)
            );
            assert_eq!(
                map_viewer_key(press(KeyCode::Char('U')), trash),
                trash.then_some(Action::Restore)
            );
            for key in [KeyCode::Char('?'), KeyCode::F(1)] {
                assert_eq!(map_viewer_key(press(key), trash), Some(Action::Help));
                assert_eq!(map_main_key(press(key)), Some(Action::Help));
            }
        }
    }

    #[test]
    fn test_navigation() {
        assert_eq!(
            map_main_key(press(KeyCode::Char('k'))),
            Some(Action::MoveUp)
        );
        assert_eq!(map_main_key(press(KeyCode::Up)), Some(Action::MoveUp));
        assert_eq!(
            map_main_key(press(KeyCode::Char('j'))),
            Some(Action::MoveDown)
        );
        assert_eq!(map_main_key(press(KeyCode::Down)), Some(Action::MoveDown));
    }

    #[test]
    fn test_confirm_keys() {
        assert_eq!(
            map_confirm_key(press(KeyCode::Char('y'))),
            Some(Action::ConfirmYes)
        );
        assert_eq!(
            map_confirm_key(press(KeyCode::Enter)),
            Some(Action::ConfirmNo)
        );
        assert_eq!(
            map_confirm_key(press(KeyCode::Char('n'))),
            Some(Action::ConfirmNo)
        );
        assert_eq!(
            map_confirm_key(press(KeyCode::Esc)),
            Some(Action::ConfirmNo)
        );
    }

    #[test]
    fn test_transfer_keys() {
        assert_eq!(
            map_transfer_key(press(KeyCode::Up)),
            Some(Action::TransferPrevTarget)
        );
        assert_eq!(
            map_transfer_key(press(KeyCode::Char('k'))),
            Some(Action::TransferPrevTarget)
        );
        assert_eq!(
            map_transfer_key(press(KeyCode::Down)),
            Some(Action::TransferNextTarget)
        );
        assert_eq!(
            map_transfer_key(press(KeyCode::Char('j'))),
            Some(Action::TransferNextTarget)
        );
        assert_eq!(
            map_transfer_key(press(KeyCode::Enter)),
            Some(Action::TransferConfirm)
        );
        assert_eq!(
            map_transfer_key(press(KeyCode::Esc)),
            Some(Action::TransferCancel)
        );
    }

    #[test]
    fn test_agent_actions() {
        assert_eq!(
            map_main_key(press(KeyCode::Char('a'))),
            Some(Action::CycleProvider)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('A'))),
            Some(Action::ToggleMarkAll)
        );
        for key in ['p', 'P'] {
            assert_eq!(map_main_key(press(KeyCode::Char(key))), None);
        }
        assert_eq!(
            map_main_key(press(KeyCode::Char('m'))),
            Some(Action::TransferStart)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('M'))),
            Some(Action::TransferStart)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('o'))),
            Some(Action::ResumeSession)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('O'))),
            Some(Action::ResumeSession)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('s'))),
            Some(Action::CycleSort)
        );
        assert_eq!(
            map_main_key(press(KeyCode::Char('S'))),
            Some(Action::CycleSort)
        );
        assert_eq!(
            map_viewer_key(press(KeyCode::Char('o')), false),
            Some(Action::ResumeSession)
        );
    }
}
