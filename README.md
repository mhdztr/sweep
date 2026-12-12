# sweep

[![CI](https://github.com/mhdztr/sweep/actions/workflows/ci.yml/badge.svg)](https://github.com/mhdztr/sweep/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/mhdztr/sweep)](LICENSE)
![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange?logo=rust&logoColor=white)
![Status: v0.1.0-rc](https://img.shields.io/badge/status-v0.1.0--rc-blue)

**Advanced, safety-first storage cleaner for Linux, Arch-first, distro-aware everywhere.**

## Contents

- [Why](#why)
- [Install](#install)
- [Quickstart](#quickstart)
- [Presets](#presets)
- [Safety invariants (non-negotiable)](#safety-invariants-non-negotiable)
- [Rule catalog](#rule-catalog)
- [Commands](#commands)
- [FAQ](#faq)
- [Documentation](#documentation)
- [Contributing](#contributing)
- [License](#license)

`sweep` scans your system for reclaimable space, lets you toggle cleanup categories
in a color-coded checklist, and cleans them behind explicit safety gates. Regular
cleanup is a two-key affair; the *full purge* (everything, including your entire
`~/Downloads`) demands you type `PURGE` per category, on purpose.

> **Status: `v0.1.0` release candidate.** Code, tests, systemd units, and AUR
> packaging recipes are complete locally; maintainer VM matrix testing and the
> `v0.1.0` tag publish remain in [ROADMAP.md](ROADMAP.md).

## Why

Six wiki pages (`paccache`, `journalctl --vacuum`, `docker system df`, AUR cache
locations, orphan removal, browser caches) collapse into one checklist with:

- **Tiers of danger**: `+` safe defaults · `!` opt-in cautions · `#` gated destruction · `~` report-only
- **Nothing blind**: scan first, sizes + counts + newest-file age before any delete
- **Honest skips**: running guarded apps, open files in `/tmp`, live sockets, and protected paths are reported rather than silently touched
- **Scriptable**: `--json`, stable exit codes, `--dry-run`, presets, and TOML `[[custom]]` rules

## Install

### Arch Linux (AUR)

```sh
yay -S sweep-bin        # prebuilt static musl binary + man page + completions + timer
yay -S sweep            # source build from release tarball
```

### Static release binary

Download `sweep-v0.1.0-x86_64-unknown-linux-musl.tar.gz` (or `gnu` / `aarch64`)
from GitHub Releases, then verify checksums and SLSA provenance:

```sh
sha256sum -c checksums.sha256
gh attestation verify sweep-v0.1.0-x86_64-unknown-linux-musl.tar.gz -R mhdztr/sweep
tar xzf sweep-v0.1.0-x86_64-unknown-linux-musl.tar.gz
```

### From source

```sh
cargo install --path . --locked
```

> Flatpak is **not** planned: the sandbox has a private `/tmp`, no sudo, and no
> pacman/systemd, so a storage cleaner cannot do its job correctly inside it.
> The decision and its rationale are in [docs/CI-CD.md](docs/CI-CD.md) §7.3.

## Quickstart

```sh
sweep scan                            # read-only: what is reclaimable?
sweep clean                           # interactive checklist (default flow)
sweep clean --preset safe --yes       # scripted, safe tier only
sweep clean --preset safe --dry-run   # preview safe cleanup, touch nothing
sweep top                             # largest directories under ~
sweep doctor                          # distro, tools, and active rule diagnostics
sweep history --logs                  # past runs and audit logs
sweep config init                     # write ~/.config/sweep/config.toml (0600)
```

Optional shell alias:

```sh
alias sweep-full='sweep clean --preset full'
```

## Presets

| Preset | What's selected |
|---|---|
| `safe` | only always-safe categories (tmp, caches, trash, thumbnails…) |
| `regular` *(default)* | safe + your `[presets.regular]` config includes; cautions opt-in |
| `full` | everything; destructive categories unlock unchecked behind typed `PURGE` |

## Safety invariants (non-negotiable)

1. `scan` and `--dry-run` never modify anything (CI-enforced).
2. Destructive rules only unlock under `full` and require typed `PURGE` per category;
   `--yes` does **not** bypass them (only `--i-know-what-im-doing` does).
3. Hardcoded never-touch list: your Documents/Pictures/Videos/Music/Projects,
   `/etc`, `/usr`, `/boot`, live sockets, `systemd-private-*`, `.git` histories.
4. Sudo happens once, batched, after user-level cleanup, or not at all (decline = skip + report).

Full model: [docs/SAFETY.md](docs/SAFETY.md).

## Rule catalog

Tiers use ASCII glyphs: `+` safe, `!` caution, `~` report-only, `#` destructive.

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

`*` `flatpak-unused`, `docker`, and `podman` elevate only when targeting system installations or a root-owned daemon socket.
See [docs/RULES-CATALOG.md](docs/RULES-CATALOG.md) for exact paths, guards, and config keys.

## Commands

`scan` · `clean` · `top` · `history` · `doctor` · `rules list` ·
`config init|path|edit` · `completion bash|zsh|fish`, details in [docs/CLI-UX.md](docs/CLI-UX.md).

## FAQ

- **Why is `~/Downloads` in `sweep` at all?**
  It is locked outside `--preset full`, checked off by default even under `full`,
  requires typing `PURGE` interactively (or `--i-know-what-im-doing` for scripts),
  and honors `keep_days` rescue.
- **Does the systemd timer delete files automatically?**
  No. `dist/sweep.timer` ships **disabled** by the package and triggers
  `sweep scan --json` (`ProtectHome=read-only`, `ProtectSystem=strict`), writing
  a weekly report to the systemd journal (`systemctl enable --now sweep.timer`,
  inspect with `journalctl -u sweep`). Auto-cleaning requires an explicit unit
  override by the administrator.
- **How does `sudo` work?**
  All user-owned rules run first. If any selected rules need root, `sweep` writes
  a `0600` SHA-256-signed plan and invokes `sudo` (or `pkexec`) **once** via
  `sweep internal-system-pass`. Declining sudo skips only the system pass.
- **Can I stage deletions to XDG Trash instead of unlinking?**
  Yes: pass `--trash` (or set `trash_instead_of_delete = true` in config) for
  supported file/symlink rules.

## Documentation

| Doc | What |
|---|---|
| [ROADMAP.md](ROADMAP.md) | build milestones + status |
| [CONTEXT.md](CONTEXT.md) | decisions, conventions, resume playbook |
| [docs/MASTER-PLAN.md](docs/MASTER-PLAN.md) | product scope, stories, metrics |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | modules, types, config, schemas |
| [docs/RULES-CATALOG.md](docs/RULES-CATALOG.md) | all 29 rules, spec of record |
| [docs/CLI-UX.md](docs/CLI-UX.md) | commands, prompts, exit codes |
| [docs/SAFETY.md](docs/SAFETY.md) | threat model, gates, sudo protocol |
| [docs/CONFIG.md](docs/CONFIG.md) | configuration file schema and precedence |
| [docs/JSON-SCHEMAS.md](docs/JSON-SCHEMAS.md) | versioned JSON schemas (`scan`/`clean`/`top`/`history`) |
| [docs/CI-CD.md](docs/CI-CD.md) | CI, security scanning, releases, AUR packaging |
| [CONTRIBUTING.md](CONTRIBUTING.md) | development workflow, verification gate, commit style |

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). In short: read `AGENTS.md` and
`docs/SAFETY.md` first, keep `scan` and `--dry-run` non-mutating, update the
spec docs in the same commit as any rule or CLI change, and run the full
verification gate before proposing a change.

## License

MIT, see [LICENSE](LICENSE).
