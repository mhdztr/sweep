//! Read-only environment diagnostics.

use crate::cli::Root;
use crate::ctx::Ctx;
use crate::rules::command_exists;
use crate::system::snapper;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct DoctorReport {
    pub host: String,
    pub filesystem: String,
    pub package: String,
    pub sudo: String,
    pub desktop: String,
    pub snapper: String,
    pub containers: String,
    pub flatpak: String,
    pub rules: String,
    pub config: String,
}

pub fn run(root: Root) -> i32 {
    let ctx = match Ctx::build(&root) {
        Ok(ctx) => ctx,
        Err(error) => {
            eprintln!("error: {error}");
            return 1;
        }
    };
    let report = from_ctx(&ctx);
    if root.json {
        println!(
            "{}",
            serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_string())
        );
    } else {
        let theme = crate::ui::Theme {
            color: ctx.flags.color,
            unicode: ctx.flags.unicode,
        };
        print!("{}", render_themed(&report, &theme));
    }
    0
}

pub fn from_ctx(ctx: &Ctx) -> DoctorReport {
    let sudo = if command_exists("sudo") {
        "available (sudo)"
    } else if command_exists("pkexec") {
        "available (pkexec)"
    } else {
        "unavailable: neither sudo nor pkexec found"
    };
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "unavailable: XDG_CURRENT_DESKTOP not set".to_string());
    let snapper = snapper::detect()
        .map(|report| format!("{} configs, {} snapshots", report.configs, report.snapshots))
        .unwrap_or_else(|| "unavailable: snapper data could not be read".to_string());
    let containers = match (command_exists("docker"), command_exists("podman")) {
        (true, true) => "docker and podman available".to_string(),
        (true, false) => "docker available; podman unavailable".to_string(),
        (false, true) => "podman available; docker unavailable".to_string(),
        (false, false) => "unavailable: docker and podman not found".to_string(),
    };
    let flatpak = if command_exists("flatpak") {
        "available".to_string()
    } else {
        "unavailable: flatpak not found".to_string()
    };

    DoctorReport {
        host: format!("{} ({})", ctx.system.distro_name, ctx.system.distro_id),
        filesystem: format!(
            "{}; root {} / {} used",
            ctx.system.fstype, ctx.system.root_total, ctx.system.root_used
        ),
        package: ctx
            .system
            .pkgman
            .clone()
            .unwrap_or_else(|| "unavailable: no package manager detected".to_string()),
        sudo: sudo.to_string(),
        desktop,
        snapper,
        containers,
        flatpak,
        rules: "sweep rule registry active".to_string(),
        config: crate::config::default_path(&ctx.home)
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "unavailable: config path could not be resolved".to_string()),
    }
}

pub fn render(report: &DoctorReport) -> String {
    format!(
        "host: {}\nfilesystem: {}\npackage: {}\nsudo: {}\ndesktop: {}\nsnapper: {}\ncontainers: {}\nflatpak: {}\nrules: {}\nconfig: {}\n",
        report.host,
        report.filesystem,
        report.package,
        report.sudo,
        report.desktop,
        report.snapper,
        report.containers,
        report.flatpak,
        report.rules,
        report.config,
    )
}

pub fn render_themed(report: &DoctorReport, theme: &crate::ui::Theme) -> String {
    use crate::ui::theme::{self, Palette, sanitize};
    let pal = Palette::new(theme.color, theme.unicode);
    let divider = crate::ui::art::hairline(64, theme.unicode);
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
    let mut out = String::new();
    out.push_str(&format!(
        "\n  {}\n",
        pal.ansi_bold(theme::INK_BRIGHT, "sweep doctor")
    ));
    out.push_str(&format!("  {}\n", pal.ansi(theme::INK_DIM, &divider)));
    for (k, v) in rows {
        let (pill, color) = if v.starts_with("unavailable") {
            ("[OFF ]", theme::INK_MUTED)
        } else if v.contains("could not") {
            ("[WARN]", theme::CAUTION)
        } else {
            ("[OK  ]", theme::SAFE)
        };
        out.push_str(&format!(
            "  {} {} {}{}\n",
            pal.ansi(color, pill),
            pal.ansi(theme::INK_MUTED, &format!("{k}:")),
            " ".repeat(12usize.saturating_sub(k.len() + 1)),
            sanitize(v, theme.unicode)
        ));
    }
    out.push_str(&format!("  {}\n", pal.ansi(theme::INK_DIM, &divider)));
    out
}
