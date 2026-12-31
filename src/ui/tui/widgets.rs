//! Reusable tidy Ratatui widgets wrapping `tui-big-text`, `tui-piechart`, and `tui-bar-graph`.
//!
//! Each widget falls back gracefully on narrow terminals or `--no-unicode` so
//! nothing ever clips, wraps awkwardly, or leaks non-ASCII characters.

use crate::rules::Tier;
use crate::ui::art;
use crate::ui::format::format_bytes;
use crate::ui::theme::{self, Palette};
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
use tui_bar_graph::{BarGraph, BarStyle, ColorMode};
use tui_big_text::{BigText, PixelSize};
use tui_piechart::{LegendPosition, PieChart, PieSlice, Resolution};

/// Render the oversized live byte counter using `tui-big-text`.
/// Falls back cleanly to a bold crisp line if the area is compact or ASCII-only.
pub fn render_big_bytes(
    area: Rect,
    buf: &mut Buffer,
    bytes: u64,
    tier: Option<Tier>,
    subtitle: &str,
    palette: Palette,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let formatted = format_bytes(bytes);
    let accent = match tier {
        Some(Tier::Destructive) => palette.destructive(),
        Some(Tier::Caution) => palette.caution(),
        Some(Tier::Safe) => palette.safe(),
        None => palette.bright(),
    };

    // `PixelSize::Quadrant` needs 4 rows tall and ~4 cols per glyph.
    let est_width = (formatted.len() * 4) as u16;
    if palette.unicode && area.height >= 5 && area.width >= est_width.saturating_add(1) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(4), Constraint::Length(1)])
            .split(area);
        let big = BigText::builder()
            .pixel_size(PixelSize::Quadrant)
            .style(accent)
            .lines(vec![Line::raw(formatted)])
            .build();
        big.render(chunks[0], buf);
        Paragraph::new(Line::from(Span::styled(
            format!(" {subtitle}"),
            palette.muted(),
        )))
        .render(chunks[1], buf);
        return;
    }

    // Compact fallback (narrow pane or pure ASCII mode).
    let y = area.y + area.height.saturating_sub(2) / 2;
    if y < area.bottom() {
        let style = if palette.color {
            accent.add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        };
        Paragraph::new(Line::from(vec![
            Span::raw(" "),
            Span::styled(formatted, style),
        ]))
        .render(Rect::new(area.x, y, area.width, 1), buf);
    }
    if y + 1 < area.bottom() {
        Paragraph::new(Line::from(Span::styled(
            format!(" {subtitle}"),
            palette.muted(),
        )))
        .render(Rect::new(area.x, y + 1, area.width, 1), buf);
    }
}

/// Render the tier breakdown Braille donut (`tui-piechart`).
/// Falls back cleanly to 3 crisp monochrome+signal horizontal bars when narrow or ASCII.
pub fn render_tier_donut(
    area: Rect,
    buf: &mut Buffer,
    safe: u64,
    caution: u64,
    destructive: u64,
    palette: Palette,
) {
    if area.width < 12 || area.height < 3 {
        return;
    }
    let total = safe.saturating_add(caution).saturating_add(destructive);

    if palette.unicode && area.width >= 26 && area.height >= 5 && total > 0 {
        let mut slices = Vec::new();
        if safe > 0 {
            slices.push(PieSlice::new(
                "+ safe",
                safe as f64,
                if palette.color {
                    theme::rgb(theme::SAFE)
                } else {
                    Color::White
                },
            ));
        }
        if caution > 0 {
            slices.push(PieSlice::new(
                "! caut",
                caution as f64,
                if palette.color {
                    theme::rgb(theme::CAUTION)
                } else {
                    Color::Gray
                },
            ));
        }
        if destructive > 0 {
            slices.push(PieSlice::new(
                "# dest",
                destructive as f64,
                if palette.color {
                    theme::rgb(theme::DESTRUCTIVE)
                } else {
                    Color::DarkGray
                },
            ));
        }
        let chart = PieChart::new(slices)
            .resolution(Resolution::Braille)
            .hole(0.58)
            .show_legend(true)
            .show_percentages(true)
            .legend_marker(" ")
            .legend_position(LegendPosition::Right)
            .style(palette.body());
        chart.render(area, buf);
        return;
    }

    // Tidy 3-row bar fallback.
    let bar_w = (area.width.saturating_sub(20) as usize).clamp(4, 14);
    let max = total.max(1);
    let rows = [
        ("+", "safe", safe, palette.safe()),
        ("!", "caut", caution, palette.caution()),
        ("#", "dest", destructive, palette.destructive()),
    ];
    let mut lines = Vec::new();
    for (glyph, label, val, style) in rows {
        let pct = if total == 0 {
            0
        } else {
            ((val as f64 / total as f64) * 100.0).round() as u64
        };
        let bar = art::weight_bar(val, max, bar_w, palette.unicode);
        lines.push(Line::from(vec![
            Span::styled(format!(" {glyph} "), style),
            Span::styled(format!("{label:<4} "), palette.muted()),
            Span::styled(bar, style),
            Span::styled(format!(" {pct:>3}%"), palette.body()),
        ]));
    }
    Paragraph::new(lines).render(area, buf);
}

/// Render a monochrome vertical bar graph (`tui-bar-graph`) for history/throughput.
pub fn render_bar_graph(area: Rect, buf: &mut Buffer, data: &[f64], palette: Palette) {
    if area.width < 4 || area.height < 2 || data.is_empty() {
        return;
    }
    let max = data.iter().copied().fold(0.0_f64, f64::max).max(1.0);
    if palette.unicode {
        let bar_style = if palette.color {
            BarStyle::Braille
        } else {
            BarStyle::Solid
        };
        let graph = BarGraph::new(data.to_vec())
            .with_max(max)
            .with_bar_style(bar_style)
            .with_color_mode(ColorMode::Solid);
        graph.render(area, buf);
        // Re-tone every rendered cell to strict Monochrome Ink (no rainbow default).
        let h = area.height.max(1);
        for y in area.y..area.bottom() {
            let rel =
                (area.bottom().saturating_sub(1 + y)) as f32 / (h.saturating_sub(1).max(1) as f32);
            let st = if !palette.color {
                Style::default()
            } else if rel > 0.66 {
                palette.bright()
            } else if rel > 0.33 {
                palette.body()
            } else {
                palette.muted()
            };
            for x in area.x..area.right() {
                if let Some(cell) = buf.cell_mut((x, y)) {
                    cell.set_style(st);
                }
            }
        }
        return;
    }
    // Pure ASCII vertical column fallback.
    let w = area.width as usize;
    let h = area.height as usize;
    let slice = if data.len() > w {
        &data[data.len() - w..]
    } else {
        data
    };
    let mut lines = Vec::with_capacity(h);
    for row in 0..h {
        let threshold = (h - row) as f64 / h as f64;
        let mut s = String::with_capacity(slice.len());
        for &val in slice {
            let norm = (val / max).clamp(0.0, 1.0);
            s.push(if norm >= threshold {
                '#'
            } else if norm + 0.15 >= threshold && val > 0.0 {
                '='
            } else {
                ' '
            });
        }
        lines.push(Line::raw(s));
    }
    Paragraph::new(lines).render(area, buf);
}

/// Concise, plain-English description of what each rule cleans (Inspector pane).
pub fn rule_description(id: &str) -> &'static str {
    match id {
        "tmp" => "Old temporary files in /tmp and /var/tmp (protected runtime sockets kept).",
        "user-cache" => "Regenerable user cache entries under ~/.cache (active items skipped).",
        "thumbnails" => "Cached freedesktop image and video thumbnails (rebuilt on demand).",
        "trash" => "Items already moved to ~/.local/share/Trash.",
        "journal-user" => "Archived systemd user journal logs beyond configured max size.",
        "browser-cache" => "Web browser disk caches (guarded while browser is running).",
        "editor-cache" => "Editor/IDE cache directories (guarded while editor is running).",
        "tool-caches" => "Language/build tool caches (npm, cargo, pip, go, gradle, etc.).",
        "app-caches" => "Desktop application caches (guarded while matching app is open).",
        "log-rotate" => "Rotated compressed user logs safe to drop.",
        "xdg-state-junk" => "Stale XDG state history and temporary state files.",
        "xdg-state-coredumps" => "User coredump files (default off; may help debug crashes).",
        "pacman-cache" => "Old pacman package archives (keeps latest configured versions).",
        "apt-cache-clean" => "Downloaded .deb archives in APT cache (Debian/Ubuntu).",
        "dnf-cache-clean" => "Cached RPM packages and metadata (Fedora/RHEL).",
        "zypper-cache-clean" => "Cached packages in zypper cache (openSUSE).",
        "journal-system" => "Archived system journal logs (requires sudo pass).",
        "aur-builds" => "Old AUR helper build/src/pkg artifacts (git clones kept).",
        "orphans" => "Unneeded package dependencies reported by pacman (review list first).",
        "flatpak-unused" => "Unused Flatpak runtimes and extensions (user + system).",
        "docker" => "Unused Docker images, build cache, containers, or volumes.",
        "podman" => "Unused Podman images, build cache, and stopped containers.",
        "dev-artifacts" => "Stale build dirs (target, node_modules, .venv) untouched >30d.",
        "steam-shader" => "Steam shader caches (recompiled automatically on launch).",
        "snapshots-report" => "Read-only report of btrfs/Snapper snapshot usage (never deleted).",
        "downloads" => "Older files in ~/Downloads (permanent; typed PURGE gate required).",
        "cache-deep" => "Full ~/.cache purge ignoring whitelist (permanent; typed PURGE).",
        "tmp-full" => "All eligible files in /tmp and /var/tmp ignoring age gate.",
        "pkgcache-zero" => "Remove ALL cached pacman packages including current versions.",
        "purge-logs" => "Truncate/remove system and user logs (permanent; typed PURGE).",
        _ => "Configured cleanup rule. Review items below before proceeding.",
    }
}
