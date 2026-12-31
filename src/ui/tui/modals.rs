//! Tactile Ratatui modal gates (`P1`–`P6`) over a dimmed workspace backdrop.
//!
//! Enforces `docs/SAFETY.md` §2 inside the single cohesive TUI session:
//! - `P6` Guard override (amber): only `y`/`Y` proceeds; cancel is default.
//! - `P2` Caution / orphan list (amber): scrollable candidate/package list.
//! - `P1` Summary gate (crisp white; coral note if destructive included).
//! - `P3` Destructive `PURGE` (coral double border): interactive `[P][U][R][G][E]`
//!   letter-slot boxes + horizontal shake flash on mistype.
//! - `P5` Docker/Podman `volumes` (coral double border): same slot-box UX.
//! - `P4` Sudo elevation preview (amber): right before suspending for OS prompt.

use crate::ui::confirm::{ConfirmItem, GuardConfirmItem, RuleConfirmItem};
use crate::ui::format::format_bytes;
use crate::ui::motion::ModalAnim;
use crate::ui::theme::{self, Palette, sanitize};
use crate::ui::tui::view::centered_rect_fixed;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::{Alignment, Constraint, Direction, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph, Wrap};

/// Typed confirmation modal payload (`P3` = `"PURGE"`, `P5` = `"volumes"`).
#[derive(Debug, Clone)]
pub struct TypedGate {
    pub id: &'static str,
    pub title: String,
    pub bytes: u64,
    pub files: u64,
    pub note: Option<String>,
    pub samples: Vec<String>,
    pub expected: &'static str,
    pub typed: String,
    pub is_volume: bool,
}

/// Active modal gate shown over the workspace.
#[derive(Debug, Clone)]
pub enum ModalKind {
    P6Guard {
        items: Vec<GuardConfirmItem>,
    },
    P2Caution {
        item: RuleConfirmItem,
        entries: Vec<String>,
        scroll: usize,
        is_coredump: bool,
        trash: bool,
    },
    P1Summary {
        items: Vec<ConfirmItem>,
        destructive_count: usize,
    },
    P3OrP5Typed(TypedGate),
    P4Sudo {
        items: Vec<ConfirmItem>,
    },
}

/// Live modal state including entrance fade & mistype shake animation.
#[derive(Debug, Clone)]
pub struct ActiveModal {
    pub kind: ModalKind,
    pub anim: ModalAnim,
}

impl ActiveModal {
    pub fn new(kind: ModalKind, reduce_motion: bool) -> Self {
        Self {
            kind,
            anim: ModalAnim::open(reduce_motion),
        }
    }
}

/// Outcome of sending a key event to the active modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalDecision {
    Pending,
    Proceed,
    /// Closes the modal and returns cleanly to the workspace selection list.
    Cancel,
    /// Exits the entire program (`Ctrl-C`) with abort semantics (exit 2).
    QuitApp,
}

/// Pure key handler for all modal gates.
pub fn handle_modal_key(modal: &mut ActiveModal, key: KeyEvent) -> ModalDecision {
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return ModalDecision::QuitApp;
    }

    match &mut modal.kind {
        ModalKind::P6Guard { .. } | ModalKind::P1Summary { .. } | ModalKind::P4Sudo { .. } => {
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => ModalDecision::Proceed,
                KeyCode::Enter
                | KeyCode::Esc
                | KeyCode::Char('q')
                | KeyCode::Char('n')
                | KeyCode::Char('N') => ModalDecision::Cancel,
                _ => ModalDecision::Pending,
            }
        }
        ModalKind::P2Caution {
            scroll,
            entries,
            item,
            ..
        } => {
            let total_lines = entries.len().max(item.samples.len());
            match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => ModalDecision::Proceed,
                KeyCode::Up | KeyCode::Char('k') => {
                    *scroll = scroll.saturating_sub(1);
                    ModalDecision::Pending
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    if *scroll + 1 < total_lines {
                        *scroll += 1;
                    }
                    ModalDecision::Pending
                }
                KeyCode::PageUp => {
                    *scroll = scroll.saturating_sub(8);
                    ModalDecision::Pending
                }
                KeyCode::PageDown => {
                    *scroll = (*scroll + 8).min(total_lines.saturating_sub(1));
                    ModalDecision::Pending
                }
                KeyCode::Enter
                | KeyCode::Esc
                | KeyCode::Char('q')
                | KeyCode::Char('n')
                | KeyCode::Char('N') => ModalDecision::Cancel,
                _ => ModalDecision::Pending,
            }
        }
        ModalKind::P3OrP5Typed(gate) => match key.code {
            KeyCode::Esc => ModalDecision::Cancel,
            KeyCode::Backspace => {
                gate.typed.pop();
                ModalDecision::Pending
            }
            KeyCode::Enter => {
                if gate.typed == gate.expected {
                    ModalDecision::Proceed
                } else {
                    modal.anim.trigger_shake();
                    ModalDecision::Pending
                }
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                let next_idx = gate.typed.len();
                if let Some(expected_ch) = gate.expected.chars().nth(next_idx) {
                    if c == expected_ch {
                        gate.typed.push(c);
                    } else {
                        // Wrong character -> crisp tactile shake + coral flash!
                        modal.anim.trigger_shake();
                    }
                } else {
                    modal.anim.trigger_shake();
                }
                ModalDecision::Pending
            }
            _ => ModalDecision::Pending,
        },
    }
}

/// Render the active modal centered over a softly dimmed backdrop.
pub fn draw_modal(frame: &mut Frame, modal: &ActiveModal, area: Rect, pal: Palette) {
    // Subtle backdrop dimming (color mode only; pure B&W relies on Clear + crisp border).
    if pal.color {
        let buf = frame.buffer_mut();
        for y in area.y..area.bottom() {
            for x in area.x..area.right() {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_fg(theme::rgb(theme::INK_DIM));
                    cell.set_bg(theme::rgb(theme::SURFACE_DIM));
                }
            }
        }
    }

    let shake = modal.anim.shake_offset();
    match &modal.kind {
        ModalKind::P6Guard { items } => draw_p6(frame, items, area, pal),
        ModalKind::P2Caution {
            item,
            entries,
            scroll,
            is_coredump,
            trash,
        } => draw_p2(
            frame,
            item,
            entries,
            *scroll,
            *is_coredump,
            *trash,
            area,
            pal,
        ),
        ModalKind::P1Summary {
            items,
            destructive_count,
        } => draw_p1(frame, items, *destructive_count, area, pal),
        ModalKind::P3OrP5Typed(gate) => {
            draw_typed_gate(frame, gate, shake, modal.anim.is_flashing(), area, pal)
        }
        ModalKind::P4Sudo { items } => draw_p4(frame, items, area, pal),
    }
}

fn shift_rect(rect: Rect, dx: i16, bounds: Rect) -> Rect {
    let nx = (rect.x as i16 + dx).clamp(
        bounds.x as i16,
        bounds.right().saturating_sub(rect.width) as i16,
    ) as u16;
    Rect::new(nx, rect.y, rect.width, rect.height)
}

fn draw_p6(frame: &mut Frame, items: &[GuardConfirmItem], area: Rect, pal: Palette) {
    let h = (items.len() as u16 + 7).clamp(9, area.height.saturating_sub(2));
    let rect = centered_rect_fixed(60, h, area);
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.caution())
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(
            " ! RUNNING APP GUARD (P6) ",
            pal.caution(),
        )));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let mut lines = vec![
        Line::from(Span::styled(
            "Selected caches belong to running applications:",
            pal.bright(),
        )),
        Line::raw(""),
    ];
    for it in items {
        lines.push(Line::from(vec![
            Span::styled("  ! ", pal.caution()),
            Span::styled(format!("{:<18} ", it.id), pal.bright()),
            Span::styled(sanitize(&it.reason, pal.unicode), pal.body()),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("[y] ", pal.caution()),
        Span::styled("Continue anyway    ", pal.body()),
        Span::styled("[Esc/Enter] ", pal.bright()),
        Span::styled("back to list", pal.muted()),
    ]));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
}

#[allow(clippy::too_many_arguments)]
fn draw_p2(
    frame: &mut Frame,
    item: &RuleConfirmItem,
    entries: &[String],
    scroll: usize,
    is_coredump: bool,
    trash: bool,
    area: Rect,
    pal: Palette,
) {
    let sym = pal.symbols();
    let list_len = if !entries.is_empty() {
        entries.len()
    } else {
        item.samples.len()
    };
    let h = (list_len as u16 + 10).clamp(11, area.height.saturating_sub(2).min(22));
    let rect = centered_rect_fixed(68, h, area);
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.caution())
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(
            format!(" ! CAUTION {} {} ", sym.sep, item.id),
            pal.caution(),
        )));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(2),
            Constraint::Length(2),
        ])
        .split(inner);

    let mut hdr = vec![Line::from(vec![
        Span::styled(sanitize(item.title, pal.unicode), pal.bright_bold()),
        Span::styled(
            format!(
                "  {}  {}  {}  {} candidates",
                sym.sep,
                format_bytes(item.bytes),
                sym.sep,
                item.files
            ),
            pal.body(),
        ),
    ])];
    if is_coredump {
        hdr.push(Line::from(Span::styled(
            if trash {
                "User coredumps may aid crash analysis (will be staged in trash)."
            } else {
                "User coredumps may aid crash analysis."
            },
            pal.caution(),
        )));
    } else if item.id == "orphans" {
        hdr.push(Line::from(Span::styled(
            "Removing orphans also removes their unused dependencies.",
            pal.caution(),
        )));
    } else if let Some(note) = &item.note {
        hdr.push(Line::from(Span::styled(
            sanitize(note, pal.unicode),
            pal.muted(),
        )));
    } else if item.needs_sudo {
        hdr.push(Line::from(Span::styled(
            "Requires the batched system (sudo) pass.",
            pal.muted(),
        )));
    }
    frame.render_widget(Paragraph::new(hdr), chunks[0]);

    let source: Vec<String> = if !entries.is_empty() {
        entries.to_vec()
    } else {
        item.samples.clone()
    };
    let vh = chunks[1].height as usize;
    let list_lines: Vec<Line<'static>> = source
        .iter()
        .skip(scroll)
        .take(vh)
        .map(|s| {
            Line::from(vec![
                Span::styled(format!("  {} ", sym.arrow), pal.dim()),
                Span::styled(sanitize(s, pal.unicode), pal.body()),
            ])
        })
        .collect();
    frame.render_widget(Paragraph::new(list_lines), chunks[1]);

    let page_hint = if source.len() > vh {
        format!(
            "showing {}-{} of {}  (j/k scroll)",
            scroll + 1,
            (scroll + vh).min(source.len()),
            source.len()
        )
    } else {
        String::new()
    };
    let footer = vec![
        Line::from(Span::styled(page_hint, pal.dim())),
        Line::from(vec![
            Span::styled("[y] ", pal.caution()),
            Span::styled("Confirm rule    ", pal.body()),
            Span::styled("[Esc/Enter] ", pal.bright()),
            Span::styled("back to list", pal.muted()),
        ]),
    ];
    frame.render_widget(Paragraph::new(footer), chunks[2]);
}

fn draw_p1(
    frame: &mut Frame,
    items: &[ConfirmItem],
    destructive_count: usize,
    area: Rect,
    pal: Palette,
) {
    let sym = pal.symbols();
    let total_bytes: u64 = items.iter().map(|i| i.bytes).sum();
    let all_trash = items.iter().all(|i| i.trash);
    let sudo_count = items.iter().filter(|i| i.needs_sudo).count();
    let noun = if items.len() == 1 {
        "category"
    } else {
        "categories"
    };
    let action = if all_trash {
        "will be staged in trash"
    } else {
        "will be deleted"
    };
    let border_st = if destructive_count > 0 {
        pal.caution()
    } else {
        pal.border_active()
    };

    let rect = centered_rect_fixed(56, 11, area);
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(border_st)
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(
            " Confirm Cleanup ",
            pal.bright_bold(),
        )));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let mut lines = vec![
        Line::raw(""),
        Line::from(vec![
            Span::styled(format!("{} {noun}", items.len()), pal.bright_bold()),
            Span::styled(format!(" {} ", sym.sep), pal.muted()),
            Span::styled(format_bytes(total_bytes), pal.bright_bold()),
            Span::styled(format!(" {action}"), pal.body()),
        ]),
    ];
    if sudo_count > 0 {
        lines.push(Line::from(Span::styled(
            format!("{sudo_count} rule(s) will use one batched sudo pass"),
            pal.muted(),
        )));
    }
    if destructive_count > 0 {
        lines.push(Line::from(Span::styled(
            format!("# {destructive_count} destructive category requires typed PURGE next"),
            pal.destructive(),
        )));
    } else {
        lines.push(Line::raw(""));
    }
    lines.push(Line::from(Span::styled(
        if all_trash {
            "Space is not freed until trash is emptied."
        } else {
            "Deletions are permanent (use --trash to stage instead)."
        },
        pal.muted(),
    )));
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("[y] ", pal.safe()),
        Span::styled("Proceed    ", pal.body()),
        Span::styled("[Esc/Enter] ", pal.bright()),
        Span::styled("back to list", pal.muted()),
    ]));
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_p4(frame: &mut Frame, items: &[ConfirmItem], area: Rect, pal: Palette) {
    let sym = pal.symbols();
    let h = (items.len() as u16 + 7).clamp(9, area.height.saturating_sub(2));
    let rect = centered_rect_fixed(58, h, area);
    frame.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.border_set())
        .border_style(pal.caution())
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(
            " ! SYSTEM PASS (SUDO) ",
            pal.caution(),
        )));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let mut lines = vec![
        Line::from(Span::styled(
            "One batched sudo elevation will run now:",
            pal.bright(),
        )),
        Line::raw(""),
    ];
    for it in items {
        lines.push(Line::from(vec![
            Span::styled("  - ", pal.muted()),
            Span::styled(format!("{:<20}", it.id), pal.bright()),
            Span::styled(
                format!(" {} {}", sym.sep, format_bytes(it.bytes)),
                pal.body(),
            ),
        ]));
    }
    lines.push(Line::raw(""));
    lines.push(Line::from(vec![
        Span::styled("[y] ", pal.caution()),
        Span::styled("Authenticate    ", pal.body()),
        Span::styled("[Enter/Esc] ", pal.muted()),
        Span::styled("Skip sudo pass", pal.muted()),
    ]));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// Coral-red double-bordered typed confirmation modal with tactile letter-slot boxes.
fn draw_typed_gate(
    frame: &mut Frame,
    gate: &TypedGate,
    shake: i16,
    flashing: bool,
    area: Rect,
    pal: Palette,
) {
    let sym = pal.symbols();
    let base = centered_rect_fixed(66, 17, area);
    let rect = shift_rect(base, shake, area);
    frame.render_widget(Clear, rect);

    let border_st = if flashing && pal.color {
        pal.bright_bold()
    } else {
        pal.destructive()
    };
    let heading = if gate.is_volume {
        " # VOLUME PRUNE CONFIRMATION "
    } else {
        " # DESTRUCTIVE PURGE CONFIRMATION "
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_set(pal.heavy_border_set())
        .border_style(border_st)
        .padding(Padding::horizontal(2))
        .title(Line::from(Span::styled(heading, border_st)));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // target metadata
            Constraint::Length(4), // preview samples
            Constraint::Length(1), // warning line
            Constraint::Length(1), // prompt label
            Constraint::Length(3), // tactile [P][U][R][G][E] slot boxes
            Constraint::Length(1), // footer hint
        ])
        .split(inner);

    let mut meta = vec![
        Line::from(vec![
            Span::styled("Target   ", pal.muted()),
            Span::styled(sanitize(gate.id, pal.unicode), pal.bright_bold()),
            Span::styled(
                format!("  {}  {}", sym.sep, sanitize(&gate.title, pal.unicode)),
                pal.body(),
            ),
        ]),
        Line::from(vec![
            Span::styled("Impact   ", pal.muted()),
            Span::styled(format_bytes(gate.bytes), pal.destructive()),
            Span::styled(format!("  {}  {} items", sym.sep, gate.files), pal.body()),
        ]),
    ];
    if let Some(note) = &gate.note {
        meta.push(Line::from(vec![
            Span::styled("Detail   ", pal.muted()),
            Span::styled(sanitize(note, pal.unicode), pal.body()),
        ]));
    }
    frame.render_widget(Paragraph::new(meta), chunks[0]);

    let mut sample_lines = Vec::new();
    let shown = gate.samples.iter().take(3).collect::<Vec<_>>();
    for (i, s) in shown.iter().enumerate() {
        let branch = if i + 1 == shown.len() && gate.samples.len() <= 3 {
            sym.tree_end
        } else {
            sym.tree_mid
        };
        sample_lines.push(Line::from(vec![
            Span::styled(format!("  {branch} "), pal.dim()),
            Span::styled(sanitize(s, pal.unicode), pal.body()),
        ]));
    }
    if gate.samples.len() > 3 {
        sample_lines.push(Line::from(Span::styled(
            format!("  {} + {} more", sym.tree_end, gate.samples.len() - 3),
            pal.dim(),
        )));
    }
    frame.render_widget(Paragraph::new(sample_lines), chunks[1]);

    let dash = if pal.unicode { "—" } else { "-" };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("! ", pal.destructive()),
            Span::styled(
                format!("Permanent deletion {dash} bypasses Trash, cannot be undone."),
                pal.destructive(),
            ),
        ])),
        chunks[2],
    );

    let matched = gate.typed.len();
    let total = gate.expected.len();
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(format!("Type {} to unlock ", gate.expected), pal.bright()),
            Span::styled(format!("({matched}/{total})"), pal.muted()),
            Span::styled(
                if flashing { "  wrong key!" } else { "" },
                pal.destructive(),
            ),
        ])),
        chunks[3],
    );

    // Tactile letter-slot boxes: [ P ] [ U ] [ R ] [ G ] [ E ]
    draw_letter_slots(frame, gate, chunks[4], pal);

    let ready = gate.typed == gate.expected;
    let footer = Line::from(vec![
        Span::styled(
            "[Enter] ",
            if ready { pal.destructive() } else { pal.dim() },
        ),
        Span::styled(
            if ready {
                "CONFIRM PERMANENT DELETE    "
            } else {
                "locked until exact match    "
            },
            if ready {
                pal.bright_bold()
            } else {
                pal.muted()
            },
        ),
        Span::styled("[Esc] ", pal.bright()),
        Span::styled("back to list", pal.muted()),
    ]);
    frame.render_widget(Paragraph::new(footer), chunks[5]);
}

fn draw_letter_slots(frame: &mut Frame, gate: &TypedGate, area: Rect, pal: Palette) {
    let slot_w = 5u16;
    let gap = 1u16;
    let count = gate.expected.len() as u16;
    let total_w = count * slot_w + count.saturating_sub(1) * gap;
    let start_x = area.x + area.width.saturating_sub(total_w) / 2;

    for (i, expected_ch) in gate.expected.chars().enumerate() {
        let sx = start_x + (i as u16) * (slot_w + gap);
        let box_rect = Rect::new(sx, area.y, slot_w, 3.min(area.height));
        let is_matched = i < gate.typed.len();
        let is_cursor = i == gate.typed.len();
        let bstyle = if is_matched {
            pal.destructive()
        } else if is_cursor {
            pal.bright_bold()
        } else {
            pal.dim()
        };
        let label = if is_matched {
            expected_ch.to_string()
        } else if is_cursor {
            "_".to_string()
        } else {
            " ".to_string()
        };
        let lstyle = if is_matched {
            pal.bright_bold().add_modifier(Modifier::BOLD)
        } else if is_cursor {
            pal.bright()
        } else {
            pal.dim()
        };
        let b = Block::default()
            .borders(Borders::ALL)
            .border_set(pal.border_set())
            .border_style(bstyle);
        let content = Paragraph::new(Span::styled(label, lstyle))
            .alignment(Alignment::Center)
            .block(b);
        frame.render_widget(content, box_rect);
    }
}
