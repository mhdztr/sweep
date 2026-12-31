//! Application state machine for the Ratatui tactile TUI.
//!
//! Pure state (no terminal I/O inside methods) so `view.rs` and `events.rs`
//! remain 100% testable with `ratatui::backend::TestBackend`.

use crate::cli::Preset;
use crate::cli::doctor::DoctorReport;
use crate::rules::Tier;
use crate::scan::top::TopScanResult;
use crate::scan::{RuleResult, ScanOutput};
use crate::state::HistoryRecord;
use crate::ui::Theme;
use crate::ui::checklist::Selection;
use crate::ui::motion::{AnimatedValue, BroomMode, BroomScene, MiniBroom, RowPulse};
use crate::ui::theme::Palette;
use crate::ui::tui::modals::ActiveModal;
use ratatui::layout::Rect;
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

/// Host metadata passed cleanly into `App` constructors.
#[derive(Debug, Clone)]
pub struct HostInfo {
    pub distro_name: String,
    pub hostname: String,
    pub root_total: u64,
    pub root_used: u64,
    pub home: PathBuf,
}

/// Top-level workspace tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Clean,
    DiskMap,
    History,
    Doctor,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Clean, Tab::DiskMap, Tab::History, Tab::Doctor];

    pub const fn label(self) -> &'static str {
        match self {
            Tab::Clean => "Clean",
            Tab::DiskMap => "Map",
            Tab::History => "History",
            Tab::Doctor => "Doctor",
        }
    }

    pub const fn number(self) -> &'static str {
        match self {
            Tab::Clean => "1",
            Tab::DiskMap => "2",
            Tab::History => "3",
            Tab::Doctor => "4",
        }
    }

    pub fn from_digit(c: char) -> Option<Self> {
        match c {
            '1' => Some(Tab::Clean),
            '2' => Some(Tab::DiskMap),
            '3' => Some(Tab::History),
            '4' => Some(Tab::Doctor),
            _ => None,
        }
    }
}

/// Focused pane inside the `Clean` tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    List,
    Inspector,
}

/// Lifecycle phase of the interactive `sweep clean` TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppPhase {
    Scanning,
    Workspace,
    Executing,
    Victory,
}

/// Outcome returned when the TUI exits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TuiExit {
    Proceed(Vec<crate::ui::checklist::Selected>),
    Abort,
}

/// Progress snapshot streamed during `AppPhase::Scanning`.
#[derive(Debug, Clone, Default)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
    pub discovered_bytes: u64,
    pub recent: Vec<(String, String)>, // (id, status/size)
}

/// Clickable hitboxes recorded during the most recent render frame.
#[derive(Debug, Clone, Default)]
pub struct HitMap {
    pub tabs: Vec<(Tab, Rect)>,
    pub presets: Vec<(Preset, Rect)>,
    pub rows: Vec<(usize, Rect)>, // (index in Selection::rows(), Rect)
    pub list_area: Option<Rect>,
    pub inspector_area: Option<Rect>,
    pub disk_rows: Vec<(usize, Rect)>,
    pub history_rows: Vec<(usize, Rect)>,
}

/// Interactive state for the `Disk Map` tab (`scan::top` explorer).
#[derive(Debug, Clone)]
pub struct DiskMapState {
    pub root: PathBuf,
    pub files_mode: bool,
    pub cursor: usize,
    pub result: Option<TopScanResult>,
    pub error: Option<String>,
    pub loaded: bool,
}

impl DiskMapState {
    pub fn new(home: PathBuf) -> Self {
        Self {
            root: home,
            files_mode: false,
            cursor: 0,
            result: None,
            error: None,
            loaded: false,
        }
    }
}

/// State for the `History` tab.
#[derive(Debug, Clone, Default)]
pub struct HistoryState {
    pub records: Vec<HistoryRecord>,
    pub malformed: usize,
    pub cursor: usize,
    pub loaded: bool,
}

/// Execution progress line rendered during `AppPhase::Executing`.
#[derive(Debug, Clone)]
pub struct ExecRowStatus {
    pub id: &'static str,
    pub state: ExecRowState,
    pub freed: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecRowState {
    Queued,
    Running,
    Done,
    Skipped,
    Error,
}

/// State for `AppPhase::Executing` and `AppPhase::Victory`.
#[derive(Debug, Clone, Default)]
pub struct ExecProgress {
    pub rows: Vec<ExecRowStatus>,
    pub done: usize,
    pub total: usize,
    pub freed_total: u64,
    pub throughput_samples: Vec<f64>,
    pub dry_run: bool,
    pub trash: bool,
    pub elapsed_secs: f32,
    pub victory_remaining: f32,
}

/// Central TUI application state.
pub struct App {
    pub phase: AppPhase,
    pub tab: Tab,
    pub focus: Focus,
    pub palette: Palette,
    pub reduce_motion: bool,
    pub show_help: bool,

    // Host metadata for header & disk bar.
    pub distro_name: String,
    pub hostname: String,
    pub root_total: u64,
    pub root_used: u64,
    pub home: PathBuf,
    pub scan_ms: u64,

    // Scan data + selection state.
    pub results: Vec<RuleResult>,
    pub selection: Selection,
    pub guards: BTreeMap<&'static str, String>,
    pub result_by_id: BTreeMap<&'static str, usize>,

    // Filtering + scroll.
    pub filter_active: bool,
    pub filter_query: String,
    pub list_scroll: usize,
    pub inspector_scroll: u16,

    // Sub-tab data (lazy-loaded on first visit in live mode).
    pub scan_progress: ScanProgress,
    pub disk_map: DiskMapState,
    pub history: HistoryState,
    pub doctor: Option<DoctorReport>,
    pub exec_progress: ExecProgress,

    // Motion & tactile animation state.
    pub broom: BroomScene,
    pub mini_broom: MiniBroom,
    pub selected_bytes_anim: AnimatedValue,
    pub discovered_bytes_anim: AnimatedValue,
    pub freed_bytes_anim: AnimatedValue,
    pub row_pulses: Vec<RowPulse>,
    pub preset_flash: f32,
    pub tick_count: u64,

    // Mouse hitboxes updated each frame.
    pub hit_map: HitMap,

    // Modal gate state (P1-P6).
    pub active_modal: Option<ActiveModal>,
    pub modal_queue: VecDeque<crate::ui::tui::modals::ModalKind>,

    // Exit signal.
    pub should_exit: Option<TuiExit>,
    pub status_hint: Option<String>,
}

impl App {
    pub fn new_scanning(
        host: HostInfo,
        total_rules: usize,
        theme: Theme,
        reduce_motion: bool,
    ) -> Self {
        let palette = Palette::new(theme.color, theme.unicode);
        let empty_sel = Selection::from_results(&[], Preset::Regular);
        Self {
            phase: AppPhase::Scanning,
            tab: Tab::Clean,
            focus: Focus::List,
            palette,
            reduce_motion,
            show_help: false,
            distro_name: host.distro_name,
            hostname: host.hostname,
            root_total: host.root_total,
            root_used: host.root_used,
            disk_map: DiskMapState::new(host.home.clone()),
            home: host.home,
            scan_ms: 0,
            results: Vec::new(),
            selection: empty_sel,
            guards: BTreeMap::new(),
            result_by_id: BTreeMap::new(),
            filter_active: false,
            filter_query: String::new(),
            list_scroll: 0,
            inspector_scroll: 0,
            scan_progress: ScanProgress {
                total: total_rules.max(1),
                ..Default::default()
            },
            history: HistoryState::default(),
            doctor: None,
            exec_progress: ExecProgress::default(),
            broom: BroomScene::new(BroomMode::Patrol, reduce_motion),
            mini_broom: MiniBroom::default(),
            selected_bytes_anim: AnimatedValue::new(0, reduce_motion),
            discovered_bytes_anim: AnimatedValue::new(0, reduce_motion),
            freed_bytes_anim: AnimatedValue::new(0, reduce_motion),
            row_pulses: Vec::new(),
            preset_flash: 0.0,
            tick_count: 0,
            hit_map: HitMap::default(),
            active_modal: None,
            modal_queue: VecDeque::new(),
            should_exit: None,
            status_hint: None,
        }
    }

    /// Construct an `App` straight in `Workspace` mode (great for tests & post-scan).
    pub fn from_scan(
        host: HostInfo,
        out: ScanOutput,
        selection: Selection,
        guards: BTreeMap<&'static str, String>,
        theme: Theme,
        reduce_motion: bool,
    ) -> Self {
        let mut app = Self::new_scanning(host, out.results.len(), theme, reduce_motion);
        app.finish_scan(out, selection, guards);
        app
    }

    pub fn finish_scan(
        &mut self,
        out: ScanOutput,
        selection: Selection,
        guards: BTreeMap<&'static str, String>,
    ) {
        self.scan_ms = out.totals.scan_ms;
        self.result_by_id = out
            .results
            .iter()
            .enumerate()
            .map(|(idx, r)| (r.id, idx))
            .collect();
        self.results = out.results;
        self.selection = selection;
        self.guards = guards;
        self.selected_bytes_anim =
            AnimatedValue::new(self.selection.selected_bytes(), self.reduce_motion);
        self.phase = AppPhase::Workspace;
        self.list_scroll = 0;
        self.inspector_scroll = 0;
    }

    /// Advance all animations deterministically by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.tick_count = self.tick_count.wrapping_add(1);
        match self.phase {
            AppPhase::Scanning => {
                let frac = self.scan_progress.done as f32 / self.scan_progress.total.max(1) as f32;
                self.broom.set_mode(BroomMode::Patrol);
                self.broom.step(dt, frac);
                self.discovered_bytes_anim.step(dt);
            }
            AppPhase::Workspace => {
                self.mini_broom.step(dt);
                self.selected_bytes_anim.step(dt);
                self.row_pulses.retain_mut(|p| p.step(dt));
                if let Some(modal) = &mut self.active_modal {
                    modal.anim.step(dt);
                }
                if self.preset_flash > 0.0 {
                    self.preset_flash = (self.preset_flash - dt).max(0.0);
                }
            }
            AppPhase::Executing => {
                let frac = self.exec_progress.done as f32 / self.exec_progress.total.max(1) as f32;
                self.broom.set_mode(BroomMode::Sweep);
                self.broom.step(dt, frac);
                self.freed_bytes_anim.step(dt);
                self.exec_progress.elapsed_secs += dt;
            }
            AppPhase::Victory => {
                self.broom.set_mode(BroomMode::Victory);
                self.broom.step(dt, 1.0);
                self.freed_bytes_anim.step(dt);
                if self.exec_progress.victory_remaining > 0.0 {
                    self.exec_progress.victory_remaining =
                        (self.exec_progress.victory_remaining - dt).max(0.0);
                }
            }
        }
    }

    /// Indices into `self.selection.rows()` matching the active `/` filter.
    pub fn visible_row_indices(&self) -> Vec<usize> {
        let query = self.filter_query.trim().to_ascii_lowercase();
        self.selection
            .rows()
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                if query.is_empty() {
                    return true;
                }
                row.id.to_ascii_lowercase().contains(&query)
                    || row.title.to_ascii_lowercase().contains(&query)
                    || row.category.to_ascii_lowercase().contains(&query)
                    || row.location.to_ascii_lowercase().contains(&query)
            })
            .map(|(idx, _)| idx)
            .collect()
    }

    /// Sync the tween target whenever selection changes.
    pub fn sync_selection_totals(&mut self) {
        self.selected_bytes_anim
            .set_target(self.selection.selected_bytes());
    }

    pub fn toggle_current(&mut self) {
        let cursor = self.selection.cursor();
        if let Some(row) = self.selection.rows().get(cursor) {
            let id = row.id;
            let was_toggleable = row.is_toggleable();
            self.selection.toggle_current();
            if was_toggleable {
                self.row_pulses.retain(|p| p.row_id != id);
                self.row_pulses.push(RowPulse::trigger(id));
                self.mini_broom.trigger(self.reduce_motion);
                self.status_hint = None;
            }
        }
        self.sync_selection_totals();
    }

    pub fn toggle_row_at(&mut self, row_idx: usize) {
        self.selection.set_cursor(row_idx);
        self.inspector_scroll = 0;
        self.toggle_current();
    }

    pub fn move_cursor_delta(&mut self, delta: isize) {
        let visible = self.visible_row_indices();
        if visible.is_empty() {
            return;
        }
        let pos = visible
            .iter()
            .position(|&idx| idx == self.selection.cursor())
            .unwrap_or(0) as isize;
        let next_pos = (pos + delta).clamp(0, visible.len() as isize - 1) as usize;
        self.selection.set_cursor(visible[next_pos]);
        self.inspector_scroll = 0;
    }

    pub fn jump_cursor_edge(&mut self, end: bool) {
        let visible = self.visible_row_indices();
        if let Some(&idx) = if end { visible.last() } else { visible.first() } {
            self.selection.set_cursor(idx);
            self.inspector_scroll = 0;
        }
    }

    pub fn set_preset(&mut self, preset: Preset) {
        self.selection.set_preset(preset);
        self.mini_broom.trigger(self.reduce_motion);
        self.preset_flash = if self.reduce_motion { 0.0 } else { 0.45 };
        self.status_hint = Some(format!("preset -> {} (defaults applied)", preset.as_str()));
        self.sync_selection_totals();
    }

    pub fn cycle_preset(&mut self) {
        self.selection.cycle_preset();
        let p = self.selection.preset();
        self.mini_broom.trigger(self.reduce_motion);
        self.preset_flash = if self.reduce_motion { 0.0 } else { 0.45 };
        self.status_hint = Some(format!("preset -> {} (defaults applied)", p.as_str()));
        self.sync_selection_totals();
    }

    /// Selected tier breakdown `(safe, caution, destructive)` bytes.
    pub fn selected_tier_bytes(&self) -> (u64, u64, u64) {
        let mut safe = 0u64;
        let mut caution = 0u64;
        let mut destructive = 0u64;
        for row in self.selection.rows() {
            if !row.is_selected() {
                continue;
            }
            match row.tier {
                Tier::Safe => safe = safe.saturating_add(row.bytes),
                Tier::Caution => caution = caution.saturating_add(row.bytes),
                Tier::Destructive => destructive = destructive.saturating_add(row.bytes),
            }
        }
        (safe, caution, destructive)
    }

    /// All reclaimable tier breakdown `(safe, caution, destructive)` bytes.
    pub fn reclaimable_tier_bytes(&self) -> (u64, u64, u64) {
        let mut safe = 0u64;
        let mut caution = 0u64;
        let mut destructive = 0u64;
        for r in &self.results {
            if !r.applied || r.report_only {
                continue;
            }
            match r.tier {
                Tier::Safe => safe = safe.saturating_add(r.info.bytes),
                Tier::Caution => caution = caution.saturating_add(r.info.bytes),
                Tier::Destructive => destructive = destructive.saturating_add(r.info.bytes),
            }
        }
        (safe, caution, destructive)
    }

    /// Highest-risk tier currently selected (drives subtle counter tint).
    pub fn highest_selected_tier(&self) -> Option<Tier> {
        let (safe, caution, destructive) = self.selected_tier_bytes();
        if destructive > 0 {
            Some(Tier::Destructive)
        } else if caution > 0 {
            Some(Tier::Caution)
        } else if safe > 0 {
            Some(Tier::Safe)
        } else {
            None
        }
    }

    /// Active scan result for the currently highlighted checklist row.
    pub fn current_result(&self) -> Option<&RuleResult> {
        let row = self.selection.rows().get(self.selection.cursor())?;
        let &idx = self.result_by_id.get(row.id)?;
        self.results.get(idx)
    }

    pub fn pulse_for(&self, id: &str) -> Option<&RowPulse> {
        self.row_pulses.iter().find(|p| p.row_id == id)
    }

    pub fn max_row_bytes(&self) -> u64 {
        self.selection
            .rows()
            .iter()
            .filter(|r| !matches!(r.state, crate::ui::checklist::RowState::ReportOnly))
            .map(|r| r.bytes)
            .max()
            .unwrap_or(0)
    }
}
