# sweep: Safety Model (the *guarantees*)

Mantra: **no deletion happens without the user having seen the size, the count,
and the tier of what's about to go, and every destructive path is abortable.**

This document is normative: if code contradicts it, code is wrong.

---

## 1. Threat model: what we defend against

| # | Scenario | Defense |
|---|---|---|
| T1 | **User error**: fat-finger selects Downloads | tier defaults (destructive off), summary P1 with default=cancel, typed PURGE per category, newest-age display |
| T2 | **Script misuse**: `--yes` in a cron job wiping everything | `--yes` never bypasses destructive (D7); only explicit `--i-know-what-im-doing`; timer unit ships report-only |
| T3 | **Symlink race** in shared `/tmp` (entry swapped between scan & delete) | never follow symlinks anywhere; fd-relative unlink where feasible; protected/`S_ISSOCK` re-check at execution time |
| T4 | **Wrong scope**: walker descends into a mount (external HDD, bind mount, NFS) with different content | mount-bounded walks (device id check at every subtree) |
| T5 | **Stale/tampered sudo plan**: a crafted plan file escalates deletions | plan JSON carries schema version + HMAC-ish checksum (sha256 of canonical plan + uid + run_id written by parent; child re-verifies), child re-runs `detect()` per rule, child re-validates gate acks; plan file in `state/tmp` with 0600, deleted after |
| T6 | **Silent partial failure**: half-cleaning reported as success | continue-on-error + exit 3 + summary always lists errors/skips |
| T7 | **Config tricks**: user custom rule points at `/etc` or `~` root | custom rule validation: expanded path must be ≠ home/root, not under `/etc,/usr,/boot,/var/lib`; destructive custom still needs PURGE gate |
| T8 | **Two sweeps at once** corrupting state or racing deletes | `flock` single-instance lock for **mutating runs only** (`state/sweep.lock`); second mutating instance exits 1 with pid info |
| T9 | **Low disk / read-only state** mid-run | log/history write failures degrade to warnings (never abort clean); trash mode pre-checks free space |
| T10 | **Running-app corruption** (browser/editor/docker in use) | process guards at detect + execution; docker list-first; volume sub-gate typed word |
| T11 | **Destructive-with-`--yes` confusion in CI** | tested behavior: exits 2 with actionable message; `--json` requires non-interactive flow |

Non-goals of the threat model: multi-user adversarial hosts (sweep assumes the
invoking user owns their data), compromised root (sudo already implies trust),
kernel/filesystem bugs.

---

## 2. Gating matrix (normative)

| Tier | Visible when | Default selection | Confirmations | Bypass |
|---|---|---|---|---|
| `+` safe | always (if detect=ready) | **checked** in `safe`+`regular`; preset include/exclude may override | **P1** shared summary (default N) | `--yes` |
| `!` caution | always | **unchecked** by default; a preset include may select | **P1** + **P2** per rule (list-first where data-bearing) | `--yes` |
| `#` destructive | only under `full` (unless explicit `--i-know-what-im-doing`) | **locked** outside full; **unlocked-but-unchecked** under full unless included | **P1** + **P3 typed PURGE per category** | only `--i-know-what-im-doing` |
| `~` report-only | when applicable | n/a | never selectable | n/a |
| guarded rows | always | **unchecked** by default; a preset include may select | P6 remains required | n/a |

**Phase invariants:**
1. `scan` phase performs zero mutations (CI-verified: snapshot test asserts no
   filesystem deltas after `sweep scan` in sandbox).
2. `--dry-run` stops before `Execute`; prints samples (≤20/rule) + argv list.
3. Enter/`y`/`Y` semantics: P1 and P2 accept only literal `y`/`Y` (Enter = no).
   P3 accepts only exact `PURGE`.
4. Any prompt: `Esc`/`Ctrl-C` → abort message `aborted, nothing was deleted` → exit 2.
5. Execution re-validates each target against the allowed-prefix list
   (independent second check, not trusting the plan alone).
6. M2 `clean` executes the 11 safe rules, plus a caution-tier coredump row that
   is unchecked by default. It builds plans from full eligible scan candidates,
   never display samples; execution independently re-checks prefixes,
   never-touch roots, symlinks, special files, process guards, and open `/tmp`
   files, plus temp/cache/log age gates. Dry-run takes no lock and writes no
   state. A real run holds the mutating lock through execution and history/log
   writes. `--trash` stages supported files/symlinks and does not report them as
   freed space. An accepted empty selection exits 0 with
   `nothing selected, exiting`; interactive abort still exits 2 with
   `aborted, nothing was deleted`.
7. `[presets.<name>].include` and `exclude` alter only selection defaults;
   exclusions win, and no configured default bypasses P1/P2/P3, P6, or the
   destructive lock. `--yes` still never bypasses destructive gates.

## 3. Never-touch list (hardcoded; not configurable away)

- **Home & user data:** `$HOME` itself; `~/Documents`, `~/Pictures`, `~/Videos`,
  `~/Music`, `~/Projects`, `~/Desktop`, **no rule may root here** (only
  `~/Downloads` destructively, `~/.cache*` and `~/.config/<app>/Cache*` scoped
  otherwise). Custom rules targeting these roots are rejected at config validation.
- **System:** `/etc`, `/usr`, `/boot`, `/var/lib/pacman`, `/var/lib/container*`
  (docker *volumes* data), service units, package databases.
- **Inside `/tmp`:** `systemd-private-*`, `snap.mount*`, `X11-unix`, `.XIM-unix`,
  `.ICE-unix`, `.X*-lock`, sockets/FIFOs/device nodes.
- **Symlinks:** never followed (scan counts size 0 & doesn't descend; delete
  unlinks the link itself only when the link's parent rule applies).
- **The sweep repo itself** (`Ctx::exe_dir` walk-up to `.git`), excluded from
  `dev-artifacts` and custom `$HOME`-scoped rules.
- **`.git` directories**: `dev-artifacts` never enters them (project history).
- **Volumes (docker/podman)**: never in default selection; typed-word gate (P5).
- **btrfs snapshots**: report-only, D9, never deleted.
- **Live journald/log inodes** under `purge-logs`, truncated, not unlinked.

## 4. Age gates (normative defaults)

| Rule | Gate | Default | Override |
|---|---|---|---|
| `tmp` | keep newer than | 1 day | `--keep-days`, `[general].keep_days` |
| `tmp-full` | none (destructive) | – | – |
| `downloads` | rescue newer than | 0 (off) | `--keep-days`, `[rules.downloads].keep_days` |
| `dev-artifacts` | untouched older than | 30 days | `[rules.dev-artifacts].min_age_days` |
| `user-cache`/`browser-cache`/`editor-cache`/`tool-caches`/`app-caches` | hot-write skip | 5 min | – (not configurable v0.1) |
| `aur-builds` | keep newer than | 1 day | config |
| `xdg-state-junk` coredump row | keep newer than | 1 day | none (v0.1) |
| `log-rotate` | rotated + ≥1 day | 1 day | config |
| custom rules | `older_than_days` | **required** | per-rule |

Age basis = **mtime** (newest descendant for directories). Documented limitation:
`noatime` mounts make atime useless; "stale" means "not written to".

## 5. Running-process guards

| Guard scope | Match method | Held rules |
|---|---|---|
| Browsers | `/proc/[pid]/comm` ∈ {firefox, chromium, chrome, brave, edge, msedge} | `browser-cache` |
| Editors/apps | ∈ {code, cursor, codium, slack, discord, element, obsidian, signal, telegram-desktop} | `editor-cache`, `app-caches` (matched paths) |
| Steam | `steam`, `steamwebhelper` | `steam-shader` |
| Build in progress | `makepkg` running **and** cwd under a given AUR repo → per-repo skip | `aur-builds` |
| Open files in `/tmp` | `/proc/[pid]/fd` symlink targets | `tmp` |
| Docker daemon | `docker info` ≤2 s timeout | `docker` (Guarded) |

Guarded rows are pre-unchecked and shown. User override requires P6. Execution
rechecks app processes before each guarded rule's removal pass. `/tmp` open-file
paths are excluded at scan and checked again before the tmp removal pass. The
`/proc` root is injectable in tests.

## 6. Failure & interruption matrix

| Situation | Behavior | Exit |
|---|---|---|
| one rule's delete fails (EACCES/EBUSY) | collect error, continue other rules, summary + log detail | 3 |
| scan of one rule unreadable | rule shows `? error (reason)`, excluded from totals with note | 0 |
| Esc / Ctrl-C at any prompt | `aborted, nothing was deleted` | 2 |
| Ctrl-C during execution | finish current rule, mark rest `skipped (aborted)`, print partial summary | 2 |
| sudo declined | system items `skipped (sudo declined)`; user pass result stands | 0 (or 3 if a selected rule errored) |
| sudo pass command fails | errors reported per item | 3 |
| config invalid | refuse before any scan | 1 |
| lock held | refuse with owner pid | 1 |
| history/log write fails | warning, run result still printed | as applicable |
| wrong PURGE text | abort that category; per P3: **entire run aborts** (all-or-nothing at gate stage) | 2 |

## 7. Sudo system-pass protocol (D8, step by step)

```
parent (user pass complete):
  1. plan_selected_sudo = [items…] with per-item {id, action, purge_ack?}
  2. write plan JSON to state/tmp/system-pass-<run_id>.json (mode 0600):
       { v:1, run_id, uid, created_unix,
         items:[{id, action, purge_ack: bool}], digest: sha256(canonical body) }
  3. prompt P4 (once) → if declined: mark skipped, done (exit 0)
  4. exec elevation once, argv only, no shell, no inherited env beyond PATH:
     sudo -- <current_exe> internal-system-pass <path>     (pkexec fallback)
child (internal pass):
  5. open the path; refuse non-regular files, mode != 0600, or foreign uid;
     check v, ≤ 64 items, 300 s TTL, and the digest
  6. for each item: re-run detect() → must be Ready; re-verify gate acks exist
     for destructive ids; re-validate allowed prefixes (same check as user pass),
     reject `..` and symlink ancestors
  7. execute sequentially; emit single JSON result on stdout:
       { ok:[{id,freed,removed}], skipped:[…], errors:[{id,message}] }
  8. parent merges child JSON into RunReport (never trusts free text/other streams)
```
Fail-safe: any step 5/6 failure → child refuses, parent reports
`system pass refused: <reason>` (exit 3), user pass results unaffected. Missing
`sudo`/`pkexec` degrades to `skipped (sudo unavailable)` and exit 0. The parent
deletes the plan file in a guard even when the child fails.

## 8. Audit log & history (what gets recorded)

**Action log** `state/logs/<run_id>.log` (text, human-first):
```
[2026-10-19T14:03:11Z] run start id=01J… preset=regular dry_run=false trash=false keep_days=1
[2026-10-19T14:03:15Z] gate ok: P1=confirm P2=[pacman-cache] P3=[downloads:purge]
[2026-10-19T14:03:15Z] rule tmp: deleted 4100 entries, 1288490188 B (kept 37 newer-than-gate, 2 open-fd, 4 protected)
[2026-10-19T14:03:16Z] cmd  argv=["paccache","-rk2"] → rc=0
[2026-10-19T14:03:19Z] rule docker: skipped (daemon not running)
[2026-10-19T14:03:19Z] run end: freed=14280000000 B errors=0 exit=0
```
Rules: never log file *contents*; sample paths ≤10/rule in `-v` only;
log pruned to last 30 files.

**History record** (`history.jsonl`, see ARCHITECTURE §7): append-only; one JSON
object per run: ts, preset, mode, items[{id,freed,removed,skipped[]}], freed_total,
duration_ms, dry_run. Pruned to `history_keep_runs` (100).

## 9. Undo / trash semantics

- `--trash` implements XDG: move to `Trash/files/<unique-name>` + write
  `Trash/info/<unique-name>.trashinfo` (deletionDate, path). Staged items are
  not counted as freed space. Existing trash contents and user-journal vacuum
  cannot be staged. For cross-filesystem regular files, staging requires enough
  destination space for the copy plus a 5% + 512 MiB reserve; unsupported or
  failed moves leave the source in place and are reported.
- Hard deletes have **no undo**: honesty copy in P1: "deletions are permanent".
- Mitigations: dry-run first, gates, logs with samples, age gates, `--keep-days`.

## 10. Concurrency & environment hardening

- Single-instance `flock` for every **mutating** run (clean start through history
  write); read-only commands never take or create the lock.
- Plans/logs written via temp + rename; state dir 0700.
- External commands: argv arrays only (never `sh -c`), `Command::env_clear`-ish
  minimal env for sudo pass, PATH resolved once at startup and recorded.
- No network syscalls in any path (policy; enforced by code review checklist).
- Scan after mount changes: device ids re-checked at execution (T4 defense in depth).

## 11. PR safety checklist (must pass review)

- [ ] New/changed rule has: tier justification, protected/age/guard behavior, tests
      for detect/scan/clean/gate (per RULES-CATALOG §test coverage requirement)
- [ ] No new deletion path outside `exec/del.rs` primitives
- [ ] No `$HOME` string literal, uses `Ctx::home`
- [ ] No `sh -c`, no new network, no `unwrap()` outside tests
- [ ] Destructive changes ship WITH their gate in the same change (D-safety rule)
- [ ] Docs updated: `docs/RULES-CATALOG.md` + `docs/CLI-UX.md` copy catalog
- [ ] Golden snapshots re-recorded deliberately (not blindly accepted)
- [ ] Exit-code behavior for new failure paths defined in CLI-UX §6

## 12. Safety verification strategy (tests)

| Layer | What | Where |
|---|---|---|
| Sandbox guard | harness refuses real `$HOME` (`SWEEP_TEST_GUARD`) | tests/harness |
| Mutation assertion | `scan` + `dry-run` runs leave sandbox byte-identical (mtime+content manifest) | gate_tests |
| Gate flow | wrong PURGE → 2; `--yes` blocked on destructive with message; `--i-know-what-im-doing` proceeds | gate_tests |
| Protected entries | sockets/systemd-private/X11/open-fd survive `tmp` AND `tmp-full` | rules/tmp |
| Mount bound | fake device boundary stops walk (bind-mount simulated via chroot-ish fixture or dev-id stub) | walker_tests |
| Prefix re-check | plan targeting outside allowed prefixes refused at execute | exec_tests |
| Sudo plan | tampered digest → child refuses; schema mismatch → refuses (run child without sudo in tests) | sudo_tests |
| Guard processes | fake /proc seed (injectable procfs) → guarded detect + P6 | rules/browsers |
| Lock | second concurrent instance exits 1 | command_tests |
| Snapshot fidelity | docs table == `rules list` JSON == implementation | golden, CI |

---

## 13. Gate and system-pass implementation contract (M3–M7)

This section pins the *implementation* of the guarantees above so a future
change cannot quietly reorder a gate.

### 13.1 Single validation point

`Plan::validate` is the only place that decides whether a plan may mutate. It
runs before the user pass and before the system pass, and returns `GateError`
(exit 2) or `PlanError` (exit 1) without touching the filesystem. It enforces,
in order:

1. plan schema version;
2. every caution item has `caution_confirmed`;
3. every destructive item has `purge_typed`;
4. every action with `CommandGate::Volume` has `volume_confirmed`;
5. every `requires_sudo()` item is allowed by the M5 system-pass path;
6. `--yes` never sets `purge_typed` (set only by real P3 input or the explicit
   `--i-know-what-im-doing` bypass).

`execute()` must never re-derive a gate decision; it trusts `validate`.

### 13.2 Interactive gate order

```
P6/P2 per-row pre-flight (guards, caution lists)
  → P1 summary (default cancel)
  → P3 one per selected destructive category (exact word PURGE)
  → P5 volume word (exact word volumes, only if selected)
  → P4 sudo authorisation (once)
  → user pass
  → single system pass
```

Any abort at P1/P2/P3/P5/P6 returns **2** before a plan executes, and the
filesystem manifest is unchanged. Aborting a later P3 after an earlier P3 was
accepted is still all-or-nothing: no item runs. P4 decline is not an abort: it
marks each sudo item `skipped (sudo declined)` and exits 0.

### 13.3 Scripted destructive refusal

`--yes` never stands in for a typed word. In a scripted flow with a destructive
row selected and no `--i-know-what-im-doing`, print exactly:

```
--yes does not confirm destructive rules; re-run with --preset full --i-know-what-im-doing for scripting
```

and return 2. The bypass flag prints exactly one stderr banner:

```
warning: --i-know-what-im-doing unlocks destructive rules; the typed PURGE gate still applies
```

and then sets `purge_typed` for the selected destructive ids. It does not skip
P5 (volumes), P2 (caution lists), or the system-pass validation.

### 13.4 System-pass trust model

The parent must not pass argv, environment, or free text to the child. It passes
one path to a `0600` plan file. The child independently:

- refuses non-regular files, mode != `0600`, foreign uid;
- checks version, ≤ 64 items, 300 s TTL, and the SHA-256 digest over the
  canonical body;
- resolves every path against `system_paths_allowed(id)` and rejects `..` or a
  symlink ancestor;
- re-runs each rule's `detect()` and re-checks destructive acks;
- executes argv-only and prints exactly one JSON result to stdout.

The parent merges only that JSON; it never trusts stderr or other streams. Any
child refusal is exit 3 and leaves the successful user pass intact. Missing
`sudo`/`pkexec` degrades to `skipped (sudo unavailable)` with exit 0 per
CLI-UX §5.

### 13.5 Execution-time re-checks

Immediately before every unlink, `exec/del.rs` re-checks prefix, never-touch,
symlink ancestor, open fd (`/proc/*/fd`), and the age gate. A file that became
open after scanning is `skipped (open fd)`; a path that became a symlink is
`skipped (symlink)`. This is defence in depth; the scan-time check is not
trusted alone.

### 13.6 Report-only invariant

`snapshots-report` has `action: None`, is visible but not selectable
(`REPORT_ONLY_IDS`), and `build_plan_items` filters report-only results. It can
never reach `execute()`.

### 13.7 Never-touch enforcement

All rules (built-in and custom) root under `ctx.home` or an allowlisted system
path. Custom rules with `sudo=true` require an absolute expanded path outside
`/etc`, `/usr`, `/boot`, and the user-data directories. A protected root is a
validation error at config load, not a runtime surprise.
