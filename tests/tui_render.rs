//! Headless `ratatui::backend::TestBackend` tests for the animated Monochrome-Signal TUI.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::collections::BTreeMap;
use std::path::PathBuf;
use sweep::cli::Preset;
use sweep::cli::doctor::DoctorReport;
use sweep::rules::Tier;
use sweep::scan::top::{TopEntry, TopMode, TopScanResult};
use sweep::scan::{RuleResult, ScanInfo, ScanOutput, Totals};
use sweep::state::{HistoryItem, HistoryRecord};
use sweep::ui::Theme;
use sweep::ui::checklist::Selection;
use sweep::ui::confirm::{ConfirmItem, GuardConfirmItem, RuleConfirmItem};
use sweep::ui::tui::app::{
    App, AppPhase, ExecProgress, ExecRowState, ExecRowStatus, Focus, HostInfo, Tab, TuiExit,
};
use sweep::ui::tui::events::{handle_key, handle_mouse};
use sweep::ui::tui::modals::{ActiveModal, ModalDecision, ModalKind, TypedGate, handle_modal_key};
use sweep::ui::tui::view;

fn rr(id: &'static str, title: &'static str, tier: Tier, bytes: u64, sudo: bool) -> RuleResult {
    RuleResult {
        id,
        title,
        category: "test",
        tier,
        applied: true,
        reason: None,
        needs_sudo: sudo,
        location: format!("~/.cache/{id}"),
        info: ScanInfo {
            bytes,
            files: 12,
            dirs: 3,
            samples: vec![PathBuf::from(format!("/home/user/.cache/{id}/a.tmp"))],
            note: Some("sample note".into()),
            ..Default::default()
        },
        net_of: Vec::new(),
        skipped: BTreeMap::new(),
        report_only: false,
        action: None,
        guarded: None,
    }
}

fn sample_app(theme: Theme, reduce_motion: bool) -> App {
    let mut snap = rr(
        "snapshots-report",
        "Btrfs snapshots",
        Tier::Safe,
        34 * 1024 * 1024 * 1024,
        false,
    );
    snap.report_only = true;
    let results = vec![
        rr(
            "tmp",
            "Temporary files",
            Tier::Safe,
            1900 * 1024 * 1024,
            false,
        ),
        rr(
            "user-cache",
            "User cache",
            Tier::Safe,
            1400 * 1024 * 1024,
            false,
        ),
        rr(
            "browser-cache",
            "Browser cache",
            Tier::Safe,
            840 * 1024 * 1024,
            false,
        ),
        rr(
            "dev-artifacts",
            "Dev artifacts",
            Tier::Caution,
            12400 * 1024 * 1024,
            false,
        ),
        rr(
            "pacman-cache",
            "Pacman cache",
            Tier::Caution,
            2100 * 1024 * 1024,
            true,
        ),
        rr(
            "downloads",
            "Downloads",
            Tier::Destructive,
            1500 * 1024 * 1024,
            false,
        ),
        snap,
    ];
    let mut guards = BTreeMap::new();
    guards.insert("browser-cache", "firefox running".to_string());
    let sel = Selection::new(&results, Preset::Regular, false, false, &guards);
    let out = ScanOutput {
        results,
        totals: Totals {
            reclaimable_bytes: 20_140 * 1024 * 1024,
            regular_bytes: 3300 * 1024 * 1024,
            scan_ms: 250,
        },
    };
    let host = HostInfo {
        distro_name: "Arch Linux".into(),
        hostname: "workstation".into(),
        root_total: 256 * 1024 * 1024 * 1024,
        root_used: 164 * 1024 * 1024 * 1024,
        home: PathBuf::from("/home/user"),
    };
    App::from_scan(host, out, sel, guards, theme, reduce_motion)
}

fn render_to_string(app: &mut App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut term = Terminal::new(backend).expect("test terminal");
    term.draw(|f| view::draw(f, app)).expect("draw");
    let buf = term.backend().buffer();
    let mut out = String::new();
    for y in 0..height {
        for x in 0..width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

#[test]
fn scanning_broom_patrol_animates_and_respects_ascii_mode() {
    let host = HostInfo {
        distro_name: "Arch".into(),
        hostname: "box".into(),
        root_total: 100,
        root_used: 50,
        home: PathBuf::from("/home/user"),
    };
    let mut app = App::new_scanning(
        host,
        10,
        Theme {
            color: false,
            unicode: false,
        },
        false,
    );
    app.scan_progress.done = 3;
    let f0 = render_to_string(&mut app, 92, 24);
    for _ in 0..10 {
        app.step(0.05);
    }
    let f1 = render_to_string(&mut app, 92, 24);
    assert_ne!(f0, f1, "broom patrol must animate across ticks");
    assert!(
        f1.is_ascii(),
        "ascii scanning frame leaked non-ASCII:\n{f1}"
    );
    assert!(f1.contains("3/10 rules"));
}

#[test]
fn clean_tab_renders_cleanly_at_wide_standard_and_narrow_widths() {
    let mut app = sample_app(
        Theme {
            color: true,
            unicode: true,
        },
        false,
    );
    let wide = render_to_string(&mut app, 120, 36);
    assert!(wide.contains("Categories"));
    assert!(wide.contains("Selected to Free"));
    assert!(wide.contains("Inspector"));
    assert!(wide.contains("Temporary files"));
    assert!(wide.contains("Dev artifacts"));
    assert!(wide.contains("Downloads"));
    assert!(wide.contains("Btrfs snapshots"));

    let std_view = render_to_string(&mut app, 88, 28);
    assert!(std_view.contains("Categories"));
    assert!(std_view.contains("Inspector"));

    let narrow = render_to_string(&mut app, 64, 22);
    assert!(narrow.contains("Categories"));
}

#[test]
fn ascii_workspace_is_strictly_ascii_and_sanitizes_control_chars() {
    let mut app = sample_app(
        Theme {
            color: false,
            unicode: false,
        },
        true,
    );
    app.hostname = "café\x1b[2J\u{9b}31m".into();
    app.guards
        .insert("browser-cache", "fox\x1b[31m running é".into());
    let frame = render_to_string(&mut app, 110, 32);
    assert!(
        frame.is_ascii(),
        "ascii workspace leaked non-ASCII:\n{frame}"
    );
    assert!(!frame.contains('\x1b'));
    assert!(!frame.contains('\u{9b}'));
}

#[test]
fn all_four_tabs_render_and_respond_to_keys_and_mouse() {
    let mut app = sample_app(
        Theme {
            color: true,
            unicode: true,
        },
        false,
    );
    app.disk_map.loaded = true;
    app.disk_map.result = Some(TopScanResult {
        roots: vec![PathBuf::from("/home/user")],
        mode: TopMode::Dirs,
        depth: 2,
        min_size: 0,
        follow_mounts: false,
        entries: vec![TopEntry {
            path: PathBuf::from("/home/user/bigdir"),
            bytes: 4 * 1024 * 1024 * 1024,
            files: Some(100),
            depth: Some(1),
        }],
        scan_ms: 42,
    });
    app.history.loaded = true;
    app.history.records = vec![HistoryRecord {
        v: 1,
        ts: "2026-12-30T10:00:00Z".into(),
        preset: "regular".into(),
        mode: "clean".into(),
        items: vec![HistoryItem {
            id: "tmp".into(),
            freed: 1024 * 1024 * 500,
            removed: 10,
            skipped: Vec::new(),
        }],
        freed_total: 1024 * 1024 * 500,
        duration_ms: 350,
        dry_run: false,
        trash: false,
    }];
    app.doctor = Some(DoctorReport {
        host: "Arch Linux (arch)".into(),
        filesystem: "btrfs".into(),
        package: "pacman".into(),
        sudo: "available (sudo)".into(),
        desktop: "Hyprland".into(),
        snapper: "unavailable: snapper data could not be read".into(),
        containers: "docker available; podman unavailable".into(),
        flatpak: "available".into(),
        rules: "sweep rule registry active".into(),
        config: "/home/user/.config/sweep/config.toml".into(),
    });

    // Render Clean, capture hit_map for tab clicks.
    let _ = render_to_string(&mut app, 110, 32);
    let map_rect = app
        .hit_map
        .tabs
        .iter()
        .find(|(t, _)| *t == Tab::DiskMap)
        .expect("map tab hitbox")
        .1;
    handle_mouse(
        &mut app,
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: map_rect.x,
            row: map_rect.y,
            modifiers: KeyModifiers::NONE,
        },
    );
    assert_eq!(app.tab, Tab::DiskMap);
    assert!(render_to_string(&mut app, 110, 32).contains("bigdir"));

    handle_key(&mut app, key(KeyCode::Char('3')));
    assert_eq!(app.tab, Tab::History);
    let hist = render_to_string(&mut app, 110, 32);
    assert!(hist.contains("Freed Trend"));
    assert!(hist.contains("2026-12-30T10:00:00Z"));

    handle_key(&mut app, key(KeyCode::Char('4')));
    assert_eq!(app.tab, Tab::Doctor);
    let doc = render_to_string(&mut app, 110, 32);
    assert!(doc.contains("[OK  ]"));
    assert!(doc.contains("[OFF ]"));
}

#[test]
fn filter_toggle_pulse_and_tab_focus_work() {
    let mut app = sample_app(
        Theme {
            color: false,
            unicode: true,
        },
        false,
    );
    handle_key(&mut app, key(KeyCode::Char('/')));
    assert!(app.filter_active);
    for c in "dev".chars() {
        handle_key(&mut app, key(KeyCode::Char(c)));
    }
    handle_key(&mut app, key(KeyCode::Enter));
    assert!(!app.filter_active);
    assert_eq!(app.visible_row_indices().len(), 1);

    handle_key(&mut app, key(KeyCode::Esc));
    assert!(app.filter_query.is_empty());

    handle_key(&mut app, key(KeyCode::Char(' ')));
    assert!(app.mini_broom.is_swishing());
    assert!(!app.row_pulses.is_empty());

    handle_key(&mut app, key(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Inspector);
}

#[test]
fn purge_modal_slots_light_up_shake_on_mistype_and_unlock_only_on_exact_match() {
    let mut app = sample_app(
        Theme {
            color: true,
            unicode: true,
        },
        false,
    );
    let gate = TypedGate {
        id: "downloads",
        title: "Downloads".into(),
        bytes: 1500 * 1024 * 1024,
        files: 47,
        note: Some("12 newer kept".into()),
        samples: vec!["~/Downloads/old.iso".into()],
        expected: "PURGE",
        typed: String::new(),
        is_volume: false,
    };
    app.active_modal = Some(ActiveModal::new(ModalKind::P3OrP5Typed(gate), false));

    let m = app.active_modal.as_mut().expect("modal");
    assert_eq!(
        handle_modal_key(m, key(KeyCode::Char('P'))),
        ModalDecision::Pending
    );
    assert_eq!(
        handle_modal_key(m, key(KeyCode::Char('X'))),
        ModalDecision::Pending
    );
    assert!(m.anim.is_flashing(), "wrong key must trigger shake/flash");
    assert_eq!(
        handle_modal_key(m, key(KeyCode::Enter)),
        ModalDecision::Pending
    );

    for ch in "URGE".chars() {
        assert_eq!(
            handle_modal_key(m, key(KeyCode::Char(ch))),
            ModalDecision::Pending
        );
    }
    let frame = render_to_string(&mut app, 100, 30);
    assert!(frame.contains("CONFIRM PERMANENT DELETE"));
    assert!(frame.contains("(5/5)"));

    let m = app.active_modal.as_mut().expect("modal");
    assert_eq!(
        handle_modal_key(m, key(KeyCode::Enter)),
        ModalDecision::Proceed
    );
}

#[test]
fn p1_p2_p4_p6_and_help_modals_render_cleanly() {
    let mut app = sample_app(
        Theme {
            color: false,
            unicode: false,
        },
        true,
    );
    let modals = vec![
        ModalKind::P6Guard {
            items: vec![GuardConfirmItem {
                id: "browser-cache",
                reason: "firefox running".into(),
            }],
        },
        ModalKind::P2Caution {
            item: RuleConfirmItem {
                id: "orphans",
                title: "Orphaned packages",
                bytes: 0,
                files: 2,
                note: None,
                samples: Vec::new(),
                needs_sudo: true,
            },
            entries: vec!["alpha".into(), "beta".into()],
            scroll: 0,
            is_coredump: false,
            trash: false,
        },
        ModalKind::P1Summary {
            items: vec![ConfirmItem {
                id: "tmp",
                bytes: 1024,
                needs_sudo: false,
                trash: false,
            }],
            destructive_count: 1,
        },
        ModalKind::P4Sudo {
            items: vec![ConfirmItem {
                id: "pacman-cache",
                bytes: 2048,
                needs_sudo: true,
                trash: false,
            }],
        },
    ];
    for kind in modals {
        app.active_modal = Some(ActiveModal::new(kind, true));
        let rendered = render_to_string(&mut app, 100, 30);
        assert!(
            rendered.is_ascii(),
            "ascii modal leaked non-ASCII:\n{rendered}"
        );
    }
    app.active_modal = None;
    app.show_help = true;
    assert!(render_to_string(&mut app, 100, 30).contains("Keys"));
}

#[test]
fn executing_and_victory_screens_render_and_animate() {
    let mut app = sample_app(
        Theme {
            color: true,
            unicode: true,
        },
        false,
    );
    app.phase = AppPhase::Executing;
    app.exec_progress = ExecProgress {
        rows: vec![ExecRowStatus {
            id: "tmp",
            state: ExecRowState::Done,
            freed: 1024 * 1024 * 50,
            detail: "done".into(),
        }],
        done: 1,
        total: 2,
        freed_total: 1024 * 1024 * 50,
        throughput_samples: Vec::new(),
        dry_run: false,
        trash: false,
        elapsed_secs: 0.4,
        victory_remaining: 0.5,
    };
    let exec_f = render_to_string(&mut app, 100, 28);
    assert!(exec_f.contains("sweeping"));
    assert!(exec_f.contains("tmp"));

    app.phase = AppPhase::Victory;
    app.step(0.05);
    let vic_f = render_to_string(&mut app, 100, 28);
    assert!(vic_f.contains("CLEAN"));
    assert!(vic_f.contains("complete"));
}

#[test]
fn abort_sets_exit_without_changing_selection() {
    let mut app = sample_app(
        Theme {
            color: false,
            unicode: true,
        },
        true,
    );
    let before = app.selection.selected();
    handle_key(&mut app, key(KeyCode::Char('q')));
    assert_eq!(app.should_exit, Some(TuiExit::Abort));
    assert_eq!(app.selection.selected(), before);
}

#[test]
fn modal_esc_returns_to_workspace_and_ctrl_c_quits_program() {
    let cases = vec![
        ModalKind::P6Guard {
            items: vec![GuardConfirmItem {
                id: "browser-cache",
                reason: "firefox running".into(),
            }],
        },
        ModalKind::P2Caution {
            item: RuleConfirmItem {
                id: "dev-artifacts",
                title: "Dev artifacts",
                bytes: 1024,
                files: 1,
                note: None,
                samples: Vec::new(),
                needs_sudo: false,
            },
            entries: Vec::new(),
            scroll: 0,
            is_coredump: false,
            trash: false,
        },
        ModalKind::P1Summary {
            items: vec![ConfirmItem {
                id: "tmp",
                bytes: 1024,
                needs_sudo: false,
                trash: false,
            }],
            destructive_count: 0,
        },
        ModalKind::P3OrP5Typed(TypedGate {
            id: "downloads",
            title: "Downloads".into(),
            bytes: 1024,
            files: 1,
            note: None,
            samples: Vec::new(),
            expected: "PURGE",
            typed: String::new(),
            is_volume: false,
        }),
    ];

    for kind in cases {
        let mut m = ActiveModal::new(kind.clone(), true);
        assert_eq!(
            handle_modal_key(&mut m, key(KeyCode::Esc)),
            ModalDecision::Cancel
        );
        assert_eq!(
            handle_modal_key(
                &mut m,
                KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
            ),
            ModalDecision::QuitApp
        );

        let mut app = sample_app(
            Theme {
                color: false,
                unicode: false,
            },
            true,
        );
        app.active_modal = Some(ActiveModal::new(kind, true));
        handle_key(&mut app, key(KeyCode::Esc));
        assert!(app.active_modal.is_none());
        assert_eq!(app.should_exit, None, "Esc in modal must stay in workspace");
        assert!(
            app.status_hint
                .as_deref()
                .is_some_and(|s| s.contains("back to selection"))
        );
    }
}

#[test]
fn keycap_footer_is_clear_contextual_and_ascii_safe() {
    let mut app = sample_app(
        Theme {
            color: false,
            unicode: false,
        },
        true,
    );
    let clean = render_to_string(&mut app, 118, 30);
    assert!(clean.contains("[Space] toggle"), "{clean}");
    assert!(clean.contains("[Enter] clean"), "{clean}");
    assert!(clean.contains("[q] quit"), "{clean}");
    assert!(clean.contains("preset: regular"), "{clean}");
    assert!(clean.is_ascii(), "{clean}");

    app.tab = Tab::DiskMap;
    let map = render_to_string(&mut app, 118, 30);
    assert!(map.contains("[Bksp] parent"), "{map}");
    assert!(map.contains("[f] files/dirs"), "{map}");
    assert!(map.is_ascii(), "{map}");
}
