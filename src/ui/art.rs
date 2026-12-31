//! Tidy ASCII/Unicode art assets: wordmark, broom keyframes, disk bar, and weight bars.
//!
//! Every frame array guarantees uniform display width across its lines so
//! animations and borders never jitter or skew. Zero emoji (D13).

use crate::ui::theme::{self, Palette, Symbols};
use ratatui::text::{Line, Span};

/// Sculpted 3-line `SWEEP` wordmark (Unicode half-blocks, 23 cols wide).
pub const WORDMARK_UNICODE: [&str; 3] = [
    "█▀▀ █   █ █▀▀ █▀▀ █▀█",
    "▀▀█ █▄█▄█ █▀▀ █▀▀ █▀▀",
    "▀▀▀  ▀ ▀  ▀▀▀ ▀▀▀ ▀  ",
];

/// Crisp 3-line `SWEEP` wordmark (pure 7-bit ASCII, 25 cols wide).
pub const WORDMARK_ASCII: [&str; 3] = [
    " ___ _ _ _ ___ ___ ___ ",
    "|_ -| | | | -_| -_| . |",
    "|___|_____|___|___|  _|",
];

/// Compact 1-line wordmark for tight headers (< 60 cols).
pub const WORDMARK_COMPACT: &str = "SWEEP";

/// Header mini broom mascot — 2 poses × 3 lines (Unicode, 7 cols wide).
pub const MINI_BROOM_UNICODE: [[&str; 3]; 2] = [
    ["   /   ", " _/|_  ", "/||||\\ "],
    ["    \\  ", "  _|\\_ ", " /||||\\"],
];

/// Header mini broom mascot — 2 poses × 3 lines (pure ASCII, 7 cols wide).
pub const MINI_BROOM_ASCII: [[&str; 3]; 2] = [
    ["   /   ", " _/|_  ", "/||||\\ "],
    ["    \\  ", "  _|\\_ ", " /||||\\"],
];

/// Full animated broom character — 4 sweep keyframes × 5 lines (Unicode, 11 cols wide).
/// Poses: 0 = backswing, 1 = strike, 2 = push, 3 = follow-through.
pub const BROOM_FRAMES_UNICODE: [[&str; 5]; 4] = [
    [
        "      /    ",
        "     /     ",
        "    /      ",
        "  _/|_     ",
        " /||||\\    ",
    ],
    [
        "     |     ",
        "     |     ",
        "     |     ",
        "   _[|]_   ",
        "  /|||||\\  ",
    ],
    [
        "    \\      ",
        "     \\     ",
        "      \\    ",
        "     _|\\_  ",
        "    /||||\\ ",
    ],
    [
        "     |     ",
        "     |     ",
        "     |     ",
        "   _[|]_   ",
        "  /|||||\\  ",
    ],
];

/// Full animated broom character — 4 sweep keyframes × 5 lines (pure ASCII, 11 cols wide).
pub const BROOM_FRAMES_ASCII: [[&str; 5]; 4] = [
    [
        "      /    ",
        "     /     ",
        "    /      ",
        "  _/|_     ",
        " /||||\\    ",
    ],
    [
        "     |     ",
        "     |     ",
        "     |     ",
        "   _[|]_   ",
        "  /|||||\\  ",
    ],
    [
        "    \\      ",
        "     \\     ",
        "      \\    ",
        "     _|\\_  ",
        "    /||||\\ ",
    ],
    [
        "     |     ",
        "     |     ",
        "     |     ",
        "   _[|]_   ",
        "  /|||||\\  ",
    ],
];

/// Resting/victory broom pose (5 lines, 11 cols wide).
pub const BROOM_VICTORY: [&str; 5] = [
    "        \\  ",
    "         \\ ",
    "          \\",
    "        _|\\",
    "       /|||",
];

/// 1-line compact broom frames for the stderr scan spinner (uniform 5 cols).
pub const SPINNER_BROOM_UNICODE: [&str; 4] = ["_/|_ ", " [|] ", " _|\\_", " [|] "];
pub const SPINNER_BROOM_ASCII: [&str; 4] = ["_/|_ ", " [|] ", " _|\\_", " [|] "];

/// Return the 3-line wordmark matching the resolved Unicode flag.
pub const fn wordmark(unicode: bool) -> &'static [&'static str; 3] {
    if unicode {
        &WORDMARK_UNICODE
    } else {
        &WORDMARK_ASCII
    }
}

/// Return a 3-line mini broom pose (`0` idle, `1` swish).
pub const fn mini_broom(unicode: bool, swish: bool) -> &'static [&'static str; 3] {
    let idx = if swish { 1 } else { 0 };
    if unicode {
        &MINI_BROOM_UNICODE[idx]
    } else {
        &MINI_BROOM_ASCII[idx]
    }
}

/// Return one of the 4 full 5-line broom keyframes.
pub const fn broom_frame(unicode: bool, pose: usize) -> &'static [&'static str; 5] {
    let idx = pose % 4;
    if unicode {
        &BROOM_FRAMES_UNICODE[idx]
    } else {
        &BROOM_FRAMES_ASCII[idx]
    }
}

/// Breakdown values for the segmented disk usage bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiskSegments {
    pub total: u64,
    pub kept: u64,
    pub safe: u64,
    pub caution: u64,
    pub destructive: u64,
}

impl DiskSegments {
    /// Build segments from root stats and reclaimable tier totals.
    /// `used` includes reclaimable bytes; `kept = used.saturating_sub(reclaimable)`.
    pub fn from_root(
        root_total: u64,
        root_used: u64,
        safe: u64,
        caution: u64,
        destructive: u64,
    ) -> Self {
        let reclaimable = safe.saturating_add(caution).saturating_add(destructive);
        let kept = root_used.saturating_sub(reclaimable);
        let total = root_total.max(root_used).max(1);
        Self {
            total,
            kept,
            safe,
            caution,
            destructive,
        }
    }

    /// Compute integer cell widths summing exactly to `bar_width`.
    fn cell_counts(self, bar_width: usize) -> [usize; 5] {
        if bar_width == 0 {
            return [0; 5];
        }
        let total = self.total.max(1) as f64;
        let raw = [self.kept, self.safe, self.caution, self.destructive];
        let mut counts = [0usize; 5];
        let mut used = 0usize;
        for (i, &val) in raw.iter().enumerate() {
            if val == 0 {
                continue;
            }
            let frac = (val as f64 / total) * bar_width as f64;
            let mut n = frac.round() as usize;
            // Ensure any non-zero tier gets at least 1 cell if room remains.
            if n == 0 && val > 0 && used < bar_width {
                n = 1;
            }
            let take = n.min(bar_width.saturating_sub(used));
            counts[i] = take;
            used += take;
        }
        counts[4] = bar_width.saturating_sub(used);
        counts
    }

    /// Render as Ratatui spans (Monochrome kept + surgical tier signals).
    pub fn render_spans(self, bar_width: usize, palette: Palette) -> Vec<Span<'static>> {
        let sym = palette.symbols();
        let [kept, safe, caution, destructive, free] = self.cell_counts(bar_width);
        let mut spans = Vec::with_capacity(7);
        spans.push(Span::styled("[", palette.dim()));
        if kept > 0 {
            spans.push(Span::styled(
                sym.bar_kept.to_string().repeat(kept),
                palette.fg(theme::INK_MUTED),
            ));
        }
        if safe > 0 {
            spans.push(Span::styled(
                sym.bar_safe.to_string().repeat(safe),
                palette.safe(),
            ));
        }
        if caution > 0 {
            spans.push(Span::styled(
                sym.bar_caution.to_string().repeat(caution),
                palette.caution(),
            ));
        }
        if destructive > 0 {
            spans.push(Span::styled(
                sym.bar_destructive.to_string().repeat(destructive),
                palette.destructive(),
            ));
        }
        if free > 0 {
            spans.push(Span::styled(
                sym.bar_empty.to_string().repeat(free),
                palette.dim(),
            ));
        }
        spans.push(Span::styled("]", palette.dim()));
        spans
    }

    /// Render as a Ratatui `Line`.
    pub fn render_line(self, bar_width: usize, palette: Palette) -> Line<'static> {
        Line::from(self.render_spans(bar_width, palette))
    }

    /// Render as an ANSI-colored (or plain) string for static CLI output.
    pub fn render_ansi(self, bar_width: usize, palette: Palette) -> String {
        let sym = palette.symbols();
        let [kept, safe, caution, destructive, free] = self.cell_counts(bar_width);
        let mut out = String::new();
        out.push_str(&palette.ansi(theme::INK_DIM, "["));
        if kept > 0 {
            out.push_str(&palette.ansi(theme::INK_MUTED, &sym.bar_kept.to_string().repeat(kept)));
        }
        if safe > 0 {
            out.push_str(&palette.ansi(theme::SAFE, &sym.bar_safe.to_string().repeat(safe)));
        }
        if caution > 0 {
            out.push_str(
                &palette.ansi(theme::CAUTION, &sym.bar_caution.to_string().repeat(caution)),
            );
        }
        if destructive > 0 {
            out.push_str(&palette.ansi(
                theme::DESTRUCTIVE,
                &sym.bar_destructive.to_string().repeat(destructive),
            ));
        }
        if free > 0 {
            out.push_str(&palette.ansi(theme::INK_DIM, &sym.bar_empty.to_string().repeat(free)));
        }
        out.push_str(&palette.ansi(theme::INK_DIM, "]"));
        out
    }
}

/// Render a tidy monochrome proportional weight bar of exact width `cells`.
/// Example: `weight_bar(50, 100, 5, true)` -> `"██▌░░"`.
pub fn weight_bar(value: u64, max_value: u64, cells: usize, unicode: bool) -> String {
    if cells == 0 {
        return String::new();
    }
    let sym = if unicode {
        Symbols::UNICODE
    } else {
        Symbols::ASCII
    };
    if max_value == 0 || value == 0 {
        return sym.bar_empty.to_string().repeat(cells);
    }
    let ratio = (value as f64 / max_value as f64).clamp(0.0, 1.0);
    let scaled = ratio * cells as f64;
    let mut full = scaled.floor() as usize;
    let frac = scaled - full as f64;
    let has_half = if frac >= 0.75 {
        full = (full + 1).min(cells);
        false
    } else {
        frac >= 0.25 && full < cells
    };
    let mut out = String::with_capacity(cells * 3);
    for _ in 0..full {
        out.push(sym.bar_full);
    }
    if has_half {
        out.push(sym.bar_partial);
    }
    let drawn = full + usize::from(has_half);
    for _ in drawn..cells {
        out.push(sym.bar_empty);
    }
    out
}

/// Render a hairline divider string of exact column width.
pub fn hairline(width: usize, unicode: bool) -> String {
    let ch = if unicode {
        Symbols::UNICODE.hline
    } else {
        Symbols::ASCII.hline
    };
    ch.to_string().repeat(width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::table::display_width;

    #[test]
    fn wordmarks_have_uniform_line_widths_and_ascii_compliance() {
        let uw = display_width(WORDMARK_UNICODE[0]);
        for line in WORDMARK_UNICODE {
            assert_eq!(display_width(line), uw, "unicode wordmark line: {line:?}");
        }
        let aw = display_width(WORDMARK_ASCII[0]);
        for line in WORDMARK_ASCII {
            assert!(line.is_ascii(), "ascii wordmark must be ascii: {line:?}");
            assert_eq!(display_width(line), aw, "ascii wordmark line: {line:?}");
        }
    }

    #[test]
    fn broom_frames_have_uniform_dimensions() {
        for frame in BROOM_FRAMES_UNICODE {
            for line in frame {
                assert_eq!(display_width(line), 11, "unicode broom line: {line:?}");
            }
        }
        for frame in BROOM_FRAMES_ASCII {
            for line in frame {
                assert!(line.is_ascii(), "ascii broom line: {line:?}");
                assert_eq!(display_width(line), 11, "ascii broom line: {line:?}");
            }
        }
        for line in BROOM_VICTORY {
            assert!(line.is_ascii(), "victory broom line: {line:?}");
            assert_eq!(display_width(line), 11, "victory broom line: {line:?}");
        }
        for pose in MINI_BROOM_ASCII {
            for line in pose {
                assert!(line.is_ascii());
                assert_eq!(display_width(line), 7);
            }
        }
    }

    #[test]
    fn disk_segments_sum_to_requested_width() {
        let segs = DiskSegments::from_root(100, 65, 5, 15, 2);
        let counts = segs.cell_counts(24);
        assert_eq!(counts.iter().sum::<usize>(), 24);
        let ascii = segs.render_ansi(24, Palette::new(false, false));
        assert!(ascii.is_ascii());
        assert_eq!(ascii.len(), 26); // brackets + 24 cells
    }

    #[test]
    fn weight_bar_handles_zero_and_full_and_ascii() {
        assert_eq!(weight_bar(0, 100, 5, true), "░░░░░");
        assert_eq!(weight_bar(0, 100, 5, false), "-----");
        assert_eq!(weight_bar(100, 100, 5, true), "█████");
        assert_eq!(weight_bar(100, 100, 5, false), "#####");
        assert_eq!(display_width(&weight_bar(50, 100, 5, true)), 5);
        assert!(weight_bar(50, 100, 5, false).is_ascii());
    }
}
