# sweep: Rule Catalog (spec of record)

**29 rules today.** M5 ships three family-scoped cache rules (27–29) for
Debian/Fedora/openSUSE. This
document is the source of truth for behavior; `sweep rules list` must always
match it (CI snapshot enforces). Code changes without a same-commit update here
are bugs.

**Tiers:** `+` `safe` (checked in `safe`+`regular` unless excluded) · `!`
`caution` (visible, unchecked unless included) · `#` `destructive` (locked
outside `full`, typed `PURGE`; an include can preselect only after unlock) · `~`
report-only (no clean action ever). `[presets.<name>]` includes/excludes modify
selection defaults only; confirmation gates remain mandatory.

**Field meanings:**
- **Targets:** exact paths/globs (Arch; `detect()` substitutes elsewhere).
- **Action:** what execution does (built-in walker delete or external argv).
- **Guard:** condition that blocks/holds the rule with a shown reason.
- **Age/keep:** keep-newer-than-N policy and defaults.
- **Config:** keys under `[rules.<id>]`.
- **Tests:** required sandbox tests for that rule.

---

## Summary tables

| #  | id                 | tier | sudo  | default in `regular`            |
|----|--------------------|------|-------|---------------------------------|
| 1  | `tmp`              | +    | –     | [x] checked                     |
| 2  | `user-cache`       | +    | –     | [x]                             |
| 3  | `thumbnails`       | +    | –     | [x]                             |
| 4  | `trash`            | +    | –     | [x]                             |
| 5  | `journal-user`     | +    | –     | [x]                             |
| 6  | `browser-cache`    | +    | –     | [x] (guard-held if app running) |
| 7  | `editor-cache`     | +    | –     | [x] (guard-held if app running) |
| 8  | `tool-caches`      | +    | –     | [x]                             |
| 9  | `app-caches`       | +    | –     | [x]                             |
| 10 | `log-rotate`       | +    | –     | [x]                             |
| 11 | `xdg-state-junk`   | +    | –     | [x]                             |
| 12 | `pacman-cache`     | !    | sudo  | [ ]                             |
| 13 | `journal-system`   | !    | sudo  | [ ]                             |
| 14 | `aur-builds`       | !    | –     | [ ]                             |
| 15 | `orphans`          | !    | sudo  | [ ]                             |
| 16 | `flatpak-unused`   | !    | –     | [ ]                             |
| 17 | `apt-cache-clean`  | !    | sudo  | [ ]                             |
| 18 | `dnf-cache-clean`  | !    | sudo  | [ ]                             |
| 19 | `zypper-cache-clean` | ! | sudo  | [ ]                             |
| 20 | `docker`           | !    | sudo* | [ ]                             |
| 21 | `podman`           | !    | –     | [ ]                             |
| 22 | `dev-artifacts`    | !    | –     | [ ]                             |
| 23 | `steam-shader`     | !    | –     | [ ]                             |
| 24 | `snapshots-report` | ~    | –     | n/a (always listed)             |
| 25 | `downloads`        | #    | –     | locked (needs `full`)           |
| 26 | `cache-deep`       | #    | –     | locked                          |
| 27 | `tmp-full`         | #    | –     | locked                          |
| 28 | `pkgcache-zero`    | #    | sudo  | locked                          |
| 29 | `purge-logs`       | #    | sudo  | locked                          |

\* only when the docker socket requires root; normally group-based, unprivileged.

---

# Tier `+`: safe rules

## 1. `tmp`: Temp files, `+` safe
- **Targets:** `/tmp/*`, `/var/tmp/*`.
- **Protections (shared with `tmp-full`, single source `rules::tmp::PROTECTED`):**
  subdirs matching `systemd-private-*`, `snap.mount*`, `dbus-*` *sockets*;
  entries `X11-unix`, `.XIM-unix`, `.ICE-unix`; any socket/FIFO/device node
  (`S_ISSOCK|S_ISFIFO|S_ISCHR`); `/tmp/.X*-lock`. Open files listed under
  `/proc/*/fd` are skipped during `tmp` scan and execution.
- **Action:** bottom-up walker delete of non-protected entries; never follows symlinks.
- **Age:** default **keep ≥ 1 day old** (`keep_days=1`); `--keep-days 0` cleans all non-protected.
  Execution rechecks candidate mtimes against the same keep-days value.
- **Guard:** none. **Sudo:** no (falls back to skipping unreadable root-owned entries
  with `skipped{not readable}`; never escalates silently).
- **Config:** `[rules.tmp] enabled`, `[general] keep_days`.
- **Preview copy:** `1.2 GiB · 4,211 files · oldest 12d · newest 2d (37 newer than keep-days kept)`.
- **Tests:** protected entries survive (seed socket + `systemd-private-x` dir); age
  gate counts exact; symlink into `~/` not followed; open-fd file skipped at scan
  and execution.

## 2. `user-cache`: User caches, `+` safe
- **Targets:** `~/.cache/*` top-level entries, **minus** whitelist `keep` and minus
  entries owned by destructive `cache-deep` handling (same root; `user-cache` skips
  whitelisted, `cache-deep` ignores whitelist).
- **Action:** delete each non-whitelisted entry (whole subdir trees).
- **Age:** none (cache semantics), but skips entries modified < 5 min ago (hot writes);
  execution rechecks candidate mtimes.
- **Guard:** none. **Sudo:** no.
- **Config:** `[rules.user-cache] keep = [...]` (default `[]`), `enabled`.
- **Note:** `thumbnails` and other dedicated cache rules remain separate;
  scan accounting subtracts overlaps with thumbnails, browser/editor/tool/app
  caches, AUR build dirs (`~/.cache/{paru,yay}`), rotated cache logs, and XDG
  crash-state targets.
- **Tests:** whitelist survivor; hot-write skip; byte accounting excludes sibling rules.

## 3. `thumbnails`: Thumbnail cache, `+` safe
- **Targets:** `~/.cache/thumbnails/**` (normal + large + x-large + xx-large).
- **Action:** delete tree. Regenerated by file managers on demand.
- **Age:** none. **Guard:** none. **Sudo:** no. **Config:** `enabled`.
- **Preview:** `612 MiB · 8,940 files`.
- **Tests:** exact byte count; directory recreated as empty on clean (or removed; decided: removed).

## 4. `trash`: XDG trash, `+` safe
- **Targets:** `~/.local/share/Trash/files/**` + `~/.local/share/Trash/info/**`.
- **Action:** delete both trees. Preview counts trashed items and sums sizes.
- **Age:** none. **Guard:** none. **Sudo:** no.
- **Config:** `enabled`. **UI note:** "empties trash; permanent".
- **Tests:** files+info removed; unrelated `~/.local/share` untouched.

## 5. `journal-user`: User systemd journal, `+` safe
- **Targets:** user journal (`journalctl --user -o json` size probe → runtime dir
  under `~/.local/state/log/journal` or `/run/user/<uid>/log/journal`).
- **Action:** argv `journalctl --user --vacuum-size=<max>`; if journalctl absent →
  NotApplicable.
- **Age:** n/a (size-based). **Guard:** systemd user instance reachable.
- **Sudo:** no. **Config:** `[rules.journal-user] max_size = "100M"`.
- **Tests:** argv exactness (mock journalctl in PATH via sandbox); absent-tool detect.

## 6. `browser-cache`: Browser caches, `+` safe
- **Targets (globs):**
  - Firefox: `~/.cache/mozilla/firefox/*/cache2`, `startupCache`, `OfflineCache`
  - Zen Browser: `~/.cache/zen/*/cache2`, `startupCache`, `OfflineCache`
  - Chromium family: `~/.cache/{chromium,google-chrome,BraveSoftware/Brave-Browser,microsoft-edge}/*/Cache`, `Code Cache`, `GPUCache`, `Service Worker/CacheStorage`
  - Snap FF (Arch rarely): `~/snap/firefox/common/.cache/mozilla/firefox/*/cache2`
- **Action:** delete matched dirs only (never `~/.cache/mozilla/firefox/*` profiles:
  cookies/logins live there; `Service Worker` **only** `CacheStorage` subtree).
- **Guard:** browser process running (`firefox|zen|zen-bin|chromium|chrome|brave|edge|msedge` comm
  match) → row pre-unchecked; if user checks it anyway, P6 confirmation is
  required. Execution rechecks the process.
- **Age:** skip entries modified < 5 min; execution rechecks candidate mtimes.
  **Sudo:** no. **Config:** `enabled`.
- **Tests:** guarded detect with fake `/proc` seed (proc scanner injectable);
  profile files (cookies.sqlite) survive; per-browser glob coverage.

## 7. `editor-cache`: Editor caches, `+` safe
- **Targets:** `~/.config/Code/Cache`, `Code Cache`, `GPUCache`, `CachedData`,
  `CachedExtensionVSIXs`; same under `~/.config/Cursor`, `VSCodium`, `~/.vscode-oss`;
  `~/.config/{Slack,Discord,Element}/Cache*`.
- **Action:** delete matched cache dirs only, never `User/`, `extensions/`, `globalStorage/`.
- **Guard:** app running. **Age:** 5-min hot skip, rechecked at execution.
  **Sudo:** no. **Config:** `enabled`.
- **Tests:** settings survive (`User/settings.json` seeded); guard behavior.

## 8. `tool-caches`: Dev tool caches, `+` safe
- **Targets & actions:**
  | Tool | Path | Action |
  |---|---|---|
  | npm | `~/.npm/_cacache` | delete |
  | pnpm | `~/.local/share/pnpm/store` | argv `pnpm store prune` if pnpm present, else delete `v3/files` only |
  | yarn | `~/.cache/yarn` | delete |
  | pip | `~/.cache/pip` | delete |
  | uv | `~/.cache/uv` | delete (archive + built-wheels; NOT `~/.local/share/uv/python`) |
  | cargo | `~/.cargo/registry/cache`, `~/.cargo/registry/.package-cache` | delete; **never** `registry/src`? → src IS regenerable but re-extract costly: **cache only** (src kept, documented) |
  | rustup | `~/.rustup/downloads`, `~/.rustup/tmp` | delete |
  | go | `$(go env GOMODCACHE)/cache/download` | delete `cache/download` only |
  | gem | `~/.cache/gem` | delete |
  | composer | `~/.cache/composer` | delete |
  | deno | `~/.cache/deno` | delete |
  | pipx | `~/.cache/pipx` | delete |
- **Action semantics:** all present tool targets are summed under one rule.
- **Guard:** none (caches are safe while tools idle; concurrent build worst case =
  re-download). **Age:** 5-min hot skip, rechecked at execution. **Sudo:** no.
- **Config:** `[rules.tool-caches] disable_tools = ["cargo"]`.
- **Tests:** per-tool fixture presence/absence; cargo `src/` and `bin/` survive;
  go `cache/download` only.

## 9. `app-caches`: Misc app caches, `+` safe
- **Targets:** `~/.cache/electron`, `~/.cache/mesa_shader_cache`,
  `~/.cache/fontconfig`, `~/.cache/libvirt`, `~/.cache/gdk-pixbuf`,
  `~/.cache/ibus`, `~/.cache/dconf`, `~/.cache/glib-2.0`,
  `~/.cache/{obsidian,signal,telegram-desktop}/Cache*`,
  `~/.cache/QtWebEngine` variants.
- **Action:** delete matched. fontconfig/mesa/gdk-pixbuf regenerate on next launch
  (UI note: "regenerated automatically").
- **Age:** 5-min hot skip, rechecked at execution. **Guard:** matched app running → guarded (obsidian/signal/telegram).
- **Sudo:** no. **Config:** `enabled`, `extra_paths = []` (app-specific additions).
- **Tests:** fixture matching; guarded ones respect process inject.

## 10. `log-rotate`: Rotated logs, `+` safe
- **Targets:** `/var/log/*.gz`, `/var/log/*.[0-9]`, `/var/log/*.1`,
  `/var/log/*-202[0-9]*.gz`, `/var/log/journal/*/*.journal~`;
  `~/.local/state/**/log/*.{gz,[0-9],[0-9][0-9]}`; `~/.cache/thunderbird/*/Mail/*.log` (if present).
- **Action:** delete matching files only (never the live `journal/` files, never
  current `syslog`/`Xorg.0.log`).
- **Age:** rotated suffix implies age; still skip < 1 day and recheck at execution.
- **Guard:** none. **Sudo:** no. Unwritable `/var/log` directories are skipped
  in the unprivileged pass instead of failing with permission-denied errors.
- **Config:** `enabled`. **Tests:** live log survives, `.gz`/`.1` removed.

## 11. `xdg-state-junk`: Crash dumps, `+` safe
- **Targets:** `~/.cache/*/Crashpad/{Reports,crashpad_metrics}*`,
  `~/.config/*/crashes`, `~/.local/share/*/Crashpad`.
- **Action:** delete matched crash directories/files. User coredumps named
  `core.*` under `~/.local/state/libuuid/coredump` appear in a separate
  caution-tier sub-row (`xdg-state-coredumps`), default unchecked, and can be
  selected independently after a P2 confirmation. Coredumps younger than one
  day are kept.
- **Guard:** none. **Sudo:** no. **Config:** `enabled`.
- **Tests:** crash dirs cleared; coredump sub-row default-off; unrelated config survives.

---

# Tier `!`: caution rules

## 12. `pacman-cache`: Pacman package cache, `!` caution · `sudo`
- **Targets:** `/var/cache/pacman/pkg/*.pkg.tar.*` (+ `.sig` siblings).
- **Action:** `paccache -rk{N}` with N = `keep_versions` (default **2**; `full`
  preset uses **0** unless `[rules.pacman-cache].keep_versions` set). Fallback if
  `paccache` missing (pacman-contrib not installed): NotApplicable with reason
  `"paccache missing; install pacman-contrib"` (never ad-hoc `rm` of the cache dir).
- **Age:** version-based, not time-based. **Guard:** none.
- **Sudo:** yes. System pass (readable scan unprivileged: `du` the dir).
- **Config:** `[rules.pacman-cache] keep_versions = 2`.
- **Preview:** `6.7 GiB · 310 packages · keeping newest 2 versions (≈ 140 kept)`;
  kept count computed from `pacman -Q` pairs where cheap, else estimated + marked ≈.
- **Non-Arch:** absent.
- **Tests:** argv (`-rk2`); keep_versions override; missing paccache detect;
  scan works without root.

## 13. `journal-system`: System journald, `!` caution · `sudo`
- **Targets:** `/var/log/journal` (+ `/run/log/journal` fallback).
- **Action:** `journalctl --vacuum-size=<max>` (default `100M`).
- **Guard:** journalctl present. **Sudo:** yes (system pass; scan = `journalctl --disk-usage` unprivileged when permitted, else estimate via `du` if readable).
- **Config:** `[rules.journal-system] max_size = "100M"`.
- **Preview:** `1.9 GiB → 100 MiB (vacuum)`.
- **Tests:** argv; config parse of human sizes (K/M/G/T, KiB base).

## 14. `aur-builds`: AUR build artifacts, `!` caution
- **Targets:** `~/.cache/paru/clone/*/{src,pkg,pkg.tar.*}`, `~/.cache/yay/*/{src,pkg,pkg.tar.*}`,
  `~/.cache/paru/clone/*/*.log`, plus `~/.cache/.temp` makepkg temp.
- **Kept:** the git checkouts themselves (`<repo>/.git` tree and working files
  *outside* `src/` `pkg/`): rebuild + diff safety. Also kept: `~/.cache/paru/aur.json`.
- **Action:** per-repo deletion of `src/` + `pkg/` + built `*.pkg.tar.*` leftovers.
- **Age:** ≥ 1 day (don't nuke a build in progress). **Guard:** `makepkg`/`git`
  process running in a given repo → that repo skipped.
- **Sudo:** no. **Config:** `enabled`, `keep_days`.
- **Preview:** `12 repos · 8.9 GiB (src 7.1 · pkg 1.6 · logs 0.2) · git checkouts kept`.
- **Tests:** `.git` survives; `src`/`pkg` removed; in-progress build (fresh mtime) kept.

## 15. `orphans`: Orphaned packages, `!` caution · `sudo`
- **Detection:** `pacman -Qtdq` empty → Ready with 0 (shows `0 orphans`, disabled
  selection) or NotApplicable (choose: **Ready-0**, so the row explains "none found").
- **Action:** `pacman -Rns -- <all pkgs>` in ONE invocation (batched; config
  `confirm_batch` paginates the *display* only; Up/Down browses pages and one
  `y` confirms the complete list without changing the execution batch).
- **Guard:** none. **Sudo:** yes (system pass). **Extra safety:** `--print` mode in
  preview shows the full list + total installed size; confirm copy warns
  "removing orphans also removes their unused deps".
- **Config:** `[rules.orphans] confirm_batch = 200` (must be positive),
  `exclude = ["pkg1","pkg2"]`.
- **Non-Arch:** absent (apt: *not* auto-mapped to `autoremove` in v0.1; see
  distro matrix note).
- **Tests:** argv batch; exclude list honored; empty-orphans display state.

## 16. `flatpak-unused`: Unused Flatpak runtimes, `!` caution
- **Detection:** `flatpak` binary + any installation (`flatpak remotes`).
- **Preview:** `flatpak uninstall --unused --dry-run` output parsed → list runtimes
  + size (`flatpak list --runtime --columns=application,size` when available).
- **Action:** `flatpak uninstall --unused -y`.
- **Guard:** flatpak absent / no installations → NotApplicable.
- **Sudo:** no (user installation); system-wide installation present → needs_sudo=true for that half (split pass: user half user-pass, system half system-pass).
- **Tests:** argv; no-flatpak detect; split-pass selection logic.

## 17. `docker`: Docker reclaim, `!` caution · `sudo`*
- **Detection:** `docker` binary AND daemon reachable (`docker info` ≤ 2 s timeout).
- **Preview (list-first, mandatory):** `docker system df --format json` →
  "dangling 42 images · 18.2 GiB reclaimable; build cache 6.1 GiB". Sub-rows:
  `[x] dangling images` (checkable; checked by default when the rule is selected),
  `[ ] build cache` (unchecked by default), `[ ] stopped containers` (unchecked by
  default, lists names), `[ ] unused volumes` (unchecked by default **and** requires
  typing `volumes` at confirm; volumes = data).
- **Action:** `docker image prune -f` / `docker builder prune -f` /
  `docker container prune -f` / `docker volume prune -f` (gated); one argv per checked sub-row.
- **Guard:** daemon unreachable → Guarded {"daemon not running"}.
- **Sudo:** needs_sudo only if socket permission requires (detect via `docker info`
  failure + group membership probe; typically no).
- **Tests:** sub-row defaults; volume gate requires typed word; unreachable daemon guard;
  JSON parse of `system df`.

## 18. `podman`: Podman reclaim, `!` caution
- **Detection:** `podman` present. **Preview:** `podman system df --format json`.
- **Action:** `podman image prune -f` (+ build cache sub-row, unchecked by default);
  **never** `podman system prune --all` (would kill stopped containers by default;
  stopped-containers sub-row unchecked by default, lists names).
- **Guard:** none. **Sudo:** no (rootless); rootful storage detected → system pass.
- **Tests:** argv choices; rootless/rootful pass split.

## 19. `dev-artifacts`: Stale build artifacts, `!` caution *(the big one)*
- **Targets:** directories named in `paths`
  (`node_modules`, `target`, `.venv`, `__pycache__`, `.pytest_cache`, `.gradle`,
  `.cache/pypoetry`, `dist`? → **excluded** (may hold release builds), `build`? →
  **excluded** (too ambiguous), `elm-stuff`, `.n2`, `.bundle`) discovered in a
  **single mount-bounded walk of `$HOME`** honoring `scan.exclude_paths`.
- **Age:** directory's **recursive max mtime older than `min_age_days` (30)**,
  computed during the same walk (per-dir newest-descendant tracking, no second pass).
- **Protections:** never enters `.git/` subtrees; never descends into a second
  mount; **self-excludes `~/Projects/sweep`** (via `Ctx::exe_dir` + config);
  skips dotdirs at depth 1 except `.cache`-adjacent? → no: applies at any depth but
  skips anything under `~/`, depth-1 dirs unless named match (e.g. `~/code/target`? →
  depth irrelevant, age gate is the protection).
- **Action:** delete matched directories (whole subtree). Preview lists **top-20 by
  size** with project path + age ("`~/Projects/foo/target` · 12.4 GiB · 47d").
- **Guard:** none (age is the guard). **Sudo:** no.
- **Config:** `[rules.dev-artifacts] min_age_days = 30`, `paths = [...]`,
  `[scan] exclude_paths = [...]`.
- **Performance:** shares walker with scan; progress bar mandatory (budget ≤ 30 s SSD).
- **Tests:** fresh vs stale dirs; `.git` boundary; exclude_paths; self-exclusion;
  age = newest descendant (seed nested file mtime).

## 20. `steam-shader`: Steam shader cache, `!` caution
- **Targets:** `~/.steam/steam/appshadercache`, `~/.local/share/Steam/appshadercache`,
  `~/.local/share/Steam/shadercache/**`, `~/.steam/steam/steamapps/shadercache`.
- **Action:** delete. **Warning note:** "shaders recompile → stutter on next launch".
- **Guard:** `steam` process running → guarded. **Age:** none. **Sudo:** no.
- **Tests:** glob coverage; guard.

## 21. `snapshots-report`: btrfs/snapper report, `~` report-only
- **Detection:** root fstype == btrfs **and** (`snapper` present or `/etc/snapper/configs/*`).
- **Output (always shown in scan when applicable, never selectable):**
  "btrfs · 3 configs · 48 snapshots · ~120 GiB (size via `snapper list -s`; if
  unavailable: count-only + hint)". In `sweep clean` it renders as an info row with
  suggested manual commands. `clean()` → unreachable (`report_only=true`).
- **Sudo:** no (snapper list may run unprivileged; size hint mentions sudo).
- **Tests:** btrfs detect paths; report-only never enters Plan (assert).

---

# Tier `#`: destructive rules (`full` preset only)

All five: unlocked only under `--preset full` (or `p` → full in checklist), red
rows with `lock`, each independently gated by typed `PURGE` after a summary screen.
`--yes` does NOT bypass (D7); only `--i-know-what-im-doing` does.

## 22. `downloads`: Entire `~/Downloads`, `#` destructive
- **Targets:** everything under `~/Downloads` (recursive), top-level entries moved
  through the same protected checks (sockets impossible but symlinks: unlinked, not followed).
- **Preview (mandatory in gate screen):** total bytes, **file count**, **newest
  file age** ("newest: 2 hours ago"), oldest, top-5 sample names, and with
  `--keep-days N`: "37 files newer than N days will be preserved".
- **Action:** delete tree (or move top-level entries older than keep_days). After
  run: report survivors count when age rescue active.
- **Guard:** none (the PURGE gate IS the guard). **Sudo:** no.
- **Config:** `[rules.downloads] keep_days = 0`, `enabled` (can disable entirely).
- **Edge cases:** `~/Downloads` absent → NotApplicable; is a symlink → refuse
  (Guarded {"symlink; refusing"}); equals XDG `DOWNLOAD` dir other than default →
  still handled (resolve via `xdg-user-dirs`), path shown in preview.
- **Tests:** keep-days survivors exact; symlinked Downloads refused; gate required
  even with `--yes`; `--i-know-what-im-doing` documented bypass works.

## 23. `cache-deep`: Full `~/.cache` wipe, `#` destructive
- **Targets:** all of `~/.cache` (whitelist ignored).
- **Preview:** per-subdir count table (top 10) + grand total.
- **Action:** delete entries inside `~/.cache` (dir itself recreated).
- **Guard:** running-app guards still apply to browser/editor cache subdirs (a
  running Firefox's `cache2` is skipped even here; documented).
- **Sudo:** no. **Config:** `enabled`.
- **Tests:** whitelist ignored here but honored in `user-cache`; running-guard holds;
  fresh (<5 min) entries still skipped? → **decision: NOT skipped in cache-deep**
  (destructive = destructive, gate covers it); test asserts.

## 24. `tmp-full`: Full `/tmp` + `/var/tmp`, `#` destructive
- **Targets:** all entries incl. recent files.
- **Keeps (non-negotiable):** the shared PROTECTED list + open-fd files.
- **Action:** walker delete. **Age:** none. **Sudo:** no (root-owned leftovers
  reported as skipped with count; visible honesty).
- **Tests:** protected/open-fd survivors under full mode; root-owned skip reporting.

## 25. `pkgcache-zero`: Pacman cache → zero, `#` destructive · `sudo`
- **Action:** `paccache -rk0` (fallback `pacman -Scc --noconfirm` when paccache absent).
- **Gate extras:** warning line "updates after this re-download packages".
- **Sudo:** yes. **Config:** none (its semantics are zero).
- **Tests:** argv variants; warning text snapshot.

## 26. `purge-logs`: All logs, `#` destructive · `sudo`
- **Targets:** `/var/log/*` contents (truncate live logs, delete archives), journal
  vacuum to `0`.
- **Action:** truncate files in place (inode kept: services keep writing) rather
  than unlink where the file is a live log; delete rotated archives.
- **Sudo:** yes. **Gate extras:** shows current total + biggest 3 files.
- **Tests:** truncate-not-unlink semantics (inode stability), archive deletion.

# Planned additions: family cache rules (M5)

> These are **real rule ids**, not aliases, implemented in `rules/pkg.rs` during
> M5. Until then they are absent from `rules list` and the summary table. They
> replace the old “substitute on the `pacman-cache` slot” idea: ids stay honest,
> appear only on their family, and `rules list` / JSON never show a fake
> `pacman-cache` on Debian. Registry order: after `flatpak-unused`, before
> `docker`. At M5, add rows 27–29 to the summary table and update the count.

## 27. `apt-cache-clean`: APT package cache, `!` caution · `sudo`
- **Family:** Debian only (`ID_LIKE` resolves to Debian). Absent on Arch/Fedora/openSUSE.
- **Targets:** `/var/cache/apt/archives`.
- **Action:** two argv entries in one composite: `apt clean` (remove cached
  `.deb` files) then `apt autoclean` (remove obsolete `.deb` files). Never
  `autoremove`; orphan package removal is out of scope for v0.1.
- **Guard:** `apt` binary present; otherwise `NotApplicable { "apt missing" }`.
- **Sudo:** yes (single system pass). **Preview:** `≈` size because `apt` decides
  the real reclaimable count.
- **Tests:** argv pair; family gating; missing-command reason; sizes marked `≈`.

## 28. `dnf-cache-clean`: DNF package cache, `!` caution · `sudo`
- **Family:** Fedora only. Absent elsewhere.
- **Targets:** the DNF cache tree.
- **Action:** `dnf clean all` in one argv entry.
- **Guard:** `dnf` binary present; otherwise `NotApplicable { "dnf missing" }`.
- **Sudo:** yes (system pass). **Preview:** `≈` until execution.
- **Tests:** argv; family gating; missing-command reason.

## 29. `zypper-cache-clean`: Zypper package cache, `!` caution · `sudo`
- **Family:** openSUSE only. Absent elsewhere.
- **Targets:** the Zypper package cache.
- **Action:** `zypper clean --all` in one argv entry.
- **Guard:** `zypper` binary present; otherwise `NotApplicable { "zypper missing" }`.
- **Sudo:** yes (system pass). **Preview:** `≈` until execution.
- **Tests:** argv; family gating; missing-command reason.

---

# Cross-cutting behavior

## Distro matrix
| Family | Active rules | Missing (with reason surfaced by `doctor`) |
|---|---|---|
| **Arch** | 1–26 (27–29 hidden: wrong family) | – |
| Debian | 1–11, 13 (journal), 16 if docker, 17, 19, 20, 21(btrfs), **27** | 12,14,15,25 (pacman), 28–29 |
| Fedora | same as Debian with **28** instead of 27 | 12,14,15,25 (pacman), 27,29 |
| openSUSE | same with **29** instead of 27 | 12,14,15,25 (pacman), 27–28 |
| Other | 1–11 (+16/17/18/19/20 when tools present), 21 | pkg-manager rules |

Rules 27–29 (`apt-cache-clean`, `dnf-cache-clean`, `zypper-cache-clean`) are
**real, family-scoped ids**, not aliases of `pacman-cache`. They appear only on
their family, carry `!` caution semantics, and are implemented in `rules/pkg.rs`.
This keeps ids honest (no fake pacman on Debian) and lets `rules list` / JSON
name the actual command family. A missing command on the matching family is a
`NotApplicable` reason naming it (e.g. `"dnf missing"`), so `doctor` can explain
the absence.

## Rule lifecycle states (as shown by `rules list`)
`hidden` (detect NotApplicable) · `ready` · `guarded(reason)` · `checked-by-preset`
· `sudo` · `report-only` · `disabled-by-config`.

## Scan/preview honesty rules
1. Sizes shown are *reclaimable now* after age gates are applied.
2. When an external command decides the real number (paccache, docker df), the row
   shows `≈` until execution.
3. Every skipped item at execution appears in the summary with a reason; no silent skips.
4. Double-count prevention: overlapping roots (`~/.cache` vs thumbnails/browser/
   electron) are subtracted at aggregation; the JSON has a `net_of` field listing
   overlaps excluded for each rule.

## Test coverage requirement (per rule)
detect (present/absent/edge) · scan exactness (bytes+files on fixture) · age gate
boundaries (N-1, N, N+1 days) · clean survivors list · guard behavior where
declared · argv snapshot where external command · config key parsing where
declared. **No rule ships without its tests (M3/M4 acceptance gates).**

---

## Implementation map (M3–M7)

Where each rule is built, what its scan returns, and which pass runs its action.
Every action is a `CleanAction` (see `ARCHITECTURE.md` §19.1); `Sudo(...)` means
it runs in the single system pass, everything else in the user pass.

| Rule | Source | Scan | Action | Pass | Tests |
|---|---|---|---|---|---|
| `pacman-cache` | `rules/pkg.rs` | `du` cache root unprivileged | `Sudo(Command(paccache -rk<N> --cachedir ROOT))` | system | argv, keep override, missing paccache |
| `journal-system` | `rules/pkg.rs` | `journalctl --disk-usage` or `du` | `Sudo(Command(journalctl --vacuum-size=<max>))` | system | argv, human-size parse |
| `aur-builds` | `rules/pkg.rs` | per-repo `src`/`pkg`/logs walk | `DeletePaths(candidates)` | user | `.git` kept, in-progress kept |
| `orphans` | `rules/pkg.rs` | `pacman -Qtdq` + `--print` sizes | `Sudo(Command(pacman -Rns --noconfirm <pkgs>))` | system | argv order == preview list, exclude |
| `flatpak-unused` | `rules/pkg.rs` | `flatpak uninstall --dry-run` parse | `Composite([Command(user), Sudo(Command(system))])` | both | split halves, no-unused half omitted |
| `docker` | `rules/containers.rs` | `docker system df --format json` | `Composite([...prune...])`, volume step gated | user (+system if root) | volume gate, sub-row defaults |
| `podman` | `rules/containers.rs` | `podman info --format json` + df | `Composite` split rootless/rootful | both | rootless has no sudo half |
| `dev-artifacts` | `rules/dev.rs` | single home walk, recursive-newest | `DeletePaths(candidates)` | user | 30d boundary, `.git`, self-exclusion |
| `steam-shader` | `rules/steam.rs` | Steam shader paths | `DeletePaths(existing)` | user | detect absent, existing filter |
| `snapshots-report` | `rules/snapshots.rs` | `system::snapper` | `None` (report-only) | — | never in a plan |
| `downloads` | `rules/downloads.rs` | XDG Downloads walk, keep-days | `DeletePaths(candidates)` | user | keep-days survivors, symlink guard |
| `cache-deep` | `rules/cache_deep.rs` | `~/.cache` children, no whitelist | `DeletePaths(top-level)` | user | whitelist ignored, guards hold |
| `tmp-full` | `rules/tmp_full.rs` | `/tmp` + `/var/tmp`, no age gate | `DeletePaths(candidates)` | user | protected + open-fd survive |
| `pkgcache-zero` | `rules/pkgcache_zero.rs` | `paccache --dryrun -rk0` | `Sudo(Command(paccache -rk0))` or `pacman -Scc` fallback | system | argv variants, warning |
| `purge-logs` | `rules/purge_logs.rs` | `/var/log` partition | `Sudo(Composite([TruncatePaths(live), DeletePaths(archives), Command(journalctl --vacuum-size=0)]))` | system | truncate-not-unlink (inode) |
| `apt-cache-clean` | `rules/pkg.rs` | cache size `≈` | `Sudo(Command(apt clean)) + Sudo(Command(apt autoclean))` | system | argv pair, Debian-only |
| `dnf-cache-clean` | `rules/pkg.rs` | cache size `≈` | `Sudo(Command(dnf clean all))` | system | argv, Fedora-only |
| `zypper-cache-clean` | `rules/pkg.rs` | cache size `≈` | `Sudo(Command(zypper clean --all))` | system | argv, openSUSE-only |

### Scan honesty requirements used by the map

- Size is *reclaimable now* after age gates; an external command that decides the
  number shows `≈` until execution.
- `action` is built during scan so `--dry-run` prints the exact argv; tests
  snapshot the same value execution consumes.
- `snapshots-report` and every report-only rule always carry `action: None` and
  are filtered from plan construction.
- A rule whose action is a command must expose a pure argv constructor
  (`pacman_cache_command`, `docker_action`, …) so tests never spawn sudo.

### Per-rule test matrix (mandatory)

For every rule in the map:

1. detect: present / absent / command missing / disabled-in-config;
2. scan: exact bytes and file count on a fixture;
3. age gate (where applicable): N-1, N, N+1 days;
4. clean: survivor list (what must remain);
5. guard: the declared guard fires with the exact reason copy;
6. argv: `insta` snapshot for every external command;
7. config: every key that alters the rule.

The M3/M4 acceptance gates are not met until this matrix exists and is green.
