//! Event-loop transition tests driving the Ratatui `App` + `handle_key` directly.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::BTreeMap;
use std::path::PathBuf;
use sweep::cli::Preset;
use sweep::rules::Tier;
use sweep::scan::{RuleResult, ScanInfo, ScanOutput, Totals};
use sweep::ui::Theme;
use sweep::ui::checklist::Selection;
use sweep::ui::tui::app::{App, HostInfo, TuiExit};
use sweep::ui::tui::events::handle_key;

fn rr(id: &'static str, tier: Tier, bytes: u64) -> RuleResult {
    RuleResult {
        id,
        title: "Test rule",
        category: "test",
        tier,
        applied: true,
        reason: None,
        needs_sudo: false,
        location: "~/.cache/test".to_string(),
        info: ScanInfo {
            bytes,
            ..Default::default()
        },
        net_of: Vec::new(),
        skipped: BTreeMap::new(),
        report_only: false,
        action: None,
        guarded: None,
    }
}

fn app_with(results: Vec<RuleResult>) -> App {
    let sel = Selection::from_results(&results, Preset::Regular);
    let out = ScanOutput {
        results,
        totals: Totals {
            reclaimable_bytes: 70,
            regular_bytes: 30,
            scan_ms: 1,
        },
    };
    let host = HostInfo {
        distro_name: "Arch".into(),
        hostname: "box".into(),
        root_total: 1000,
        root_used: 500,
        home: PathBuf::from("/home/test"),
    };
    App::from_scan(
        host,
        out,
        sel,
        BTreeMap::new(),
        Theme {
            color: false,
            unicode: true,
        },
        true,
    )
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn enter_accepts_the_current_selection() {
    let mut app = app_with(vec![
        rr("safe-a", Tier::Safe, 10),
        rr("safe-b", Tier::Safe, 20),
    ]);
    handle_key(&mut app, key(KeyCode::Char('n')));
    handle_key(&mut app, key(KeyCode::Char(' ')));
    handle_key(&mut app, key(KeyCode::Enter));
    match app.should_exit {
        Some(TuiExit::Proceed(items)) => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].id, "safe-a");
        }
        other => panic!("expected proceed, got {other:?}"),
    }
}

#[test]
fn empty_rows_still_accept_on_enter() {
    let mut app = app_with(Vec::new());
    handle_key(&mut app, key(KeyCode::Enter));
    assert_eq!(app.should_exit, Some(TuiExit::Proceed(Vec::new())));
}

#[test]
fn abort_leaves_selection_unchanged() {
    let mut app = app_with(vec![
        rr("safe-a", Tier::Safe, 10),
        rr("safe-b", Tier::Safe, 20),
    ]);
    let before = app.selection.selected();
    handle_key(&mut app, key(KeyCode::Esc));
    assert_eq!(app.should_exit, Some(TuiExit::Abort));
    assert_eq!(app.selection.selected(), before);
}
