//! Pure key->intent tests for the Ratatui `events::handle_key` handler.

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

fn rr(id: &'static str, tier: Tier, applied: bool, bytes: u64) -> RuleResult {
    RuleResult {
        id,
        title: "Test rule",
        category: "test",
        tier,
        applied,
        reason: if applied {
            None
        } else {
            Some("disabled in config".to_string())
        },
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

fn sample_app() -> App {
    let results = vec![
        rr("safe-a", Tier::Safe, true, 10),
        rr("safe-b", Tier::Safe, true, 20),
        rr("caut", Tier::Caution, true, 30),
        rr("dang", Tier::Destructive, true, 40),
    ];
    let sel = Selection::from_results(&results, Preset::Regular);
    let out = ScanOutput {
        results,
        totals: Totals {
            reclaimable_bytes: 100,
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
fn navigation_and_toggle_update_selection() {
    let mut app = sample_app();
    assert_eq!(app.selection.cursor(), 0);
    handle_key(&mut app, key(KeyCode::Down));
    assert_eq!(app.selection.cursor(), 1);
    handle_key(&mut app, key(KeyCode::Char('k')));
    assert_eq!(app.selection.cursor(), 0);
    handle_key(&mut app, key(KeyCode::Char(' ')));
    assert_eq!(app.selection.selected_count(), 1);
}

#[test]
fn all_none_invert_and_preset_cycle_work() {
    let mut app = sample_app();
    handle_key(&mut app, key(KeyCode::Char('n')));
    assert_eq!(app.selection.selected_count(), 0);
    handle_key(&mut app, key(KeyCode::Char('a')));
    assert_eq!(app.selection.selected_count(), 2);
    handle_key(&mut app, key(KeyCode::Char('i')));
    assert_eq!(app.selection.selected_count(), 1); // caution flipped on
    handle_key(&mut app, key(KeyCode::Char('p')));
    assert_eq!(app.selection.preset(), Preset::Full);
}

#[test]
fn enter_accepts_and_esc_q_ctrl_c_abort() {
    let mut app = sample_app();
    handle_key(&mut app, key(KeyCode::Enter));
    assert!(matches!(app.should_exit, Some(TuiExit::Proceed(_))));

    let mut app = sample_app();
    handle_key(&mut app, key(KeyCode::Esc));
    assert_eq!(app.should_exit, Some(TuiExit::Abort));

    let mut app = sample_app();
    handle_key(&mut app, key(KeyCode::Char('q')));
    assert_eq!(app.should_exit, Some(TuiExit::Abort));

    let mut app = sample_app();
    handle_key(
        &mut app,
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    );
    assert_eq!(app.should_exit, Some(TuiExit::Abort));
}
