//! `sweep top`: biggest directories or files under a root.
//! Spec: `docs/CLI-UX.md` §2.3 / §12.2.

use crate::cli::Root;
use crate::ctx::Ctx;
use crate::report::TopReport;
use crate::rules::display_path;
use crate::scan::top::{self, TopMode, TopOptions, TopScanResult};
use crate::ui::Theme;
use crate::ui::format::format_bytes;
use crate::ui::render::sanitize;
use std::io::Write as _;
use std::path::Path;

pub fn run(
    root: Root,
    path: String,
    _dir: bool,
    file: bool,
    depth: u8,
    min_size: String,
    limit: usize,
) -> i32 {
    let ctx = match Ctx::build(&root) {
        Ok(ctx) => ctx,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };

    let min_bytes = match top::parse_size(&min_size) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("error: invalid --min-size '{min_size}': {error}");
            return 1;
        }
    };

    let mode = if file { TopMode::Files } else { TopMode::Dirs };
    let scan_root = top::resolve_top_root(&ctx.home, &path);
    let opts = TopOptions {
        root: scan_root,
        mode,
        depth,
        min_size: min_bytes,
        limit,
        follow_mounts: ctx.config.scan.follow_mounts,
        exclude_paths: ctx.scan_excludes.clone(),
    };

    let result = match top::scan_top(&opts) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };

    if ctx.flags.json {
        let report = TopReport::from_scan(&result);
        let output = serde_json::to_string(&report).unwrap_or_else(|_| {
            "{\"version\":1,\"kind\":\"top\",\"roots\":[],\"mode\":\"dirs\",\"entries\":[],\"scan_ms\":0}".into()
        });
        println!("{output}");
        return 0;
    }

    let theme = Theme {
        color: ctx.flags.color,
        unicode: ctx.flags.unicode,
    };

    if result.entries.is_empty() {
        let ge = if theme.unicode { "≥" } else { ">=" };
        println!("nothing {ge} {} found", format_bytes(min_bytes));
        return 0;
    }

    print!("{}", render_top_table(&result, &ctx.home, &theme));
    let _ = std::io::stdout().flush();
    0
}

pub fn render_top_table(result: &TopScanResult, home: &Path, theme: &Theme) -> String {
    let le = if theme.unicode { "≤" } else { "<=" };
    let ge = if theme.unicode { "≥" } else { ">=" };
    let sep = if theme.unicode { "·" } else { "|" };
    let root_label = result
        .roots
        .first()
        .map(|root| {
            let shown = if root == home {
                "~".to_string()
            } else {
                display_path(home, root)
            };
            sanitize(&shown, theme.unicode)
        })
        .unwrap_or_else(|| "~".to_string());

    let mut out = String::new();
    match result.mode {
        TopMode::Dirs => {
            out.push_str(&format!(
                "  biggest directories under {root_label}  (depth {le} {}, {ge} {})\n\n",
                result.depth,
                format_bytes(result.min_size)
            ));
        }
        TopMode::Files => {
            out.push_str(&format!(
                "  biggest files under {root_label}  ({ge} {})\n\n",
                format_bytes(result.min_size)
            ));
        }
    }

    let rank_width = result.entries.len().max(1).to_string().len();
    let formatted_sizes: Vec<String> = result
        .entries
        .iter()
        .map(|entry| format_bytes(entry.bytes))
        .collect();
    let size_width = formatted_sizes.iter().map(String::len).max().unwrap_or(0);

    let max_bytes = result
        .entries
        .first()
        .map(|entry| entry.bytes)
        .unwrap_or(1)
        .max(1);
    let bar_cells = 18usize;
    let pal = crate::ui::theme::Palette::new(theme.color, theme.unicode);
    let divider = crate::ui::art::hairline(68, theme.unicode);
    out.push_str(&format!(
        "  {}\n",
        pal.ansi(crate::ui::theme::INK_DIM, &divider)
    ));

    for (idx, (entry, size_text)) in result
        .entries
        .iter()
        .zip(formatted_sizes.iter())
        .enumerate()
    {
        let shown = sanitize(&display_path(home, &entry.path), theme.unicode);
        let rank = format!("{:>width$}.", idx + 1, width = rank_width);
        let padded_size = format!("{size_text:>size_width$}");
        let bar = crate::ui::art::weight_bar(entry.bytes, max_bytes, bar_cells, theme.unicode);
        out.push_str(&format!(
            "  {} {}  {}  {}\n",
            pal.ansi(crate::ui::theme::INK_MUTED, &rank),
            pal.ansi(crate::ui::theme::INK_BRIGHT, &padded_size),
            pal.ansi(
                if idx == 0 {
                    crate::ui::theme::INK_BRIGHT
                } else {
                    crate::ui::theme::INK_MUTED
                },
                &bar,
            ),
            shown
        ));
    }
    out.push_str(&format!(
        "  {}\n",
        pal.ansi(crate::ui::theme::INK_DIM, &divider)
    ));

    let mount_label = if result.follow_mounts {
        "mounts followed"
    } else {
        "mounts bounded"
    };
    let footer = format!(
        "  scan: {:.1}s {sep} {mount_label} {sep} symlinks not followed\n",
        result.scan_ms as f64 / 1000.0
    );
    out.push_str(&theme.dim(&footer));
    out
}
