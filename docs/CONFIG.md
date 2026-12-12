# sweep: Configuration Reference (`~/.config/sweep/config.toml`)

> Generated companion to `docs/ARCHITECTURE.md` §9–§10 (spec of record).
> Precedence: **CLI flags > env vars > config file > built-in defaults.**

## 9. Config (`~/.config/sweep/config.toml`): full key reference

Precedence: **CLI flags > env > config file > built-in defaults.**

```toml
[general]
preset = "regular"                # default preset: safe|regular|full
keep_days = 1                     # global age gate (tmp-style rules); 0 = off
trash_instead_of_delete = false   # == --trash
color = "auto"                    # auto|always|never
unicode = "auto"                  # auto|always|never
history_keep_runs = 100           # prune history.jsonl beyond this
scan_slow_after_ms = 2000         # UI hint threshold

[scan]
exclude_paths = ["~/code", "~/vm"]   # never descended by home-scoped scans
follow_mounts = false                # cross mount points only when true

[presets.regular]
include = []                      # extra rule ids pre-checked
exclude = ["docker"]              # rule ids never pre-checked by regular

# per-rule sections: keys validated against the rule's schema; unknown key = error
[rules.tmp]
enabled = true

[rules.pacman-cache]
keep_versions = 2                 # 0..=N; full preset uses 0 unless overridden

[rules.journal-user]  / [rules.journal-system]
max_size = "100M"                 # human size parser: K/M/G/T (KiB base)

[rules.user-cache]
keep = ["wl-clipboard"]           # whitelist: entries never removed by user-cache

[rules.dev-artifacts]
min_age_days = 30
paths = ["node_modules", "target", ".venv", "__pycache__", ".pytest_cache", ".gradle"]

[rules.downloads]
keep_days = 0                     # rescue: skip files newer than N days (0 = none)

[rules.orphans]
confirm_batch = 200               # if more than N orphans, paginate list at confirm

[[custom]]                        # user-defined rules, see ARCHITECTURE §10
id = "iso-archive"
title = "Old ISO images"
paths = ["~/Archives/isos"]
glob = "*.iso"
older_than_days = 90
tier = "caution"                  # safe|caution|destructive
sudo = false
```

**Validation:** unknown top-level keys are ignored (not fail), forward compatible;
unknown `[rules.<id>]` sections and unknown keys within known rule sections are
errors with a suggestion when a close match exists; `[custom]` is validated
strictly (id regex `^[a-z0-9-]{3,40}$`, tier enum, ≥1 path, glob compiles,
`older_than_days` required ≥ 0, duplicate/built-in IDs and reserved prefixes
`tmp-`, `pacman-` rejected, unknown custom keys refused). Roots must be `~/…`
or an allowed system cache/log path; protected user-data directories, traversal,
and symlink roots are refused. `sudo=true` is limited to absolute `/var/cache`
or `/var/log` roots.
`[rules.orphans].confirm_batch` must be a positive integer when set.
`[presets.safe]`, `[presets.regular]`, and `[presets.full]` accept `include`
and `exclude` arrays containing registered rule ids; unknown presets, keys, or
rule ids are errors with a close-match suggestion when available. Exclusions
win if an id appears in both lists. Includes can preselect rules of any tier
when that row is selectable; they do not unlock disabled, report-only, or
destructive-locked rows and do not bypass any confirmation gate. In particular,
caution rules still require P1/P2 and destructive rules retain the typed PURGE
gate (unless the explicit `--i-know-what-im-doing` bypass is used). An included
guarded row requires interactive P6 confirmation; scripted mode rejects it
instead of bypassing that gate.

## 10. Custom rules semantics

`CustomRule` implements `Rule`: `detect` = all paths exist (else NotApplicable with
path name) → `scan` = walk each path applying glob at each level + age filter →
`clean` = delete matched files (age-gated, symlinks unlinked only). Tier honored
(including destructive → PURGE gate applies). `sudo=true` custom rules allowed but
root path validation requires absolute expanded path outside `/etc,/usr,/boot`.

---

## 11. Implementation notes (M6)

### 11.1 Custom rule pipeline

- `CustomRuleConfig` lives in `src/config.rs`:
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
  `Config` gains `pub custom: Vec<CustomRuleConfig>`.
- `registry_with_custom(&[CustomRuleConfig])` and
  `scan_registry_with_custom(...)` build the live registry; `registry()` /
  `scan_registry()` remain thin wrappers over the built-ins only.
- `CustomRule` is defined in `src/rules/custom.rs`. Its `id()` returns
  `&'static str`, so the configured id is interned once with `Box::leak` (one
  allocation per custom rule per process, bounded by config size). This is
  deliberate; a test asserts two rules keep stable ids. Replace with `Arc<str>`
  if the pipeline ever changes.
- Validation happens at config load, not at execution:
  - id regex `^[a-z0-9-]{3,40}$`, reserved prefixes `tmp-` / `pacman-` rejected;
  - tier ∈ {safe, caution, destructive};
  - ≥ 1 path, every path expands under `ctx.home` or an allowed system root;
  - glob compiles (`glob` crate semantics, no shell);
  - `older_than_days` required, ≥ 0;
  - `sudo=true` requires an absolute root outside `/etc`, `/usr`, `/boot`, and
    the user-data directories;
  - unknown keys are errors.
- Scan walks each path, applies the glob at each level, applies the age gate,
  and sets `DeletePaths(candidates)` (or `Sudo(DeletePaths(...))`).
  `detect` = all paths exist, else `NotApplicable` naming the first missing one.

### 11.2 Config commands

| Command | Behaviour |
|---|---|
| `sweep config init` | write the annotated template with mode `0600`; refuse existing file unless `--force` |
| `sweep config path` | print the resolved path (`SWEEP_CONFIG` wins, else XDG config) |
| `sweep config edit` | split `$EDITOR` on whitespace into argv (no shell) and exec; if unset, print the path |

The template is `assets/config.toml`: every rule/config section with defaults
and a commented custom-rule example. `sweep config init` writes it mode `0600`
and refuses symlink targets; `--force` only replaces a regular file. A test
feeds it through `Config::load_from` so it cannot drift.

### 11.3 Precedence matrix (must be tested)

| Setting | Flag | Env | Config | Default |
|---|---|---|---|---|
| preset | `--preset` | `SWEEP_PRESET` | `[general] preset` | `regular` |
| keep-days | `--keep-days` | `SWEEP_KEEP_DAYS` | `[general] keep_days` | `1` |
| trash | `--trash` | `SWEEP_TRASH` | `[general] trash_instead_of_delete` | `false` |
| color | `--no-color` | `NO_COLOR` / `FORCE_COLOR` | `[general] color` | auto |
| unicode | `--no-unicode` | `SWEEP_NO_UNICODE` | `[general] unicode` | auto |

Flags win over env, env over config, config over defaults. Invalid env values
are `CtxError::Flags` (exit 1). Env-var tests serialize with `ENV_LOCK`.

### 11.4 `[scan].exclude_paths`

Honored by every home-scoped walker (`WalkOptions.exclude`). Paths are
canonicalised under `ctx.home`; protected roots are rejected at validation time.
Excluded paths are never descended and never counted.

### 11.5 Unknown-section suggestions

An unknown `[rules.<id>]` section is an error with a Levenshtein suggestion when
a close registered id exists:
`error: config: unknown rule section [rules.pacman]; did you mean [rules.pacman-cache]?`
exit 1. Same machinery as the unknown-rule CLI suggestion.
