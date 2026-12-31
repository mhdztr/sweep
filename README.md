<div align="center">

<img src="https://raw.githubusercontent.com/mhdztr/sweep/main/docs/assets/logo.png" alt="sweep — ASCII broom logo and wordmark" width="760" />

<br />

**A tactile, safety-first storage cleaner for Linux.**
<br />
Monochrome-first Ratatui TUI with an animated ASCII broom, explicit confirmation gates, and zero blind deletions.

<br />

[![CI](https://github.com/mhdztr/sweep/actions/workflows/ci.yml/badge.svg)](https://github.com/mhdztr/sweep/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/mhdztr/sweep?display_name=tag)](https://github.com/mhdztr/sweep/releases/latest)
[![PyPI](https://img.shields.io/pypi/v/sweep-linux)](https://pypi.org/project/sweep-linux/)
[![License: MIT](https://img.shields.io/github/license/mhdztr/sweep)](LICENSE)
![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-3a3d4a?logo=rust&logoColor=white)
![Linux](https://img.shields.io/badge/platform-linux-3a3d4a?logo=linux&logoColor=white)

<br />

<img src="https://raw.githubusercontent.com/mhdztr/sweep/main/docs/assets/screenshot-workspace.png" alt="sweep interactive workspace screenshot" width="880" />

</div>

---

## Why `sweep`?

Disk cleaners usually fall into two camps: cryptic one-liners that delete too much, or bloated GUIs that hide what they touch. `sweep` is a single fast Rust binary built for Linux power users who want **clarity, speed, and zero surprises**:

- **Monochrome-First + Surgical Signal Color:** 90% calm grayscale ink for borders, paths, and trees. Color appears strictly where it guides decisions: sage (`+` safe / done), amber (`!` caution / guard), coral (`#` destructive / locked), and ice-blue (`~` report-only).
- **Animated ASCII Broom Physics:** Watch the broom patrol your filesystem while scanning, swish when you toggle categories, push back the clutter pile while cleaning, and sparkle when done. Respects `SWEEP_REDUCE_MOTION=1`.
- **4-Tab Interactive Workspace:** `[1 Clean]` checklist with live Inspector and `/` search filter, `[2 Map]` interactive disk-usage bar explorer, `[3 History]` freed-space trend graph, and `[4 Doctor]` environment diagnostics — with full mouse click/scroll and Vim/arrow navigation.
- **Safety Gates You Can Feel:** Destructive rules stay locked outside `--preset full` and require typing `PURGE` into interactive letter-slot boxes (with a tactile shake on mistype). Pressing `Esc` in any modal returns safely to the selection list.
- **Single Batched Sudo Pass:** User-level cleanup runs first; privileged system cleanup is validated and run once after explicit confirmation. No blind `sudo` loops, no `sh -c`, no network access ever.
- **Accessible Everywhere:** First-class `--no-unicode` (strictly 7-bit ASCII), `--no-color` / `NO_COLOR`, `--json` scripting schemas, and `--dry-run` previews.

---

## Visual Tour

<table>
  <tr>
    <td align="center" width="50%">
      <img src="https://raw.githubusercontent.com/mhdztr/sweep/main/docs/assets/screenshot-broom.png" alt="sweep animated ASCII broom sweeping clutter" width="100%" />
      <br />
      <sub><strong>Live Sweep Stage</strong> — animated ASCII broom clearing clutter with real-time progress and per-rule status.</sub>
    </td>
    <td align="center" width="50%">
      <img src="https://raw.githubusercontent.com/mhdztr/sweep/main/docs/assets/screenshot-purge.png" alt="sweep destructive PURGE confirmation modal" width="100%" />
      <br />
      <sub><strong>Destructive Gate (P3)</strong> — double-bordered coral modal with letter-slot matching and mistype shake. <code>Esc</code> returns to the list.</sub>
    </td>
  </tr>
</table>

---

## Quick Start

```sh
# 1. Inspect reclaimable space (read-only)
sweep scan

# 2. Preview safe cleanup without touching files
sweep clean --preset safe --dry-run

# 3. Launch the interactive 4-tab TUI
sweep clean

# 4. Run a non-interactive safe cleanup
sweep clean --preset safe --yes
```

Explore the rest of the CLI:

```sh
sweep top                  # largest directories and files (horizontal bar view)
sweep doctor               # environment, package manager, and rule diagnostics
sweep rules list           # full rule catalog with current detect/guard state
sweep history --last 10    # past cleanup runs and audit logs
sweep config init          # write annotated ~/.config/sweep/config.toml
```

### Display Modes

```sh
sweep clean --no-unicode                 # strict 7-bit ASCII borders, bars, and broom
sweep clean --no-color                   # pure monochrome black-and-white (zero SGR)
SWEEP_REDUCE_MOTION=1 sweep clean        # freeze animations and snap counters instantly
```

---

## Interactive Controls

| Key / Input | Action |
|---|---|
| `Up` / `Down` / `j` / `k` | Move cursor (or scroll Inspector / modal list) |
| `Space` / Click | Toggle selected rule |
| `a` / `n` / `i` | Select all safe / deselect all / invert |
| `p` / Click `[Safe|Reg|Full]` | Cycle or jump to preset |
| `/` | Live filter rules (`Esc` clears filter) |
| `Tab` | Switch focus between Categories and Inspector |
| `1` – `4` / Click tab | Switch `Clean` / `Map` / `History` / `Doctor` |
| `Enter` | Proceed to confirmation gates (`Clean`) or drill down (`Map`) |
| `Esc` (in modal) | Cancel gate and return to the selection list |
| `q` / `Esc` (in workspace) | Quit without deleting anything (exit `2`) |
| `Ctrl-C` | Abort immediately (exit `2`) |
| `?` | Toggle keymap help overlay |

---

## Install

### Arch Linux (AUR)

```sh
yay -S sweep-bin   # prebuilt static musl binary (recommended)
yay -S sweep       # build from source
```

### Prebuilt Binaries (GitHub Releases)

Download the archive for `x86_64-unknown-linux-musl`, `x86_64-unknown-linux-gnu`, or `aarch64-unknown-linux-gnu` from [Releases](https://github.com/mhdztr/sweep/releases/latest) and verify its integrity:

```sh
sha256sum -c checksums.sha256
gh attestation verify sweep-v0.2.0-x86_64-unknown-linux-musl.tar.gz -R mhdztr/sweep
```

Extract and place `sweep` on your `PATH`. Release archives also include shell completions (`bash`, `zsh`, `fish`), `man sweep`, and disabled-by-default systemd report units.

### Python (`pip` / `pipx` / `uv`)

The PyPI package is named `sweep-linux` and ships the native Rust `sweep` binary directly via `maturin` (`bindings = "bin"`):

```sh
pip install sweep-linux          # or: pipx install sweep-linux
uv tool install sweep-linux      # installs the `sweep` command
uvx --from sweep-linux sweep     # run without installing
```

### From Source (Cargo)

Requires Rust **1.88+**:

```sh
cargo install --path . --locked
```

---

## Safety Model

`sweep` is conservative by design.

- `scan` and `--dry-run` never mutate the filesystem.
- Never-touch roots (Documents, Pictures, Videos, Music, Projects, `/etc`, `/usr`, `/boot`) are rejected in both scanning and execution.
- Destructive rules stay locked outside `--preset full` and require typing `PURGE` per category.
- `--yes` **never** bypasses destructive confirmations (only `--i-know-what-im-doing` does).
- External commands execute via argv arrays only (never `sh -c`), and `sweep` never makes network requests.
- Sudo is batched into one explicit, SHA-256 digest-checked system pass after user-level cleanup.

Read the full threat model and gate specification in [docs/SAFETY.md](docs/SAFETY.md).

---

## Presets

| Preset | Behavior |
|---|---|
| `safe` | Selects only safe (`+`) rules. |
| `regular` *(default)* | Selects safe rules plus your configured includes; caution rules stay opt-in. |
| `full` | Unlocks all tiers for selection; destructive (`#`) rules still require typed `PURGE`. |

---

## Rule Catalog

Tiers: `+` safe, `!` caution, `~` report-only, `#` destructive.

| id | tier | sudo | summary |
|---|---|---|---|
| `tmp` | `+` | no | Temp files in `/tmp` and `/var/tmp` past `keep_days` |
| `user-cache` | `+` | no | `~/.cache/*` minus whitelist and sibling rules |
| `thumbnails` | `+` | no | `~/.cache/thumbnails/**` |
| `trash` | `+` | no | XDG Trash files and metadata |
| `journal-user` | `+` | no | User systemd journal vacuum |
| `browser-cache` | `+` | no | Browser disk/code caches (guarded while running) |
| `editor-cache` | `+` | no | Editor caches (guarded while running) |
| `tool-caches` | `+` | no | Developer tool caches (npm, pnpm, pip, uv, cargo, go, etc.) |
| `app-caches` | `+` | no | Desktop app caches (guarded while running) |
| `log-rotate` | `+` | no | Rotated/compressed user and system logs |
| `xdg-state-junk` | `+` | no | Crash dumps/logs under `~/.local/state` (coredumps separate) |
| `pacman-cache` | `!` | yes | `paccache -rk2` (or `-rk0` under `full` unless configured) |
| `journal-system` | `!` | yes | System journal vacuum (`--vacuum-size`) |
| `aur-builds` | `!` | no | Stale paru/yay build directories (`.git` preserved) |
| `orphans` | `!` | yes | Unused pacman orphan packages (`pacman -Rns`) |
| `flatpak-unused` | `!` | no* | Unused Flatpak runtimes (user pass + optional system pass) |
| `apt-cache-clean` | `!` | yes | Debian/Ubuntu `apt clean` + `apt autoclean` |
| `dnf-cache-clean` | `!` | yes | Fedora/RHEL `dnf clean all` |
| `zypper-cache-clean` | `!` | yes | openSUSE `zypper clean --all` |
| `docker` | `!` | no* | Unused Docker images, build cache, containers, and volumes |
| `podman` | `!` | no* | Unused Podman images, build cache, and containers |
| `dev-artifacts` | `!` | no | Stale `target`/`node_modules`/`.venv` older than 30 days |
| `steam-shader` | `!` | no | Steam shader cache directories (guarded while Steam runs) |
| `snapshots-report` | `~` | no | Snapper/btrfs snapshot count report (never deletes) |
| `downloads` | `#` | no | Entire `~/Downloads` (respects `keep_days` rescue) |
| `cache-deep` | `#` | no | Full `~/.cache` wipe ignoring whitelist |
| `tmp-full` | `#` | no | `/tmp` and `/var/tmp` without age gate (protections kept) |
| `pkgcache-zero` | `#` | yes | Purge entire pacman package cache (`-rk0`) |
| `purge-logs` | `#` | yes | Truncate live `/var/log` files and delete archives |

`*` `flatpak-unused`, `docker`, and `podman` may require elevation depending on system/user scope.

See [docs/RULES-CATALOG.md](docs/RULES-CATALOG.md) for exact paths, guards, and config keys.

---

## Automation, Config & JSON

```sh
# Configuration
sweep config init      # create ~/.config/sweep/config.toml
sweep config path      # print config path
sweep config edit      # open in $EDITOR

# Machine-readable JSON output (schema v1)
sweep scan --json
sweep clean --preset safe --yes --json
sweep top --json
sweep history --json
```

Release archives ship `sweep.service` and `sweep.timer` (report-only `sweep scan --json` to the journal, shipped **disabled**).

---

## Documentation

| Document | Contents |
|---|---|
| [docs/SAFETY.md](docs/SAFETY.md) | Threat model, never-touch roots, confirmation gates, sudo protocol |
| [docs/CLI-UX.md](docs/CLI-UX.md) | Commands, TUI interactions, copy catalog, exit codes |
| [docs/RULES-CATALOG.md](docs/RULES-CATALOG.md) | Exact rule definitions, guards, and distro matrix |
| [docs/CONFIG.md](docs/CONFIG.md) | Configuration keys, presets, and `[[custom]]` rules |
| [docs/JSON-SCHEMAS.md](docs/JSON-SCHEMAS.md) | Versioned JSON output schemas |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Module layout and internal design |
| [docs/CI-CD.md](docs/CI-CD.md) | Security checks, release matrix, and AUR packaging |
| [ROADMAP.md](ROADMAP.md) | Milestones and status |

---

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-targets --locked
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines and [SECURITY.md](SECURITY.md) for vulnerability reporting.

## License

MIT — see [LICENSE](LICENSE).
