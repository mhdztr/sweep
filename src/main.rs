//! sweep CLI entry point.
//!
//! M0: full command surface parses; commands land milestone by milestone
//! (see ROADMAP.md). Everything here must stay thin: parse → dispatch → exit code.

use clap::{CommandFactory, Parser};
use std::io::Write as _;
use sweep::cli::{Commands, Root, RulesCommand};

fn main() {
    let root = Root::parse();
    let code = dispatch(root);
    std::process::exit(code);
}

fn dispatch(mut root: Root) -> i32 {
    // take() (not unwrap_or) leaves `root` fully intact, the scan arm needs
    // the global flags on it (`Ctx::build(&root)` reads them).
    let cmd = root.command.take().unwrap_or(Commands::Clean {
        only: Vec::new(),
        exclude: Vec::new(),
        no_prompt: false,
    });

    match cmd {
        Commands::Completion { shell } => {
            let mut out = std::io::stdout();
            clap_complete::generate(shell, &mut Root::command(), "sweep", &mut out);
            let _ = out.flush();
            0
        }

        Commands::InternalSystemPass { path } => sweep::cli::internal::run(&path),
        Commands::InternalManPage { path } => write_man_page(&path),

        Commands::Scan => sweep::cli::scan::run(root),
        Commands::Clean {
            only,
            exclude,
            no_prompt,
        } => sweep::cli::clean::run(root, &only, &exclude, no_prompt),
        Commands::Top {
            path,
            dir,
            file,
            depth,
            min_size,
            limit,
        } => sweep::cli::top::run(root, path, dir, file, depth, min_size, limit),
        Commands::History { last, logs } => sweep::cli::history::run(root, last, logs),
        Commands::Doctor => sweep::cli::doctor::run(root),
        Commands::Rules {
            command: RulesCommand::List { tier, json },
        } => sweep::cli::rules::run(root, tier, json),
        Commands::Config { command } => sweep::cli::config::run(root, command),
    }
}

fn write_man_page(path: &std::path::Path) -> i32 {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        && let Err(error) = std::fs::create_dir_all(parent)
    {
        eprintln!("error: cannot write man page {}: {error}", path.display());
        return 1;
    }
    let mut buf = Vec::new();
    if let Err(error) = clap_mangen::Man::new(Root::command()).render(&mut buf) {
        eprintln!("error: cannot write man page {}: {error}", path.display());
        return 1;
    }
    if let Err(error) = std::fs::write(path, buf) {
        eprintln!("error: cannot write man page {}: {error}", path.display());
        return 1;
    }
    0
}
