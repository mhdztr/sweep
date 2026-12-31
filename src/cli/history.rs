//! History viewer for past sweep runs and audit logs.

use crate::cli::Root;
use crate::ctx::Ctx;
use crate::report::HistoryReport;
use crate::state;
use crate::ui::format::format_bytes;
use std::io::Write as _;

pub fn run(root: Root, last: usize, logs: bool) -> i32 {
    let ctx = match Ctx::build(&root) {
        Ok(ctx) => ctx,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let state_dir = state::state_dir(&ctx.home);
    let (mut records, malformed) = match state::read_history(&state_dir) {
        Ok(result) => result,
        Err(error) => {
            eprintln!("error: cannot read history: {error}");
            return 1;
        }
    };
    if malformed > 0 {
        eprintln!("warning: skipped {malformed} malformed history record(s)");
    }
    if last > 0 {
        records.truncate(last);
    }

    if root.json {
        let report = HistoryReport::new(records);
        let output = serde_json::to_string(&report)
            .unwrap_or_else(|_| "{\"version\":1,\"kind\":\"history\",\"runs\":[]}".into());
        println!("{output}");
    } else if records.is_empty() {
        println!("no runs recorded yet");
    } else {
        let theme = crate::ui::Theme {
            color: ctx.flags.color,
            unicode: ctx.flags.unicode,
        };
        print!("{}", render_table_themed(&records, &theme));
        let _ = std::io::stdout().flush();
    }

    if logs && !root.json {
        print!("{}", render_logs(&state_dir));
        let _ = std::io::stdout().flush();
    }
    0
}

pub fn render_table(records: &[state::HistoryRecord]) -> String {
    render_table_themed(
        records,
        &crate::ui::Theme {
            color: false,
            unicode: false,
        },
    )
}

pub fn render_table_themed(records: &[state::HistoryRecord], theme: &crate::ui::Theme) -> String {
    let pal = crate::ui::theme::Palette::new(theme.color, theme.unicode);
    let divider = crate::ui::art::hairline(58, theme.unicode);
    let mut out = format!(
        "  {:<20} {:<11} {:<13} {}\n  {}\n",
        "when",
        "preset",
        "mode",
        "freed",
        pal.ansi(crate::ui::theme::INK_DIM, &divider)
    );
    for record in records {
        out.push_str(&format!(
            "  {:20} {:11} {:13} {}\n",
            record.ts,
            record.preset,
            record.mode,
            pal.ansi(crate::ui::theme::SAFE, &format_bytes(record.freed_total))
        ));
    }
    out.push_str(&format!(
        "  {}\n",
        pal.ansi(crate::ui::theme::INK_DIM, &divider)
    ));
    out
}

pub fn render_logs(state_dir: &std::path::Path) -> String {
    let dir = state::logs_dir_path(state_dir);
    let mut entries = std::fs::read_dir(&dir)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.flatten())
        .filter(|entry| {
            entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                == Some("log")
        })
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            Some((entry.path(), metadata.len(), metadata.modified().ok()))
        })
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| right.2.cmp(&left.2).then_with(|| left.0.cmp(&right.0)));

    let mut out = String::from(
        "\n  log files\n  when                  name                                      bytes\n",
    );
    for (path, bytes, modified) in entries {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("unknown");
        let when = modified
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| state::run_id_from_unix(duration.as_secs()))
            .unwrap_or_else(|| "unknown".into());
        out.push_str(&format!(
            "  {:20} {:40} {}\n",
            when,
            name,
            format_bytes(bytes)
        ));
    }
    out
}
