# sweep: Roadmap (the _sequence_)

Milestones are strictly ordered; each has an **acceptance gate** that must pass
before the next begins. Status: `[ ] not started · [~] in progress · [x] done`.

Task-level execution (files, functions, tests, commit messages) for every
unchecked M3–M7 item lives in **Detailed execution breakdown (M3–M7)** at the
bottom of this file. Milestone sections below stay the status summary; the
breakdown is authoritative for _how_ the work is done.

**Global Definition of Done (applies to every milestone):**

- `cargo fmt --check` + `clippy -D warnings` + `cargo test` green in CI.
- Docs in sync (RULES-CATALOG / CLI-UX / SAFETY / CI-CD match code and workflows; golden snapshots updated deliberately).
- No new safety invariant weakened without a `CONTEXT.md` §7 revision entry.
- README/ROADMAP status updated in the same change.

---

## M0: Scaffold + context docs

**Goal:** repo exists at `~/Projects/sweep`, builds, CI green, all context MDs in place.
**Depends on:** plan approval (done).

Tasks:

- [x] `cargo init --name sweep` at `~/Projects/sweep`; edition/MSRV set; MIT LICENSE
- [x] Adapt plan docs → repo: `AGENTS.md`, `CONTEXT.md` (from `sweep-CONTEXT.md`),
      `ROADMAP.md` (from this file), `README.md` (elevator pitch, pre-alpha status)
- [x] `docs/`: MASTER-PLAN, ARCHITECTURE, RULES-CATALOG, CLI-UX, SAFETY,
      CONFIG (from ARCHITECTURE §9), JSON-SCHEMAS (from ARCHITECTURE §12)
- [x] Tooling: `rustfmt.toml`, `clippy` config (Cargo `[lints]`), `.editorconfig`,
      `.gitignore`, GitHub Actions workflow (fmt/clippy/test on stable)
- [x] `main.rs` skeleton: clap root + `--version` + dispatch stubs printing "not yet"
- [x] Test harness scaffold: `sandbox()` + `SWEEP_TEST_GUARD` refusal logic
      (`tests/common/mod.rs`, `tests/env_guard.rs`, `tests/sandbox.rs`, `src/env.rs`)
- [x] Seed `CONTEXT.md` decisions D1–D10 + conventions (verbatim from plan)

**Acceptance gate:**

- [x] `cargo build && cargo test && cargo clippy -- -D warnings` pass locally & CI.
- [x] All 8+ docs exist at planned paths; `AGENTS.md` lists real build/test commands.
- [x] `sweep --version` → `sweep 0.1.0`.

## M1: Scan engine + `sweep scan`

**Goal:** read-only, trustworthy, pretty measurement.
**Depends on:** M0.

Tasks:

- [x] `Ctx` build: config load (defaults-only path), `GlobalFlags`, `run_id`, lock acquire
- [x] `system/`: `SystemCtx` minimal (distro id + fstype via statvfs/mounts), full detect in M5
- [x] `scan/walker.rs`: jwalk+rayon, symlink-safe, mount-bounded, protected-list
      hook, mtime/newest tracking, samples(20), progress mpsc, cancellation token
- [x] `rules/mod.rs`: `Rule` trait, `Tier`, `Detect`, registry; first 4 rules:
      `tmp` (full protected list + age gate), `user-cache` (whitelist + hot skip),
      `thumbnails`, `trash`
- [x] `scan/mod.rs`: run registry → `Vec<RuleResult>`, overlap accounting (`net_of`)
      for user-cache versus dedicated cache paths
- [x] `ui/`: header box, `format.rs` (bytes/age), `table.rs` (wide/narrow/ascii),
      scan progress spinner
- [x] `sweep scan` command + `--json` (schema v1, `kind:"scan"`)
- [x] `--no-color`/`NO_COLOR`/`--no-unicode`/width handling
- [x] Tests: walker fixtures (symlink, protected, mount stub, hot-skip), scan
      mutation-free assertion, golden table snapshots (wide/narrow/ascii/no-color),
      JSON required-keys test

**Acceptance gate:**

- [x] Real Arch machine: `sweep scan` <5 s for these roots; totals match `du` within tolerance.
      Verified on this host 2026-10-19 (EndeavourOS / Arch family): `time cargo run -- scan` =
      0.300 s wall (well under 5 s); `du -s --apparent-size` over `/tmp`, `/var/tmp`,
      `~/.cache`, `~/.local/share/Trash` = 20,970,427,228 B vs `scan --json --keep-days 0`
      `totals.reclaimable_bytes` 21,176,387,183 B → **+0.98%**, inside ±5%. Approximate by
      nature: `du` hits EACCES on root-owned `systemd-private-*` dirs (undercounts
      `/var/tmp`), and scan counts directories as 0 bytes.
- [x] Golden snapshots pass; sandbox manifest proves zero mutations.
- [x] All 4 rules have exact byte/count tests.

## M1.5: Repo hardening + CI/CD foundation (infra only)

**Goal:** make every future push verified beyond fmt/clippy/test, and scaffold a
repeatable release path, **without changing `sweep` behavior**.
**Depends on:** M1. **Detail:** `docs/CI-CD.md` (plan of record).

Tasks:

- [x] Restructure `ci.yml`: split jobs (fmt / clippy / test / doctest / docs /
      release-build), `--locked` on every dependency-resolving command,
      concurrency, timeouts, least-privilege permissions; remove the redundant
      "Docs sync" step (the real catalog gate lands at M3).
- [x] `deny.toml` + `security.yml`: `cargo-deny` (advisories, licenses, bans,
      sources), `cargo-machete` (milestone-commented ignores), `actionlint`,
      `typos`; PR `dependency-review`.
- [x] `scheduled.yml`: weekly CodeQL (Rust), OpenSSF Scorecard, and a
      beta-toolchain build (non-blocking); advisories run weekly in
      `security.yml`.
- [x] Dependabot (cargo + actions, grouped, weekly).
- [x] Repo settings: secret scanning + push protection verified enabled.
- [ ] Repo settings (maintainer, GitHub-side, still unchecked): private
      vulnerability reporting, branch protection (required: fmt, clippy, test,
      doctest, docs, release-build, deny), and `v*` tag protection.
- [x] `SECURITY.md`, `CHANGELOG.md`; `Cargo.toml` metadata (`repository`,
      `homepage`, `rust-version` discovered with `cargo msrv`).
- [x] `release.yml` scaffold: tag `v*` + `workflow_dispatch` dry run; build
      matrix (x86_64 gnu + static musl, aarch64 gnu); archives, `.sha256`, SBOM,
      SLSA provenance, publishes nothing without a tag.
- [x] `packaging/` layout + `packaging.yml` skeleton (actionlint lives in
      `security.yml` per CI-CD.md §5 decision G; shellcheck here; the PKGBUILD
      job is skipped until M7 files exist, nothing to validate
      before release artifacts do).
- [x] Point `AGENTS.md`, `CONTEXT.md`, `docs/MASTER-PLAN.md`, and
      `docs/ARCHITECTURE.md` at `docs/CI-CD.md`.

**Acceptance gate:**

- [ ] New workflows pass on a PR; `actionlint` clean. (`actionlint` is locally
      clean; PR #11's `clippy` job still fails on the deprecated `filetime`
      mtime helper. After this branch merges, Dependabot should rebase PR #11
      and drop the now-dead `filetime` lockfile entry; CI can then be rechecked.)
- [x] `cargo deny check` green with a reviewed allowlist; `cargo machete` green
      with milestone comments. (Verified locally 2026-10-20; allowlist green and
      `[advisories] ignore` empty — no active `unmaintained` ignores, per
      `docs/CI-CD.md` §5.1 R7 update.)
- [x] `cargo test --doc` and `cargo build --release --locked` run in CI. The
      `doctest` and `release-build` jobs passed on PRs #10, #11, and #12 (run
      IDs 45109576790, 45408480412, 45408557033).
- [x] `release.yml` dry run produces archives + checksums + SBOM + attestation
      and publishes nothing. (Verified 2026-12-12 in run `48945608372`:
      `sbom`, all three `build` targets including `musl`, `package`,
      `audit-bin`, and `attest` succeeded; `preflight`, `publish`, and `aur`
      skipped with zero releases created.)
- [x] `packaging.yml` dispatch run is green (`48944424113`: `shellcheck-pkgbuild`
      green; `pkgbuild-validate` remains gated on `ENABLE_PKGBUILD_VALIDATE`
      until `v0.1.0` artifacts exist for AUR validation).
- [ ] Branch and tag protection active (maintainer, GitHub-side).
- [x] Dependabot opened its first grouped PRs: #11 (`cargo-all`) and #12
      (`actions-all`).

## M2: Interactive clean + full safe tier

**Goal:** the daily-driver loop works end-to-end for all 11 safe rules.
**Depends on:** M1.5.
**Implementation status:** complete; the real-machine destructive acceptance
remains a maintainer-only gate.

Tasks:

- [x] UI glyph cleanup: no emoji in any output, tier glyphs are ASCII
      `+ ! #` unconditionally; width math + golden snapshots updated; README
      tier bullets plus CLI-UX/RULES-CATALOG/SAFETY examples updated in the
      same commit (decision D13). Done in R8.
- [x] `ui/checklist.rs`: hand-rolled prompt loop (D14; `inquire` not used) + keybindings
      (space/a/n/i/p/enter/esc/?), live totals, row states (ready/guarded/locked/disabled/report-only).
      Core and renderer landed in R9/R10; R13 wired the CLI through the
      interactive or preset-selected scripted flow. The safe rules build plans
      from full eligible candidates and execute after P1; `--only`/`--exclude`
      filter scan results and are registry-validated. Clean JSON, destructive
      gates, and sudo remain deferred.
- [x] Presets: safe/regular/full selection logic. Per SAFETY §2 (normative), `full`
      unlocks destructive rows as **unlocked-but-unchecked** (the core does this now;
      typed-PURGE _execution_ still arrives M4, so `full` today is a selection
      preview over safe+caution+destructive, no destructive run happens before M4)
- [x] `ui/confirm.rs`: P1 summary (default cancel), abort copy, exit 2 paths (raw mode, signal handling, only `y`/`Y` proceeds, Esc/`q`/Ctrl-C/Enter/EOF abort)
- [x] `exec/`: safe file/symlink handling, never-touch/prefix rechecks,
      process/open-file guards, sequential execution, continue-on-error,
      per-rule reports, interrupt handling, and XDG trash staging are implemented.
      Destructive rules and sudo remain deferred.
- [x] Dry-run printing (up to 20 candidates + argv) and scripted `--yes`/`--no-prompt`
      for the implemented safe rules
- [x] `ui/progress.rs` per-rule progress + `ui/summary.rs` card
- [x] Remaining safe rules: `journal-user`, `browser-cache`(+guard), `editor-cache`(+guard),
      `tool-caches` (all 12 tool paths), `app-caches`, `log-rotate`, `xdg-state-junk`
      (coredump sub-row default-off)
- [x] `system/proc.rs`: comm guards + injectable /proc for tests; open-fd scan for tmp
- [x] State: action log writer + `history.jsonl` append + pruning for mutating runs
- [x] Exit codes 0/1/2/3 wired for M2 flows; `--trash` stages supported paths
- [x] Rule scan fixtures for safe target boundaries, age gates, and coredump
      defaults; shared execution tests cover prefix/protection checks, guards,
      trash, interruption, dry-run, and checklist/P1 behavior.

**Acceptance gate:**

- [ ] Maintainer acceptance: full interactive clean on a real machine frees
      space; do not run this automatically or as part of agent validation.
- [x] Guard tests prove firefox-running → refused at execute (with P6 override path).
- [x] `--dry-run` sandbox assertion holds for a representative multi-rule clean.

## M3: Caution rule library

**Goal:** all 9 selectable caution rules implemented with list-first confirms.
**Depends on:** M2.
**Implementation status:** complete; caution-rule actions and P2 confirmations are implemented.
**Execution tasks:** M3-T1 … M3-T6 in the detailed breakdown below.

Tasks:

- [x] `rules/pkg.rs`: `pacman-cache` (paccache argv, keep_versions, unprivileged scan),
      `journal-system`, `aur-builds` (src/pkg/logs, git kept, in-progress guard),
      `orphans` (list + batched argv + exclude), `flatpak-unused` (dry-run parse + split pass)
- [x] `rules/containers.rs`: `docker` (df JSON parse, 4 sub-rows, volume typed gate P5),
      `podman` (image/buildcache/stopped sub-rows, rootless/rootful pass split)
- [x] `rules/dev.rs`: `dev-artifacts`, single home walk, recursive-newest tracking,
      progress, top-20 preview, self-exclusion, exclude_paths
- [x] `rules/steam.rs`: `steam-shader`
- [x] `rules/snapshots.rs`: `snapshots-report` (report-only; never enters Plan)
- [x] `ui/confirm.rs`: P2 per-rule confirms
- [x] List pagination (`confirm_batch`): orphan package list browses display
      pages with Up/Down; one confirmation covers the full list and cleanup
      remains a single batched operation.
- [x] `rules list` command (ready/guarded/sudo/disabled/locked states; JSON rule
      IDs, tiers, and sudo requirements checked against the catalog)
- [x] ASCII-clean `scan`/`rules list` output under `--no-unicode`, including
      dynamic text; ASCII scan snapshot and output assertion updated.
- [x] Config: `[rules.*]` section names and keys validated with typo suggestions.
- [x] Config: `[presets]` include/exclude lists honored by selection defaults;
      existing confirmation and lock gates remain mandatory.
- [x] Tests per rule per catalog requirement + sub-row defaults + argv snapshots

**Acceptance gate:**

- [x] `sweep rules list` == `docs/RULES-CATALOG.md` snapshot (CLI JSON/snapshot tests green).
- [x] dev-artifacts: fixture proves 30d boundary, `.git` boundary, self-exclusion, excludes.
- [x] docker volume gate proven to require typed word (unit test on gate logic).

## M4: Destructive tier + gating + history

**Goal:** full purge exists, is dramatic, and is safe.
**Depends on:** M3.
**Execution tasks:** M4-T1 … M4-T6 in the detailed breakdown below.

Tasks:

- [x] Rules: `downloads` (age rescue, xdg-user-dirs resolution, symlink refusal),
      `cache-deep` (whitelist ignored, running-guards hold), `tmp-full`,
      `pkgcache-zero`, `purge-logs` (truncate-vs-unlink)
- [x] Unlock logic: destructive rows selectable only under `full`; P3 typed PURGE per
      category; `--yes` refusal message (exit 2); `--i-know-what-im-doing` bypass + banner
- [x] Gate ordering: P1 → P3s → execution; abort = all-or-nothing at gate stage
- [x] `sweep history` viewer (+`--last`, `--json`, `--logs`)
- [x] Log pruning (30), history pruning (`history_keep_runs`)
- [x] Gate tests: wrong text → 2, survivors under keep-days exact, `--json` refuses
      interactive, all-or-nothing abort, bypass flag behavior locked by test

**Acceptance gate:**

- [x] Manual script: full-preset dry-run shows everything; typed-PURGE flow works;
      mistype aborts with zero mutations (sandbox manifest).
- [x] History rows match runs; pruning boundaries tested.

## M5: System pass + environment + doctor

**Goal:** sudo is single, honest, tamper-checked; distros handled; diagnostics exist.
**Depends on:** M4.
**Execution tasks:** M5-T1 … M5-T7 in the detailed breakdown below.

Tasks:

- [x] `exec/sudo.rs`: plan write (0600, digest), P4 prompt, re-exec argv, child
      validation (schema/digest/uid/detect/gates/prefixes), JSON result merge,
      pkexec fallback, decline path
- [x] Wire split-pass items: pacman-cache, journal-system, orphans, pkgcache-zero,
      purge-logs, flatpak system-half, podman rootful, docker if root
- [x] `/proc` hardening final: open-fd skip + TOCTOU re-check at execution
- [x] `system/distro.rs` full: family matrices; family-specific sibling rules
      (`apt-cache-clean`, `dnf-cache-clean`, `zypper-cache-clean`) + missing-rule reasons
- [x] `sweep doctor` (all lines from CLI-UX §2.5, degrades not vanishes)
- [x] `system/snapper.rs` sizing + report integration
- [x] Tests: tamper/decline/schema-failure child refusals (run child without sudo),
      distro fixtures (3 os-release samples), doctor golden snapshot

**Acceptance gate:**

- [x] Mixed selection = exactly one elevation (verified by counting `sudo` invocations in test double).
- [ ] Ubuntu + Fedora VM/manual pass: correct rule subset + doctor explanations.

## M6: Extensibility + scriptability + `top`

**Goal:** power users extend; scripts integrate.
**Depends on:** M5.
**Execution tasks:** M6-T1 … M6-T8 in the detailed breakdown below.

Tasks:

- [x] `rules/custom.rs`: `[[custom]]` TOML rules (validation per ARCHITECTURE §10/§T7)
- [x] `sweep config init|path|edit` (+`--force`), annotated template, CONFIG.md finalized
- [x] Full config surface: `[scan].exclude_paths`, `[presets]`, per-rule keys all honored;
      precedence tests (flag > env > config > default)
- [x] `sweep top` (dirs/files/depth/min-size/limit/path, mount-bounded, `--json`)
- [x] `--json` completeness: clean/top/history + schema docs (`docs/JSON-SCHEMAS.md`)
- [x] Unknown-rule suggestions (edit distance), error catalog messages from CLI-UX §5
- [x] Perf pass: walker benchmarks (`#[ignore]` test), bounded scan memoization within run
- [x] Tests: custom rule happy/sad paths, precedence matrix, top output golden

**Acceptance gate:**

- [x] A TOML-only rule appears in checklist and cleans correctly (integration test).
- [x] Every error string in CLI-UX §5 exists verbatim (verified by test).

## M7: Ship (v0.1.0)

**Goal:** installable on a fresh Arch box, zero-config, documented.
**Depends on:** M6.
**Execution tasks:** M7-T1 … M7-T6 in the detailed breakdown below.
**Implementation status (2026-12-12):** M3–M6 code complete and tested on this
host; M7 artifacts generate locally. Maintainer acceptance outstanding:
real-machine M2 clean, Ubuntu/Fedora VM pass, fresh-Arch AUR install, release
artifact verification, manual OS matrix, and the `v0.1.0` tag. M1.5 repository
settings remain maintainer-owned.

Tasks:

- [x] Full test matrix pass: unit/integration/golden/gate; coverage review of every rule (26 base + 3 family rules)
- [x] `sweep completion bash|zsh|fish` generation + packaged; man page (clap_mangen)
- [x] `dist/sweep.service` + `sweep.timer` (report-only default: `sweep scan --json`
      → journal; auto-clean documented as explicit override), timer **disabled** in pkg
- [x] `packaging/aur/sweep-bin` + `packaging/aur/sweep` (PKGBUILD + `.SRCINFO`);
      completions, man page, and systemd units installed from `package()`
      (split docs package optional). Spec: `docs/CI-CD.md` §7.1.
- [x] `release.yml` final: tag → x86_64 gnu + static musl (+ aarch64 gnu),
      `cargo auditable`, SBOM (CycloneDX), SLSA provenance, `.sha256`, draft
      release with notes from `CHANGELOG.md` (`docs/CI-CD.md` §6).
- [ ] Verify release artifacts: `sha256sum -c checksums.sha256`, `gh attestation verify`,
      `cargo audit bin` on the shipped binaries.
- [x] README final: install (AUR/manual), quickstart, presets, safety section
      (link SAFETY.md), rule table (generated), FAQ (Downloads? timer? sudo? trash?)
- [ ] Manual test matrix: Arch (btrfs+snapper), Arch (ext4), Ubuntu LTS, Fedora;
      checklist recorded in release notes
- [ ] Tag `v0.1.0`

**Explicitly out of scope:** Flatpak packaging (D11, sandbox has a private
`/tmp`, no sudo, no pacman/systemd; revisit only post-1.0 with a home-only
scope). Do not add Flatpak packaging or CI.

**Acceptance gate (release):**

- Fresh Arch VM: AUR install (`sweep-bin`) → `sweep doctor` clean → `sweep clean`
  end-to-end without config → frees space → history entry exists → `man sweep`
  renders → completions tab-work → timer enable → journal report appears.
- Source package `sweep` builds and tests in a clean chroot.
- Release artifacts verify on a clean machine: `sha256sum -c checksums.sha256`,
  `gh attestation verify`, `cargo audit bin`.
- All golden snapshots match docs; exit codes exercised in CI.

---

## Dependency graph

```
M0 → M1 → M1.5 → M2 → M3 → M4 → M5 → M6 → M7
          (infra)  (safe) (caution) (destructive) (sudo/distro) (ext/top) (ship)
```

No parallelization planned (single dev, sequential keeps safety invariants
coherent). M1.5 is infrastructure-only and must not touch `sweep` behavior.

## Risk register

| Risk                                        | Impact                                        | Mitigation                                                                          |
| ------------------------------------------- | --------------------------------------------- | ----------------------------------------------------------------------------------- |
| inquire custom renderer limitations         | checklist UX缩水                              | spike in M2 first task; fallback = simple own prompt loop on raw tty (termios)      |
| sudo re-exec complexity                     | M5 slip                                       | child runs fine unprivileged in tests; pkexec fallback; decline path always works   |
| dev-artifacts walk too slow on huge homes   | UX regression                                 | progress + exclude_paths + budget 30 s; can ship behind caution with scan note      |
| docker/podman JSON drift                    | wrong previews                                | list-first always shows raw `system df` table as fallback                           |
| docs drift                                  | trust loss                                    | CI snapshot `rules list` vs docs table                                              |
| jwalk/mount-boundary edge cases             | wrong deletions                               | walker tests + execution-time prefix re-check (defense in depth)                    |
| AUR package maintenance                     | adoption                                      | `-bin` first, source pkg optional                                                   |
| Flatpak sandbox conflict                    | shipping a lesser product under the same name | D11: not packaged before 1.0; revisit only with a home-only scope                   |
| Security-check noise (licenses, duplicates) | red CI ignored                                | reviewed `deny.toml` allowlist; duplicates warn first; advisories on a schedule     |
| Release automation failure                  | bad artifacts in the wild                     | dry run before every tag; draft releases; reviewer environment; never reuse a tag   |
| CI cannot test Arch/sudo                    | false confidence                              | documented out-of-scope list (`docs/CI-CD.md` §11); M7 manual VM matrix is the gate |

## Parking lot (explicitly deferred past 0.1)

Plugin binaries/WASM · i18n · Nix flake / Homebrew · `sweep watch` · apt
`autoremove`-equivalent orphan rule · persistent size cache between runs ·
`--json` streaming events · shell prompt segment helper · **Flatpak packaging**
(D11: sandbox has a private `/tmp`, no sudo, no pacman/systemd, revisit post-1.0
only) · crates.io publishing · `.deb`/`.rpm` via `nfpm`.
*(Moved out of parking lot by D18: `/` checklist filter and interactive `Map`
disk explorer now ship in the Ratatui `sweep clean` TUI.)*

---

# Detailed execution breakdown (M3–M7)

> **For the executing agent:** work task-by-task in a fresh session. Steps use
> `- [ ]` checkboxes. Do not skip a verification step; every claim of “done”
> must point at a command that ran in the current session. Commit and push
> cadence is §11; the mandatory gate is §10; per-task done criteria are §13.

**Goal:** finish every unchecked M3–M7 roadmap item with working, testable
increments: real caution actions, destructive rules plus typed gates, one
batched sudo system pass, distro families and `doctor`, custom rules and `top`,
then packaging and release artifacts.

**Scope boundary:** the agent delivers code, tests, docs, and local commits.
The agent does **not** run a real-machine destructive clean, does not push tags,
does not publish releases, and does not change GitHub repository settings.
Those are maintainer-only acceptance items, listed in §14.

---

## 0. Current baseline (verified 2026-12-07)

Branch `docs/repo-polish`, in sync with `origin/docs/repo-polish` (HEAD
`0e7f4a0`); untracked `.agent/`, `.vscode/`, and `skills/` must be preserved.

| Area          | What actually exists                                                                      | What M3–M7 must finish                                  |
| ------------- | ----------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| Rule registry | 26 rules in `src/rules/mod.rs`; 21 real scans, 5 destructive placeholders                 | actions + destructive scans                             |
| Caution scans | `pkg.rs`, `containers.rs`, `dev.rs`, `steam.rs`, `snapshots.rs` scan real data            | argv/action wiring, sub-row defaults, per-catalog tests |
| Execution     | `exec::execute` deletes path candidates; special-cases `journal-user`; skips `needs_sudo` | action dispatch, destructive gates, one sudo pass       |
| Validation    | `Plan::validate` refuses destructive, sudo, flatpak, docker, podman                       | replace refusals with verified gates                    |
| Sudo          | `exec/sudo.rs::run_system_pass()` returns `Ok(())`                                        | full plan-file protocol + child validation              |
| System        | `system/mod.rs` classification only; no `distro.rs`, `snapper.rs`, `fs.rs`                | split modules, family rules, doctor, snapper            |
| CLI stubs     | `top`, `history`, `doctor`, `config *` return `not_yet(...)`                              | implement all four                                      |
| JSON          | `scan --json` only                                                                        | clean/top/history reports                               |
| Packaging     | `packaging/README.md` only; workflows scaffolded                                          | man page, units, AUR recipes, release finalise          |

**Ground truth to re-read before M3-T1:** `ROADMAP.md` (M3–M7),
`docs/RULES-CATALOG.md`, `docs/SAFETY.md`, `docs/CLI-UX.md` §2.5/§4/§5/§6,
`docs/JSON-SCHEMAS.md`, `docs/CI-CD.md` §6–§7, `src/rules/mod.rs`,
`src/exec/mod.rs`, `src/exec/del.rs`, `src/cli/clean.rs`, `src/state.rs`.

---

## 1. Architecture decisions baked into this plan

### D-A1: clean actions travel with the scan result

Today `PlanItem` only has `paths`, and `exec::execute` hard-codes
`journal-user`. That cannot express `paccache -rk2`, `pacman -Rns`, `flatpak
uninstall`, or the user/system split.

Add one model in `src/rules/mod.rs`:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: String,
    pub args: Vec<std::ffi::OsString>,
    pub sudo: bool,
    /// Roots used for before/after measurement in the pass that runs it.
    pub measure: Vec<std::path::PathBuf>,
    /// `Volume` requires the P5 typed word; `None` needs no extra gate.
    pub gate: CommandGate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandGate {
    None,
    Volume,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CleanAction {
    DeletePaths(Vec<std::path::PathBuf>),
    TruncatePaths(Vec<std::path::PathBuf>),
    Command(CommandSpec),
    Composite(Vec<CleanAction>),
    /// Run the wrapped action in the system pass.
    Sudo(Box<CleanAction>),
}

impl CleanAction {
    pub fn requires_sudo(&self) -> bool;
    pub fn contains_volume_gate(&self) -> bool;
    pub fn as_paths(&self) -> Option<&[std::path::PathBuf]>;
}

pub struct RuleScan {
    pub info: ScanInfo,
    pub skipped: BTreeMap<SkipKind, u64>,
    /// `None` = report-only or nothing to run.
    pub action: Option<CleanAction>,
}
```

`RuleResult` gains `pub action: Option<CleanAction>`. `PlanItem` replaces
`paths: Vec<PathBuf>` with `action: CleanAction`. `build_plan_items` maps
`result.action.clone()` and falls back to
`CleanAction::DeletePaths(result.info.candidates.clone())` for the safe rules
that only produce paths.

Why: `--dry-run` can print the real argv without rescanning; tests snapshot the
same value that execution uses; the sudo pass serialises exactly one action per
item.

### D-A2: destructive rules derive their own guard state

`Detect` gains a guarded variant:

```rust
pub enum Detect {
    Ready,
    NotApplicable { reason: String },
    Guarded { reason: String }, // row visible, unchecked, P6 required
}
```

`RuleResult` gains `pub guarded: Option<String>`. `Selection` maps `guarded`
into `RowState::Guarded` exactly like the process-guard map does today. A
guarded destructive row selected under `--i-know-what-im-doing` still requires
P6 and P3.

### D-A3: gates are checked in one place, before any mutation

`Plan::validate` becomes the normative gate check:

1. schema version;
2. every caution item has `caution_confirmed`;
3. every destructive item has `purge_typed`;
4. every volume-gated action has `volume_confirmed`;
5. every sudo item is allowed by the M5 system-pass path, otherwise the old
   “not available” error remains;
6. `--yes` never sets `purge_typed` (checked in `clean.rs`, asserted in
   `Plan::validate` via a `scripted_yes: bool` field or by refusing before
   plan construction).

Gate order for an interactive run: P6/P2 (per-row pre-flight) → P1 (summary)
→ P3 (per destructive category) → P5 (if volumes selected) → P4 (if sudo
selected) → execute. If any gate aborts, no item executes and exit is 2.

### D-A4: one sudo elevation, one signed plan file

The parent writes `system-pass-<run_id>.json` with mode `0600` under
`state::state_dir`, containing a `SudoPlan`. The child
`internal-system-pass` re-reads it, validates, executes, and prints one JSON
result to stdout. The parent merges that result into `RunReport`. Decline or
missing sudo degrades to “skipped (sudo declined)” with exit 0; a child failure
is exit 3. No shell, no piped argv, no inherited environment beyond `PATH`.

Digest: SHA-256 over the canonical serialisation of the plan body. Add
`sha2 = "0.10"` (pure Rust, no network). The file layout is:

```json
{
  "v": 1,
  "run_id": "20261201T140315Z-1234",
  "uid": 1000,
  "created_unix": 1796124195,
  "items": [ ... ],
  "digest": "9f86d0..."
}
```

`digest = sha256(serde_json::to_vec(&Body { v, run_id, uid, created_unix, items }))`.
`items` are serialised from `PlanItem` with actions converted to a
`SudoAction` DTO (`delete_paths`, `truncate_paths`, `command`, `composite`).

### D-A5: distro family rules are real rules, not aliases

Add `apt-cache-clean`, `dnf-cache-clean`, `zypper-cache-clean` in
`src/rules/pkg.rs`. They appear in the registry (29 rules total), detect only
on their family, and carry `!` caution semantics. `docs/RULES-CATALOG.md` gains
sections 27–29 and the distro matrix is corrected from “substitute” wording.
`rules list` snapshots change accordingly.

### D-A6: custom rule ids are interned once

`Rule::id()` returns `&'static str`, and that type is threaded through
`RuleResult`, `Selection`, and `PlanItem`. Changing it to owned strings would
touch every rule and every test for no user-visible gain. `CustomRule::new`
therefore interns its id with `Box::leak(id.into_boxed_str())` exactly once per
process, bounded by the config size. This is documented in `src/rules/custom.rs`
and covered by a test that builds two custom rules and asserts stable ids. If a
future refactor moves the whole pipeline to `Arc<str>`, delete the leak.

---

## 2. Tech stack additions

| Crate                 | Why                                                 | Where                     |
| --------------------- | --------------------------------------------------- | ------------------------- |
| `sha2 = "0.10"`       | sudo plan digest                                    | `Cargo.toml` dependencies |
| `clap_mangen = "0.3"` | man page (already listed, still ignored by machete) | M7 hidden command         |
| `insta`               | argv/output snapshots (already dev-dep)             | tests                     |
| `tempfile`            | sandboxes (already dev-dep)                         | tests                     |

No async runtime, no HTTP client, no shell invocation. `sha2` is the only new
runtime dependency; update `deny.toml` only if the license check needs it (it
does not: `sha2` is MIT/Apache-2.0).

---

## 3. File map

**Modify**

- `src/rules/mod.rs` — action model, `Detect::Guarded`, registry additions.
- `src/scan/mod.rs` — carry `action`/`guarded` through `RuleScan`/`RuleResult`.
- `src/exec/mod.rs` — action dispatch, gate validation, sudo merge.
- `src/exec/del.rs` — path/truncate primitives, prefix re-check, open-fd re-check.
- `src/exec/sudo.rs` — plan write, P4, re-exec, result parse.
- `src/cli/clean.rs` — gate order, scripted destructive refusal, plan building.
- `src/cli/mod.rs` — `Top`, `History`, `Doctor`, `Config` flags if missing.
- `src/main.rs` — dispatch the four stubs and `internal-system-pass`.
- `src/ctx.rs` — custom rules, config path, doctor fields if needed.
- `src/config.rs` — `[[custom]]`, full key validation, template path.
- `src/report.rs` — clean/top/history JSON models.
- `src/state.rs` — history reader, plan-file path helper, prune constants.
- `src/system/mod.rs` — re-export `distro`, `snapper`.
- `src/ui/confirm.rs` — P3, P4, P5 render/confirm.
- `src/ui/checklist.rs` — `Detect::Guarded` mapping, destructive unlock.
- `src/ui/summary.rs` — sudo-pass and skipped sections.
- `src/rules/pkg.rs`, `containers.rs`, `dev.rs`, `steam.rs`, `snapshots.rs`,
  `journal_user.rs` — actions.
- `src/rules/downloads.rs`, `cache_deep.rs`, `tmp_full.rs`, `pkgcache_zero.rs`,
  `purge_logs.rs` — real scans + actions.
- `src/rules/cache.rs`, `tmp.rs`, `trash.rs`, `log_rotate.rs`, `xdg_state.rs` —
  `RuleScan { .. }` literals gain `action: None`.
- `Cargo.toml` — `sha2`.
- `ROADMAP.md`, `CHANGELOG.md`, `README.md`, `docs/*.md` — status sync.

**Add**

- `src/system/distro.rs` — os-release parsing + families.
- `src/system/snapper.rs` — config/snapshot sizing.
- `src/system/fs.rs` — `du`-style usage and statvfs helper (if not in `fsinfo`).
- `src/exec/sudo_plan.rs` — `SudoPlan`, digest, validation.
- `src/cli/history.rs` — viewer.
- `src/cli/top.rs` — top report.
- `src/cli/doctor.rs` — diagnostics.
- `src/cli/config.rs` — init/path/edit.
- `src/cli/internal.rs` — child system-pass entry.
- `src/scan/top.rs` — bounded walk for `top`.
- `src/rules/custom.rs` — TOML rules.
- `src/ui/doctor.rs` — pure renderer (golden-testable).
- `assets/config.toml` — annotated template for `config init`.
- `dist/sweep.service`, `dist/sweep.timer`.
- `packaging/aur/sweep-bin/{PKGBUILD,.SRCINFO}`,
  `packaging/aur/sweep/{PKGBUILD,.SRCINFO}`.
- `tests/m3_rules.rs`, `tests/m4_gates.rs`, `tests/m5_sudo.rs`,
  `tests/m5_distro.rs`, `tests/m5_doctor.rs`, `tests/m6_custom.rs`,
  `tests/m6_top.rs`, `tests/m6_config.rs`, `tests/m6_json.rs`,
  `tests/docs_sync.rs`.
- `tests/fixtures/os-release/{ubuntu,fedora,opensuse}`.
- `tests/snapshots/` additions for argv, doctor, top, history, errors.

---

## 4. Working-tree and commit rules

- Preserve untracked `.agent/`, `.vscode/`, `skills/`; never `git add -A`.
- One logical change per commit; one-line conventional message; focused diff.
- Allowed prefixes: `feat:`, `fix:`, `docs:`, `chore:`, `ci:`, `test:`,
  `refactor:`, `perf:`, `build:`.
- Never add assistant/Copilot/agent attribution, co-author trailers,
  collaborators, or permission changes.
- Run the full gate at every milestone boundary (§13); run the focused
  tests named in each task while iterating.
- Push after a milestone gate passes, to `origin/docs/repo-polish`, without
  force. Never push tags. The user has authorised commits and pushes for this
  plan; the repository's default “maintainer pushes” note is overridden for
  this branch only.
- If a task produces no diff, do not create an empty commit.

---

## 5. M3 — Caution rule library

**Goal:** all 9 selectable caution rules have real scans, correct argv, split
passes, sub-row defaults, and per-catalog tests.

### M3-T1: [x] Introduce action-bearing scan results

**Files:** `src/rules/mod.rs`, `src/scan/mod.rs`, `src/exec/mod.rs`,
`src/exec/del.rs`, `src/cli/clean.rs`, every `src/rules/*.rs` constructor.

- [ ] **Step 1: Write the failing model test**

Add to `src/rules/mod.rs` tests:

```rust
#[test]
fn sudo_action_is_detected_recursively() {
    let action = CleanAction::Composite(vec![
        CleanAction::DeletePaths(vec!["/tmp/x".into()]),
        CleanAction::Sudo(Box::new(CleanAction::Command(CommandSpec {
            program: "paccache".into(),
            args: vec!["-rk2".into()],
            sudo: false,
            measure: vec![],
            gate: CommandGate::None,
        }))),
    ]);
    assert!(action.requires_sudo());
    assert!(!CleanAction::DeletePaths(vec![]).contains_volume_gate());
}
```

- [ ] **Step 2: Run it and confirm the model is missing**

```sh
cargo test --lib rules::tests::sudo_action_is_detected_recursively --locked
```

- [ ] **Step 3: Add the model**

Implement `CommandSpec`, `CommandGate`, `CleanAction`, and the three helpers in
`src/rules/mod.rs`. Derive `Default` for `RuleScan`; add `action: None` via
`..Default::default()` where a literal is used. Add `guarded` to `RuleResult`
and `action` to `RuleResult`; copy both in `scan::run_with_candidates`’
result-assembly loop.

- [ ] **Step 4: Move `PlanItem` to actions**

`src/exec/mod.rs`:

```rust
pub struct PlanItem {
    pub id: &'static str,
    pub needs_sudo: bool,
    pub tier: Tier,
    pub action: CleanAction,
    pub purge_ack: bool,
    pub guard_overridden: bool,
    pub volume_confirmed: bool,
}
```

`build_plan_items` sets `needs_sudo: result.needs_sudo || action.requires_sudo()`,
`volume_confirmed: false`, and `action: result.action.clone().unwrap_or_else(...)`.
Update `del::remove_items` to read `item.action.as_paths()`; return an
`ExecError::Other("action is not path-based")` for other variants until 3.2.

- [ ] **Step 5: Prove the mechanical refactor is behaviour-neutral**

```sh
cargo test --test clean_execution --locked
cargo test --test clean_mutation_free --locked
cargo test --test m2_safe_rules --locked
```

All existing safe-rule tests must still pass before any new rule behaviour is
wired.

- [ ] **Step 6: Commit**

```sh
git add src/rules src/scan/mod.rs src/exec src/cli/clean.rs
git commit -m "refactor: carry clean actions through scan plans"
```

### M3-T2: [x] Wire package actions

**Files:** `src/rules/pkg.rs`, `src/rules/journal_user.rs`,
`src/exec/mod.rs`, `tests/m3_rules.rs`, `tests/snapshots/m3_argv.snap`.

- [ ] **Step 1: Write failing argv tests**

In `tests/m3_rules.rs` add pure constructors (extract `action_for_*` helpers
from the rules so tests need no commands):

```rust
#[test]
fn pacman_cache_argv_keeps_configured_versions() {
    let spec = sweep::rules::pkg::pacman_cache_command(2, Path::new("/var/cache/pacman/pkg"));
    assert_eq!(spec.program, "paccache");
    assert_eq!(spec.args, ["-rk2", "--cachedir", "/var/cache/pacman/pkg"]);
    assert!(spec.sudo);
}

#[test]
fn orphan_command_batches_all_packages_in_one_argv() { /* ... */ }

#[test]
fn flatpak_action_splits_user_and_system() { /* ... */ }
```

Snapshot the full argv list with `insta::assert_debug_snapshot!`.

- [ ] **Step 2: Run and confirm the constructors do not exist**

```sh
cargo test --test m3_rules pacman_cache_argv_keeps_configured_versions --locked
```

- [ ] **Step 3: Implement**

`pkg.rs`:

- `pacman_cache_command(keep, root) -> CommandSpec` with
  `["-rk{keep}", "--cachedir", root]`, `sudo: true`, `measure: [root]`.
  `PacmanCacheRule::scan` sets `action: Some(CleanAction::Sudo(Command(...)))`.
- `journal_system_command(max_size) -> CommandSpec` (`journalctl`,
  `--vacuum-size=<max>`, `sudo: true`, `measure: journal dirs`).
- `AurBuildsRule::scan` sets `action: Some(DeletePaths(candidates))` (user).
- `OrphansRule::scan` parses the package list once, stores it in the action:
  `Sudo(Command { program: "pacman", args: ["-Rns", "--noconfirm", ..pkgs] })`.
  Keep the `note` for P2 display; add `tests` asserting the note list and argv
  contain the same packages in the same order.
- `FlatpakUnusedRule::scan` sets
  `Composite([Command(flatpak uninstall --unused -y), Sudo(Command(flatpak
uninstall --system --unused -y))])`. Skip a half when the dry-run output
  says that installation has no unused refs.
- Migrate `journal_user` from the `execute` special case to
  `CleanAction::Command { program: "journalctl", args: ["--user",
"--vacuum-size=<max>"] }`; delete `run_user_journal`/`journal_usage` only
  after the generic command runner exists in 3.4. Until then keep the special
  case behind `action.is_none()` so no behaviour changes.

- [ ] **Step 4: Verify**

```sh
cargo test --test m3_rules --locked
cargo test --test scan_rules --locked
```

- [ ] **Step 5: Commit**

```sh
git add src/rules/pkg.rs src/rules/journal_user.rs src/exec tests/m3_rules.rs tests/snapshots
git commit -m "feat: wire package rule cleanup actions"
```

### M3-T3: [x] Wire container and dev actions

**Files:** `src/rules/containers.rs`, `src/rules/dev.rs`,
`src/rules/steam.rs`, `src/exec/mod.rs`, `tests/m3_rules.rs`.

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn docker_volume_subrow_requires_the_p5_word() {
    let action = sweep::rules::containers::docker_action(/* rootless */ false);
    assert!(action.contains_volume_gate());
}

#[test]
fn podman_rootless_has_no_sudo_half() { /* ... */ }

#[test]
fn dev_artifacts_only_emits_captured_candidates() { /* ... */ }
```

- [ ] **Step 2: Implement**

`containers.rs`:

- `docker_action(rootless: bool) -> CleanAction` composite of
  `docker image prune -af`, `docker builder prune -af`,
  `docker container prune -f`, and `docker volume prune -f` with
  `gate: CommandGate::Volume`.
- `podman_action(rootless: bool) -> CleanAction`: user pass for image/build
  cache/stopped containers; when rootful is present, wrap each in
  `Sudo(Command(...))` for the system half. Decide rootless by parsing
  `podman info --format json` once in `scan`; if the command fails, detect is
  `NotApplicable` with the stderr reason.
- `dev.rs`: `action: Some(DeletePaths(candidates))`; ensure `scan` only
  captures candidates when `svc.capture_candidates` is true (existing walker
  option) and sets `action: None` otherwise.
- `steam.rs`: `action: Some(DeletePaths(target_paths(ctx)))` filtered to paths
  that exist.

- [ ] **Step 3: Add the generic command runner in `exec`**

```rust
fn run_command(ctx: &Ctx, item: &PlanItem, spec: &CommandSpec) -> ItemReport
```

- argv only, no shell; `stdin` null; stdout/stderr captured for errors;
- before/after measurement over `spec.measure` using `dir_usage(path)`
  (`src/system/fs.rs`), saturating subtraction;
- non-zero exit becomes one `errors` entry with the first 200 bytes of stderr;
- `sudo` specs are not executed here; they return a `needs_sudo` marker until
  M5. Keep the M2 validator refusal until M5-T1.

- [ ] **Step 4: Verify**

```sh
cargo test --test m3_rules --locked
cargo test --test scan_rules --locked
cargo test --test clean_execution --locked
```

- [ ] **Step 5: Commit**

```sh
git add src/rules/containers.rs src/rules/dev.rs src/rules/steam.rs src/exec src/system/fs.rs tests/m3_rules.rs
git commit -m "feat: wire container and dev cleanup actions"
```

### M3-T4: [x] Snapshots stay report-only

**Files:** `src/rules/snapshots.rs`, `src/exec/mod.rs`, `tests/m3_rules.rs`.

- [ ] **Step 1: Test the invariant**

Assert `SnapshotsReportRule.report_only()` is true, `scan()` returns
`action: None`, and `build_plan_items` never contains `snapshots-report` even
if a synthetic `Selected` row names it.

- [ ] **Step 2: Implement**

Add the guard in `build_plan_items`:

```rust
.filter(|item| !result.report_only)
```

Add `report_only` to `Selected`? No: filter at plan construction, because the
row is never selectable in the checklist (`REPORT_ONLY_IDS` in
`ui/checklist.rs`). Replace the empty `REPORT_ONLY_IDS` placeholder with
`&["snapshots-report"]` and add a checklist test asserting the row is visible
but not selectable.

- [ ] **Step 3: Commit**

```sh
git add src/rules/snapshots.rs src/ui/checklist.rs tests/m3_rules.rs
git commit -m "feat: keep snapshot reports out of clean plans"
```

### M3-T5: [x] Per-catalog rule tests

**Files:** `tests/m3_rules.rs`, `tests/scan_rules.rs`,
`tests/scan_golden.rs`, `tests/snapshots/`.

- [ ] **Step 1: Add the matrix**

For each of `pacman-cache`, `journal-system`, `aur-builds`, `orphans`,
`flatpak-unused`, `docker`, `podman`, `dev-artifacts`, `steam-shader`, cover:

1. detect present / absent / command missing / disabled-in-config;
2. scan exact bytes and file count on a fixture;
3. age gate at N-1, N, N+1 days where applicable (`aur-builds`,
   `dev-artifacts`);
4. clean survivors list (paths that must remain);
5. guard behaviour (`dev-artifacts` `.git`/self-exclusion; `aur-builds`
   in-progress guard);
6. argv snapshot for every external command;
7. config keys that alter the rule.

Use `tests/common` sandbox helpers and `SWEEP_TEST_GUARD=1`; never require sudo
or network. For command-backed rules, make the command name and argv
constructors pure and test the constructor plus one fake-process fixture.

- [ ] **Step 2: Update the catalog snapshot**

`sweep rules list` must equal `docs/RULES-CATALOG.md`. Regenerate the insta
snapshot deliberately, then diff the catalog text by hand.

- [ ] **Step 3: Run**

```sh
cargo test --test m3_rules --locked
cargo test --test scan_rules --locked
cargo test --test scan_golden --locked
cargo test --test cli_smoke --locked
```

- [ ] **Step 4: Commit**

```sh
git add tests docs/RULES-CATALOG.md
git commit -m "test: cover caution rules per catalog"
```

### M3-T6: [x] Sync M3 docs

**Files:** `ROADMAP.md`, `CHANGELOG.md`, `docs/ARCHITECTURE.md`,
`docs/RULES-CATALOG.md`.

- [x] Tick only the tasks actually covered above; the M3 acceptance gate is green.
- [x] Record the action model and the report-only invariant in
      `docs/ARCHITECTURE.md` §1/§9.
- [ ] Commit:

```sh
git add ROADMAP.md CHANGELOG.md docs/ARCHITECTURE.md docs/RULES-CATALOG.md
git commit -m "docs: record M3 rule status"
```

**M3 gate:** `sweep rules list` matches the catalog; the nine caution rules
have argv snapshots and boundary tests; no sudo is executed in tests.

---

## 6. M4 — Destructive tier, gates, history

**Goal:** full purge exists, is dramatic, and is safe; history is readable.

### M4-T1: [x] Real destructive scans

**Files:** `src/rules/downloads.rs`, `cache_deep.rs`, `tmp_full.rs`,
`pkgcache_zero.rs`, `purge_logs.rs`, `src/rules/mod.rs`, `src/scan/mod.rs`,
`tests/m4_gates.rs`.

- [ ] **Step 1: Write failing scan tests**

```rust
#[test]
fn downloads_keep_days_rescues_newer_files() { /* 2 old, 1 new -> 2 candidates */ }

#[test]
fn downloads_symlink_is_guarded() { /* Detect::Guarded */ }

#[test]
fn cache_deep_ignores_the_user_cache_whitelist() { /* ... */ }

#[test]
fn tmp_full_keeps_protected_and_open_fd_entries() { /* ... */ }

#[test]
fn purge_logs_marks_live_logs_for_truncation() { /* ... */ }
```

- [ ] **Step 2: Implement scans**

- `downloads`: resolve `dirs::download_dir()` first, then
  `ctx.home/Downloads`; refuse when the resolved path is a symlink
  (`Detect::Guarded { reason: "Downloads is a symlink; refusing" }`). Walk with
  `capture_candidates`; apply `keep_days` (0 = no rescue) with the same
  newest-descendant rule as `dev-artifacts`; action
  `DeletePaths(candidates)`. Store survivor count in `info.note`
  (`"N files newer than K days preserved"`).
- `cache_deep`: scan `~/.cache` children without the user-cache whitelist;
  action `DeletePaths(top-level children)`. At execution, `del` still re-checks
  process guards for `browser-cache`/`editor-cache`/`app-caches` subpaths.
  Fresh entries are **not** skipped (catalog decision).
- `tmp_full`: scan `/tmp` and `/var/tmp` with no age gate, candidates on;
  `scan_targets` already excludes protected names and open-fd files through the
  walker; action `DeletePaths(candidates)`. Root-owned leftovers surface as
  per-item `skipped` entries from `del`.
- `pkgcache_zero`: scan with `paccache --dryrun -rk0` when present; action
  `Sudo(Command(paccache -rk0))`; fallback `Sudo(Command(pacman -Scc
--noconfirm))` when `paccache` is absent, with the catalog warning line in
  `info.note`.
- `purge_logs`: scan `/var/log`; partition regular live files (truncate) from
  rotated archives (delete); action `Sudo(Composite([TruncatePaths(live),
DeletePaths(archives), Command(journalctl --vacuum-size=0)]))`.
  `rule.action` carries the partition so `--dry-run` can print both lists.

- [ ] **Step 3: Verify**

```sh
cargo test --test m4_gates --locked
cargo test --test scan_mutation_free --locked
```

- [ ] **Step 4: Commit**

```sh
git add src/rules src/scan tests/m4_gates.rs
git commit -m "feat: scan destructive rules"
```

### M4-T2: [x] Destructive unlock and P3

**Files:** `src/ui/confirm.rs`, `src/ui/checklist.rs`, `src/cli/clean.rs`,
`src/exec/mod.rs`, `tests/m4_gates.rs`, `tests/checklist_core.rs`.

- [ ] **Step 1: Write failing gate tests**

```rust
#[test]
fn full_preset_unlocks_destructive_rows_but_leaves_them_unchecked() { /* ... */ }

#[test]
fn yes_never_confirms_destructive_rules() { /* exit 2, exact copy */ }

#[test]
fn wrong_purge_text_aborts_every_category() { /* manifest unchanged */ }

#[test]
fn i_know_what_im_doing_prints_banner_and_still_needs_purge_text() { /* ... */ }
```

- [ ] **Step 2: Implement P3**

Add to `src/ui/confirm.rs`:

```rust
pub fn render_p3(item: &ConfirmItem, theme: &Theme) -> String;
pub fn confirm_p3(item: &ConfirmItem, theme: &Theme) -> io::Result<ConfirmOutcome>;
```

Exact copy from CLI-UX §4 P3: `warn DESTRUCTIVE: <category>`, stats line,
samples, `This is permanent. Type PURGE to confirm (Enter/cancel aborts):`.
Accept only the exact bytes `PURGE`; any other input aborts with
`aborted (text mismatch): nothing was deleted` and exit 2.

- [ ] **Step 3: Unlock under `full`**

`Selection::new_with_presets` currently locks destructive rows unless the
preset is `Full`; verify and extend it so `Full` yields
`RowState::Ready { checked: false }`. Preset `include` may check them; preset
`exclude` always wins. `--i-know-what-im-doing` unlocks outside `full` and
prints exactly one stderr banner:

```text
warning: --i-know-what-im-doing unlocks destructive rules; the typed PURGE gate still applies
```

- [ ] **Step 4: Wire the flow**

Interactive: after P1, run one P3 per selected destructive id; collect
`GateAck { purge_typed: true }` only on exact match. If any P3 aborts, return
2 before building a plan. Scripted:

```rust
if ctx.flags.yes && selected.iter().any(|i| i.tier == Tier::Destructive) {
    if !ctx.flags.i_know_what_im_doing {
        eprintln!("--yes does not confirm destructive rules; re-run with --preset full --i-know-what-im-doing for scripting");
        return 2;
    }
    // bypass: set purge_typed for selected destructive ids
}
```

- [ ] **Step 5: Make `Plan::validate` enforce the ack**

Remove the unconditional destructive refusal; require
`gate_ack[id].purge_typed`. Keep the schema check and the caution check.

- [ ] **Step 6: Verify**

```sh
cargo test --test m4_gates --locked
cargo test --test checklist_core --locked
cargo test --test clean_mutation_free --locked
```

- [ ] **Step 7: Commit**

```sh
git add src/ui src/cli/clean.rs src/exec/mod.rs tests
git commit -m "feat: add typed purge gates"
```

### M4-T3: [x] P5 volume gate

**Files:** `src/ui/confirm.rs`, `src/exec/mod.rs`, `tests/m4_gates.rs`.

- [ ] Add `volume_confirmed: bool` to `GateAck` (or a sibling map keyed by
      rule id). `Plan::validate` requires it for any
      `action.contains_volume_gate()`.
- [ ] `render_p5`/`confirm_p5` accept only the exact word `volumes`; copy from
      CLI-UX §4 P5. Wire after P3, before P4.
- [ ] Test wrong word, exact word, and that a docker plan without the word is
      refused before `del` runs.
- [ ] Commit:

```sh
git add src/ui/confirm.rs src/exec/mod.rs tests/m4_gates.rs
git commit -m "feat: add docker volume gate"
```

### M4-T4: [x] History viewer

**Files:** `src/cli/history.rs`, `src/main.rs`, `src/state.rs`,
`src/report.rs`, `src/ui/table.rs`, `tests/m4_gates.rs`,
`tests/snapshots/history.snap`.

- [ ] **Step 1: Write failing tests**

Seed `history.jsonl` with three records; assert `--last 2` shows two in
descending time order, `--logs` lists audit files, `--json` emits
`{"version":1,"kind":"history","runs":[...]}`, and an empty file prints
`no runs recorded yet` with exit 0.

- [ ] **Step 2: Implement**

`src/cli/history.rs`:

```rust
pub fn run(root: Root, last: usize, logs: bool) -> i32;
fn read_records(state_dir: &Path, last: usize) -> io::Result<Vec<HistoryRecord>>;
fn render_table(records: &[HistoryRecord]) -> String;
fn render_logs(state_dir: &Path) -> String;
```

Skip malformed JSONL lines with a stderr warning, never fail the command.
`--json` writes a `HistoryReport` in `report.rs`. `--logs` adds a second table
with `when`, `name`, `bytes`.

- [ ] **Step 3: Dispatch**

Replace the `Commands::History` arm in `main.rs`.

- [ ] **Step 4: Commit**

```sh
git add src/cli/history.rs src/main.rs src/state.rs src/report.rs src/ui/table.rs tests
git commit -m "feat: add history viewer"
```

### M4-T5: [x] Lock the remaining gate behaviours

**Files:** `tests/m4_gates.rs`, `tests/cli_smoke.rs`.

- [ ] Test all-or-nothing: accept one destructive P3 then abort the next; assert
      zero filesystem deltas and exit 2.
- [ ] Test survivors under `keep-days` exactly (N-1/N/N+1).
- [ ] Test `--json` + destructive refuses before execution.
- [ ] Test purge-logs truncate-not-unlink by inode stability.
- [ ] Run the gate and commit:

```sh
cargo test --test m4_gates --locked
cargo test --test cli_smoke --locked
git add tests
git commit -m "test: lock destructive gate behavior"
```

### M4-T6: [x] Sync M4 docs

Tick M4 tasks; document the gate order, the P5 word, and the history schema in
`docs/SAFETY.md`, `docs/CLI-UX.md`, `docs/JSON-SCHEMAS.md`, `ROADMAP.md`,
`CHANGELOG.md`. Commit `docs: record M4 destructive status`.

**M4 gate:** full-preset dry-run shows every destructive category with argv;
typed-PURGE flow works; a mistype mutates nothing; history rows match runs;
pruning boundaries tested.

---

## 7. M5 — System pass, distro, doctor

**Goal:** one honest elevation, distro-aware rules, diagnostics.

### M5-T1: [x] Sudo plan file and digest

**Files:** `Cargo.toml`, `src/exec/sudo_plan.rs`, `src/exec/mod.rs`,
`tests/m5_sudo.rs`.

- [ ] **Step 1: Write failing digest/validation tests**

```rust
#[test]
fn digest_changes_when_an_item_changes() { /* ... */ }

#[test]
fn child_rejects_a_plan_with_a_foreign_uid() { /* ... */ }

#[test]
fn child_rejects_a_path_outside_the_rule_allowlist() { /* ... */ }

#[test]
fn child_rejects_destructive_items_without_purge_ack() { /* ... */ }

#[test]
fn child_rejects_a_plan_older_than_the_ttl() { /* ... */ }
```

Run the child validation function directly (no sudo, no process spawn).

- [ ] **Step 2: Implement**

Add `sha2`. In `src/exec/sudo_plan.rs`:

```rust
#[derive(Serialize, Deserialize)]
pub struct SudoPlan { pub v: u32, pub run_id: String, pub uid: u32,
                      pub created_unix: u64, pub items: Vec<SudoItem>,
                      pub digest: String }

pub fn write_plan(state_dir: &Path, run_id: &str, uid: u32,
                  items: Vec<SudoItem>) -> io::Result<PathBuf>;
pub fn read_plan(path: &Path) -> Result<SudoPlan, String>;
pub fn validate_plan(plan: &SudoPlan, euid: u32, now_unix: u64) -> Result<(), String>;
pub fn digest(body_json: &[u8]) -> String;
```

`write_plan` creates the file with `OpenOptionsExt::mode(0o600)`, writes, and
`sync_all`s. `read_plan` refuses a file whose `symlink_metadata` is not a
regular file, whose mode is not `0600`, or whose uid is not the current euid.
`validate_plan` checks version, uid, TTL (300 s), digest, item count (≤ 64),
known rule ids, tier/purge ack, every path under the per-rule allowlist
(`/var/cache/pacman/pkg`, `/var/log`, `/var/lib/pacman`, journal dirs), no
`..`, no symlink ancestor, and re-runs each rule’s `detect` before accepting.

Per-rule allowlist lives next to the rules:

```rust
pub fn system_paths_allowed(id: &str) -> &'static [&'static str];
```

- [ ] **Step 3: Commit**

```sh
git add Cargo.toml Cargo.lock src/exec/sudo_plan.rs src/exec/mod.rs tests/m5_sudo.rs
git commit -m "feat: add sudo plan protocol"
```

### M5-T2: [x] Parent pass, P4, child entry

**Files:** `src/exec/sudo.rs`, `src/exec/mod.rs`, `src/cli/internal.rs`,
`src/main.rs`, `src/ui/confirm.rs`, `tests/m5_sudo.rs`.

- [ ] **Step 1: Write failing orchestration tests**

Use a fake `sudo`/`pkexec` in `PATH` that records argv and returns a canned
JSON result. Assert:

1. a mixed selection produces exactly **one** elevation;
2. decline marks each sudo item `skipped (sudo declined)` and exits 0;
3. a non-zero child exit becomes exit 3 with the child’s message;
4. `--dry-run` writes no plan file and never elevates;
5. `internal-system-pass` with a tampered file exits 3 and mutates nothing.

- [ ] **Step 2: Implement P4**

```rust
pub fn render_p4(items: &[ConfirmItem], theme: &Theme) -> String;
pub fn confirm_p4(items: &[ConfirmItem], theme: &Theme) -> io::Result<ConfirmOutcome>;
```

Copy from CLI-UX §4 P4. Decline is a normal, non-fatal outcome.

- [ ] **Step 3: Implement the parent**

In `sudo.rs`:

```rust
pub fn run_system_pass(ctx: &Ctx, plan: &Plan, run_id: &str) -> SudoPassReport
```

- collect sudo items in plan order;
- write the plan file; on write error, mark the pass failed (exit 3);
- prompt P4 only when interactive; in scripted mode require
  `--i-know-what-im-doing`? No: scripted sudo is allowed with `--yes` because
  sudo itself prompts; document that a non-TTY `sudo -n` failure becomes
  “skipped (sudo unavailable)” exit 0 per CLI-UX §5;
- spawn once: `sudo -- <current_exe> internal-system-pass <path>`; if `sudo`
  is missing, try `pkexec`; if neither exists, skip with the warning;
- parse the child’s stdout as `SudoResult`; merge item reports; delete the plan
  file in a guard even on error.

`exec::execute` runs the user pass first, then calls `run_system_pass` when
`plan.selected` contains sudo items. The M2 refusal is removed only here.

- [ ] **Step 4: Implement the child**

`src/cli/internal.rs::run_system_pass(path) -> i32`:

```rust
let plan = sudo_plan::read_plan(&path)?;
sudo_plan::validate_plan(&plan, unsafe { libc::geteuid() }, now)?;
let report = execute_sudo_items(&plan)?;
serde_json::to_writer(stdout, &SudoResult { v: 1, ok: true, items: report })?;
```

A validation error prints one JSON object with `ok:false` to stdout and a
one-line reason to stderr; exit 3. Never trust the plan silently.

- [ ] **Step 5: Wire split-pass items**

Ensure these actions carry `CleanAction::Sudo`: `pacman-cache`,
`journal-system`, `orphans`, `pkgcache-zero`, `purge-logs`, the flatpak system
half, rootful podman, and docker when the daemon is root. Add a test that the
selection produces exactly one `sudo` invocation for any mix of them.

- [ ] **Step 6: Commit**

```sh
git add src/exec/sudo.rs src/exec/mod.rs src/cli/internal.rs src/main.rs src/ui/confirm.rs tests/m5_sudo.rs
git commit -m "feat: run batched system pass"
```

### M5-T3: [x] `/proc` hardening final

**Files:** `src/system/proc.rs`, `src/exec/del.rs`, `tests/m5_sudo.rs`.

- [ ] Add `pub fn open_fds_under(proc_root: &Path, root: &Path) ->
io::Result<Vec<PathBuf>>` that reads `/proc/*/fd` symlinks and returns
      targets under `root`.
- [ ] Immediately before every unlink in `del`, re-check: prefix, never-touch,
      symlink ancestor, open-fd, and age gate. A file that became open after
      scanning is skipped with `skipped (open fd)`; a path that became a
      symlink is skipped with `skipped (symlink)`.
- [ ] Test with a fake `/proc` tree; assert the survivor list.
- [ ] Commit:

```sh
git add src/system/proc.rs src/exec/del.rs tests/m5_sudo.rs
git commit -m "fix: re-check open fds at execution"
```

### M5-T4: [x] Distro module and family rules

**Files:** `src/system/distro.rs`, `src/system/mod.rs`, `src/rules/pkg.rs`,
`src/rules/mod.rs`, `tests/fixtures/os-release/*`, `tests/m5_distro.rs`.

- [ ] **Step 1: Write failing fixtures**

Three sample files: Ubuntu 24.04 (`ID=ubuntu`, `ID_LIKE=debian`), Fedora 40,
openSUSE Tumbleweed. Tests assert `family`, `pkgman`, and the active rule set
for each.

- [ ] **Step 2: Extract `distro.rs`**

Move `DistroFamily` and `classify` into `distro.rs`; add
`pub fn parse_os_release(text: &str) -> OsRelease` and
`pub fn family_from(id: &str, id_like: &str) -> DistroFamily`. Keep
`pub use distro::{DistroFamily, ...}` in `system/mod.rs` so existing imports
keep working. Add Arch-family tokens `cachyos`, `garuda`.

- [ ] **Step 3: Add sibling rules**

`AptCacheCleanRule` (`apt clean && apt autoclean` — two argv entries in a
composite), `DnfCacheCleanRule` (`dnf clean all`), `ZypperCacheCleanRule`
(`zypper clean --all`). Tier `Caution`, `needs_sudo: true`, `detect` only on
their family and only when the command exists; NotApplicable reason names the
missing command. Registry order: after `flatpak-unused`, before `docker`.
Update `scan_registry` counts and the spinner total.

- [ ] **Step 4: Update catalog + tests**

Add sections 27–29 to `docs/RULES-CATALOG.md`, fix the “substitute” footnote to
name real ids, and update the distro matrix. Snapshot `rules list`. Test the
Ubuntu/Fedora/openSUSE subsets and the missing-rule reasons.

- [ ] **Step 5: Commit**

```sh
git add src/system src/rules/pkg.rs src/rules/mod.rs docs/RULES-CATALOG.md tests
git commit -m "feat: split distro families and sibling rules"
```

### M5-T5: [x] Snapper sizing

**Files:** `src/system/snapper.rs`, `src/rules/snapshots.rs`,
`src/system/mod.rs`, `tests/m5_distro.rs`.

- [ ] **Step 1: Fixture tests** for `snapper --csvout list-configs` and
      `snapper --csvout list`, including the header and an empty config list.
- [ ] **Step 2: Implement** `SnapperReport { configs, snapshots }` and
      `detect() -> Option<SnapperReport>`; `snapshots-report` uses it to fill
      the note (`"N configs, M snapshots; report-only"`) while keeping
      `bytes: 0` and `action: None`.
- [ ] **Step 3: Commit**

```sh
git add src/system/snapper.rs src/system/mod.rs src/rules/snapshots.rs tests
git commit -m "feat: report snapper snapshots"
```

### M5-T6: [x] `sweep doctor`

**Files:** `src/cli/doctor.rs`, `src/ui/doctor.rs`, `src/main.rs`,
`tests/m5_doctor.rs`, `tests/snapshots/doctor.snap`.

- [ ] **Step 1: Pure renderer first**

Define `DoctorReport` with one `Option<String>` per line and render exactly the
CLI-UX §2.5 lines: host, filesystem, package, sudo, desktop, snapper,
containers, flatpak, rules active/skipped, config. A missing probe renders
`unavailable` + reason, never drops the line.

- [ ] **Step 2: Implement probes**

Use `SystemCtx`, `command_exists`, `system::snapper`, `flatpak list
--app --columns=application`, `docker info`, `podman info`, `XDG_CURRENT_DESKTOP`,
`XDG_RUNTIME_DIR`, and `state::state_dir`. Every probe is read-only; no
network; failures degrade.

- [ ] **Step 3: Golden snapshot**

Render a deterministic `DoctorReport` fixture with no environment access;
snapshot it. Add a live smoke test that only asserts exit 0 and the presence of
the section labels.

- [ ] **Step 4: Commit**

```sh
git add src/cli/doctor.rs src/ui/doctor.rs src/main.rs tests
git commit -m "feat: add doctor diagnostics"
```

### M5-T7: [x] M5 tests and docs

- [ ] Run `tests/m5_sudo.rs`, `m5_distro.rs`, `m5_doctor.rs`; assert exactly
      one elevation for a mixed selection; assert tamper/decline/schema
      refusals; assert the three distro subsets; assert the doctor snapshot.
- [ ] Tick M5 tasks in `ROADMAP.md`; update `docs/CLI-UX.md` §2.5,
      `docs/SAFETY.md` §7, `docs/ARCHITECTURE.md` §2.5,
      `docs/RULES-CATALOG.md`; add `CHANGELOG.md` entries.
- [ ] Commit `docs: record M5 system pass status`.

**M5 gate:** exactly one elevation for a mixed selection; the child refuses
tampered plans; Ubuntu/Fedora rule subsets and doctor explanations are correct.
The Ubuntu/Fedora VM/manual pass remains a maintainer item (§14).

---

## 8. M6 — Extensibility, scriptability, `top`

**Goal:** TOML rules, config management, honest JSON, `top`, and error copy.

### M6-T1: [x] Custom TOML rules

**Files:** `src/rules/custom.rs`, `src/config.rs`, `src/rules/mod.rs`,
`src/ctx.rs`, `tests/m6_custom.rs`.

- [x] **Step 1: Failing validation tests**

Happy path: a valid `[[custom]]` appears in `registry_with_custom` and scans a
fixture. Sad paths: bad id regex, reserved `tmp-`/`pacman-` prefix, missing
`older_than_days`, bad glob, protected root (`~/Documents`, `/etc`, `/usr`,
`/boot`), and a `sudo=true` root outside the allowlist.

- [x] **Step 2: Implement**

`CustomRuleConfig` in `src/config.rs`:

```rust
pub struct CustomRuleConfig {
    pub id: String,
    pub title: String,
    pub paths: Vec<String>,
    pub glob: String,
    pub older_than_days: u32,
    pub tier: String,
    #[serde(default)]
    pub sudo: bool,
}
```

`Config` gains `pub custom: Vec<CustomRuleConfig>`. `CustomRule` implements
`Rule`: `detect` = all expanded paths exist (NotApplicable naming the first
missing path); `scan` walks each path, applies the glob at each level and the
age gate, sets `DeletePaths(candidates)` (or `Sudo(DeletePaths)`); `sudo=true`
requires absolute, non-protected roots. Intern the id once with
`Box::leak` (D-A6) and document why.

Add `registry_with_custom(&[CustomRuleConfig])` and
`scan_registry_with_custom(...)`; keep `registry()`/`scan_registry()` as thin
wrappers. Update `cli/scan.rs`, `cli/clean.rs`, `cli/rules.rs`, and tests.

- [x] **Step 3: Commit**

```sh
git add src/rules/custom.rs src/rules/mod.rs src/config.rs src/ctx.rs src/cli tests/m6_custom.rs
git commit -m "feat: support custom toml rules"
```

### M6-T2: [x] Config commands and template

**Files:** `src/cli/config.rs`, `src/main.rs`, `assets/config.toml`,
`tests/m6_config.rs`, `docs/CONFIG.md`.

- [x] **Step 1: Tests**

`config path` prints the resolved path; `init` writes the template with mode
`0600` and refuses overwrite without `--force`; `init --force` overwrites;
`config edit` prints the path when `$EDITOR` is unset and invokes the editor
argv when set (fake editor records argv); the template parses through
`Config::load_from`.

- [x] **Step 2: Implement**

Add `assets/config.toml` (annotated, every section, commented defaults) and
`src/cli/config.rs` with `init`, `path`, `edit`. `edit` splits `$EDITOR` on
whitespace into argv (no shell). Dispatch from `main.rs`.

- [x] **Step 3: Commit**

```sh
git add src/cli/config.rs src/main.rs assets/config.toml tests/m6_config.rs docs/CONFIG.md
git commit -m "feat: add config management commands"
```

### M6-T3: [x] Full config surface and precedence

**Files:** `src/config.rs`, `src/ctx.rs`, `src/scan/walker.rs`,
`tests/m6_config.rs`.

- [x] Honor `[scan].exclude_paths` in every walker (`WalkOptions.exclude`),
      canonicalising under `ctx.home` and refusing protected roots.
- [x] Verify every per-rule key is read where the catalog says; add a
      precedence matrix test: flag > env > config > default for preset,
      keep-days, trash, color, unicode. Serialize env tests with the existing
      `ENV_LOCK` pattern.
- [x] Add typo suggestions for unknown `[rules.<id>]` using the same edit
      distance as M6-T5.
- [ ] Commit:

```sh
git add src/config.rs src/ctx.rs src/scan/walker.rs tests/m6_config.rs
git commit -m "feat: honor the full config surface"
```

### M6-T4: [x] `sweep top`

**Files:** `src/scan/top.rs`, `src/cli/top.rs`, `src/main.rs`,
`src/report.rs`, `tests/m6_top.rs`, `tests/snapshots/m6_top__top_table_snapshot_matches_golden.snap`.

- [x] **Step 1: Tests** for dirs vs files mode, `--depth`, `--min-size`,
      `--limit`, `--json`, mount-bounded walk, and an empty result
      (`nothing ≥ 100 MiB found`, exit 0).
- [x] **Step 2: Implement** a bounded walker that sums direct children, sorts
      by bytes, truncates to `limit`, and reports `{path, bytes, files?, depth}`.
      Resolve `~` through `ctx.home`; never follow symlinks; never cross mounts
      unless `[scan].follow_mounts`.
- [ ] **Step 3: Commit**

```sh
git add src/scan/top.rs src/cli/top.rs src/main.rs src/report.rs tests
git commit -m "feat: add top report"
```

### M6-T5: [x] Error catalog and suggestions

**Files:** `src/cli/clean.rs`, `src/cli/mod.rs`, `src/config.rs`,
`tests/m6_config.rs`, `tests/cli_smoke.rs`.

- [x] Add `fn closest_rule(input: &str) -> Option<&'static str>` using
      Levenshtein distance with a threshold of 3; copy exactly:
      `error: unknown rule 'bogus'; did you mean 'trash'?`
- [x] Add a test that every string in `docs/CLI-UX.md` §5 exists
      verbatim in the source, and that the config unknown-section message
      includes the suggestion.
- [ ] Commit:

```sh
git add src/cli src/config.rs tests
git commit -m "feat: suggest unknown rule ids"
```

### M6-T6: [x] Clean/top/history JSON

**Files:** `src/report.rs`, `src/cli/clean.rs`, `src/cli/top.rs`,
`src/cli/history.rs`, `tests/m6_json.rs`, `docs/JSON-SCHEMAS.md`.

- [x] Add `CleanReport`, `TopReport`, `HistoryReport`; keep the top-level
      `version`/`kind` contract and the documented field order. Clean JSON is
      allowed only in the scripted flow; interactive + `--json` keeps the exact
      refusal copy.
- [x] Ensure human output goes to stderr when `--json` is set and stdout
      contains exactly one JSON document.
- [x] Snapshot each report against a deterministic fixture; update
      `docs/JSON-SCHEMAS.md` with the v1 changelog table.
- [ ] Commit:

```sh
git add src/report.rs src/cli tests docs/JSON-SCHEMAS.md
git commit -m "feat: complete json reports"
```

### M6-T7: [x] Performance pass

**Files:** `src/scan/mod.rs`, `src/rules/mod.rs`, `tests/scan_walker.rs`,
`ROADMAP.md`.

- [x] Measure before changing: ran release `sweep scan --json` three times on a
      500-file sandbox fixture (615.18 ms, 710.80 ms, 611.15 ms; external probe
      spawns dominate wall time).
- [x] Add only bounded memoization: a per-run `Mutex<HashMap<(PathBuf,
      Option<SystemTime>, bool), WalkStats>>` (`walk_cache`, capped at 256) for
      identical unpruned/ungated roots; do not add a persistent cache (v0.1 contract).
      Post-change 3x release `sweep scan --json` on the same fixture shape:
      975.27 ms, 838.05 ms, 851.58 ms (process wall time dominated by external
      command probes; in-process `walk_cached` unit tests verify repeated
      unpruned walks reuse cached results without colliding with pruned walks).
- [x] Keep the walker measurement as an `#[ignore]` test in
      `tests/scan_walker.rs` without adding a `criterion` dev-dependency.
- [ ] Commit:

```sh
git add src/scan src/rules tests/scan_walker.rs ROADMAP.md
git commit -m "perf: memoize repeated scan roots"
```

### M6-T8: [x] M6 tests and docs

- [x] Run `m6_custom`, `m6_config`, `m6_top`, `m6_json`, `cli_smoke`.
- [x] Tick M6 in `ROADMAP.md`; update `docs/CONFIG.md`,
      `docs/JSON-SCHEMAS.md`, `docs/CLI-UX.md` §2.1/§2.3/§2.4/§5,
      `docs/ARCHITECTURE.md` §10, `CHANGELOG.md`.
- [ ] Commit `docs: record M6 extensibility status`.

**M6 gate:** a TOML-only rule appears in the checklist and cleans in an
integration test; every CLI-UX §5 string exists verbatim; all three JSON kinds
validate.

---

## 9. M7 — Ship v0.1.0

**Goal:** fresh-Arch installable, zero-config, documented, verifiable.

### M7-T1: [x] Man page and artifact generation

**Files:** `src/main.rs`, `src/cli/mod.rs`, `Cargo.toml`,
`.github/workflows/release.yml`, `packaging/README.md`.

- [x] Add a hidden `internal-man-page <PATH>` command that renders
      `clap_mangen::Man::new(Root::command())` to the path. It is invoked by
      the packaging job, never by users.
- [x] Extend the release `package` job to generate the man page and the three
      completions into each archive at the documented paths.
- [ ] Commit:

```sh
git add src/main.rs src/cli/mod.rs Cargo.toml .github/workflows/release.yml packaging/README.md
git commit -m "feat: generate man page and package artifacts"
```

### M7-T2: [x] systemd report units

**Files:** `dist/sweep.service`, `dist/sweep.timer`,
`packaging/README.md`.

- [x] `sweep.service`: `Type=oneshot`, `ExecStart=/usr/bin/sweep scan --json`,
      `StandardOutput=journal`, `NoNewPrivileges=yes`, `PrivateTmp=yes`,
      `ProtectSystem=strict`, `ProtectHome=read-only`.
- [x] `sweep.timer`: weekly `OnCalendar=weekly`, `Persistent=true` (timer disabled by
      default; document `systemctl enable --now sweep.timer`).
- [x] Test the unit files with `systemd-analyze verify --man=no` (reports only
      `/usr/bin/sweep` not installed on build host; zero syntax/directive errors).
- [ ] Commit:

```sh
git add dist packaging/README.md
git commit -m "feat: add systemd report units"
```

### M7-T3: [x] AUR recipes

**Files:** `packaging/aur/sweep-bin/{PKGBUILD,.SRCINFO}`,
`packaging/aur/sweep/{PKGBUILD,.SRCINFO}`.

- [x] Write both PKGBUILDs exactly per `docs/CI-CD.md` §7.1: x86_64 only,
      `provides`/`conflicts`, musl tarball for `-bin`, source tarball plus
      `cargo build --release --locked` and `cargo test --release --locked` for
      the source package, man/completions/units in `package()`.
- [x] Generate both `.SRCINFO` files via `makepkg --printsrcinfo` (verified on
      host; `SKIP` checksums updated at `v0.1.0` publish).
- [ ] Commit:

```sh
git add packaging/aur
git commit -m "build: add aur packaging recipes"
```

### M7-T4: [x] Release workflow finalise

**Files:** `.github/workflows/release.yml`, `.github/workflows/packaging.yml`, `docs/CI-CD.md`.

- [x] Add the `aur` job (gated on `AUR_SSH_PRIVATE_KEY`, never on forks) and
      attach man/completions/units to the `package` archives.
- [x] Keep `preflight`, SBOM, attestation, `.sha256`, and draft release as
      already scaffolded; keep `cargo audit bin` in `audit-bin`.
- [ ] Run `actionlint` locally (`actionlint` unavailable on this host).
- [ ] Commit:

```sh
git add .github/workflows/release.yml .github/workflows/packaging.yml docs/CI-CD.md
git commit -m "ci: finish release packaging"
```

### M7-T5: [x] README, rule table, and docs final

**Files:** `README.md`, `docs/RULES-CATALOG.md`, `docs/CLI-UX.md`,
`docs/SAFETY.md`, `docs/CONFIG.md`, `CHANGELOG.md`, `tests/docs_sync.rs`.

- [x] README: install (AUR `sweep-bin` / manual), quickstart, presets, safety
      link, rule table (ids + tiers), FAQ (Downloads, timer, sudo,
      trash). No emoji.
- [x] Add `tests/docs_sync.rs` asserting the README rule table ids and tiers
      equal the registry and the catalog.
- [x] Move `CHANGELOG.md` `[Unreleased]` items under `[0.1.0] - 2026-12-12`.
- [ ] Commit:

```sh
git add README.md docs CHANGELOG.md tests/docs_sync.rs
git commit -m "docs: finalize release documentation"
```

### M7-T6: [x] Full matrix and release-candidate gate

- [x] Run every test target, including the M3–M6 suites and `docs_sync`.
- [x] Run the release-profile binary against a sandbox home:
      `sweep scan`, `sweep doctor`, `sweep rules list`, `sweep top`,
      `sweep history`, `sweep completion bash|zsh|fish`, `internal-man-page`.
- [x] Do **not** tag or publish. Leave §14’s fresh-VM/AUR/release matrix to the
      maintainer.
- [ ] Commit any final status edits with `docs: record M7 release candidate`.

**M7 code gate:** all local checks pass; artifacts generate locally into a temp
directory; unit files verify where `systemd-analyze` exists.

---

## 10. Verification gate (run at every milestone boundary)

Run each command separately and report the actual result:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-targets --locked
cargo test --doc --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --document-private-items --locked
cargo build --release --locked
cargo run -- --version
cargo test --test cli_smoke --locked
```

Tooling when installed (record “unavailable” otherwise, never “passed”):

```sh
cargo deny check
cargo machete
actionlint
typos
git diff --check
```

Milestone-specific additions:

| Milestone | Extra commands                                                                       |
| --------- | ------------------------------------------------------------------------------------ |
| M3        | `cargo test --test m3_rules --locked`; `rules list` snapshot diff                    |
| M4        | `cargo test --test m4_gates --locked`; mutation-free manifest check                  |
| M5        | `cargo test --test m5_sudo --test m5_distro --test m5_doctor --locked`               |
| M6        | `cargo test --test m6_custom --test m6_config --test m6_top --test m6_json --locked` |
| M7        | `cargo test --test docs_sync --locked`; local artifact generation                    |

---

## 11. Commit and push cadence

Commit after each task (messages above). Push after each milestone gate is
green, not after every task:

| Push | After        | Branch                    |
| ---- | ------------ | ------------------------- |
| 1    | M3 gate      | `origin/docs/repo-polish` |
| 2    | M4 gate      | same                      |
| 3    | M5 gate      | same                      |
| 4    | M6 gate      | same                      |
| 5    | M7 code gate | same                      |

Rules:

- Stage explicit paths; never `git add -A`.
- No empty commits.
- No force-push, no tags, no release publication.
- If the push is rejected, stop and report; do not rewrite history.
- Each push updates PR #10; re-check PR #11 (Dependabot lockfile) after the
  branch merges, not during this plan.

---

## 12. Risk register and stop conditions

| Risk                                    | Mitigation                                      | Stop condition              |
| --------------------------------------- | ----------------------------------------------- | --------------------------- |
| Action model refactor breaks safe clean | 3.1 verifies all M2 suites before new behaviour | any M2 regression           |
| Destructive gate bypass                 | 4.2 tests `--yes`, wrong text, all-or-nothing   | any mutation on abort       |
| Sudo plan tampering                     | digest + uid + TTL + allowlist + detect re-run  | child accepts a bad plan    |
| `/proc` race                            | re-check immediately before unlink              | survivor test fails         |
| Distro rules on the wrong family        | fixture matrix                                  | wrong rule active           |
| Custom rule escapes protected roots     | validation server-side + test                   | protected root accepted     |
| JSON stdout contamination               | one-doc tests                                   | any extra byte on stdout    |
| Packaging drift                         | docs-sync test + CI-CD §7.1                     | archive missing an artifact |

Hard stops: a safety invariant in `AGENTS.md` is violated; a test requires
sudo/network; a task cannot be verified on this host (record it, do not fake
it); the same failure persists across two fix attempts.

---

## 13. Definition of done per task

- [ ] The failing test was written first and observed failing.
- [ ] The implementation makes it pass without weakening existing tests.
- [ ] The focused test command ran in this session and its result is recorded.
- [ ] `git diff --check` is clean.
- [ ] Docs affected by the behaviour changed in the same commit.
- [ ] The commit message is one line and follows the prefix list.
- [ ] Untracked `.agent/`, `.vscode/`, `skills/` are untouched.

---

## 14. Maintainer-only items (do not run, do not mark done)

### M1.5 GitHub-side

- [ ] Enable private vulnerability reporting.
- [ ] Protect `main` (required checks, no force-push, no deletion).
- [ ] Protect `v*` tags (no update/delete).
- [ ] Decide and configure the `release` environment + required reviewer.
- [ ] Trigger `workflow_dispatch` dry runs for `release.yml` and
      `packaging.yml` and record the URLs.

### M2 real-machine acceptance

- [ ] Full interactive clean on a real machine frees space.
- [ ] Do not automate this; the agent must never run it.

### M5 environment acceptance

- [ ] Ubuntu and Fedora VM/manual pass: correct rule subset and doctor copy.

### M7 release acceptance

- [ ] Fresh Arch VM: AUR `sweep-bin` install → `sweep doctor` clean →
      `sweep clean` end-to-end without config → history entry → `man sweep` →
      completions → timer → journal report.
- [ ] Source `sweep` package builds and tests in a clean chroot.
- [ ] Release artifacts verify on a clean machine: `sha256sum -c`,
      `gh attestation verify`, `cargo audit bin`.
- [ ] Manual matrix: Arch (btrfs+snapper), Arch (ext4), Ubuntu LTS, Fedora.
- [ ] Tag `v0.1.0` and publish the draft release.
- [ ] Rebase/close Dependabot PR #11 after this branch merges.

---

## 15. Post-plan status snapshot to write into `ROADMAP.md`

When M7’s code gate passes, add this exact status block under M7 (adjust dates
only if the work spans days):

```markdown
**Implementation status (2026-12-07):** M3–M6 code complete and tested on this
host; M7 artifacts generate locally. Maintainer acceptance outstanding:
real-machine M2 clean, Ubuntu/Fedora VM pass, fresh-Arch AUR install, release
artifact verification, manual OS matrix, and the `v0.1.0` tag. M1.5 repository
settings remain maintainer-owned.
```

Do not tick the M7 acceptance gate until the maintainer confirms every item in
§14.
