//! Framed Monochrome + Surgical Signal ASCII cleanup receipt.

use crate::exec::RunReport;
use crate::ui::Theme;
use crate::ui::format;
use crate::ui::table::display_width;
use crate::ui::theme::{self, Palette};

pub fn print_summary(report: &RunReport) {
    print_summary_themed(
        report,
        &Theme {
            color: false,
            unicode: false,
        },
    );
}

pub fn print_summary_themed(report: &RunReport, theme: &Theme) {
    print!("{}", render_summary(report, theme));
}

pub fn render_summary(report: &RunReport, theme: &Theme) -> String {
    let pal = Palette::new(theme.color, theme.unicode);
    let sym = pal.symbols();
    let errors: usize = report.items.iter().map(|i| i.errors.len()).sum();
    let skipped: usize = report.items.iter().map(|i| i.skipped.len()).sum();
    let cleaned = report.items.len();
    let staged: u64 = report.items.iter().map(|i| i.staged).sum();

    let (status, accent_rgb) = if report.dry_run {
        ("dry run, nothing changed", theme::INK_BRIGHT)
    } else if report.aborted {
        ("interrupted; partial cleanup", theme::CAUTION)
    } else if report.trash && errors == 0 {
        ("staged to trash", theme::SAFE)
    } else if errors > 0 {
        ("completed with errors", theme::DESTRUCTIVE)
    } else {
        ("clean completed", theme::SAFE)
    };

    let (tl, tr, bl, br, h, v) = if pal.unicode {
        ('╭', '╮', '╰', '╯', '─', '│')
    } else {
        ('+', '+', '+', '+', '-', '|')
    };

    let headline = format!(
        "{}  {status}",
        if errors > 0 { sym.cross } else { sym.check }
    );
    let metric = if report.trash {
        format!(
            "staged: {staged} items  {}  {:.1}s",
            sym.sep,
            report.duration.as_secs_f64()
        )
    } else {
        format!(
            "freed: {}  {}  {:.1}s",
            format::format_bytes(report.freed_total),
            sym.sep,
            report.duration.as_secs_f64()
        )
    };
    let counts = format!("cleaned: {cleaned}  skipped: {skipped}  errors: {errors}");

    let content_w = [
        display_width(&headline),
        display_width(&metric),
        display_width(&counts),
        48,
    ]
    .into_iter()
    .max()
    .unwrap_or(48);
    let inner_w = content_w + 4;
    let bar = h.to_string().repeat(inner_w);

    let line = |text: &str, color: (u8, u8, u8)| -> String {
        let pad = content_w.saturating_sub(display_width(text));
        let painted = pal.ansi(color, text);
        let left = pal.ansi(theme::INK_DIM, &format!("{v}"));
        let right = pal.ansi(theme::INK_DIM, &format!("{v}"));
        format!("  {left}  {painted}{}  {right}\n", " ".repeat(pad))
    };

    let mut out = String::new();
    out.push_str(&format!(
        "  {}\n",
        pal.ansi(theme::INK_DIM, &format!("{tl}{bar}{tr}"))
    ));
    out.push_str(&line(&headline, accent_rgb));
    out.push_str(&line(&metric, theme::INK_BRIGHT));
    out.push_str(&line(&counts, theme::INK_MUTED));
    out.push_str(&format!(
        "  {}\n",
        pal.ansi(theme::INK_DIM, &format!("{bl}{bar}{br}"))
    ));
    if errors > 0 {
        let mut shown = 0usize;
        for item in &report.items {
            for err in &item.errors {
                if shown < 3 {
                    let prefix = pal.ansi(theme::DESTRUCTIVE, &format!("  error: [{}]", item.id));
                    let msg = pal.ansi(theme::INK_MUTED, err);
                    out.push_str(&format!("{prefix} {msg}\n"));
                    shown += 1;
                }
            }
        }
        if errors > shown {
            out.push_str(&format!(
                "{}\n",
                pal.ansi(
                    theme::INK_DIM,
                    &format!(
                        "  ... and {} more (see ~/.local/state/sweep/logs/)",
                        errors - shown
                    ),
                )
            ));
        } else {
            out.push_str(&format!(
                "{}\n",
                pal.ansi(theme::INK_DIM, "  details: ~/.local/state/sweep/logs/")
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::render_summary;
    use crate::exec::{ExitCode, RunReport, SudoPassReport};
    use crate::ui::Theme;
    use std::time::Duration;

    fn sample_report() -> RunReport {
        RunReport {
            items: Vec::new(),
            freed_total: 4 * 1024 * 1024,
            duration: Duration::from_millis(600),
            dry_run: false,
            trash: false,
            aborted: false,
            exit_hint: ExitCode::Ok,
            sudo_pass: SudoPassReport {
                declined: false,
                failed: false,
                items: Vec::new(),
            },
        }
    }

    #[test]
    fn summary_receipt_is_aligned_and_ascii_under_no_unicode() {
        let ascii = render_summary(
            &sample_report(),
            &Theme {
                color: false,
                unicode: false,
            },
        );
        assert!(ascii.is_ascii(), "{ascii:?}");
        assert!(ascii.contains("clean completed"));
        assert!(ascii.contains("4 MiB"));
        let widths: Vec<usize> = ascii.lines().map(str::len).collect();
        assert!(widths.iter().all(|&w| w == widths[0]), "{ascii}");
    }

    #[test]
    fn summary_receipt_unicode_has_rounded_border_and_zero_sgr_without_color() {
        let uni = render_summary(
            &sample_report(),
            &Theme {
                color: false,
                unicode: true,
            },
        );
        assert!(uni.contains('╭') && uni.contains('╯'));
        assert!(!uni.contains('\x1b'));
    }

    #[test]
    fn summary_receipt_shows_capped_error_details_and_log_path() {
        let mut report = sample_report();
        report.items.push(crate::exec::ItemReport {
            id: "log-rotate",
            freed: 0,
            removed: 0,
            staged: 0,
            skipped: Vec::new(),
            errors: vec![
                "err 1".into(),
                "err 2".into(),
                "err 3".into(),
                "err 4".into(),
            ],
        });
        let rendered = render_summary(
            &report,
            &Theme {
                color: false,
                unicode: false,
            },
        );
        assert!(rendered.is_ascii(), "{rendered:?}");
        assert!(!rendered.contains('\x1b'));
        assert!(rendered.contains("completed with errors"));
        assert!(rendered.contains("error: [log-rotate] err 1"));
        assert!(rendered.contains("error: [log-rotate] err 3"));
        assert!(!rendered.contains("err 4"));
        assert!(rendered.contains("... and 1 more (see ~/.local/state/sweep/logs/)"));
    }
}
