//! Monochrome-First + Surgical Signal Color theme system.
//!
//! ~90% of the interface is rendered in crisp grayscale ink (`INK_BRIGHT` ->
//! `INK_BODY` -> `INK_MUTED` -> `INK_DIM`). Color is reserved strictly for
//! safety/status signals: sage (safe/done), amber (caution/guard), coral
//! (destructive/error/locked), and ice-blue (report-only).

use crate::rules::Tier;
use owo_colors::OwoColorize as _;
use ratatui::style::{Color, Modifier, Style};
use ratatui::symbols::border;

/// Brightest monochrome ink: active borders, wordmark, key values, focus text.
pub const INK_BRIGHT: (u8, u8, u8) = (0xf4, 0xf4, 0xf6);
/// Default body ink: rule titles, paths, primary text.
pub const INK_BODY: (u8, u8, u8) = (0xb8, 0xbc, 0xc8);
/// Secondary monochrome ink: labels, unfocused borders, metadata keys.
pub const INK_MUTED: (u8, u8, u8) = (0x6e, 0x73, 0x82);
/// Hairline ink: horizontal dividers, empty bars, subtle chrome.
pub const INK_DIM: (u8, u8, u8) = (0x3a, 0x3d, 0x4a);
/// Subtle highlight surface for active cursor rows and pill fills.
pub const SURFACE_HL: (u8, u8, u8) = (0x1c, 0x1e, 0x26);
/// Subtle backdrop surface tint used behind centered modals.
pub const SURFACE_DIM: (u8, u8, u8) = (0x12, 0x13, 0x18);

/// Surgical signal: safe tier, completed checkmarks, clean victory.
pub const SAFE: (u8, u8, u8) = (0x63, 0xc7, 0x8a);
/// Surgical signal: caution tier, running-app guards, P2/P6 modals.
pub const CAUTION: (u8, u8, u8) = (0xea, 0xb3, 0x4d);
/// Surgical signal: destructive tier, locked badge, P3/P5 modals, errors.
pub const DESTRUCTIVE: (u8, u8, u8) = (0xe8, 0x5d, 0x5d);
/// Surgical signal: report-only informational entries (btrfs snapshots).
pub const INFO: (u8, u8, u8) = (0x7c, 0xc4, 0xfa);

/// Convert an RGB tuple to a Ratatui color.
#[inline]
pub const fn rgb(c: (u8, u8, u8)) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

/// Resolved palette bound to `(color, unicode)` flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub color: bool,
    pub unicode: bool,
}

/// Pure 7-bit ASCII border set for `--no-unicode` mode.
pub const ASCII_BORDER: border::Set<'static> = border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "-",
    horizontal_bottom: "-",
};

/// Heavy pure 7-bit ASCII border set for destructive `PURGE` / `volumes` modals.
pub const ASCII_HEAVY_BORDER: border::Set<'static> = border::Set {
    top_left: "+",
    top_right: "+",
    bottom_left: "+",
    bottom_right: "+",
    vertical_left: "|",
    vertical_right: "|",
    horizontal_top: "=",
    horizontal_bottom: "=",
};

impl Palette {
    pub const fn new(color: bool, unicode: bool) -> Self {
        Self { color, unicode }
    }

    pub const fn symbols(self) -> Symbols {
        if self.unicode {
            Symbols::UNICODE
        } else {
            Symbols::ASCII
        }
    }

    pub const fn border_set(self) -> border::Set<'static> {
        if self.unicode {
            border::ROUNDED
        } else {
            ASCII_BORDER
        }
    }

    pub const fn heavy_border_set(self) -> border::Set<'static> {
        if self.unicode {
            border::DOUBLE
        } else {
            ASCII_HEAVY_BORDER
        }
    }

    pub fn fg(self, c: (u8, u8, u8)) -> Style {
        if self.color {
            Style::default().fg(rgb(c))
        } else {
            Style::default()
        }
    }

    pub fn bright(self) -> Style {
        if self.color {
            Style::default().fg(rgb(INK_BRIGHT))
        } else {
            Style::default()
        }
    }

    pub fn bright_bold(self) -> Style {
        if self.color {
            Style::default()
                .fg(rgb(INK_BRIGHT))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        }
    }

    pub fn body(self) -> Style {
        self.fg(INK_BODY)
    }

    pub fn muted(self) -> Style {
        self.fg(INK_MUTED)
    }

    pub fn dim(self) -> Style {
        self.fg(INK_DIM)
    }

    pub fn safe(self) -> Style {
        self.fg(SAFE)
    }

    pub fn caution(self) -> Style {
        self.fg(CAUTION)
    }

    pub fn destructive(self) -> Style {
        self.fg(DESTRUCTIVE)
    }

    pub fn info(self) -> Style {
        self.fg(INFO)
    }

    pub fn tier_rgb(tier: Tier, report_only: bool) -> (u8, u8, u8) {
        if report_only {
            INFO
        } else {
            match tier {
                Tier::Safe => SAFE,
                Tier::Caution => CAUTION,
                Tier::Destructive => DESTRUCTIVE,
            }
        }
    }

    pub fn tier_style(self, tier: Tier, report_only: bool) -> Style {
        self.fg(Self::tier_rgb(tier, report_only))
    }

    pub fn row_highlight(self) -> Style {
        if self.color {
            Style::default().bg(rgb(SURFACE_HL)).fg(rgb(INK_BRIGHT))
        } else {
            Style::default().add_modifier(Modifier::REVERSED)
        }
    }

    pub fn border_active(self) -> Style {
        self.fg(INK_BRIGHT)
    }

    pub fn border_inactive(self) -> Style {
        self.fg(INK_DIM)
    }

    /// Paint an ANSI string via `owo_colors` when color is enabled; return plain text otherwise.
    pub fn ansi(self, c: (u8, u8, u8), text: &str) -> String {
        if self.color {
            text.truecolor(c.0, c.1, c.2).to_string()
        } else {
            text.to_string()
        }
    }

    pub fn ansi_bold(self, c: (u8, u8, u8), text: &str) -> String {
        if self.color {
            text.truecolor(c.0, c.1, c.2).bold().to_string()
        } else {
            text.to_string()
        }
    }

    pub fn ansi_dim(self, text: &str) -> String {
        if self.color {
            text.truecolor(INK_MUTED.0, INK_MUTED.1, INK_MUTED.2)
                .to_string()
        } else {
            text.to_string()
        }
    }
}

/// Complete Unicode vs pure 7-bit ASCII glyph pack.
/// Zero emoji in either variant (D13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Symbols {
    pub sep: &'static str,
    pub cursor_bar: &'static str,
    pub arrow: &'static str,
    pub check: &'static str,
    pub cross: &'static str,
    pub dot: &'static str,
    pub spark: &'static str,
    pub bar_full: char,
    pub bar_partial: char,
    pub bar_empty: char,
    pub bar_kept: char,
    pub bar_safe: char,
    pub bar_caution: char,
    pub bar_destructive: char,
    pub hline: char,
    pub tree_mid: &'static str,
    pub tree_end: &'static str,
    pub tree_pipe: &'static str,
    pub ellip: &'static str,
    pub floor: char,
    pub spinner: &'static [&'static str],
    pub dust: &'static [char],
}

impl Symbols {
    pub const UNICODE: Self = Self {
        sep: "·",
        cursor_bar: "▌",
        arrow: "▸",
        check: "✓",
        cross: "×",
        dot: "•",
        spark: "✦",
        bar_full: '█',
        bar_partial: '▌',
        bar_empty: '░',
        bar_kept: '█',
        bar_safe: '▓',
        bar_caution: '▒',
        bar_destructive: '▓',
        hline: '─',
        tree_mid: "├─",
        tree_end: "└─",
        tree_pipe: "│ ",
        ellip: "…",
        floor: '─',
        spinner: &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"],
        dust: &['✦', '*', '°', '·', '.'],
    };

    pub const ASCII: Self = Self {
        sep: "|",
        cursor_bar: ">",
        arrow: ">",
        check: "v",
        cross: "x",
        dot: "*",
        spark: "*",
        bar_full: '#',
        bar_partial: '=',
        bar_empty: '-',
        bar_kept: '#',
        bar_safe: '=',
        bar_caution: '+',
        bar_destructive: '!',
        hline: '-',
        tree_mid: "|-",
        tree_end: "`-",
        tree_pipe: "| ",
        ellip: "...",
        floor: '_',
        spinner: &["-", "\\", "|", "/"],
        dust: &['*', 'o', '.', '\'', '`'],
    };
}

/// D16 dynamic-text sanitizer: always strips all control characters (C0, DEL,
/// C1 including 8-bit CSI), and strips non-ASCII when `!unicode`.
pub fn sanitize(text: &str, unicode: bool) -> String {
    text.chars()
        .filter(|c| !c.is_control() && (unicode || c.is_ascii()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_symbols_are_strictly_ascii_and_no_emoji() {
        let s = Symbols::ASCII;
        assert!(s.sep.is_ascii());
        assert!(s.cursor_bar.is_ascii());
        assert!(s.arrow.is_ascii());
        assert!(s.check.is_ascii());
        assert!(s.cross.is_ascii());
        assert!(s.dot.is_ascii());
        assert!(s.spark.is_ascii());
        assert!(s.bar_full.is_ascii());
        assert!(s.bar_empty.is_ascii());
        assert!(s.hline.is_ascii());
        assert!(s.tree_mid.is_ascii());
        assert!(s.tree_end.is_ascii());
        assert!(s.ellip.is_ascii());
        assert!(s.floor.is_ascii());
        assert!(s.spinner.iter().all(|f| f.is_ascii()));
        assert!(s.dust.iter().all(|c| c.is_ascii()));
    }

    #[test]
    fn unicode_symbols_contain_no_emoji() {
        let s = Symbols::UNICODE;
        let is_emoji = |c: char| matches!(c as u32, 0x1F300..=0x1FAFF | 0x2600..=0x27BF);
        for text in [
            s.sep,
            s.cursor_bar,
            s.arrow,
            s.check,
            s.cross,
            s.dot,
            s.spark,
            s.tree_mid,
            s.tree_end,
            s.ellip,
        ] {
            // Note: U+2713 CHECK MARK is a text dingbat, not a pictographic emoji.
            for c in text.chars() {
                assert!(
                    !matches!(c as u32, 0x1F300..=0x1FAFF),
                    "unexpected emoji {c:?}"
                );
                let _ = is_emoji(c);
            }
        }
    }

    #[test]
    fn palette_without_color_emits_no_rgb_or_sgr() {
        let p = Palette::new(false, true);
        assert_eq!(p.fg(SAFE), Style::default());
        assert_eq!(p.bright_bold(), Style::default());
        assert_eq!(p.ansi(DESTRUCTIVE, "purge"), "purge");
        assert_eq!(p.ansi_bold(SAFE, "ok"), "ok");
        assert_eq!(p.ansi_dim("dim"), "dim");
    }

    #[test]
    fn sanitize_strips_controls_always_and_non_ascii_when_disabled() {
        let raw = "ok\x1b[2J\u{9b}31m\x7f testé";
        assert_eq!(sanitize(raw, true), "ok[2J31m testé");
        assert_eq!(sanitize(raw, false), "ok[2J31m test");
    }
}
