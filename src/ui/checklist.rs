//! Renderer-agnostic interactive checklist state (core model shared by the Ratatui TUI).
//! Spec: docs/CLI-UX.md §3; gates: docs/SAFETY.md §2.

use crate::cli::Preset;
use crate::config::{PresetRuleConfig, PresetsConfig};
use crate::rules::Tier;
use crate::scan::RuleResult;
use std::collections::BTreeMap;

/// Documented preset cycle order (`safe -> regular -> full -> safe`).
pub const PRESET_CYCLE: [Preset; 3] = [Preset::Safe, Preset::Regular, Preset::Full];

/// Legacy report-only id list kept for backward compatibility.
/// Report-only rules are identified by `RuleResult::report_only` / `Tier::Report`.
const REPORT_ONLY_IDS: &[&str] = &[];

/// Per-row state (CLI-UX §3.3 + SAFETY §2). Renderer maps these to glyphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowState {
    /// Toggleable; `checked` is user-editable. Used for safe/caution/destructive-unlocked.
    Ready { checked: bool },
    /// Guard held (browser running, etc.): shown, unchecked by default, override allowed.
    /// A configured include may check it; P6 is still a gate concern.
    Guarded { reason: String, checked: bool },
    /// Destructive row outside `full`: visible, toggle refused.
    Locked,
    /// `applied == false` for a non-guard reason ("disabled in config", root missing).
    Disabled { reason: String },
    /// `~` report-only row (btrfs snapshots, D9): no checkbox, never selectable.
    ReportOnly,
}

/// One checklist row. Owns a *snapshot* of the display fields the renderer needs.
#[derive(Debug, Clone)]
pub struct Row {
    pub id: &'static str,
    pub title: &'static str,
    pub category: &'static str,
    pub tier: Tier,
    /// Display path (from RuleResult.location).
    pub location: String,
    /// Bytes the row contributes when selected (0 for report-only/disabled).
    pub bytes: u64,
    pub needs_sudo: bool,
    pub state: RowState,
}

impl Row {
    /// Whether this row currently counts toward the selection.
    pub fn is_selected(&self) -> bool {
        match &self.state {
            RowState::Ready { checked } => *checked,
            RowState::Guarded { checked, .. } => *checked,
            RowState::Locked | RowState::Disabled { .. } | RowState::ReportOnly => false,
        }
    }

    /// Whether `space` is allowed to change it (renderer hint; gates live elsewhere).
    pub fn is_toggleable(&self) -> bool {
        matches!(
            self.state,
            RowState::Ready { .. } | RowState::Guarded { .. }
        )
    }
}

/// Renderer-agnostic selection state over an ordered, tier-grouped row list.
#[derive(Debug, Clone)]
pub struct Selection {
    rows: Vec<Row>,
    cursor: usize,
    preset: Preset,
    presets: PresetsConfig,
    /// Sticky CLI-level unlock (SAFETY §2 bypass column). Configured preset
    /// defaults are reapplied after each `p` cycle.
    i_know_what_im_doing: bool,
}

/// Totals snapshot for the live bar (CLI-UX §3.4), computed by one pass, O(n).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Totals {
    pub selected_count: usize,
    pub selected_bytes: u64,
    pub guarded_count: usize,
    pub locked_count: usize,
}

/// One selected item handed to `build_plan` (ARCHITECTURE §3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selected {
    pub id: &'static str,
    pub bytes: u64,
    pub needs_sudo: bool,
    /// true when the user overrode a guard (drives P6 at the gate stage).
    pub guard_overridden: bool,
}

/// Tier ordering for row display: safe → caution → destructive (CLI-UX §3.1).
/// A private rank, deliberately NOT an `Ord` impl on `Tier` (Decision C):
/// `Tier` is also the JSON serialization tier and reordering it would leak
/// into other surfaces.
fn tier_rank(t: Tier) -> u8 {
    match t {
        Tier::Safe => 0,
        Tier::Caution => 1,
        Tier::Destructive => 2,
    }
}

/// Row-display sort key: `(is_report_only, tier_rank)` (CLI-UX §3.1).
///
/// Report-only rows sort **after** every non-report-only row regardless of the
/// `Tier` they carry: a report-only row has no `Tier` of its own yet (D9), so
/// it inherits whatever tier its rule declares and would otherwise be slotted
/// into that tier's group mid-list. `sort_by_key` is stable, so input order is
/// preserved within a group.
fn row_sort_key(row: &Row) -> (u8, u8) {
    let report_only = u8::from(matches!(row.state, RowState::ReportOnly));
    (report_only, tier_rank(row.tier))
}

impl Selection {
    /// Build from scan results. Rows are ordered safe → caution → destructive →
    /// report-only, stable within tier by input order (CLI-UX §3.1).
    ///
    /// `preset`: drives destructive lock/unlock + initial selection.
    /// `yes`: recorded but has NO effect on selection (SAFETY §2: `--yes` never
    ///        selects destructive). Kept in the signature so slice 2 can pass
    ///        flags uniformly and so a test can prove it is inert.
    /// `i_know_what_im_doing`: unlocks destructive rows (unchecked) even outside
    ///        `full` (SAFETY §2 bypass column). Sticky: it is stored on the
    ///        `Selection` and survives `cycle_preset` (a preset cycle re-applies
    ///        defaults, but the flag is a CLI-level unlock, not a per-preset
    ///        default).
    /// `guards`: guard-held reasons keyed by rule id; slice 2 supplies this from
    ///        `system/proc.rs`. Slice 1 passes an empty map in tests (or a
    ///        synthetic one). A map, not `Detect` (Decision A).
    pub fn new(
        results: &[RuleResult],
        preset: Preset,
        yes: bool,
        i_know_what_im_doing: bool,
        guards: &BTreeMap<&str, String>,
    ) -> Selection {
        Self::new_with_presets(
            results,
            preset,
            yes,
            i_know_what_im_doing,
            guards,
            &PresetsConfig::default(),
        )
    }

    /// Build a selection with user-configured per-preset defaults.
    pub fn new_with_presets(
        results: &[RuleResult],
        preset: Preset,
        yes: bool,
        i_know_what_im_doing: bool,
        guards: &BTreeMap<&str, String>,
        presets: &PresetsConfig,
    ) -> Selection {
        // `yes` is intentionally inert here (SAFETY §2 bypass applies at the
        // *gate*, not the checklist); name it so the intent is explicit.
        let _ = yes;

        let mut rows: Vec<Row> = results
            .iter()
            .map(|r| {
                let state = apply_config_defaults(
                    row_state_for(r, preset, i_know_what_im_doing, guards),
                    r.id,
                    presets.for_preset(preset),
                );
                Row {
                    id: r.id,
                    title: r.title,
                    category: r.category,
                    tier: r.tier,
                    location: r.location.clone(),
                    bytes: row_bytes(r),
                    needs_sudo: r.needs_sudo,
                    state,
                }
            })
            .collect();

        // Stable sort by (report-only last, tier rank), input order preserved
        // within a group. `sort_by_key` is stable, so no index key is needed.
        rows.sort_by_key(row_sort_key);

        Selection {
            rows,
            cursor: 0,
            preset,
            i_know_what_im_doing,
            presets: presets.clone(),
        }
    }

    /// Convenience for tests / slice 2 when no guards are held.
    pub fn from_results(results: &[RuleResult], preset: Preset) -> Selection {
        Selection::new(results, preset, false, false, &BTreeMap::new())
    }

    /// Test/advanced constructor: build directly from rows (drives report-only /
    /// disabled branches that no current rule produces). Keeps `new` thin.
    /// `i_know_what_im_doing` defaults to `false`; use [`Selection::new`] when
    /// the flag matters.
    pub fn from_rows(mut rows: Vec<Row>, preset: Preset) -> Selection {
        rows.sort_by_key(row_sort_key);
        Selection {
            rows,
            cursor: 0,
            preset,
            i_know_what_im_doing: false,
            presets: PresetsConfig::default(),
        }
    }

    // ---- cursor (semantics of Up/Down, Ctrl-P/N) ----

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Move the cursor up one row; clamps at the first row (no wrap:
    /// predictable). No-op on an empty list.
    pub fn move_up(&mut self) {
        if self.cursor > 0 {
            self.cursor -= 1;
        }
    }

    /// Move the cursor down one row; clamps at the last row (no wrap).
    /// No-op on an empty list.
    pub fn move_down(&mut self) {
        if self.cursor + 1 < self.rows.len() {
            self.cursor += 1;
        }
    }

    /// Move the cursor directly to `idx`, clamped to the row bounds.
    pub fn set_cursor(&mut self, idx: usize) {
        if self.rows.is_empty() {
            self.cursor = 0;
        } else {
            self.cursor = idx.min(self.rows.len() - 1);
        }
    }

    // ---- space ----

    /// Toggle the cursor row. No-op for Locked/Disabled/ReportOnly.
    /// For Guarded: toggles `checked` (P6 is enforced by the gate, not core).
    pub fn toggle_current(&mut self) {
        self.toggle_at(self.cursor);
    }

    /// Toggle row at `idx` if toggleable. No-op for Locked/Disabled/ReportOnly.
    pub fn toggle_at(&mut self, idx: usize) {
        let Some(row) = self.rows.get_mut(idx) else {
            return;
        };
        match &mut row.state {
            RowState::Ready { checked } => *checked = !*checked,
            RowState::Guarded { checked, .. } => *checked = !*checked,
            RowState::Locked | RowState::Disabled { .. } | RowState::ReportOnly => {}
        }
    }

    // ---- a / n / i ----

    /// `a`: check every Ready{Safe}. Leaves Caution, Locked, Guarded, Disabled,
    /// ReportOnly untouched.
    pub fn select_all_safe(&mut self) {
        for row in &mut self.rows {
            if row.tier == Tier::Safe
                && let RowState::Ready { checked } = &mut row.state
            {
                *checked = true;
            }
        }
    }

    /// `n`: uncheck every row (Ready|Guarded -> checked:false). Locked/Disabled/
    /// ReportOnly unchanged.
    pub fn select_none(&mut self) {
        for row in &mut self.rows {
            match &mut row.state {
                RowState::Ready { checked } | RowState::Guarded { checked, .. } => *checked = false,
                RowState::Locked | RowState::Disabled { .. } | RowState::ReportOnly => {}
            }
        }
    }

    /// `i`: invert every Ready row's checked bit (Safe+Caution+unlocked
    /// Destructive). Guarded/Locked/Disabled/ReportOnly untouched.
    pub fn invert(&mut self) {
        for row in &mut self.rows {
            if let RowState::Ready { checked } = &mut row.state {
                *checked = !*checked;
            }
        }
    }

    // ---- p ----

    /// Cycle safe -> regular -> full -> safe and RE-APPLY that preset's
    /// defaults (CLI-UX §3.2: "re-applies defaults; warns 'replaces your
    /// selection'"). The warning is the renderer's job; this method just
    /// replaces state.
    pub fn cycle_preset(&mut self) {
        let idx = PRESET_CYCLE
            .iter()
            .position(|&p| p == self.preset)
            .unwrap_or(0);
        let next = PRESET_CYCLE[(idx + 1) % PRESET_CYCLE.len()];
        self.set_preset(next);
    }

    /// Re-apply `preset`'s defaults, discarding manual selection.
    /// `i_know_what_im_doing` is sticky (see [`Selection::new`]): a preset cycle
    /// re-applies *preset* defaults, it does not revoke the CLI-level unlock.
    pub fn set_preset(&mut self, preset: Preset) {
        self.preset = preset;
        let i_know = self.i_know_what_im_doing;
        for row in &mut self.rows {
            row.state = apply_config_defaults(
                apply_preset_to_state(&row.state, row.tier, preset, i_know),
                row.id,
                self.presets.for_preset(preset),
            );
        }
    }

    pub fn preset(&self) -> Preset {
        self.preset
    }

    // ---- live totals (one O(n) pass; CLI-UX §3.4 "<16 ms pre-aggregated") ----

    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        for row in &self.rows {
            match &row.state {
                RowState::Ready { checked } => {
                    if *checked {
                        t.selected_count += 1;
                        t.selected_bytes += row.bytes;
                    }
                }
                RowState::Guarded { checked, .. } => {
                    t.guarded_count += 1;
                    if *checked {
                        t.selected_count += 1;
                        t.selected_bytes += row.bytes;
                    }
                }
                RowState::Locked => t.locked_count += 1,
                RowState::Disabled { .. } | RowState::ReportOnly => {}
            }
        }
        t
    }

    /// Number of rows currently selected.
    pub fn selected_count(&self) -> usize {
        self.totals().selected_count
    }

    /// Bytes the current selection would reclaim.
    pub fn selected_bytes(&self) -> u64 {
        self.totals().selected_bytes
    }

    /// Guarded rows, regardless of checked.
    pub fn guarded_count(&self) -> usize {
        self.totals().guarded_count
    }

    /// Locked rows.
    pub fn locked_count(&self) -> usize {
        self.totals().locked_count
    }

    // ---- enter ----

    /// Selected items in cursor/tier order. Empty selection -> empty Vec
    /// (renderer prints "nothing selected" and exits 0).
    pub fn selected(&self) -> Vec<Selected> {
        self.rows
            .iter()
            .filter(|r| r.is_selected())
            .map(|r| Selected {
                id: r.id,
                bytes: r.bytes,
                needs_sudo: r.needs_sudo,
                guard_overridden: matches!(r.state, RowState::Guarded { .. }),
            })
            .collect()
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// No selected rows.
    pub fn is_empty(&self) -> bool {
        !self.rows.iter().any(|r| r.is_selected())
    }
}

// ---------------------------------------------------------------------------
// Slice 2: the event loop (impure shell) + the pure key→intent seam.
// Spec: docs/CLI-UX.md §3.2 (keys) / §6 (exit codes); SAFETY §2 (abort gate).
// ---------------------------------------------------------------------------

/// What the event loop decided (see `run_interactive`). A later slice maps
/// these to exit codes: `Aborted` → 2 + `aborted, nothing was deleted`
/// (CLI-UX §6, SAFETY §2), `Accepted` → on to the gates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// `enter`: proceed with these items (possibly empty, CLI-UX §3.2).
    Accepted(Vec<Selected>),
    /// `esc` / `q` / Ctrl-C: abort, exit 2, nothing done.
    Aborted,
}

/// Bytes a row contributes when selected (0 when it cannot be selected).
fn row_bytes(r: &RuleResult) -> u64 {
    if r.applied && !r.report_only && !REPORT_ONLY_IDS.contains(&r.id) {
        r.info.bytes
    } else {
        0
    }
}

/// Initial row state from one scan result (SAFETY §2, normative matrix).
///
/// Precedence, deliberate and test-covered:
/// 1. report-only marker (D9), never selectable, wins over everything;
/// 2. `applied == false`, `Disabled` with its reason (the guard map cannot
///    promote a rule the scan never applied to a *selectable* state);
/// 3. guard held, `Guarded`, but **only** when the tier would otherwise be
///    selectable. A destructive row outside `full` stays `Locked` even when
///    guarded: SAFETY §2 ("destructive ... locked → unlocked-but-unchecked
///    under full") and CLI-UX §3.2 ("destructive rows: only when preset=full")
///    both say destructive is not toggleable outside `full`, and a guard must
///    never *widen* what is selectable.
/// 4. otherwise the tier/preset default.
fn row_state_for(
    r: &RuleResult,
    preset: Preset,
    i_know_what_im_doing: bool,
    guards: &BTreeMap<&str, String>,
) -> RowState {
    if r.report_only || REPORT_ONLY_IDS.contains(&r.id) {
        return RowState::ReportOnly;
    }
    if !r.applied {
        return RowState::Disabled {
            reason: r
                .reason
                .clone()
                .unwrap_or_else(|| "not applicable".to_string()),
        };
    }
    if let Some(reason) = guards.get(r.id) {
        // Destructive locking wins outside `full` (SAFETY §2 invariant).
        if r.tier == Tier::Destructive && preset != Preset::Full && !i_know_what_im_doing {
            return RowState::Locked;
        }
        return RowState::Guarded {
            reason: reason.clone(),
            checked: false,
        };
    }
    default_state_for(r.tier, preset, i_know_what_im_doing)
}

/// The default selection for a live, non-guarded, non-report-only row.
///
/// Transcribed from SAFETY §2:
/// - safe: checked by default in every preset (`--yes` is inert here)
/// - caution: unchecked by default
/// - destructive: locked outside `full`; unlocked-but-unchecked under `full`
///   or with `--i-know-what-im-doing`
///
/// User-configured includes/excludes are applied after this built-in baseline.
fn default_state_for(tier: Tier, preset: Preset, i_know_what_im_doing: bool) -> RowState {
    match tier {
        Tier::Safe => RowState::Ready { checked: true },
        Tier::Caution => RowState::Ready { checked: false },
        Tier::Destructive => {
            if preset == Preset::Full || i_know_what_im_doing {
                RowState::Ready { checked: false }
            } else {
                RowState::Locked
            }
        }
    }
}

/// Re-derive a row's state for a new preset, keeping guards intact.
///
/// `i_know_what_im_doing` is sticky across preset cycles (SAFETY §2 bypass is a
/// CLI-level unlock): destructive rows re-derive as unlocked-but-unchecked in
/// every preset when the flag is set. User-configured defaults are applied
/// after this state transition.
fn apply_preset_to_state(
    state: &RowState,
    tier: Tier,
    preset: Preset,
    i_know_what_im_doing: bool,
) -> RowState {
    match state {
        RowState::Guarded { reason, .. } => {
            // Same precedence as `row_state_for`: re-lock a guarded destructive
            // row if the new preset no longer allows toggling it.
            if tier == Tier::Destructive && preset != Preset::Full && !i_know_what_im_doing {
                return RowState::Locked;
            }
            RowState::Guarded {
                reason: reason.clone(),
                checked: false,
            }
        }

        RowState::Disabled { reason } => RowState::Disabled {
            reason: reason.clone(),
        },
        RowState::ReportOnly => RowState::ReportOnly,
        // Ready/Locked: recompute the preset default. `i_know_what_im_doing`
        // is sticky (a CLI-level unlock survives a preset cycle), the rest of
        // the state is a fresh default application (CLI-UX §3.2).
        RowState::Ready { .. } | RowState::Locked => {
            default_state_for(tier, preset, i_know_what_im_doing)
        }
    }
}

fn apply_config_defaults(state: RowState, id: &str, config: &PresetRuleConfig) -> RowState {
    let checked = if config.exclude.iter().any(|excluded| excluded == id) {
        Some(false)
    } else if config.include.iter().any(|included| included == id) {
        Some(true)
    } else {
        None
    };
    match (state, checked) {
        (RowState::Ready { .. }, Some(checked)) => RowState::Ready { checked },
        (RowState::Guarded { reason, .. }, Some(checked)) => RowState::Guarded { reason, checked },
        (state, _) => state,
    }
}
