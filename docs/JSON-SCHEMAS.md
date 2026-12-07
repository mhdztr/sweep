# sweep: JSON Schemas (v1)

> Spec of record: `docs/ARCHITECTURE.md` §11 (state/history) + §12 (schemas).

## 11. State & data files

| Path (XDG) | File | Format | Retention |
|---|---|---|---|
| state | `~/.local/state/sweep/history.jsonl` | JSONL per run | `history_keep_runs` |
| state | `~/.local/state/sweep/logs/<run_id>.log` | plain text audit log | last 30 logs pruned |
| state | `~/.local/state/sweep/sweep.lock` | flock | n/a |
| state/tmp | `system-pass-<run_id>.json` | plan for sudo re-exec | deleted after pass |
| config | `~/.config/sweep/config.toml` | toml | user-owned |
| cache | *(none in v0.1: no persistent size cache; sizes always fresh)* | — | — |
| trash | `~/.local/share/Trash/{files,info}` | XDG trash | user-managed |

**History record**: one JSON object per line in `history.jsonl`, appended after
every clean run (schema v1):

```jsonc
{"v":1,"ts":"2026-10-19T14:03:11Z","preset":"regular","mode":"interactive",
 "items":[{"id":"tmp","freed":1288490188,"removed":4100,
           "skipped":["browser-cache:firefox running"]}],
 "freed_total":60123456789,"duration_ms":9211,"dry_run":false,"trash":false}
```

**Audit log line schema** (see SAFETY §9), every executed command and top-level
path-tree removal, with run_id correlation.


## 12. JSON outputs & versioning

`report.rs` owns all serializable structs. Top-level always contains
`"version": <u32>` (starts at 1) + `"kind": "scan"|"clean"|"top"|"history"`.

- **scan:** `host{distro,family,pkgman,fstype,hostname}`, `rules[{id,title,tier,
  applied,reason,needs_sudo,bytes,files,dirs,newest_age_secs,samples?}]`,
  `totals{reclaimable_bytes,regular_bytes,scan_ms}`, `config{preset,keep_days}`.
- **clean:** same `rules` (only selected), plus `run{freed_bytes,removed,
  skipped[{id,reason}],errors[{id,message}],duration_ms,dry_run,trash,
  sudo_pass{declined,failed,items}}`.
- **top:** `roots[], mode: dirs|files, entries[{path,bytes,files?,depth}]`.
- **history:** array of history records (see state table).
- `samples` and `host.hostname` omitted unless `-v`.
- **Versioning policy:** additive fields don't bump; removals/renames do; documented
  in `docs/JSON-SCHEMAS.md` with a changelog table per version.

---

## 13. Implementation schemas (M4–M7)

`report.rs` owns `ScanReport`, `CleanReport`, `TopReport`, `HistoryReport`.
All documents are one object on stdout; with `--json`, human output and progress
go to stderr only.

### 13.1 `kind: "clean"`

```jsonc
{
  "version": 1,
  "kind": "clean",
  "run": {
    "freed_bytes": 14280000000,
    "removed": 4123,
    "duration_ms": 9211,
    "dry_run": false,
    "trash": false,
    "items": [
      {"id":"tmp","freed":1288490188,"removed":4100,
       "skipped":["open fd","protected"]}
    ],
    "skipped": [{"id":"browser-cache","reason":"firefox running"}],
    "errors":  [{"id":"purge-logs","message":"permission denied"}],
    "sudo_pass": {"declined":false,"failed":false,"items":[]}
  }
}
```

- Only selected rules appear in `run.items`.
- `skipped`/`errors` aggregate at run level; per-item `skipped` stays short.
- `sudo_pass.declined` / `.failed` mirror the outcome; `.items` carries the
  child's per-rule reports.
- Allowed only in the scripted flow (`--yes`/`--only`/`--preset`); interactive
  + `--json` keeps the CLI-UX §5 refusal.

### 13.2 `kind: "top"`

```jsonc
{
  "version": 1,
  "kind": "top",
  "roots": ["/home/u"],
  "mode": "dirs",
  "entries": [
    {"path":"/home/u/Projects/legacy-game/target","bytes":159123456789,"files":41233,"depth":3}
  ],
  "scan_ms": 6200
}
```

`files` is present in dirs mode when counted; `depth` is present in dirs mode.

### 13.3 `kind: "history"`

```jsonc
{
  "version": 1,
  "kind": "history",
  "runs": [
    {"v":1,"ts":"2026-10-19T14:03:11Z","preset":"regular","mode":"interactive",
     "items":[{"id":"tmp","freed":1288490188,"removed":4100,"skipped":[]}],
     "freed_total":60123456789,"duration_ms":9211,"dry_run":false,"trash":false}
  ]
}
```

`runs` is newest-first and already truncated to `--last`. Malformed JSONL lines
are skipped with a stderr warning and never emitted.

### 13.4 Determinism and snapshots

- Field order is fixed by the struct definition; tests snapshot the full
  document against a deterministic fixture.
- No timestamps or host data are added in tests (inject a fixed `run_id`/`ts`).
- `samples` and `host.hostname` are omitted unless `-v`, matching §12.

### 13.5 Version changelog

| Version | Change |
|---|---|
| 1 | scan (M1); clean/top/history added in M4/M6 without bumping (additive kinds) |

A removal or rename of any existing field bumps `version` to 2 and is recorded
here.

