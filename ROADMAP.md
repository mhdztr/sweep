# sweep: Roadmap (the *sequence*)

Milestones are strictly ordered; each has an **acceptance gate** that must pass
before the next begins. Status: `[ ] not started · [~] in progress · [x] done`.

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
- [ ] `release.yml` dry run produces archives + checksums + SBOM + attestation
      and publishes nothing.
- [ ] `packaging.yml` dispatch run is green and skips cleanly when no PKGBUILDs
      exist (the AUR job activates at M7).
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
      typed-PURGE *execution* still arrives M4, so `full` today is a selection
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
**Implementation status:** in progress; per-rule P2 confirmation is in place.

Tasks:
- [ ] `rules/pkg.rs`: `pacman-cache` (paccache argv, keep_versions, unprivileged scan),
      `journal-system`, `aur-builds` (src/pkg/logs, git kept, in-progress guard),
      `orphans` (list + batched argv + exclude), `flatpak-unused` (dry-run parse + split pass)
- [ ] `rules/containers.rs`: `docker` (df JSON parse, 4 sub-rows, volume typed gate P5),
      `podman` (image/buildcache/stopped sub-rows, rootless/rootful pass split)
- [ ] `rules/dev.rs`: `dev-artifacts`, single home walk, recursive-newest tracking,
      progress, top-20 preview, self-exclusion, exclude_paths
- [ ] `rules/steam.rs`: `steam-shader`
- [ ] `rules/snapshots.rs`: `snapshots-report` (report-only; never enters Plan)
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
- [ ] Tests per rule per catalog requirement + sub-row defaults + argv snapshots

**Acceptance gate:**
- `sweep rules list` == `docs/RULES-CATALOG.md` snapshot.
- dev-artifacts: fixture proves 30d boundary, `.git` boundary, self-exclusion, excludes.
- docker volume gate proven to require typed word (unit test on gate logic).

## M4: Destructive tier + gating + history
**Goal:** full purge exists, is dramatic, and is safe.
**Depends on:** M3.

Tasks:
- [ ] Rules: `downloads` (age rescue, xdg-user-dirs resolution, symlink refusal),
      `cache-deep` (whitelist ignored, running-guards hold), `tmp-full`,
      `pkgcache-zero`, `purge-logs` (truncate-vs-unlink)
- [ ] Unlock logic: destructive rows selectable only under `full`; P3 typed PURGE per
      category; `--yes` refusal message (exit 2); `--i-know-what-im-doing` bypass + banner
- [ ] Gate ordering: P1 → P3s → execution; abort = all-or-nothing at gate stage
- [ ] `sweep history` viewer (+`--last`, `--json`, `--logs`)
- [ ] Log pruning (30), history pruning (`history_keep_runs`)
- [ ] Gate tests: wrong text → 2, survivors under keep-days exact, `--json` refuses
      interactive, all-or-nothing abort, bypass flag behavior locked by test

**Acceptance gate:**
- Manual script: full-preset dry-run shows everything; typed-PURGE flow works;
  mistype aborts with zero mutations (sandbox manifest).
- History rows match runs; pruning boundaries tested.

## M5: System pass + environment + doctor
**Goal:** sudo is single, honest, tamper-checked; distros handled; diagnostics exist.
**Depends on:** M4.

Tasks:
- [ ] `exec/sudo.rs`: plan write (0600, digest), P4 prompt, re-exec argv, child
      validation (schema/digest/uid/detect/gates/prefixes), JSON result merge,
      pkexec fallback, decline path
- [ ] Wire split-pass items: pacman-cache, journal-system, orphans, pkgcache-zero,
      purge-logs, flatpak system-half, podman rootful, docker if root
- [ ] `/proc` hardening final: open-fd skip + TOCTOU re-check at execution
- [ ] `system/distro.rs` full: family matrices; family-specific sibling rules
      (`apt-cache-clean`, `dnf-cache-clean`, `zypper-cache-clean`) + missing-rule reasons
- [ ] `sweep doctor` (all lines from CLI-UX §2.5, degrades not vanishes)
- [ ] `system/snapper.rs` sizing + report integration
- [ ] Tests: tamper/decline/schema-failure child refusals (run child without sudo),
      distro fixtures (3 os-release samples), doctor golden snapshot

**Acceptance gate:**
- Mixed selection = exactly one elevation (verified by counting `sudo` invocations in test double).
- Ubuntu + Fedora VM/manual pass: correct rule subset + doctor explanations.

## M6: Extensibility + scriptability + `top`
**Goal:** power users extend; scripts integrate.
**Depends on:** M5.

Tasks:
- [ ] `rules/custom.rs`: `[[custom]]` TOML rules (validation per ARCHITECTURE §10/§T7)
- [ ] `sweep config init|path|edit` (+`--force`), annotated template, CONFIG.md finalized
- [ ] Full config surface: `[scan].exclude_paths`, `[presets]`, per-rule keys all honored;
      precedence tests (flag > env > config > default)
- [ ] `sweep top` (dirs/files/depth/min-size/limit/path, mount-bounded, `--json`)
- [ ] `--json` completeness: clean/top/history + schema docs (`docs/JSON-SCHEMAS.md`)
- [ ] Unknown-rule suggestions (edit distance), error catalog messages from CLI-UX §5
- [ ] Perf pass: walker benchmarks (`criterion` optional), scan memoization within run
- [ ] Tests: custom rule happy/sad paths, precedence matrix, top output golden

**Acceptance gate:**
- A TOML-only rule appears in checklist and cleans correctly (integration test).
- Every error string in CLI-UX §5 exists verbatim (snapshot).

## M7: Ship (v0.1.0)
**Goal:** installable on a fresh Arch box, zero-config, documented.
**Depends on:** M6.

Tasks:
- [ ] Full test matrix pass: unit/integration/golden/gate; coverage review of 26 rules
- [ ] `sweep completion bash|zsh|fish` generation + packaged; man page (clap_mangen)
- [ ] `dist/sweep.service` + `sweep.timer` (report-only default: `sweep scan --json`
      → journal; auto-clean documented as explicit override), timer **disabled** in pkg
- [ ] `packaging/aur/sweep-bin` + `packaging/aur/sweep` (PKGBUILD + `.SRCINFO`);
      completions, man page, and systemd units installed from `package()`
      (split docs package optional). Spec: `docs/CI-CD.md` §7.1.
- [ ] `release.yml` final: tag → x86_64 gnu + static musl (+ aarch64 gnu),
      `cargo auditable`, SBOM (CycloneDX), SLSA provenance, `.sha256`, draft
      release with notes from `CHANGELOG.md` (`docs/CI-CD.md` §6).
- [ ] Verify release artifacts: `sha256sum -c checksums.sha256`, `gh attestation verify`,
      `cargo audit bin` on the shipped binaries.
- [ ] README final: install (AUR/manual), quickstart, presets, safety section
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

| Risk | Impact | Mitigation |
|---|---|---|
| inquire custom renderer limitations | checklist UX缩水 | spike in M2 first task; fallback = simple own prompt loop on raw tty (termios) |
| sudo re-exec complexity | M5 slip | child runs fine unprivileged in tests; pkexec fallback; decline path always works |
| dev-artifacts walk too slow on huge homes | UX regression | progress + exclude_paths + budget 30 s; can ship behind caution with scan note |
| docker/podman JSON drift | wrong previews | list-first always shows raw `system df` table as fallback |
| docs drift | trust loss | CI snapshot `rules list` vs docs table |
| jwalk/mount-boundary edge cases | wrong deletions | walker tests + execution-time prefix re-check (defense in depth) |
| AUR package maintenance | adoption | `-bin` first, source pkg optional |
| Flatpak sandbox conflict | shipping a lesser product under the same name | D11: not packaged before 1.0; revisit only with a home-only scope |
| Security-check noise (licenses, duplicates) | red CI ignored | reviewed `deny.toml` allowlist; duplicates warn first; advisories on a schedule |
| Release automation failure | bad artifacts in the wild | dry run before every tag; draft releases; reviewer environment; never reuse a tag |
| CI cannot test Arch/sudo | false confidence | documented out-of-scope list (`docs/CI-CD.md` §11); M7 manual VM matrix is the gate |

## Parking lot (explicitly deferred past 0.1)

Fullscreen ncdu-style browser · `/` filter in checklist · plugin binaries/WASM ·
i18n · Nix flake / Homebrew · `sweep watch` · apt `autoremove`-equivalent orphan
rule · persistent size cache between runs · `--json` streaming events · shell
prompt segment helper · **Flatpak packaging** (D11: sandbox has a private `/tmp`,
no sudo, no pacman/systemd, revisit post-1.0 only) · crates.io publishing ·
`.deb`/`.rpm` via `nfpm`.
