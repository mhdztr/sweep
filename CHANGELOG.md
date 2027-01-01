# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.2] - 2027-01-01

### Fixed

- Hoisted `/proc/*/fd` open-file scanning out of the per-file deletion loop in
  `src/exec/del.rs` (once per rule into a `HashSet`), cached ancestor symlink
  checks, precomputed never-touch roots, and merged duplicate
  `symlink_metadata` calls — cutting ~120k-file cleanups from ~16 minutes down
  to seconds.
- Treated `NotFound` races on files vanishing between scan and deletion as
  benign instead of failing the run with exit code `3`.
- Skipped unwritable `/var/log` directories in unprivileged `log-rotate` scans
  instead of failing with `Permission denied`.
- Excluded `aur-builds` (`~/.cache/paru`, `~/.cache/yay`) from `user-cache`
  overlaps so safe cleanup does not sweep caution-tier AUR checkouts.

### Added

- Added Zen Browser (`~/.cache/zen/*/{cache2,startupCache,OfflineCache}` and
  `zen` / `zen-bin` process guard) to `browser-cache`.
- Displayed up to 3 per-rule error details and the
  `~/.local/state/sweep/logs/` path below the summary receipt when errors occur.

### Changed

- Updated `.github/workflows/release.yml` to publish GitHub Releases directly
  instead of creating drafts.
- Promoted `pip` / `pipx` / `uv` (`sweep-linux`) to the top of `README.md`'s
  Install section.

## [0.2.1] - 2027-01-01

### Added

- **PyPI (`sweep-linux`) packaging:**
  - Added `pyproject.toml` using `maturin` (`bindings = "bin"`, dynamic version
    from `Cargo.toml`) to ship the native Rust `sweep` binary via `pip`,
    `pipx`, and `uv`.
  - Added `build-wheels` (`manylinux` x86_64/aarch64, `musllinux_1_2` x86_64,
    and `sdist`) and OIDC Trusted Publishing `pypi` job to
    `.github/workflows/release.yml`.

### Fixed

- Applied `rustfmt` formatting in `src/scan/walker.rs` so the CI `fmt` check
  passes.

## [0.2.0] - 2026-12-31

### Added

- **Monochrome-First + Surgical Signal Color animated Ratatui TUI (D18):**
  - Replaced the flat inline checklist with a fullscreen 4-tab workspace
    (`Clean`, `Map`, `History`, `Doctor`) powered by `ratatui` 0.30,
    `crossterm` 0.29, `tui-big-text`, `tui-piechart`, and `tui-bar-graph`.
  - Added deterministic ASCII broom & dust-particle physics
    (`src/ui/motion.rs`, `src/ui/art.rs`): Broom Patrol scan stage, header
    mini-broom swish, clutter-clearing sweep execution stage, victory sparkles,
    odometer byte counter tweens, row toggle ripples, and `SWEEP_REDUCE_MOTION=1`
    support.
  - Added live `/` filtering, scrollable ASCII-tree Inspector, clickable
    `[Safe|Reg|Full]` preset pills, mouse click/scroll support, and Vim/arrow
    navigation.
  - Added centered dimmed-backdrop `P1`–`P6` confirmation modals including
    interactive `[P][U][R][G][E]` and `volumes` letter-slot boxes with
    horizontal shake + coral flash on mistype and clean `TuiTerminal::suspend()`
    / `resume()` handoff around `P4` sudo prompts.
  - Added strict 7-bit ASCII border sets (`+-+|`, `=`) under `--no-unicode` and
    zero-SGR pure monochrome output under `--no-color`.
  - Added headless `TestBackend` rendering and interaction tests
    (`tests/tui_render.rs`) and refreshed PTY/mutation-free tests.
- **Documentation & Visual Identity:**
  - Redesigned `README.md` with an ASCII broom logo (`docs/assets/logo.png`)
    and authentic Retina TUI screenshots (`docs/assets/screenshot-*.png`).

### Changed

- Redesigned static CLI views (`scan`, `top`, `doctor`, `history`,
  `rules list`), scrollback cleanup receipt (`src/ui/summary.rs`), and the
  1-line animated mini-broom stderr spinner (`src/ui/progress.rs`) to share the
  Monochrome-First + Surgical Signal aesthetic with hairline tables and
  proportional weight bars.
- Replaced the hand-rolled ~990-line `unsafe` termios module (`src/ui/tty.rs`)
  with `crossterm` plus a minimal SIGINT guard (`src/ui/signal.rs`), and
  retired `inquire`.

### Fixed

- Pressing `Esc` (or cancel-by-default keys) inside confirmation modals now
  closes the modal and returns cleanly to the selection list with checkboxes
  preserved instead of exiting the whole program; `Ctrl-C` exits immediately
  with code `2`.
- Replaced the cramped 1-line footer with a crystal-clear 2-line status bar and
  contextual styled keycap guide (`[Space] toggle`, `[Enter] clean`, etc.)
  that clearly separates hotkeys from descriptions.

## [0.1.0] - 2026-12-12

### Added

- **M7 release preparation and packaging slice:**
    - Added hidden `internal-man-page <PATH>` generator via `clap_mangen` and
      retired unused-dependency ignores for `inquire` and `clap_mangen`.
    - Added hardened, report-only `dist/sweep.service` and disabled-by-default
      weekly `dist/sweep.timer`.
    - Added Arch AUR recipes and `makepkg --printsrcinfo` metadata under
      `packaging/aur/sweep-bin/` and `packaging/aur/sweep/`.
    - Finalized `.github/workflows/release.yml` (attaching man page, shell
      completions, and systemd units to archives; gated `aur` job) and
      `.github/workflows/packaging.yml`.
    - Finalized `README.md` with install, quickstart, full 29-rule catalog
      table, and FAQ, enforced against `rules::registry()` by `tests/docs_sync.rs`.

- **M6 extensibility, scriptability, and `top` slice:**
    - Added validated `[[custom]]` TOML user rules with protected-path and
      sudo-allowlist checks.
    - Added `sweep config init|path|edit`, annotated `assets/config.toml`
      template, `[scan].exclude_paths` / `[scan].follow_mounts`, `[general]`
      `color`/`unicode`/`trash_instead_of_delete` precedence, and per-rule
      toggles across destructive and distro-family rules.
    - Added `sweep top` (`--path`, `--dir`, `--file`, `--depth`, `--min-size`,
      `--limit`, `--json`, mount-bounded, symlink-safe).
    - Added unknown-rule Levenshtein/prefix suggestions (`did you mean '...'?`)
      and aligned CLI-UX §5 error/warning diagnostics.
    - Completed `CleanReport`, `TopReport`, and `HistoryReport` JSON outputs
      (scripted `clean --json`, single-document stdout discipline).
    - Added bounded per-run memoization (`ScanService::walk_cached`) for
      repeated unpruned/ungated walks.

- **M5 system pass and environment slice:**
    - Added a 0600, digest-checked sudo plan protocol, hidden privileged child,
      P4 elevation prompt, pkexec fallback, and batched result merging.
    - Added final `/proc` open-fd and symlink TOCTOU execution checks.
    - Added Debian/Fedora/openSUSE family rules, Snapper reporting, and
      `sweep doctor` diagnostics.

- **M4 destructive clean and history slice:**
    - Added real destructive scans for Downloads, deep cache, full tmp roots,
      zeroed pacman cache, and log purge partitioning.
    - Added typed PURGE and Docker volume gates, with `--yes` destructive refusal
      and the explicit `--i-know-what-im-doing` bypass/banner.
    - Added `sweep history` human, JSON, `--last`, and `--logs` output.

- **M3 caution-rule cleanup slice:**
    - Added action-bearing plan items for all caution-rule cleanup paths.
    - Added pure argv constructors for pacman, journald, orphans, Flatpak,
      Docker, and Podman cleanup; sudo-backed halves remain deferred to M5.
    - Added generic argv execution for non-sudo action composites, Docker volume
      gates, report-only snapshot handling, and dedicated M3 integration tests.

- **M2 safe clean execution slice:**
    - `sweep clean --yes` and `--no-prompt` execute preset-selected safe rules
      without requiring a TTY.
    - Clean plans use full eligible scan candidates instead of display samples;
      dry-run prints bounded samples and argv-shaped operations without mutation.
    - Safe file/symlink execution re-checks allowed prefixes, never-touch roots,
      protected tmp components, and special files; real runs write an action log
      and schema-v1 history record.
    - Added execution, mutation, state, and scripted CLI tests.
    - Completed the 11 safe rules, including guarded browser/cache/tool rules and
      the default-off user-coredump sub-row.
    - `--trash` stages supported file/symlink candidates in the XDG trash and
      reports staged items separately from freed space; the existing trash rule
      and user-journal vacuum cannot themselves be staged.

- **M1.5, repo hardening + CI/CD foundation (infra only, no `sweep` behavior
  change):**
    - `ci.yml` restructured into `fmt`, `clippy`, `test`, `doctest`, `docs`,
      `release-build`, and `msrv` jobs with `--locked`, timeouts,
      concurrency cancellation, and least-privilege permissions.
    - `security.yml`: `cargo-deny` (advisories, licenses, bans, sources),
      `cargo-machete`, `actionlint`, `typos`, and PR-only
      `dependency-review`; weekly cron + manual dispatch.
    - `scheduled.yml`: weekly CodeQL (Rust), OpenSSF Scorecard (SARIF), and a
      non-blocking beta-toolchain build.
    - `release.yml`: tag-gated (`v*`) build/package/SBOM/attestation scaffold
      with a manual dry-run dispatch that publishes nothing; `audit-bin` job
      proves `cargo auditable` metadata survives stripping.
    - `packaging.yml`: PKGBUILD shellcheck + validation skeleton, skipping
      cleanly until the M7 recipes exist.
    - `.github/dependabot.yml`: grouped weekly `cargo` + `github-actions`
      updates.
    - `deny.toml`: reviewed license allowlist, `yanked = "deny"`, wildcard
      bans, registry/source restrictions (docs/CI-CD.md §5.1).
    - `SECURITY.md` (disclosure policy) and this changelog.
    - `Cargo.toml`: `repository`, `homepage`, `rust-version = "1.88"`
      (discovered), `strip = "debuginfo"` in the release profile so
      `cargo auditable` metadata survives; milestone-commented cargo-machete
      ignores.

### Changed

- Replaced deprecated `filetime` fixture helpers with MSRV-safe
  `std::fs::FileTimes` via opened handles; the dependency is removed.

### Notes

`0.1.0` shipped the M0–M7 core CLI, rule library, confirmation gates, sudo
system pass, systemd units, and AUR packaging recipes.
