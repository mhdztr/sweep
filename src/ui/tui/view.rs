//! Pure immediate-mode Ratatui renderer for the `sweep` TUI.
//!
//! Layout priorities:
//! - Tidy breathing room (`Padding::horizontal(1)`, clean hairlines, zero clutter).
//! - ~90% crisp monochrome ink (`INK_BRIGHT`, `INK_BODY`, `INK_MUTED`, `INK_DIM`).
//! - ~10% surgical signal color ONLY on tier glyphs, badges, donut/disk slices,
//!   active risk counter, and victory/warning accents.
//! - Zero emoji (D13); every dynamic string passes `theme::sanitize` (D16).

use crate::cli::Preset;
use crate::rules::{Tier, display_path};
use crate::ui::art::{self, DiskSegments};
use crate::ui::checklist::{Row, RowState};
use crate::ui::format::format_bytes;
use crate::ui::table::truncate;
use crate::ui::theme::{self, sanitize};
use crate::ui::tui::app::{App, AppPhase, ExecRowState, Focus, HitMap, Tab};
use crate::ui::tui::widgets;
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, Padding, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState,
    Wrap,
};

/// Main frame entry point.
pub fn draw(frame: &mut Frame, app: &mut App) {
    app.hit_map = HitMap::default();
    let area = frame.area();
    if area.width < 20 || area.height < 10 {
        let p = Paragraph::new("Terminal too small (min 20x10)")
            .alignment(Alignment::Center)
            .style(app.palette.body());
        frame.render_widget(p, area);
        return;
    }

    match app.phase {
        AppPhase::Scanning => draw_scanning(frame, app, area),
        AppPhase::Workspace => draw_workspace(frame, app, area),
        AppPhase::Executing => draw_executing(frame, app, area, false),
        AppPhase::Victory => draw_executing(frame, app, area, true),
    }

    if let Some(modal) = &app.active_modal {
        crate::ui::tui::modals::draw_modal(frame, modal, area, app.palette);
    } else if app.show_help && app.phase == AppPhase::Workspace {
        draw_help_modal(frame, app, area);
    }
}

/// Centered live `Broom Patrol` scanning screen.
fn draw_scanning(frame: &mut Frame, app: &mut App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_inactive())
        .padding(Padding::horizontal(2))
        .title(Line::from(vec![
            Span::styled(" sweep ", pal.bright_bold()),
            Span::styled(format!("{} scanning ", sym.sep), pal.muted()),
        ]));

    let card_w = area.width.saturating_sub(4).clamp(44, 88);
    let card_h = 15u16.min(area.height.saturating_sub(2)).max(10);
    let card = centered_rect_fixed(card_w, card_h, area);
    let inner = block.inner(card);
    frame.render_widget(block, card);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // breathing space
            Constraint::Min(6),    // animated broom stage
            Constraint::Length(1), // spacer
            Constraint::Length(1), // progress bar
            Constraint::Length(1), // recent rules ticker
        ])
        .split(inner);

    // Broom Patrol animation.
    let scene_lines = app
        .broom
        .render_lines(chunks[1].width, chunks[1].height, pal);
    frame.render_widget(Paragraph::new(scene_lines), chunks[1]);

    // Progress bar + discovered counter.
    let prog = &app.scan_progress;
    let ratio = (prog.done as f64 / prog.total.max(1) as f64).clamp(0.0, 1.0);
    let count_text = format!(
        "  {}/{} rules  {}  {} found",
        prog.done,
        prog.total,
        sym.sep,
        format_bytes(app.discovered_bytes_anim.display())
    );
    let bar_w = (chunks[3].width as usize)
        .saturating_sub(count_text.len() + 2)
        .clamp(8, 36);
    let filled = (ratio * bar_w as f64).round() as usize;
    let empty = bar_w.saturating_sub(filled);
    let bar_line = Line::from(vec![
        Span::styled("[", pal.dim()),
        Span::styled(sym.bar_full.to_string().repeat(filled), pal.bright()),
        Span::styled(sym.bar_empty.to_string().repeat(empty), pal.dim()),
        Span::styled("]", pal.dim()),
        Span::styled(count_text, pal.body()),
    ]);
    frame.render_widget(Paragraph::new(bar_line), chunks[3]);

    // Recent rules completed ticker.
    let mut ticker_spans: Vec<Span<'static>> = Vec::new();
    for (idx, (id, status)) in prog.recent.iter().rev().take(3).enumerate() {
        if idx > 0 {
            ticker_spans.push(Span::raw("   "));
        }
        ticker_spans.push(Span::styled(format!("{} ", sym.check), pal.safe()));
        ticker_spans.push(Span::styled(sanitize(id, pal.unicode), pal.body()));
        if !status.is_empty() {
            ticker_spans.push(Span::styled(
                format!(" ({})", sanitize(status, pal.unicode)),
                pal.muted(),
            ));
        }
    }
    if ticker_spans.is_empty() {
        let spin = sym.spinner[(app.tick_count as usize / 2) % sym.spinner.len()];
        ticker_spans.push(Span::styled(format!("{spin} "), pal.bright()));
        ticker_spans.push(Span::styled("walking filesystem roots...", pal.muted()));
    }
    frame.render_widget(Paragraph::new(Line::from(ticker_spans)), chunks[4]);

    // Bottom hint.
    let hint_y = card.bottom().min(area.bottom().saturating_sub(1));
    if hint_y > card.y && hint_y < area.bottom() {
        let hint = Paragraph::new(Line::from(Span::styled("esc cancel", pal.muted())))
            .alignment(Alignment::Center);
        frame.render_widget(hint, Rect::new(area.x, hint_y, area.width, 1));
    }
}

/// Main 4-tab tactile workspace.
fn draw_workspace(frame: &mut Frame, app: &mut App, area: Rect) {
    let header_h = if area.width >= 68 && area.height >= 18 {
        5
    } else {
        3
    };
    let footer_h = if area.height >= 16 { 2 } else { 1 };
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(header_h), // tidy header card
            Constraint::Min(6),           // active tab body
            Constraint::Length(footer_h), // status bar + styled keycap guide
        ])
        .split(area);

    draw_header(frame, app, root[0]);
    match app.tab {
        Tab::Clean => draw_clean_tab(frame, app, root[1]),
        Tab::DiskMap => draw_disk_map_tab(frame, app, root[1]),
        Tab::History => draw_history_tab(frame, app, root[1]),
        Tab::Doctor => draw_doctor_tab(frame, app, root[1]),
    }
    draw_footer(frame, app, root[2]);
}

/// Sculpted monochrome wordmark + swishing mini-broom + tabs + segmented disk bar.
fn draw_header(frame: &mut Frame, app: &mut App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_inactive())
        .padding(Padding::horizontal(1));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let (reclaim_safe, reclaim_caution, reclaim_destructive) = app.reclaimable_tier_bytes();
    let segs = DiskSegments::from_root(
        app.root_total,
        app.root_used,
        reclaim_safe,
        reclaim_caution,
        reclaim_destructive,
    );
    let used_pct = if app.root_total == 0 {
        0
    } else {
        ((app.root_used as f64 / app.root_total as f64) * 100.0).round() as u64
    };
    let free_pct = 100u64.saturating_sub(used_pct);

    if inner.height >= 3 && inner.width >= 62 {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Length(34), Constraint::Min(28)])
            .split(inner);

        // Left: wordmark + tiny animated broom mascot.
        let wm = art::wordmark(pal.unicode);
        let broom = art::mini_broom(pal.unicode, app.mini_broom.is_swishing());
        let mut left_lines = Vec::with_capacity(3);
        for i in 0..3 {
            left_lines.push(Line::from(vec![
                Span::styled(wm[i], pal.bright_bold()),
                Span::raw("  "),
                Span::styled(broom[i], if i == 2 { pal.bright() } else { pal.muted() }),
            ]));
        }
        frame.render_widget(Paragraph::new(left_lines), cols[0]);

        // Right: row 1 = host + tabs; row 2 = segmented disk bar; row 3 = compact legend.
        let right_rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(cols[1]);

        let host_label = sanitize(
            &format!(
                "v{} {} {}",
                env!("CARGO_PKG_VERSION"),
                sym.sep,
                app.hostname
            ),
            pal.unicode,
        );
        let tab_spans = build_tab_spans(app, right_rows[0], &host_label);
        frame.render_widget(Paragraph::new(Line::from(tab_spans)), right_rows[0]);

        // Segmented disk bar.
        let pct_label = format!(" {used_pct}% used {} {free_pct}% free", sym.sep);
        let bar_w = (right_rows[1].width as usize)
            .saturating_sub(pct_label.len() + 6)
            .clamp(8, 36);
        let mut disk_spans = vec![Span::styled("DISK  ", pal.muted())];
        disk_spans.extend(segs.render_spans(bar_w, pal));
        disk_spans.push(Span::styled(pct_label, pal.body()));
        frame.render_widget(Paragraph::new(Line::from(disk_spans)), right_rows[1]);

        // Clean concise legend (monochrome kept + surgical tier totals).
        let kept = app
            .root_used
            .saturating_sub(reclaim_safe + reclaim_caution + reclaim_destructive);
        let legend = Line::from(vec![
            Span::styled("kept ", pal.muted()),
            Span::styled(format_bytes(kept), pal.body()),
            Span::raw("  "),
            Span::styled("+ ", pal.safe()),
            Span::styled(format_bytes(reclaim_safe), pal.body()),
            Span::raw("  "),
            Span::styled("! ", pal.caution()),
            Span::styled(format_bytes(reclaim_caution), pal.body()),
            Span::raw("  "),
            Span::styled("# ", pal.destructive()),
            Span::styled(format_bytes(reclaim_destructive), pal.body()),
        ]);
        frame.render_widget(Paragraph::new(legend), right_rows[2]);
    } else {
        // Compact 1-line header.
        let mut spans = vec![
            Span::styled(art::WORDMARK_COMPACT, pal.bright_bold()),
            Span::styled(format!(" {} ", sym.sep), pal.dim()),
        ];
        spans.extend(build_compact_tab_spans(app, inner));
        frame.render_widget(Paragraph::new(Line::from(spans)), inner);
    }
}

fn build_tab_spans(app: &mut App, area: Rect, host_label: &str) -> Vec<Span<'static>> {
    let pal = app.palette;
    let tabs_total_w: usize = Tab::ALL
        .iter()
        .map(|t| t.label().len() + 5)
        .sum::<usize>()
        .saturating_add(1);
    let show_host = area.width as usize >= host_label.len() + tabs_total_w + 2;

    let mut spans = Vec::new();
    let mut x = area.x;
    if show_host {
        spans.push(Span::styled(host_label.to_string(), pal.muted()));
        let pad = (area.width as usize).saturating_sub(host_label.len() + tabs_total_w);
        spans.push(Span::raw(" ".repeat(pad)));
        x = x.saturating_add((host_label.len() + pad) as u16);
    }
    for tab in Tab::ALL {
        let active = app.tab == tab;
        let text = format!("[{} {}]", tab.number(), tab.label());
        let w = text.len() as u16;
        app.hit_map.tabs.push((tab, Rect::new(x, area.y, w, 1)));
        let style = if active {
            if pal.color {
                pal.bright_bold().bg(theme::rgb(theme::SURFACE_HL))
            } else {
                pal.bright_bold().add_modifier(Modifier::REVERSED)
            }
        } else {
            pal.muted()
        };
        spans.push(Span::styled(text, style));
        spans.push(Span::raw(" "));
        x = x.saturating_add(w + 1);
    }
    spans
}

fn build_compact_tab_spans(app: &mut App, area: Rect) -> Vec<Span<'static>> {
    let pal = app.palette;
    let mut spans = Vec::new();
    let mut x = area.x.saturating_add(8);
    for tab in Tab::ALL {
        let active = app.tab == tab;
        let text = format!("[{}{}]", tab.number(), &tab.label()[..1]);
        let w = text.len() as u16;
        app.hit_map.tabs.push((tab, Rect::new(x, area.y, w, 1)));
        spans.push(Span::styled(
            text,
            if active {
                pal.bright_bold()
            } else {
                pal.muted()
            },
        ));
        spans.push(Span::raw(" "));
        x = x.saturating_add(w + 1);
    }
    spans
}

/// `[1] Clean` split-pane tab: Categories + Big Counter/Donut + Inspector.
fn draw_clean_tab(frame: &mut Frame, app: &mut App, area: Rect) {
    if area.width >= 82 {
        let left_pct = if area.width >= 104 { 56 } else { 52 };
        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(left_pct),
                Constraint::Percentage(100 - left_pct),
            ])
            .split(area);
        draw_categories_pane(frame, app, panes[0]);
        draw_right_pane(frame, app, panes[1]);
    } else {
        // Narrow terminal: toggle cleanly between List and Inspector with Tab.
        match app.focus {
            Focus::List => draw_categories_pane(frame, app, area),
            Focus::Inspector => draw_right_pane(frame, app, area),
        }
    }
}

fn draw_categories_pane(frame: &mut Frame, app: &mut App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let focused = app.focus == Focus::List;
    let border_style = if focused {
        pal.border_active()
    } else {
        pal.border_inactive()
    };

    let visible = app.visible_row_indices();
    let count_title = format!(" Categories ({}) ", visible.len());
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(border_style)
        .padding(Padding::horizontal(1))
        .title(Line::from(Span::styled(
            count_title,
            if focused {
                pal.bright_bold()
            } else {
                pal.body()
            },
        )));

    let inner = block.inner(area);
    app.hit_map.list_area = Some(area);
    frame.render_widget(block, area);

    // Record clickable preset pills on the top border line (right-aligned).
    let presets = [Preset::Safe, Preset::Regular, Preset::Full];
    let preset_labels = ["Safe", "Reg", "Full"];
    let pills_w: u16 = preset_labels
        .iter()
        .map(|l| l.len() as u16 + 2)
        .sum::<u16>()
        + 2;
    if area.width > pills_w + 22 {
        let mut px = area.right().saturating_sub(pills_w + 2);
        for (preset, label) in presets.into_iter().zip(preset_labels) {
            let active = app.selection.preset() == preset;
            let text = format!("[{label}]");
            let w = text.len() as u16;
            app.hit_map
                .presets
                .push((preset, Rect::new(px, area.y, w, 1)));
            let style = if active {
                if app.preset_flash > 0.0 && pal.color {
                    pal.safe().add_modifier(Modifier::BOLD)
                } else {
                    pal.bright_bold()
                }
            } else {
                pal.muted()
            };
            frame.render_widget(
                Paragraph::new(Span::styled(text, style)),
                Rect::new(px, area.y, w, 1),
            );
            px = px.saturating_add(w + 1);
        }
    }

    // Optional inline `/` filter bar when active or holding a query.
    let show_filter = app.filter_active || !app.filter_query.is_empty();
    let list_chunks = if show_filter {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(0), Constraint::Min(1)])
            .split(inner)
    };

    if show_filter {
        let cursor = if app.filter_active { "_" } else { "" };
        let filter_line = Line::from(vec![
            Span::styled("/ ", pal.bright_bold()),
            Span::styled(sanitize(&app.filter_query, pal.unicode), pal.bright()),
            Span::styled(cursor, pal.muted()),
            Span::styled("   (esc clear)", pal.dim()),
        ]);
        frame.render_widget(Paragraph::new(filter_line), list_chunks[0]);
    }

    let list_area = list_chunks[1];
    let rows = app.selection.rows();
    let max_bytes = app.max_row_bytes();

    // Build visual lines (group headings + row items), tracking cursor line index.
    enum VisualItem {
        Spacer,
        Header(char, &'static str, (u8, u8, u8)),
        Data(usize),
    }

    let mut items: Vec<VisualItem> = Vec::with_capacity(visible.len() + 8);
    let mut last_group: Option<u8> = None;
    let mut cursor_visual = 0usize;

    for &idx in &visible {
        let row = &rows[idx];
        let is_report = matches!(row.state, RowState::ReportOnly);
        let group_key = if is_report {
            3u8
        } else {
            match row.tier {
                Tier::Safe => 0,
                Tier::Caution => 1,
                Tier::Destructive => 2,
            }
        };
        if last_group != Some(group_key) {
            if last_group.is_some() {
                items.push(VisualItem::Spacer);
            }
            let (glyph, label, color) = match group_key {
                0 => ('+', "SAFE", theme::SAFE),
                1 => ('!', "CAUTION", theme::CAUTION),
                2 => ('#', "DESTRUCTIVE", theme::DESTRUCTIVE),
                _ => ('~', "REPORT-ONLY", theme::INFO),
            };
            items.push(VisualItem::Header(glyph, label, color));
            last_group = Some(group_key);
        }
        if idx == app.selection.cursor() {
            cursor_visual = items.len();
        }
        items.push(VisualItem::Data(idx));
    }

    if visible.is_empty() {
        let empty = Paragraph::new(Line::from(Span::styled(
            "no matching rules — press esc to clear filter",
            pal.muted(),
        )));
        frame.render_widget(empty, list_area);
        return;
    }

    // Ensure cursor is always scrolled comfortably into view.
    let viewport_h = list_area.height as usize;
    if cursor_visual < app.list_scroll {
        app.list_scroll = cursor_visual;
    } else if viewport_h > 0 && cursor_visual >= app.list_scroll + viewport_h {
        app.list_scroll = cursor_visual + 1 - viewport_h;
    }
    let max_scroll = items.len().saturating_sub(viewport_h);
    app.list_scroll = app.list_scroll.min(max_scroll);

    let show_bars = list_area.width >= 44;
    let bar_cells = if list_area.width >= 56 { 6 } else { 4 };

    for (dy, item) in items
        .iter()
        .skip(app.list_scroll)
        .take(viewport_h)
        .enumerate()
    {
        let y = list_area.y + dy as u16;
        let row_rect = Rect::new(list_area.x, y, list_area.width, 1);
        match item {
            VisualItem::Spacer => {}
            VisualItem::Header(glyph, label, color) => {
                let extra = if *label == "DESTRUCTIVE" && app.selection.locked_count() > 0 {
                    format!("  {} unlock with [Full]", sym.sep)
                } else {
                    String::new()
                };
                let line = Line::from(vec![
                    Span::styled(format!(" {glyph} "), pal.fg(*color)),
                    Span::styled(label.to_string(), pal.muted()),
                    Span::styled(extra, pal.dim()),
                ]);
                frame.render_widget(Paragraph::new(line), row_rect);
            }
            VisualItem::Data(row_idx) => {
                let row = &rows[*row_idx];
                app.hit_map.rows.push((*row_idx, row_rect));
                let is_cursor = *row_idx == app.selection.cursor();
                let line = render_clean_row(
                    row,
                    is_cursor,
                    list_area.width as usize,
                    max_bytes,
                    show_bars,
                    bar_cells,
                    app,
                );
                let mut p = Paragraph::new(line);
                if is_cursor {
                    p = p.style(pal.row_highlight());
                } else if let Some(pulse) = app.pulse_for(row.id)
                    && pulse.progress < 0.4
                    && pal.color
                {
                    p = p.style(ratatui::style::Style::default().bg(theme::rgb(theme::SURFACE_HL)));
                }
                frame.render_widget(p, row_rect);
            }
        }
    }

    // Subtle monochrome scrollbar when content overflows.
    if items.len() > viewport_h && viewport_h > 0 {
        let mut sb_state = ScrollbarState::new(items.len()).position(app.list_scroll);
        let sb = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .thumb_symbol(if pal.unicode { "┃" } else { "#" })
            .track_symbol(if pal.unicode { Some("│") } else { Some("|") })
            .begin_symbol(None)
            .end_symbol(None)
            .thumb_style(pal.muted())
            .track_style(pal.dim());
        let sb_area = Rect::new(
            area.right().saturating_sub(1),
            list_area.y,
            1,
            list_area.height,
        );
        frame.render_stateful_widget(sb, sb_area, &mut sb_state);
    }
}

fn render_clean_row(
    row: &Row,
    is_cursor: bool,
    width: usize,
    max_bytes: u64,
    show_bars: bool,
    bar_cells: usize,
    app: &App,
) -> Line<'static> {
    let pal = app.palette;
    let sym = pal.symbols();
    let is_report = matches!(row.state, RowState::ReportOnly);

    let marker = match row.state {
        RowState::Ready { checked: true } | RowState::Guarded { checked: true, .. } => "[x]",
        RowState::Ready { checked: false } => "[ ]",
        RowState::Guarded { checked: false, .. } => "[!]",
        RowState::Locked => "[#]",
        RowState::Disabled { .. } => "[-]",
        RowState::ReportOnly => "[~]",
    };
    let marker_style = match row.state {
        RowState::Ready { checked: true } => pal.safe(),
        RowState::Guarded { .. } => pal.caution(),
        RowState::Locked => pal.destructive(),
        RowState::Disabled { .. } => pal.dim(),
        RowState::ReportOnly => pal.info(),
        RowState::Ready { checked: false } => pal.muted(),
    };
    let tier_glyph = if is_report { "~" } else { row.tier.glyph() };
    let tier_style = pal.tier_style(row.tier, is_report);

    let tag: Option<(&'static str, ratatui::style::Style)> = match &row.state {
        RowState::Guarded { .. } => Some(("guard", pal.caution())),
        RowState::Locked => Some(("lock", pal.destructive())),
        RowState::Disabled { .. } => Some(("off", pal.dim())),
        RowState::ReportOnly => Some(("info", pal.info())),
        RowState::Ready { .. } if row.needs_sudo => Some(("sudo", pal.muted())),
        RowState::Ready { .. } => None,
    };

    let size_text = if row.bytes == 0 {
        "-".to_string()
    } else {
        format_bytes(row.bytes)
    };
    let size_w = size_text.len().max(7);
    let tag_w = tag.map_or(0, |(t, _)| t.len() + 2);
    let spark = app
        .pulse_for(row.id)
        .map(|p| p.spark_suffix(pal.unicode))
        .unwrap_or("");
    let spark_w = spark.chars().count();
    let bar_w = if show_bars { bar_cells + 2 } else { 0 };
    // prefix: "{cursor_bar} {marker} {tier} " = 8 cols
    let prefix_w = 8usize;
    let title_room = width
        .saturating_sub(prefix_w + tag_w + spark_w + bar_w + size_w + 2)
        .max(6);
    let title = truncate(&sanitize(row.title, pal.unicode), title_room, pal.unicode);
    let title_w = crate::ui::table::display_width(&title);
    let gap = width
        .saturating_sub(prefix_w + title_w + spark_w + tag_w + bar_w + size_w)
        .max(1);

    let lead = if is_cursor { sym.cursor_bar } else { " " };
    let title_style = if is_cursor {
        pal.bright_bold()
    } else if matches!(row.state, RowState::Disabled { .. }) {
        pal.dim()
    } else {
        pal.body()
    };

    let mut spans = vec![
        Span::styled(
            format!("{lead} "),
            if is_cursor { pal.bright() } else { pal.dim() },
        ),
        Span::styled(format!("{marker} "), marker_style),
        Span::styled(format!("{tier_glyph} "), tier_style),
        Span::styled(title, title_style),
    ];
    if !spark.is_empty() {
        spans.push(Span::styled(spark.to_string(), pal.bright()));
    }
    spans.push(Span::raw(" ".repeat(gap)));
    if let Some((t, st)) = tag {
        spans.push(Span::styled(format!("{t}  "), st));
    }
    if show_bars {
        let bar = if is_report {
            sym.hline.to_string().repeat(bar_cells)
        } else {
            art::weight_bar(row.bytes, max_bytes, bar_cells, pal.unicode)
        };
        let bar_style = if is_report {
            pal.dim()
        } else if row.is_selected() {
            tier_style
        } else {
            pal.muted()
        };
        spans.push(Span::styled(format!("{bar}  "), bar_style));
    }
    spans.push(Span::styled(
        format!("{size_text:>size_w$}"),
        if is_cursor || row.is_selected() {
            pal.bright()
        } else {
            pal.muted()
        },
    ));
    Line::from(spans)
}

/// Right column: `Selected to Free` (BigText + Braille Donut) and scrollable `Inspector`.
fn draw_right_pane(frame: &mut Frame, app: &mut App, area: Rect) {
    app.hit_map.inspector_area = Some(area);
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(9), Constraint::Min(6)])
        .split(area);

    draw_selected_card(frame, app, rows[0]);
    draw_inspector_card(frame, app, rows[1]);
}

fn draw_selected_card(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_inactive())
        .padding(Padding::horizontal(1))
        .title(Line::from(Span::styled(" Selected to Free ", pal.muted())));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let totals = app.selection.totals();
    let sudo_count = app
        .selection
        .selected()
        .iter()
        .filter(|s| s.needs_sudo)
        .count();
    let subtitle = if sudo_count > 0 {
        format!(
            "{} rules {} {sudo_count} sudo",
            totals.selected_count, sym.sep
        )
    } else {
        format!("{} rules selected", totals.selected_count)
    };
    let (sel_safe, sel_caution, sel_destructive) = app.selected_tier_bytes();
    let highest = app.highest_selected_tier();

    if inner.width >= 48 {
        let split = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
            .split(inner);
        widgets::render_big_bytes(
            split[0],
            frame.buffer_mut(),
            app.selected_bytes_anim.display(),
            highest,
            &subtitle,
            pal,
        );
        widgets::render_tier_donut(
            split[1],
            frame.buffer_mut(),
            sel_safe,
            sel_caution,
            sel_destructive,
            pal,
        );
    } else {
        let split = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(3), Constraint::Min(3)])
            .split(inner);
        widgets::render_big_bytes(
            split[0],
            frame.buffer_mut(),
            app.selected_bytes_anim.display(),
            highest,
            &subtitle,
            pal,
        );
        widgets::render_tier_donut(
            split[1],
            frame.buffer_mut(),
            sel_safe,
            sel_caution,
            sel_destructive,
            pal,
        );
    }
}

fn draw_inspector_card(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let focused = app.focus == Focus::Inspector;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(if focused {
            pal.border_active()
        } else {
            pal.border_inactive()
        })
        .padding(Padding::horizontal(1))
        .title(Line::from(vec![
            Span::styled(
                " Inspector ",
                if focused {
                    pal.bright_bold()
                } else {
                    pal.body()
                },
            ),
            Span::styled(if focused { "(scroll j/k)" } else { "(Tab)" }, pal.dim()),
        ]));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(row) = app.selection.rows().get(app.selection.cursor()) else {
        frame.render_widget(
            Paragraph::new(Span::styled("select a rule to inspect", pal.muted())),
            inner,
        );
        return;
    };
    let result = app.current_result();
    let is_report = matches!(row.state, RowState::ReportOnly);
    let tier_label = if is_report {
        "~ report"
    } else {
        match row.tier {
            Tier::Safe => "+ safe",
            Tier::Caution => "! caution",
            Tier::Destructive => "# destructive",
        }
    };
    let pass = if is_report {
        "read-only"
    } else if row.needs_sudo {
        "sudo pass"
    } else {
        "user pass"
    };

    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(vec![
        Span::styled(sanitize(row.id, pal.unicode), pal.bright_bold()),
        Span::raw("  "),
        Span::styled(
            format!("[{tier_label}]"),
            pal.tier_style(row.tier, is_report),
        ),
        Span::styled(format!("  {}  {pass}", sym.sep), pal.muted()),
    ]));
    lines.push(Line::from(Span::styled(
        widgets::rule_description(row.id),
        pal.body(),
    )));
    lines.push(Line::raw(""));

    lines.push(Line::from(vec![
        Span::styled("Path   ", pal.muted()),
        Span::styled(sanitize(&row.location, pal.unicode), pal.bright()),
    ]));
    if let Some(r) = result {
        lines.push(Line::from(vec![
            Span::styled("Size   ", pal.muted()),
            Span::styled(
                format!(
                    "{}  {}  {} items",
                    format_bytes(r.info.bytes),
                    sym.sep,
                    r.info.files
                ),
                pal.body(),
            ),
        ]));
        if let Some(note) = &r.info.note {
            lines.push(Line::from(vec![
                Span::styled("Note   ", pal.muted()),
                Span::styled(sanitize(note, pal.unicode), pal.body()),
            ]));
        }
    }

    // State callout banner when guarded / locked / disabled.
    match &row.state {
        RowState::Guarded { reason, .. } => {
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled("! guard  ", pal.caution()),
                Span::styled(sanitize(reason, pal.unicode), pal.caution()),
            ]));
        }
        RowState::Locked => {
            lines.push(Line::raw(""));
            lines.push(Line::from(Span::styled(
                "# locked — press p to switch to Full preset to unlock",
                pal.destructive(),
            )));
        }
        RowState::Disabled { reason } => {
            lines.push(Line::raw(""));
            lines.push(Line::from(vec![
                Span::styled("- off  ", pal.dim()),
                Span::styled(sanitize(reason, pal.unicode), pal.muted()),
            ]));
        }
        _ => {}
    }

    if let Some(r) = result
        && !r.info.samples.is_empty()
    {
        lines.push(Line::raw(""));
        lines.push(Line::from(Span::styled("Preview", pal.muted())));
        let total = r.info.samples.len();
        for (i, sample) in r.info.samples.iter().enumerate() {
            let branch = if i + 1 == total {
                sym.tree_end
            } else {
                sym.tree_mid
            };
            let shown = sanitize(&display_path(&app.home, sample), pal.unicode);
            lines.push(Line::from(vec![
                Span::styled(format!("{branch} "), pal.dim()),
                Span::styled(shown, pal.body()),
            ]));
        }
    }

    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((app.inspector_scroll, 0));
    frame.render_widget(p, inner);
}

/// `[2] Disk Map` tab — interactive `dust`-style horizontal bar explorer.
fn draw_disk_map_tab(frame: &mut Frame, app: &mut App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let mode_label = if app.disk_map.files_mode {
        "files"
    } else {
        "dirs"
    };
    let root_label = sanitize(&display_path(&app.home, &app.disk_map.root), pal.unicode);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_active())
        .padding(Padding::horizontal(1))
        .title(Line::from(vec![
            Span::styled(" Disk Map ", pal.bright_bold()),
            Span::styled(
                format!("{} {root_label} {} {mode_label} ", sym.sep, sym.sep),
                pal.muted(),
            ),
        ]));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if let Some(err) = &app.disk_map.error {
        frame.render_widget(
            Paragraph::new(Span::styled(sanitize(err, pal.unicode), pal.destructive())),
            inner,
        );
        return;
    }
    let Some(result) = &app.disk_map.result else {
        frame.render_widget(
            Paragraph::new(Span::styled("Scanning directory usage...", pal.muted())),
            inner,
        );
        return;
    };
    if result.entries.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled(
                "No entries found under this path.",
                pal.muted(),
            )),
            inner,
        );
        return;
    }

    let max_bytes = result.entries.first().map(|e| e.bytes).unwrap_or(1).max(1);
    let bar_w = (inner.width as usize / 3).clamp(10, 32);
    let vh = inner.height.saturating_sub(1) as usize;
    let start = app.disk_map.cursor.saturating_sub(vh.saturating_sub(1));

    for (dy, entry) in result.entries.iter().skip(start).take(vh).enumerate() {
        let idx = start + dy;
        let is_cursor = idx == app.disk_map.cursor;
        let rect = Rect::new(inner.x, inner.y + dy as u16, inner.width, 1);
        app.hit_map.disk_rows.push((idx, rect));

        let size_s = format_bytes(entry.bytes);
        let bar = art::weight_bar(entry.bytes, max_bytes, bar_w, pal.unicode);
        let shown_room = (inner.width as usize).saturating_sub(bar_w + 18).max(10);
        let shown = truncate(
            &sanitize(&display_path(&app.home, &entry.path), pal.unicode),
            shown_room,
            pal.unicode,
        );
        let lead = if is_cursor { sym.cursor_bar } else { " " };
        let line = Line::from(vec![
            Span::styled(
                format!("{lead} {:>2}. ", idx + 1),
                if is_cursor { pal.bright() } else { pal.muted() },
            ),
            Span::styled(
                format!("{size_s:>9}  "),
                if is_cursor {
                    pal.bright_bold()
                } else {
                    pal.body()
                },
            ),
            Span::styled(
                format!("{bar}  "),
                if is_cursor { pal.bright() } else { pal.muted() },
            ),
            Span::styled(
                shown,
                if is_cursor {
                    pal.bright_bold()
                } else {
                    pal.body()
                },
            ),
        ]);
        let mut p = Paragraph::new(line);
        if is_cursor {
            p = p.style(pal.row_highlight());
        }
        frame.render_widget(p, rect);
    }

    let hint = Line::from(Span::styled(
        format!(
            "  Enter drill down {} Backspace parent {} f toggle files/dirs {} {:.1}s",
            sym.sep,
            sym.sep,
            sym.sep,
            result.scan_ms as f64 / 1000.0
        ),
        pal.dim(),
    ));
    if inner.height >= 2 {
        frame.render_widget(
            Paragraph::new(hint),
            Rect::new(inner.x, inner.bottom().saturating_sub(1), inner.width, 1),
        );
    }
}

/// `[3] History` tab — `tui-bar-graph` freed trend + past runs table + detail card.
fn draw_history_tab(frame: &mut Frame, app: &mut App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(7), Constraint::Min(6)])
        .split(area);

    // Top trend chart.
    let chart_block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_inactive())
        .padding(Padding::horizontal(1))
        .title(Line::from(Span::styled(" Freed Trend ", pal.bright_bold())));
    let chart_inner = chart_block.inner(rows[0]);
    frame.render_widget(chart_block, rows[0]);

    let data: Vec<f64> = app
        .history
        .records
        .iter()
        .rev()
        .map(|r| r.freed_total as f64 / (1024.0 * 1024.0))
        .collect();
    if data.is_empty() {
        frame.render_widget(
            Paragraph::new(Span::styled("no cleanup history recorded yet", pal.muted())),
            chart_inner,
        );
    } else {
        widgets::render_bar_graph(chart_inner, frame.buffer_mut(), &data, pal);
    }

    // Bottom split: runs table | selected run breakdown.
    let bottom = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(52), Constraint::Percentage(48)])
        .split(rows[1]);

    let list_block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_active())
        .padding(Padding::horizontal(1))
        .title(Line::from(Span::styled(
            format!(" Runs ({}) ", app.history.records.len()),
            pal.bright_bold(),
        )));
    let list_inner = list_block.inner(bottom[0]);
    frame.render_widget(list_block, bottom[0]);

    for (i, rec) in app
        .history
        .records
        .iter()
        .take(list_inner.height as usize)
        .enumerate()
    {
        let is_cursor = i == app.history.cursor;
        let rect = Rect::new(list_inner.x, list_inner.y + i as u16, list_inner.width, 1);
        app.hit_map.history_rows.push((i, rect));
        let lead = if is_cursor { sym.cursor_bar } else { " " };
        let line = Line::from(vec![
            Span::styled(format!("{lead} "), pal.bright()),
            Span::styled(
                format!("{:<20} ", sanitize(&rec.ts, pal.unicode)),
                pal.body(),
            ),
            Span::styled(
                format!("{:<8} ", sanitize(&rec.preset, pal.unicode)),
                pal.muted(),
            ),
            Span::styled(format_bytes(rec.freed_total), pal.safe()),
        ]);
        let mut p = Paragraph::new(line);
        if is_cursor {
            p = p.style(pal.row_highlight());
        }
        frame.render_widget(p, rect);
    }

    let detail_block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_inactive())
        .padding(Padding::horizontal(1))
        .title(Line::from(Span::styled(" Breakdown ", pal.body())));
    let detail_inner = detail_block.inner(bottom[1]);
    frame.render_widget(detail_block, bottom[1]);

    if let Some(rec) = app.history.records.get(app.history.cursor) {
        let mut lines = vec![
            Line::from(vec![
                Span::styled("Total  ", pal.muted()),
                Span::styled(format_bytes(rec.freed_total), pal.safe()),
                Span::styled(
                    format!("  {}  {:.1}s", sym.sep, rec.duration_ms as f64 / 1000.0),
                    pal.muted(),
                ),
            ]),
            Line::raw(""),
        ];
        for item in &rec.items {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("{:<20} ", sanitize(&item.id, pal.unicode)),
                    pal.body(),
                ),
                Span::styled(format_bytes(item.freed), pal.bright()),
            ]));
        }
        frame.render_widget(
            Paragraph::new(lines).wrap(Wrap { trim: false }),
            detail_inner,
        );
    } else {
        frame.render_widget(
            Paragraph::new(Span::styled("select a run to inspect", pal.muted())),
            detail_inner,
        );
    }
}

/// `[4] Doctor` tab — monochrome diagnostics card with surgical status pills.
fn draw_doctor_tab(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.palette;
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_active())
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(
            " Environment Diagnostics ",
            pal.bright_bold(),
        )));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let Some(report) = &app.doctor else {
        frame.render_widget(
            Paragraph::new(Span::styled("loading diagnostics...", pal.muted())),
            inner,
        );
        return;
    };

    let rows = [
        ("host", report.host.as_str()),
        ("filesystem", report.filesystem.as_str()),
        ("package", report.package.as_str()),
        ("sudo", report.sudo.as_str()),
        ("desktop", report.desktop.as_str()),
        ("snapper", report.snapper.as_str()),
        ("containers", report.containers.as_str()),
        ("flatpak", report.flatpak.as_str()),
        ("rules", report.rules.as_str()),
        ("config", report.config.as_str()),
    ];
    let mut lines = vec![Line::raw("")];
    for (k, v) in rows {
        let (pill, st) = if v.starts_with("unavailable") {
            ("[OFF ]", pal.muted())
        } else if v.contains("could not") {
            ("[WARN]", pal.caution())
        } else {
            ("[OK  ]", pal.safe())
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{pill} "), st),
            Span::styled(format!("{k:<12}"), pal.muted()),
            Span::styled(sanitize(v, pal.unicode), pal.body()),
        ]));
    }
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

/// Animated live clutter-clearing `Sweep` & `Victory` screen.
fn draw_executing(frame: &mut Frame, app: &App, area: Rect, victory: bool) {
    let pal = app.palette;
    let sym = pal.symbols();
    let title = if victory {
        format!(" {} complete ", sym.spark)
    } else if app.exec_progress.dry_run {
        " dry-run preview ".to_string()
    } else {
        " sweeping ".to_string()
    };
    let border_style = if victory {
        pal.safe()
    } else {
        pal.border_active()
    };
    let card_w = area.width.saturating_sub(4).clamp(44, 88);
    let card_h = (area.height.saturating_sub(2)).clamp(12, 22);
    let card = centered_rect_fixed(card_w, card_h, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(border_style)
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(title, border_style)));
    let inner = block.inner(card);
    frame.render_widget(block, card);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(7), // animated broom clearing clutter
            Constraint::Length(1),
            Constraint::Length(1), // progress gauge
            Constraint::Length(1),
            Constraint::Min(3), // per-rule timeline
        ])
        .split(inner);

    let scene = app
        .broom
        .render_lines(chunks[1].width, chunks[1].height, pal);
    frame.render_widget(Paragraph::new(scene), chunks[1]);

    let ep = &app.exec_progress;
    let ratio = if victory {
        1.0
    } else {
        (ep.done as f64 / ep.total.max(1) as f64).clamp(0.0, 1.0)
    };
    let stats = format!(
        "  {:.0}% {} {} freed {} {:.1}s",
        ratio * 100.0,
        sym.sep,
        format_bytes(app.freed_bytes_anim.display()),
        sym.sep,
        ep.elapsed_secs
    );
    let bar_w = (chunks[3].width as usize)
        .saturating_sub(stats.len() + 2)
        .clamp(8, 36);
    let filled = (ratio * bar_w as f64).round() as usize;
    let empty = bar_w.saturating_sub(filled);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("[", pal.dim()),
            Span::styled(
                sym.bar_full.to_string().repeat(filled),
                if victory { pal.safe() } else { pal.bright() },
            ),
            Span::styled(sym.bar_empty.to_string().repeat(empty), pal.dim()),
            Span::styled("]", pal.dim()),
            Span::styled(stats, if victory { pal.safe() } else { pal.body() }),
        ])),
        chunks[3],
    );

    let mut lines = Vec::new();
    for r in &ep.rows {
        let (glyph, st) = match r.state {
            ExecRowState::Done => (sym.check, pal.safe()),
            ExecRowState::Running => (
                sym.spinner[(app.tick_count as usize / 2) % sym.spinner.len()],
                pal.bright(),
            ),
            ExecRowState::Skipped => ("-", pal.caution()),
            ExecRowState::Error => (sym.cross, pal.destructive()),
            ExecRowState::Queued => ("·", pal.dim()),
        };
        let glyph_s = if pal.unicode {
            glyph
        } else if r.state == ExecRowState::Queued {
            "."
        } else {
            glyph
        };
        let detail = if r.freed > 0 {
            format!("{} freed", format_bytes(r.freed))
        } else {
            sanitize(&r.detail, pal.unicode)
        };
        lines.push(Line::from(vec![
            Span::styled(format!("[{glyph_s}] "), st),
            Span::styled(format!("{:<22} ", sanitize(r.id, pal.unicode)), pal.body()),
            Span::styled(detail, pal.muted()),
        ]));
    }
    frame.render_widget(Paragraph::new(lines), chunks[5]);
}

/// Build visually distinct `[Key] description` spans so hotkeys and labels never blur together.
fn keycap_spans(pairs: &[(&str, &str)], pal: crate::ui::theme::Palette) -> Vec<Span<'static>> {
    let key_style = if pal.color {
        pal.bright_bold().bg(theme::rgb(theme::SURFACE_HL))
    } else {
        pal.bright_bold()
    };
    let mut spans = vec![Span::raw(" ")];
    for (i, &(key, desc)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(format!("[{key}]"), key_style));
        spans.push(Span::styled(format!(" {desc}"), pal.muted()));
    }
    spans
}

/// Crystal-clear 2-line footer: status summary above, styled contextual keycap badges below.
fn draw_footer(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.palette;
    let sym = pal.symbols();
    let totals = app.selection.totals();

    let status_text = if let Some(msg) = &app.status_hint {
        sanitize(msg, pal.unicode)
    } else {
        format!(
            " {} selected {} {}  {}  {} guarded {} {} locked",
            totals.selected_count,
            sym.sep,
            format_bytes(totals.selected_bytes),
            sym.sep,
            totals.guarded_count,
            sym.sep,
            totals.locked_count
        )
    };
    let preset_tag = format!("preset: {} ", app.selection.preset().as_str());
    let status_style = if app.status_hint.is_some() {
        pal.caution()
    } else {
        pal.body()
    };

    let pairs: &[(&str, &str)] = match app.tab {
        Tab::Clean if app.filter_active => &[
            ("Type", "filter"),
            ("Up/Dn", "move"),
            ("Enter", "keep"),
            ("Esc", "clear"),
        ],
        Tab::Clean if area.width >= 106 => &[
            ("Space", "toggle"),
            ("a", "all-safe"),
            ("n", "none"),
            ("p", "preset"),
            ("/", "search"),
            ("Tab", "inspect"),
            ("Enter", "clean"),
            ("?", "help"),
            ("q", "quit"),
        ],
        Tab::Clean => &[
            ("Space", "toggle"),
            ("p", "preset"),
            ("/", "search"),
            ("Enter", "clean"),
            ("?", "help"),
            ("q", "quit"),
        ],
        Tab::DiskMap => &[
            ("j/k", "move"),
            ("Enter", "open dir"),
            ("Bksp", "parent"),
            ("f", "files/dirs"),
            ("1-4", "tabs"),
            ("q", "quit"),
        ],
        Tab::History => &[("j/k", "select run"), ("1-4", "tabs"), ("q", "quit")],
        Tab::Doctor => &[("1-4", "tabs"), ("q", "quit")],
    };

    if area.height >= 2 {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Length(1)])
            .split(area);
        let pad = (rows[0].width as usize).saturating_sub(status_text.len() + preset_tag.len());
        let status_line = Line::from(vec![
            Span::styled(status_text, status_style),
            Span::raw(" ".repeat(pad)),
            Span::styled(preset_tag, pal.dim()),
        ]);
        frame.render_widget(Paragraph::new(status_line), rows[0]);
        frame.render_widget(
            Paragraph::new(Line::from(keycap_spans(pairs, pal))),
            rows[1],
        );
    } else {
        frame.render_widget(Paragraph::new(Line::from(keycap_spans(pairs, pal))), area);
    }
}

/// Centered monochrome `?` keymap overlay.
fn draw_help_modal(frame: &mut Frame, app: &App, area: Rect) {
    let pal = app.palette;
    let w = 58u16.min(area.width.saturating_sub(4));
    let h = 15u16.min(area.height.saturating_sub(2));
    let rect = centered_rect_fixed(w, h, area);
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.border_active())
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(" Keys ", pal.bright_bold())));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let pairs = [
        ("Up / Down / j / k", "Move cursor"),
        ("g / G / PgUp / PgDn", "Jump top / bottom / page"),
        ("Space / Click", "Toggle selected rule"),
        ("a / n / i", "All safe / None / Invert"),
        ("p / [Safe|Reg|Full]", "Cycle or pick preset"),
        ("/", "Live filter rules"),
        ("Tab", "Focus Inspector (scroll tree)"),
        ("1 - 4", "Switch Clean / Map / Hist / Doc"),
        ("Enter", "Proceed to confirmation gates"),
        ("Esc / q / Ctrl-C", "Abort (nothing is deleted)"),
        ("?", "Toggle this help"),
    ];
    let lines: Vec<Line<'static>> = pairs
        .into_iter()
        .map(|(k, v)| {
            Line::from(vec![
                Span::styled(format!("{k:<22}"), pal.bright()),
                Span::styled(v, pal.body()),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Helper: centered fixed-size rectangle clamped inside `outer`.
pub fn centered_rect_fixed(width: u16, height: u16, outer: Rect) -> Rect {
    let w = width.min(outer.width);
    let h = height.min(outer.height);
    let x = outer.x + outer.width.saturating_sub(w) / 2;
    let y = outer.y + outer.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}
