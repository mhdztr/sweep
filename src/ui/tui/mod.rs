//! Ratatui + Crossterm interactive TUI shell.
//!
//! Manages raw mode, alternate screen, mouse capture, panic-safe restoration,
//! and clean `suspend()`/`resume()` around privileged `sudo`/`pkexec` prompts.

pub mod app;
pub mod events;
pub mod modals;
pub mod view;
pub mod widgets;

use crate::ctx::Ctx;
use crate::exec::{self, ExecEvent, GateAck, Plan, RunReport};
use crate::scan::top::{self, TopMode, TopOptions};
use crate::scan::{self, ScanEvent, ScanOutput};
use crate::state;
use crate::ui::Theme;
use crate::ui::checklist::{Selected, Selection};
use crate::ui::confirm::{ConfirmItem, GuardConfirmItem, RuleConfirmItem};
use crate::ui::motion::{self, AnimatedValue, BroomMode};
use crate::ui::tui::app::{
    App, AppPhase, ExecProgress, ExecRowState, ExecRowStatus, HostInfo, TuiExit,
};
use crate::ui::tui::events::EventEffect;
use crate::ui::tui::modals::{ActiveModal, ModalDecision, ModalKind, TypedGate};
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

/// Outcome of running the full interactive `sweep clean` TUI session.
pub enum CleanSessionOutcome {
    EmptySelection,
    Aborted,
    Executed(RunReport),
    Error(String),
}

/// Interactive `sweep clean` flow: live animated Broom Patrol scan -> 4-tab workspace
/// -> in-TUI `P6`/`P2`/`P1`/`P3`/`P5`(+`P4`) confirmation modals (zero flicker!).
pub fn run_scan_and_workspace(
    ctx: &Ctx,
    only: &[String],
    exclude: &[String],
    theme: &Theme,
) -> io::Result<(ScanOutput, BTreeMap<&'static str, String>, TuiExit)> {
    let mut term = TuiTerminal::enter()?;
    let mut app = run_scan_phase(&mut term, ctx, only, exclude, theme)?;
    let exit = run_workspace_loop(&mut term, &mut app, ctx)?;
    let _ = term.restore();
    let totals = scan::Totals {
        reclaimable_bytes: 0,
        regular_bytes: 0,
        scan_ms: app.scan_ms,
    };
    let out = ScanOutput {
        results: std::mem::take(&mut app.results),
        totals,
    };
    let guards = std::mem::take(&mut app.guards);
    Ok((out, guards, exit))
}

/// Result of running the safety gate modal sequence.
enum GateOutcome {
    Confirmed(BTreeMap<String, GateAck>),
    BackToWorkspace,
    QuitApp,
}

/// Run the cohesive interactive `sweep clean` flow (Scan -> Workspace <-> Modals -> Exec).
/// Pressing `Esc` in any confirmation modal returns cleanly to the workspace
/// with selections preserved; `Ctrl-C` inside a modal or `q`/`Esc` in the
/// workspace exits the whole program with exit code `2` and zero mutations.
pub fn run_clean_with_gates(
    ctx: &Ctx,
    only: &[String],
    exclude: &[String],
    theme: &Theme,
) -> io::Result<CleanSessionOutcome> {
    let mut term = TuiTerminal::enter()?;
    let mut app = run_scan_phase(&mut term, ctx, only, exclude, theme)?;

    let (items, gate_ack) = loop {
        let exit = run_workspace_loop(&mut term, &mut app, ctx)?;
        let items = match exit {
            TuiExit::Abort => {
                let _ = term.restore();
                return Ok(CleanSessionOutcome::Aborted);
            }
            TuiExit::Proceed(items) if items.is_empty() => {
                let _ = term.restore();
                return Ok(CleanSessionOutcome::EmptySelection);
            }
            TuiExit::Proceed(items) => items,
        };

        match run_gate_modals(&mut term, &mut app, ctx, &items)? {
            GateOutcome::Confirmed(gate_ack) => break (items, gate_ack),
            GateOutcome::BackToWorkspace => {
                app.status_hint = Some(
                    if app.palette.unicode {
                        "cancelled · back to selection"
                    } else {
                        "cancelled | back to selection"
                    }
                    .into(),
                );
            }
            GateOutcome::QuitApp => {
                let _ = term.restore();
                return Ok(CleanSessionOutcome::Aborted);
            }
        }
    };

    // Build validated plan and execute with live broom sweep animation.
    let plan = Plan {
        selected: crate::cli::clean::build_plan_items(&items, &app.results),
        gate_ack,
        keep_days: Some(ctx.keep_days()),
        dry_run: ctx.flags.dry_run,
        trash: ctx.flags.trash,
        schema: crate::SCHEMA_VERSION,
    };

    let has_sudo = !plan.dry_run && plan.selected.iter().any(|p| p.needs_sudo);
    let run_sudo = if has_sudo {
        let sudo_items: Vec<ConfirmItem> = items
            .iter()
            .filter(|i| i.needs_sudo)
            .map(|i| ConfirmItem {
                id: i.id,
                bytes: i.bytes,
                needs_sudo: true,
                trash: ctx.flags.trash,
            })
            .collect();
        match run_single_modal(&mut term, &mut app, ModalKind::P4Sudo { items: sudo_items })? {
            ModalDecision::Proceed => true,
            ModalDecision::QuitApp => {
                let _ = term.restore();
                return Ok(CleanSessionOutcome::Aborted);
            }
            ModalDecision::Cancel | ModalDecision::Pending => false,
        }
    } else {
        false
    };

    let report = run_exec_phase(&mut term, &mut app, ctx, plan, run_sudo)?;
    let _ = term.restore();
    match report {
        Ok(r) => Ok(CleanSessionOutcome::Executed(r)),
        Err(e) => Ok(CleanSessionOutcome::Error(e.to_string())),
    }
}

fn run_exec_phase(
    term: &mut TuiTerminal,
    app: &mut App,
    ctx: &Ctx,
    plan: Plan,
    run_sudo: bool,
) -> io::Result<Result<RunReport, exec::ExecError>> {
    app.phase = AppPhase::Executing;
    app.broom.set_mode(BroomMode::Sweep);
    app.freed_bytes_anim = AnimatedValue::new(0, app.reduce_motion);
    app.exec_progress = ExecProgress {
        rows: plan
            .selected
            .iter()
            .map(|item| ExecRowStatus {
                id: item.id,
                state: ExecRowState::Queued,
                freed: 0,
                detail: if item.needs_sudo {
                    "queued (sudo)".to_string()
                } else {
                    "queued".to_string()
                },
            })
            .collect(),
        done: 0,
        total: plan.selected.len().max(1),
        freed_total: 0,
        throughput_samples: Vec::new(),
        dry_run: plan.dry_run,
        trash: plan.trash,
        elapsed_secs: 0.0,
        victory_remaining: if app.reduce_motion { 0.0 } else { 0.65 },
    };

    // If sudo pass is requested, run user pass inside TUI first, then suspend
    // cleanly so the native OS password prompt never corrupts the alternate screen.
    let deferred_sudo = run_sudo;
    let user_run_sudo = false;

    let (ev_tx, ev_rx) = mpsc::channel::<ExecEvent>();
    let (res_tx, res_rx) = mpsc::channel::<Result<RunReport, exec::ExecError>>();
    let ctx_bg = ctx.clone();
    let plan_bg = plan.clone();
    let mut exec_thread = Some(std::thread::spawn(move || {
        let res = exec::execute_with_events(&ctx_bg, &plan_bg, Some(ev_tx), true, user_run_sudo);
        let _ = res_tx.send(res);
    }));

    let mut last_tick = Instant::now();
    let mut exec_result: Option<Result<RunReport, exec::ExecError>> = None;

    loop {
        while let Ok(ev) = ev_rx.try_recv() {
            match ev {
                ExecEvent::RuleStarted { id } => {
                    if let Some(row) = app.exec_progress.rows.iter_mut().find(|r| r.id == id) {
                        row.state = ExecRowState::Running;
                        row.detail = "running...".to_string();
                    }
                }
                ExecEvent::RuleDone {
                    id,
                    freed,
                    skipped,
                    errors,
                    detail,
                } => {
                    if let Some(row) = app.exec_progress.rows.iter_mut().find(|r| r.id == id) {
                        row.state = if errors > 0 {
                            ExecRowState::Error
                        } else if skipped {
                            ExecRowState::Skipped
                        } else {
                            ExecRowState::Done
                        };
                        row.freed = freed;
                        row.detail = detail;
                    }
                    app.exec_progress.done = app.exec_progress.done.saturating_add(1);
                    app.exec_progress.freed_total =
                        app.exec_progress.freed_total.saturating_add(freed);
                    app.freed_bytes_anim
                        .set_target(app.exec_progress.freed_total);
                }
                ExecEvent::SudoPassStarting | ExecEvent::SudoPassDone | ExecEvent::Finished => {}
            }
        }

        if exec_result.is_none()
            && let Ok(res) = res_rx.try_recv()
        {
            if let Some(handle) = exec_thread.take() {
                let _ = handle.join();
            }
            exec_result = Some(res);

            // Cleanly suspend TUI for the batched sudo pass if approved.
            if deferred_sudo && let Some(Ok(mut report)) = exec_result.take() {
                let _ = term.suspend();
                let sudo_pass = exec::sudo::run_system_pass(ctx, &plan);
                for sr in &sudo_pass.items {
                    report.freed_total = report.freed_total.saturating_add(sr.freed);
                    if !sr.errors.is_empty() {
                        report.exit_hint = exec::ExitCode::ExecErr;
                    }
                    if let Some(row) = app.exec_progress.rows.iter_mut().find(|r| r.id == sr.id) {
                        row.state = if !sr.errors.is_empty() {
                            ExecRowState::Error
                        } else if !sr.skipped.is_empty() && sr.removed == 0 {
                            ExecRowState::Skipped
                        } else {
                            ExecRowState::Done
                        };
                        row.freed = sr.freed;
                    }
                }
                report.items.extend(sudo_pass.items.clone());
                report.sudo_pass = sudo_pass;
                app.exec_progress.freed_total = report.freed_total;
                app.freed_bytes_anim.set_target(report.freed_total);
                exec_result = Some(Ok(report));
                let _ = term.resume();
            }

            app.phase = AppPhase::Victory;
            app.broom.set_mode(BroomMode::Victory);
        }

        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32().min(0.1);
        last_tick = now;
        app.step(dt);
        term.draw(app)?;

        let timeout = TICK_INTERVAL.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)?
            && let Event::Key(k) = event::read()?
        {
            let _ = events::handle_key(app, k);
        }

        if app.phase == AppPhase::Victory && app.exec_progress.victory_remaining <= 0.0 {
            return Ok(exec_result.unwrap_or_else(|| {
                Err(exec::ExecError::Other(
                    "execution ended without report".into(),
                ))
            }));
        }
    }
}

fn run_scan_phase(
    term: &mut TuiTerminal,
    ctx: &Ctx,
    only: &[String],
    exclude: &[String],
    theme: &Theme,
) -> io::Result<App> {
    let reduce = motion::reduce_motion_enabled();
    let total_rules = crate::rules::scan_registry_with_custom(&ctx.config.custom).len();
    let host = HostInfo {
        distro_name: ctx.system.distro_name.clone(),
        hostname: ctx.system.hostname.clone(),
        root_total: ctx.system.root_total,
        root_used: ctx.system.root_used,
        home: ctx.home.clone(),
    };
    let mut app = App::new_scanning(host, total_rules, *theme, reduce);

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
    loop {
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

        if let Ok((mut out, guards)) = done_rx.try_recv() {
            let _ = scan_thread.join();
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
            app.finish_scan(out, sel, guards);
            return Ok(app);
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
                Event::Resize(_, _) => EventEffect::None,
                _ => EventEffect::None,
            };
            if eff == EventEffect::CancelScan {
                cancel.store(true, Ordering::Relaxed);
                let _ = scan_thread.join();
                return Ok(app);
            }
        }
    }
}

fn run_workspace_loop(term: &mut TuiTerminal, app: &mut App, ctx: &Ctx) -> io::Result<TuiExit> {
    if let Some(exit) = app.should_exit.take() {
        return Ok(exit);
    }
    let mut last_tick = Instant::now();
    loop {
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32().min(0.1);
        last_tick = now;
        app.step(dt);
        term.draw(app)?;

        let timeout = TICK_INTERVAL.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)? {
            let eff = match event::read()? {
                Event::Key(k) => events::handle_key(app, k),
                Event::Mouse(m) => events::handle_mouse(app, m),
                Event::Resize(_, _) => EventEffect::None,
                _ => EventEffect::None,
            };
            apply_effect(app, ctx, eff);
        }
        if let Some(exit) = app.should_exit.take() {
            return Ok(exit);
        }
    }
}

/// Show one modal gate and block smoothly until Proceed or Abort.
pub fn run_single_modal(
    term: &mut TuiTerminal,
    app: &mut App,
    kind: ModalKind,
) -> io::Result<ModalDecision> {
    app.active_modal = Some(ActiveModal::new(kind, app.reduce_motion));
    let mut last_tick = Instant::now();
    loop {
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f32().min(0.1);
        last_tick = now;
        app.step(dt);
        term.draw(app)?;

        let timeout = TICK_INTERVAL.saturating_sub(last_tick.elapsed());
        if event::poll(timeout)?
            && let Event::Key(k) = event::read()?
            && let Some(modal) = app.active_modal.as_mut()
        {
            match modals::handle_modal_key(modal, k) {
                ModalDecision::Pending => {}
                dec => {
                    app.active_modal = None;
                    return Ok(dec);
                }
            }
        }
    }
}

/// Execute the full SAFETY §2 modal gate sequence (`P6` -> `P2` -> `P1` -> `P3` -> `P5`).
fn run_gate_modals(
    term: &mut TuiTerminal,
    app: &mut App,
    ctx: &Ctx,
    items: &[Selected],
) -> io::Result<GateOutcome> {
    let mut gate_ack = BTreeMap::new();
    let confirm_items: Vec<ConfirmItem> = items
        .iter()
        .map(|i| ConfirmItem {
            id: i.id,
            bytes: i.bytes,
            needs_sudo: i.needs_sudo,
            trash: ctx.flags.trash,
        })
        .collect();

    // 1. P6 guard override.
    let guard_items: Vec<GuardConfirmItem> = items
        .iter()
        .filter(|item| item.guard_overridden)
        .map(|item| GuardConfirmItem {
            id: item.id,
            reason: app
                .guards
                .get(item.id)
                .cloned()
                .unwrap_or_else(|| "application state changed".into()),
        })
        .collect();
    if !guard_items.is_empty() {
        match run_single_modal(term, app, ModalKind::P6Guard { items: guard_items })? {
            ModalDecision::Proceed => {}
            ModalDecision::QuitApp => return Ok(GateOutcome::QuitApp),
            ModalDecision::Cancel | ModalDecision::Pending => {
                return Ok(GateOutcome::BackToWorkspace);
            }
        }
    }

    // 2. P2 caution rules (including scrollable orphan list & coredumps).
    for item in items {
        let Some(&idx) = app.result_by_id.get(item.id) else {
            continue;
        };
        let result = &app.results[idx];
        if result.tier != crate::rules::Tier::Caution {
            continue;
        }
        let rule_item = RuleConfirmItem {
            id: result.id,
            title: result.title,
            bytes: result.info.bytes,
            files: result.info.files,
            note: result.info.note.clone(),
            samples: result
                .info
                .samples
                .iter()
                .map(|p| crate::rules::display_path(&ctx.home, p))
                .collect(),
            needs_sudo: result.needs_sudo,
        };
        let entries = if result.id == "orphans" {
            result
                .info
                .note
                .as_deref()
                .and_then(|n| n.split_once(" · ").map(|(_, rest)| rest))
                .map(|rest| rest.split(", ").map(str::to_string).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let is_coredump = item.id == "xdg-state-coredumps";
        let kind = ModalKind::P2Caution {
            item: rule_item,
            entries,
            scroll: 0,
            is_coredump,
            trash: ctx.flags.trash,
        };
        match run_single_modal(term, app, kind)? {
            ModalDecision::Proceed => {}
            ModalDecision::QuitApp => return Ok(GateOutcome::QuitApp),
            ModalDecision::Cancel | ModalDecision::Pending => {
                return Ok(GateOutcome::BackToWorkspace);
            }
        }
        gate_ack.insert(
            item.id.to_string(),
            GateAck {
                purge_typed: false,
                caution_confirmed: true,
                volume_confirmed: false,
                at: std::time::SystemTime::now(),
            },
        );
    }

    // 3. P1 summary gate.
    let destructive_count = items
        .iter()
        .filter(|item| {
            app.result_by_id
                .get(item.id)
                .is_some_and(|&idx| app.results[idx].tier == crate::rules::Tier::Destructive)
        })
        .count();
    match run_single_modal(
        term,
        app,
        ModalKind::P1Summary {
            items: confirm_items,
            destructive_count,
        },
    )? {
        ModalDecision::Proceed => {}
        ModalDecision::QuitApp => return Ok(GateOutcome::QuitApp),
        ModalDecision::Cancel | ModalDecision::Pending => {
            return Ok(GateOutcome::BackToWorkspace);
        }
    }

    // 4. P3 destructive typed `PURGE` & P5 docker/podman `volumes`.
    for item in items {
        let Some(&idx) = app.result_by_id.get(item.id) else {
            continue;
        };
        let (
            res_id,
            res_title,
            res_bytes,
            res_files,
            res_note,
            res_samples,
            is_destructive,
            has_volume,
        ) = {
            let result = &app.results[idx];
            (
                result.id,
                result.title.to_string(),
                result.info.bytes,
                result.info.files,
                result.info.note.clone(),
                result
                    .info
                    .samples
                    .iter()
                    .map(|p| crate::rules::display_path(&ctx.home, p))
                    .collect::<Vec<_>>(),
                result.tier == crate::rules::Tier::Destructive,
                result
                    .action
                    .as_ref()
                    .is_some_and(|a| a.contains_volume_gate()),
            )
        };

        if is_destructive {
            let gate = TypedGate {
                id: res_id,
                title: res_title.clone(),
                bytes: res_bytes,
                files: res_files,
                note: res_note.clone(),
                samples: res_samples.clone(),
                expected: "PURGE",
                typed: String::new(),
                is_volume: false,
            };
            match run_single_modal(term, app, ModalKind::P3OrP5Typed(gate))? {
                ModalDecision::Proceed => {}
                ModalDecision::QuitApp => return Ok(GateOutcome::QuitApp),
                ModalDecision::Cancel | ModalDecision::Pending => {
                    return Ok(GateOutcome::BackToWorkspace);
                }
            }
            gate_ack.insert(
                item.id.to_string(),
                GateAck {
                    purge_typed: true,
                    caution_confirmed: false,
                    volume_confirmed: false,
                    at: std::time::SystemTime::now(),
                },
            );
        }
        if has_volume {
            let gate = TypedGate {
                id: res_id,
                title: res_title,
                bytes: res_bytes,
                files: res_files,
                note: res_note,
                samples: res_samples,
                expected: "volumes",
                typed: String::new(),
                is_volume: true,
            };
            match run_single_modal(term, app, ModalKind::P3OrP5Typed(gate))? {
                ModalDecision::Proceed => {}
                ModalDecision::QuitApp => return Ok(GateOutcome::QuitApp),
                ModalDecision::Cancel | ModalDecision::Pending => {
                    return Ok(GateOutcome::BackToWorkspace);
                }
            }
            gate_ack
                .entry(item.id.to_string())
                .and_modify(|ack| ack.volume_confirmed = true)
                .or_insert(GateAck {
                    purge_typed: false,
                    caution_confirmed: false,
                    volume_confirmed: true,
                    at: std::time::SystemTime::now(),
                });
        }
    }

    Ok(GateOutcome::Confirmed(gate_ack))
}
