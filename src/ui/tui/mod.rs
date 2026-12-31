//! Ratatui + Crossterm interactive TUI shell.
//!
//! Manages raw mode, alternate screen, mouse capture, panic-safe restoration,
//! and clean `suspend()`/`resume()` around privileged `sudo`/`pkexec` prompts.

pub mod app;
pub mod events;
pub mod view;
pub mod widgets;

use crate::ctx::Ctx;
use crate::scan::top::{self, TopMode, TopOptions};
use crate::scan::{self, ScanEvent, ScanOutput};
use crate::state;
use crate::ui::Theme;
use crate::ui::checklist::Selection;
use crate::ui::motion;
use crate::ui::tui::app::{App, TuiExit};
use crate::ui::tui::events::EventEffect;
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::collections::BTreeMap;
use std::io::{self, IsTerminal as _, Stdout};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// Target frame interval (~30 fps — silky smooth ASCII animation with tiny CPU cost).
const TICK_INTERVAL: Duration = Duration::from_millis(33);

/// RAII terminal guard for alternate-screen Ratatui sessions.
pub struct TuiTerminal {
    terminal: Terminal<CrosstermBackend<Stdout>>,
    active: bool,
}

impl TuiTerminal {
    pub fn enter() -> io::Result<Self> {
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return Err(io::Error::new(
                io::ErrorKind::NotConnected,
                crate::cli::clean::NO_TTY_COPY,
            ));
        }
        install_panic_hook();
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)?;
        Ok(Self {
            terminal,
            active: true,
        })
    }

    pub fn draw(&mut self, app: &mut App) -> io::Result<()> {
        self.terminal.draw(|frame| view::draw(frame, app))?;
        Ok(())
    }

    /// Cleanly drop out of alternate screen + raw mode (e.g. for `sudo` password entry).
    pub fn suspend(&mut self) -> io::Result<()> {
        if !self.active {
            return Ok(());
        }
        disable_raw_mode()?;
        execute!(
            self.terminal.backend_mut(),
            LeaveAlternateScreen,
            DisableMouseCapture
        )?;
        self.terminal.show_cursor()?;
        self.active = false;
        Ok(())
    }

    /// Re-enter alternate screen + raw mode after a suspended OS prompt.
    pub fn resume(&mut self) -> io::Result<()> {
        if self.active {
            return Ok(());
        }
        enable_raw_mode()?;
        execute!(
            self.terminal.backend_mut(),
            EnterAlternateScreen,
            EnableMouseCapture
        )?;
        self.terminal.clear()?;
        self.active = true;
        Ok(())
    }

    /// Restore the terminal cleanly (idempotent; also called by `Drop`).
    pub fn restore(&mut self) -> io::Result<()> {
        self.suspend()
    }
}

impl Drop for TuiTerminal {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}

fn install_panic_hook() {
    static INSTALLED: std::sync::Once = std::sync::Once::new();
    INSTALLED.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = disable_raw_mode();
            let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
            prev(info);
        }));
    });
}

/// Apply lazy-load / navigation effects requested by pure event handlers.
pub fn apply_effect(app: &mut App, ctx: &Ctx, effect: EventEffect) {
    match effect {
        EventEffect::None | EventEffect::CancelScan => {}
        EventEffect::LoadDiskMap => load_disk_map(app, ctx),
        EventEffect::DrillDiskMap => {
            let next = app
                .disk_map
                .result
                .as_ref()
                .and_then(|r| r.entries.get(app.disk_map.cursor))
                .map(|e| e.path.clone());
            if let Some(path) = next
                && path.is_dir()
            {
                app.disk_map.root = path;
                app.disk_map.cursor = 0;
                load_disk_map(app, ctx);
            }
        }
        EventEffect::UpDiskMap => {
            if let Some(parent) = app.disk_map.root.parent().map(std::path::Path::to_path_buf) {
                app.disk_map.root = parent;
                app.disk_map.cursor = 0;
                load_disk_map(app, ctx);
            }
        }
        EventEffect::ToggleDiskMode => {
            app.disk_map.files_mode = !app.disk_map.files_mode;
            app.disk_map.cursor = 0;
            load_disk_map(app, ctx);
        }
        EventEffect::LoadHistory => {
            let sd = state::state_dir(&ctx.home);
            match state::read_history(&sd) {
                Ok((records, malformed)) => {
                    app.history.records = records;
                    app.history.malformed = malformed;
                    app.history.cursor = 0;
                    app.history.loaded = true;
                }
                Err(_) => {
                    app.history.records.clear();
                    app.history.loaded = true;
                }
            }
        }
        EventEffect::LoadDoctor => {
            app.doctor = Some(crate::cli::doctor::from_ctx(ctx));
        }
    }
}

fn load_disk_map(app: &mut App, ctx: &Ctx) {
    let opts = TopOptions {
        root: app.disk_map.root.clone(),
        mode: if app.disk_map.files_mode {
            TopMode::Files
        } else {
            TopMode::Dirs
        },
        depth: 2,
        min_size: 0,
        limit: 40,
        follow_mounts: ctx.config.scan.follow_mounts,
        exclude_paths: ctx.scan_excludes.clone(),
    };
    match top::scan_top(&opts) {
        Ok(res) => {
            app.disk_map.result = Some(res);
            app.disk_map.error = None;
        }
        Err(err) => {
            app.disk_map.result = None;
            app.disk_map.error = Some(err.to_string());
        }
    }
    app.disk_map.loaded = true;
}

/// Interactive `sweep clean` flow: live animated Broom Patrol scan -> 4-tab workspace.
/// Returns `(ScanOutput, Guards, TuiExit)` when the user accepts or aborts.
pub fn run_scan_and_workspace(
    ctx: &Ctx,
    only: &[String],
    exclude: &[String],
    theme: &Theme,
) -> io::Result<(ScanOutput, BTreeMap<&'static str, String>, TuiExit)> {
    let mut term = TuiTerminal::enter()?;
    let reduce = motion::reduce_motion_enabled();
    let total_rules = crate::rules::scan_registry_with_custom(&ctx.config.custom).len();

    let mut app = App::new_scanning(
        ctx.system.distro_name.clone(),
        ctx.system.hostname.clone(),
        ctx.system.root_total,
        ctx.system.root_used,
        ctx.home.clone(),
        total_rules,
        *theme,
        reduce,
    );

    // Spawn background scan streaming `ScanEvent`s.
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_bg = Arc::clone(&cancel);
    let (ev_tx, ev_rx) = mpsc::channel::<ScanEvent>();
    let (done_tx, done_rx) = mpsc::channel::<(ScanOutput, BTreeMap<&'static str, String>)>();
    let ctx_bg = ctx.clone();
    let scan_thread = std::thread::spawn(move || {
        let out = scan::run_with_candidates(&ctx_bg, cancel_bg, Some(ev_tx), true);
        let guards = crate::cli::clean::process_guards(&ctx_bg);
        let _ = done_tx.send((out, guards));
    });

    let mut last_tick = Instant::now();
    let mut finished_totals: Option<scan::Totals> = None;

    loop {
        // Drain streaming scan events.
        while let Ok(ev) = ev_rx.try_recv() {
            match ev {
                ScanEvent::RuleDone { id, done, total } => {
                    app.scan_progress.done = done;
                    app.scan_progress.total = total.max(1);
                    app.scan_progress
                        .recent
                        .push((id.to_string(), String::new()));
                    if app.scan_progress.recent.len() > 8 {
                        app.scan_progress.recent.remove(0);
                    }
                }
                ScanEvent::Walk { bytes, .. } => {
                    app.scan_progress.discovered_bytes = bytes;
                    app.discovered_bytes_anim.set_target(bytes);
                }
            }
        }

        // Transition smoothly from Broom Patrol -> 4-tab Workspace when scan completes.
        if finished_totals.is_none()
            && let Ok((mut out, guards)) = done_rx.try_recv()
        {
            out.results.retain(|r| {
                let in_only = only.is_empty() || only.iter().any(|w| w == r.id);
                let excluded = exclude.iter().any(|b| b == r.id);
                in_only && !excluded
            });
            let sel = Selection::new_with_presets(
                &out.results,
                ctx.effective_preset(),
                ctx.flags.yes,
                ctx.flags.i_know_what_im_doing,
                &guards,
                &ctx.config.presets,
            );
            finished_totals = Some(scan::Totals {
                reclaimable_bytes: out.totals.reclaimable_bytes,
                regular_bytes: out.totals.regular_bytes,
                scan_ms: out.totals.scan_ms,
            });
            app.finish_scan(out, sel, guards);
        }

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32().min(0.1);
        last_tick = now;
        app.step(dt);
        term.draw(&mut app)?;

        let timeout = TICK_INTERVAL.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)? {
            let eff = match event::read()? {
                Event::Key(k) => events::handle_key(&mut app, k),
                Event::Mouse(m) => events::handle_mouse(&mut app, m),
                Event::Resize(_, _) => EventEffect::None,
                _ => EventEffect::None,
            };
            if eff == EventEffect::CancelScan {
                cancel.store(true, Ordering::Relaxed);
            } else {
                apply_effect(&mut app, ctx, eff);
            }
        }

        if let Some(exit) = app.should_exit.take() {
            cancel.store(true, Ordering::Relaxed);
            let _ = scan_thread.join();
            let _ = term.restore();
            let totals = finished_totals.unwrap_or(scan::Totals {
                reclaimable_bytes: 0,
                regular_bytes: 0,
                scan_ms: 0,
            });
            let out = ScanOutput {
                results: std::mem::take(&mut app.results),
                totals,
            };
            let guards = std::mem::take(&mut app.guards);
            return Ok((out, guards, exit));
        }
    }
}
