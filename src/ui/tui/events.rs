//! Pure keyboard and mouse input handlers for the `sweep` TUI.
//!
//! Kept free of terminal I/O so every interaction (vim/arrows, filtering,
//! presets, tab switching, mouse click/scroll) is unit- and `TestBackend`-testable.

use crate::ui::tui::app::{App, AppPhase, Focus, Tab, TuiExit};
use crate::ui::tui::modals::{self, ModalDecision};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

/// Result of handling one input event (signals lazy-loading hooks to the shell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventEffect {
    None,
    LoadDiskMap,
    DrillDiskMap,
    UpDiskMap,
    ToggleDiskMode,
    LoadHistory,
    LoadDoctor,
    CancelScan,
}

fn contains(r: Rect, col: u16, row: u16) -> bool {
    col >= r.x && col < r.right() && row >= r.y && row < r.bottom()
}

pub fn handle_key(app: &mut App, key: KeyEvent) -> EventEffect {
    // Ctrl-C always aborts immediately.
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        app.should_exit = Some(TuiExit::Abort);
        return if app.phase == AppPhase::Scanning {
            EventEffect::CancelScan
        } else {
            EventEffect::None
        };
    }

    match app.phase {
        AppPhase::Scanning => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) {
                app.should_exit = Some(TuiExit::Abort);
                return EventEffect::CancelScan;
            }
            EventEffect::None
        }
        AppPhase::Executing => EventEffect::None,
        AppPhase::Victory => {
            app.exec_progress.victory_remaining = 0.0;
            EventEffect::None
        }
        AppPhase::Workspace => handle_workspace_key(app, key),
    }
}

fn handle_workspace_key(app: &mut App, key: KeyEvent) -> EventEffect {
    if let Some(modal) = app.active_modal.as_mut() {
        let decision = modals::handle_modal_key(modal, key);
        match decision {
            ModalDecision::Pending => {}
            ModalDecision::Proceed => {
                app.active_modal = None;
            }
            ModalDecision::Cancel => {
                app.active_modal = None;
                app.modal_queue.clear();
                app.status_hint = Some(
                    if app.palette.unicode {
                        "cancelled · back to selection"
                    } else {
                        "cancelled | back to selection"
                    }
                    .into(),
                );
            }
            ModalDecision::QuitApp => {
                app.active_modal = None;
                app.modal_queue.clear();
                app.should_exit = Some(TuiExit::Abort);
            }
        }
        return EventEffect::None;
    }

    if app.show_help {
        if matches!(
            key.code,
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') | KeyCode::Enter
        ) {
            app.show_help = false;
        }
        return EventEffect::None;
    }

    // Active `/` filter bar captures typing cleanly.
    if app.filter_active && app.tab == Tab::Clean {
        match key.code {
            KeyCode::Esc => {
                app.filter_query.clear();
                app.filter_active = false;
            }
            KeyCode::Enter => {
                app.filter_active = false;
            }
            KeyCode::Backspace => {
                app.filter_query.pop();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                app.filter_query.push(c);
                app.list_scroll = 0;
            }
            KeyCode::Up => app.move_cursor_delta(-1),
            KeyCode::Down => app.move_cursor_delta(1),
            _ => {}
        }
        return EventEffect::None;
    }

    // Global workspace shortcuts.
    if let KeyCode::Char(c) = key.code
        && let Some(tab) = Tab::from_digit(c)
    {
        return switch_tab(app, tab);
    }
    match key.code {
        KeyCode::Char('?') => {
            app.show_help = true;
            return EventEffect::None;
        }
        KeyCode::Esc => {
            if !app.filter_query.is_empty() && app.tab == Tab::Clean {
                app.filter_query.clear();
                app.filter_active = false;
                return EventEffect::None;
            }
            app.should_exit = Some(TuiExit::Abort);
            return EventEffect::None;
        }
        KeyCode::Char('q') => {
            app.should_exit = Some(TuiExit::Abort);
            return EventEffect::None;
        }
        _ => {}
    }

    match app.tab {
        Tab::Clean => handle_clean_key(app, key),
        Tab::DiskMap => handle_disk_key(app, key),
        Tab::History => handle_history_key(app, key),
        Tab::Doctor => EventEffect::None,
    }
}

fn switch_tab(app: &mut App, tab: Tab) -> EventEffect {
    app.tab = tab;
    app.status_hint = None;
    match tab {
        Tab::Clean => EventEffect::None,
        Tab::DiskMap if !app.disk_map.loaded => EventEffect::LoadDiskMap,
        Tab::History if !app.history.loaded => EventEffect::LoadHistory,
        Tab::Doctor if app.doctor.is_none() => EventEffect::LoadDoctor,
        _ => EventEffect::None,
    }
}

fn handle_clean_key(app: &mut App, key: KeyEvent) -> EventEffect {
    match key.code {
        KeyCode::Tab => {
            app.focus = match app.focus {
                Focus::List => Focus::Inspector,
                Focus::Inspector => Focus::List,
            };
        }
        KeyCode::Char('/') => {
            app.focus = Focus::List;
            app.filter_active = true;
        }
        KeyCode::Up | KeyCode::Char('k') => {
            if app.focus == Focus::Inspector {
                app.inspector_scroll = app.inspector_scroll.saturating_sub(1);
            } else {
                app.move_cursor_delta(-1);
            }
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if app.focus == Focus::Inspector {
                app.inspector_scroll = app.inspector_scroll.saturating_add(1);
            } else {
                app.move_cursor_delta(1);
            }
        }
        KeyCode::Char('p') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.move_cursor_delta(-1);
        }
        KeyCode::Char('n') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            app.move_cursor_delta(1);
        }
        KeyCode::PageUp => {
            if app.focus == Focus::Inspector {
                app.inspector_scroll = app.inspector_scroll.saturating_sub(8);
            } else {
                app.move_cursor_delta(-8);
            }
        }
        KeyCode::PageDown => {
            if app.focus == Focus::Inspector {
                app.inspector_scroll = app.inspector_scroll.saturating_add(8);
            } else {
                app.move_cursor_delta(8);
            }
        }
        KeyCode::Home | KeyCode::Char('g') => {
            if app.focus == Focus::Inspector {
                app.inspector_scroll = 0;
            } else {
                app.jump_cursor_edge(false);
            }
        }
        KeyCode::End | KeyCode::Char('G') => {
            if app.focus == Focus::List {
                app.jump_cursor_edge(true);
            }
        }
        KeyCode::Char(' ') => app.toggle_current(),
        KeyCode::Char('a') => {
            app.selection.select_all_safe();
            app.mini_broom.trigger(app.reduce_motion);
            app.sync_selection_totals();
        }
        KeyCode::Char('n') => {
            app.selection.select_none();
            app.mini_broom.trigger(app.reduce_motion);
            app.sync_selection_totals();
        }
        KeyCode::Char('i') => {
            app.selection.invert();
            app.mini_broom.trigger(app.reduce_motion);
            app.sync_selection_totals();
        }
        KeyCode::Char('p') => app.cycle_preset(),
        KeyCode::Enter => {
            app.should_exit = Some(TuiExit::Proceed(app.selection.selected()));
        }
        _ => {}
    }
    EventEffect::None
}

fn handle_disk_key(app: &mut App, key: KeyEvent) -> EventEffect {
    let len = app.disk_map.result.as_ref().map_or(0, |r| r.entries.len());
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => {
            app.disk_map.cursor = app.disk_map.cursor.saturating_sub(1);
            EventEffect::None
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if len > 0 {
                app.disk_map.cursor = (app.disk_map.cursor + 1).min(len - 1);
            }
            EventEffect::None
        }
        KeyCode::Enter => EventEffect::DrillDiskMap,
        KeyCode::Backspace => EventEffect::UpDiskMap,
        KeyCode::Char('f') | KeyCode::Char('d') => EventEffect::ToggleDiskMode,
        _ => EventEffect::None,
    }
}

fn handle_history_key(app: &mut App, key: KeyEvent) -> EventEffect {
    let len = app.history.records.len();
    match key.code {
        KeyCode::Up | KeyCode::Char('k') => {
            app.history.cursor = app.history.cursor.saturating_sub(1);
        }
        KeyCode::Down | KeyCode::Char('j') if len > 0 => {
            app.history.cursor = (app.history.cursor + 1).min(len - 1);
        }
        _ => {}
    }
    EventEffect::None
}

pub fn handle_mouse(app: &mut App, mouse: MouseEvent) -> EventEffect {
    if app.phase != AppPhase::Workspace || app.show_help {
        return EventEffect::None;
    }
    let col = mouse.column;
    let row = mouse.row;
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            // Check tab strip clicks first.
            let tabs = app.hit_map.tabs.clone();
            for (tab, rect) in tabs {
                if contains(rect, col, row) {
                    return switch_tab(app, tab);
                }
            }
            match app.tab {
                Tab::Clean => {
                    let presets = app.hit_map.presets.clone();
                    for (preset, rect) in presets {
                        if contains(rect, col, row) {
                            app.set_preset(preset);
                            return EventEffect::None;
                        }
                    }
                    let rows = app.hit_map.rows.clone();
                    for (idx, rect) in rows {
                        if contains(rect, col, row) {
                            app.focus = Focus::List;
                            app.toggle_row_at(idx);
                            return EventEffect::None;
                        }
                    }
                    if let Some(area) = app.hit_map.inspector_area
                        && contains(area, col, row)
                    {
                        app.focus = Focus::Inspector;
                    } else if let Some(area) = app.hit_map.list_area
                        && contains(area, col, row)
                    {
                        app.focus = Focus::List;
                    }
                }
                Tab::DiskMap => {
                    let rows = app.hit_map.disk_rows.clone();
                    for (idx, rect) in rows {
                        if contains(rect, col, row) {
                            app.disk_map.cursor = idx;
                            return EventEffect::None;
                        }
                    }
                }
                Tab::History => {
                    let rows = app.hit_map.history_rows.clone();
                    for (idx, rect) in rows {
                        if contains(rect, col, row) {
                            app.history.cursor = idx;
                            return EventEffect::None;
                        }
                    }
                }
                Tab::Doctor => {}
            }
        }
        MouseEventKind::ScrollUp => match app.tab {
            Tab::Clean => {
                if app
                    .hit_map
                    .inspector_area
                    .is_some_and(|r| contains(r, col, row))
                {
                    app.inspector_scroll = app.inspector_scroll.saturating_sub(2);
                } else {
                    app.move_cursor_delta(-2);
                }
            }
            Tab::DiskMap => {
                app.disk_map.cursor = app.disk_map.cursor.saturating_sub(2);
            }
            Tab::History => {
                app.history.cursor = app.history.cursor.saturating_sub(1);
            }
            Tab::Doctor => {}
        },
        MouseEventKind::ScrollDown => match app.tab {
            Tab::Clean => {
                if app
                    .hit_map
                    .inspector_area
                    .is_some_and(|r| contains(r, col, row))
                {
                    app.inspector_scroll = app.inspector_scroll.saturating_add(2);
                } else {
                    app.move_cursor_delta(2);
                }
            }
            Tab::DiskMap => {
                let len = app.disk_map.result.as_ref().map_or(0, |r| r.entries.len());
                if len > 0 {
                    app.disk_map.cursor = (app.disk_map.cursor + 2).min(len - 1);
                }
            }
            Tab::History => {
                let len = app.history.records.len();
                if len > 0 {
                    app.history.cursor = (app.history.cursor + 1).min(len - 1);
                }
            }
            Tab::Doctor => {}
        },
        _ => {}
    }
    EventEffect::None
}
