# sweep

[![CI](https://github.com/mhdztr/sweep/actions/workflows/ci.yml/badge.svg)](https://github.com/mhdztr/sweep/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/mhdztr/sweep?display_name=tag)](https://github.com/mhdztr/sweep/releases/latest)
[![License: MIT](https://img.shields.io/github/license/mhdztr/sweep)](LICENSE)
![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange?logo=rust&logoColor=white)

`sweep` is a safety-first disk cleanup CLI for Linux. It scans for reclaimable space, shows exactly what will be removed, and only performs cleanup behind explicit confirmations.

It is designed for Arch-based systems first, with distro-aware rule detection for Debian/Ubuntu, Fedora/RHEL, and openSUSE.

## What it does

- Scans common reclaimable locations (caches, temp files, trash, logs, package caches, container/build artifacts).
- Classifies every rule by risk tier before any deletion.
- Supports interactive selection and scripted runs (`--dry-run`, `--yes`, `--json`, presets).
- Runs privileged cleanup as a single, explicit system pass (no blind `sudo` calls).
- Keeps a local run history for auditability.

## Safety model

`sweep` is conservative by default.

- `scan` and `--dry-run` never modify the filesystem.
- Destructive rules are locked outside `--preset full`.
- Destructive cleanup requires typing `PURGE` per category.
- `--yes` does **not** bypass destructive confirmations (only `--i-know-what-im-doing` does).
- Protected paths and live/runtime-sensitive locations are excluded by design.
- Sudo is batched: user-level cleanup runs first; system cleanup runs once after confirmation.

See the full threat model and gates in [docs/SAFETY.md](docs/SAFETY.md).

## Install

### Arch Linux (AUR)

```sh
yay -S sweep-bin   # prebuilt release binary (recommended)
yay -S sweep       # build from source
```

### Prebuilt binaries (GitHub Releases)

Download the archive for your target from [Releases](https://github.com/mhdztr/sweep/releases/latest), then verify it:

```sh
sha256sum -c checksums.sha256
gh attestation verify sweep-v0.1.0-x86_64-unknown-linux-musl.tar.gz -R mhdztr/sweep
```

Extract and place `sweep` on your `PATH`.

### From source

```sh
cargo install --path . --locked
```

## Quick start

```sh
# 1) Inspect what can be reclaimed (read-only)
sweep scan

# 2) Preview a safe cleanup (no changes)
sweep clean --preset safe --dry-run

# 3) Run interactive cleanup
sweep clean

# 4) Scripted safe cleanup (non-interactive)
sweep clean --preset safe --yes
```

Useful commands:

```sh
sweep top                              # largest files/directories
sweep doctor                           # environment + rule diagnostics
sweep rules list                       # rule catalog and current state
sweep history --last 10                # recent runs
sweep config init                      # write ~/.config/sweep/config.toml
```

## Presets

| Preset | Behavior |
|---|---|
| `safe` | Selects only safe (`+`) rules. |
| `regular` (default) | Selects safe rules plus your configured includes; caution rules stay opt-in. |
| `full` | Unlocks all tiers for selection, but destructive (`#`) rules still require typed `PURGE`. |

## Rule catalog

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

For exact paths, guards, and configuration keys, see [docs/RULES-CATALOG.md](docs/RULES-CATALOG.md).

## Automation

A report-only systemd user/system unit is included in release archives (`sweep.service` / `sweep.timer`).

- The timer runs `sweep scan --json` and writes output to the journal.
- It does **not** delete files automatically.
- The timer is shipped disabled; enable it explicitly if you want scheduled reports.

## Configuration

```sh
sweep config init      # create config file
sweep config path      # print config path
sweep config edit      # open in $EDITOR
```

Default config path: `~/.config/sweep/config.toml` (see [docs/CONFIG.md](docs/CONFIG.md)).

## JSON output

Machine-readable output is available for scripting:

```sh
sweep scan --json
sweep clean --preset safe --yes --json
sweep top --json
sweep history --json
```

Schema details: [docs/JSON-SCHEMAS.md](docs/JSON-SCHEMAS.md).

## Documentation

- [docs/SAFETY.md](docs/SAFETY.md) - safety model and gates
- [docs/CLI-UX.md](docs/CLI-UX.md) - command behavior and UX
- [docs/RULES-CATALOG.md](docs/RULES-CATALOG.md) - rule specifications
- [docs/CONFIG.md](docs/CONFIG.md) - configuration reference
- [docs/JSON-SCHEMAS.md](docs/JSON-SCHEMAS.md) - JSON output schemas
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) - internal design
- [docs/CI-CD.md](docs/CI-CD.md) - release/CI pipeline
- [ROADMAP.md](ROADMAP.md) - project status and milestones

## Development

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-targets --locked
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the full workflow.

## License

MIT. See [LICENSE](LICENSE).
