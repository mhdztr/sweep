//! Scan pipeline: walker, rule orchestration, aggregation. Spec: plan §2.8.

pub mod fsinfo;
pub mod top;
pub mod walker;

pub use walker::ScanError;

use crate::ctx::Ctx;
use crate::rules::Tier;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, SystemTime};
use walker::{SkipKind, WalkOptions, WalkStats};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScanInfo {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    /// now − newest counted entry.
    pub newest_age: Option<Duration>,
    /// ≤ 20.
    pub samples: Vec<PathBuf>,
    /// Counted file and symlink paths captured only for clean planning.
    pub candidates: Vec<PathBuf>,
    /// e.g. "1 newer than keep-days kept" | "(excl. thumbnails)", human
    /// table only (parenthesization happens in the renderer).
    pub note: Option<String>,
}

impl ScanInfo {
    /// Sum bytes/files/dirs, max newest (min age), concat samples capped at
    /// 20, prefer Some(note).
    pub fn merge(&mut self, other: ScanInfo) {
        self.bytes += other.bytes;
        self.files += other.files;
        self.dirs += other.dirs;
        self.newest_age = match (self.newest_age, other.newest_age) {
            (Some(a), Some(b)) => Some(a.min(b)), // younger = smaller age
            (Some(a), None) => Some(a),
            (None, b) => b,
        };
        for s in other.samples {
            if self.samples.len() < 20 {
                self.samples.push(s);
            }
        }
        self.candidates.extend(other.candidates);
        if self.note.is_none() {
            self.note = other.note;
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RuleScan {
    pub info: ScanInfo,
    pub skipped: BTreeMap<SkipKind, u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanEvent {
    RuleDone {
        id: &'static str,
        done: usize,
        total: usize,
    },
    Walk {
        dirs: u64,
        bytes: u64,
    },
}

/// Key for per-run unpruned walk memoization: `(root, root_mtime, capture_candidates)`.
pub type WalkCacheKey = (PathBuf, Option<SystemTime>, bool);

/// Bounded per-run cache for unpruned, ungated directory walks.
pub type WalkCache = Arc<Mutex<HashMap<WalkCacheKey, WalkStats>>>;

/// Shared services handed to every rule, lives for the duration of `run()`.
pub struct ScanService {
    pub cancel: Arc<AtomicBool>,
    pub events: Option<mpsc::Sender<ScanEvent>>,
    /// num_threads = available_parallelism(), min 1.
    pub pool: Arc<rayon::ThreadPool>,
    /// Captured ONCE per run (consistent age cutoffs).
    pub now: SystemTime,
    /// Capture eligible file paths for a clean plan; ordinary scans keep only
    /// bounded preview samples.
    pub capture_candidates: bool,
    pub exclude_paths: Vec<PathBuf>,
    pub follow_mounts: bool,
    /// Per-run memoization for unpruned, ungated directory walks (bounded).
    pub walk_cache: WalkCache,
}

impl ScanService {
    /// Walk `root`, memoizing unpruned and ungated walks within this scan run.
    pub fn walk_cached(
        &self,
        root: &std::path::Path,
        opts: &WalkOptions,
    ) -> Result<WalkStats, ScanError> {
        const MAX_CACHED_ROOTS: usize = 256;

        if opts.prune.is_some() || opts.gate.is_some() || opts.root_dev.is_some() {
            return walker::walk(root, opts);
        }
        let mtime = std::fs::symlink_metadata(root)
            .ok()
            .and_then(|meta| meta.modified().ok());
        let key = (root.to_path_buf(), mtime, opts.capture_candidates);
        if let Some(cached) = self
            .walk_cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&key).cloned())
        {
            return Ok(cached);
        }
        let stats = walker::walk(root, opts)?;
        if let Ok(mut cache) = self.walk_cache.lock()
            && cache.len() < MAX_CACHED_ROOTS
        {
            cache.insert(key, stats.clone());
        }
        Ok(stats)
    }
}

#[derive(Debug)]
pub struct RuleResult {
    pub id: &'static str,
    pub title: &'static str,
    /// Table label (D-5), differs from JSON `title`.
    pub category: &'static str,
    pub tier: Tier,
    /// detect()==Ready AND scan succeeded.
    pub applied: bool,
    /// detect reason OR root-level scan error text.
    pub reason: Option<String>,
    pub needs_sudo: bool,
    /// display_path(home, primary root).
    pub location: String,
    /// zeros when !applied.
    pub info: ScanInfo,
    /// ["thumbnails"] for user-cache after subtraction.
    pub net_of: Vec<&'static str>,
    /// for -v output only.
    pub skipped: BTreeMap<SkipKind, u64>,
    pub report_only: bool,
    pub action: Option<crate::rules::CleanAction>,
    pub guarded: Option<String>,
}

pub struct Totals {
    pub reclaimable_bytes: u64,
    pub regular_bytes: u64,
    pub scan_ms: u64,
}

pub struct ScanOutput {
    pub results: Vec<RuleResult>,
    pub totals: Totals,
}

fn clean_action_for(ctx: &Ctx, id: &str, info: &ScanInfo) -> Option<crate::rules::CleanAction> {
    use crate::rules::{CleanAction, CommandGate, CommandSpec};

    match id {
        "pacman-cache" => {
            let keep = ctx.config.rules.pacman_cache.keep_versions.unwrap_or(
                if ctx.effective_preset() == crate::cli::Preset::Full {
                    0
                } else {
                    2
                },
            );
            let root = ctx.var_cache_root.join("pacman/pkg");
            Some(CleanAction::Sudo(Box::new(CleanAction::Command(
                crate::rules::pkg::pacman_cache_command(keep, &root),
            ))))
        }
        "journal-system" => {
            let max_size = ctx
                .config
                .rules
                .journal_system
                .max_size
                .as_deref()
                .unwrap_or("100M");
            Some(CleanAction::Sudo(Box::new(CleanAction::Command(
                crate::rules::pkg::journal_system_command(
                    max_size,
                    &crate::rules::pkg::journal_system_paths(ctx),
                ),
            ))))
        }
        "aur-builds" | "dev-artifacts" | "steam-shader" => {
            Some(CleanAction::DeletePaths(info.candidates.clone()))
        }
        "orphans" => {
            let packages: Vec<String> = info
                .note
                .as_deref()
                .and_then(|note| note.split_once(" · ").map(|(_, names)| names))
                .map(|names| {
                    names
                        .split(',')
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            Some(crate::rules::pkg::orphan_command(packages))
        }
        "apt-cache-clean" => Some(CleanAction::Sudo(Box::new(CleanAction::Composite(vec![
            CleanAction::Command(CommandSpec {
                program: "apt".into(),
                args: vec!["clean".into()],
                sudo: true,
                measure: vec![],
                gate: CommandGate::None,
            }),
            CleanAction::Command(CommandSpec {
                program: "apt".into(),
                args: vec!["autoclean".into()],
                sudo: true,
                measure: vec![],
                gate: CommandGate::None,
            }),
        ])))),
        "dnf-cache-clean" => Some(CleanAction::Sudo(Box::new(CleanAction::Command(
            CommandSpec {
                program: "dnf".into(),
                args: vec!["clean".into(), "all".into()],
                sudo: true,
                measure: vec![],
                gate: CommandGate::None,
            },
        )))),
        "zypper-cache-clean" => Some(CleanAction::Sudo(Box::new(CleanAction::Command(
            CommandSpec {
                program: "zypper".into(),
                args: vec!["clean".into(), "--all".into()],
                sudo: true,
                measure: vec![],
                gate: CommandGate::None,
            },
        )))),
        "flatpak-unused" => {
            let runtimes: Vec<String> = info
                .note
                .as_deref()
                .and_then(|note| note.split_once(" · ").map(|(_, names)| names))
                .map(|names| {
                    names
                        .split(',')
                        .map(str::trim)
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            Some(crate::rules::pkg::flatpak_unused_action(&runtimes))
        }
        "docker" => Some(crate::rules::containers::docker_action(false)),
        "podman" => Some(crate::rules::containers::podman_action(true)),
        "downloads" | "cache-deep" | "tmp-full" => {
            Some(CleanAction::DeletePaths(info.candidates.clone()))
        }
        "pkgcache-zero" => {
            let root = ctx.var_cache_root.join("pacman/pkg");
            let spec = if crate::rules::command_exists("paccache") {
                crate::rules::CommandSpec {
                    program: "paccache".into(),
                    args: vec![
                        "-rk0".into(),
                        "--cachedir".into(),
                        root.as_os_str().to_owned(),
                    ],
                    sudo: true,
                    measure: vec![root.clone()],
                    gate: crate::rules::CommandGate::None,
                }
            } else {
                crate::rules::CommandSpec {
                    program: "pacman".into(),
                    args: vec!["-Scc".into(), "--noconfirm".into()],
                    sudo: true,
                    measure: vec![root],
                    gate: crate::rules::CommandGate::None,
                }
            };
            Some(CleanAction::Sudo(Box::new(CleanAction::Command(spec))))
        }
        "purge-logs" => {
            let live = info.samples.clone();
            let archives = info.candidates.clone();
            let journal = crate::rules::CommandSpec {
                program: "journalctl".into(),
                args: vec!["--vacuum-size=0".into()],
                sudo: true,
                measure: vec![
                    ctx.var_log_root.join("journal"),
                    ctx.run_root.join("log/journal"),
                ],
                gate: crate::rules::CommandGate::None,
            };
            Some(CleanAction::Sudo(Box::new(CleanAction::Composite(vec![
                CleanAction::TruncatePaths(live),
                CleanAction::DeletePaths(archives),
                CleanAction::Command(journal),
            ]))))
        }
        "snapshots-report" => None,
        other => ctx
            .config
            .custom
            .iter()
            .find(|rule| rule.id == other)
            .map(|custom| {
                let paths = CleanAction::DeletePaths(info.candidates.clone());
                if custom.sudo {
                    CleanAction::Sudo(Box::new(paths))
                } else {
                    paths
                }
            }),
    }
}

/// Run the full scan: detect → parallel rule walks (scoped threads outside
/// the shared pool) → registry-ordered assembly → totals.
pub fn run(
    ctx: &Ctx,
    cancel: Arc<AtomicBool>,
    events: Option<mpsc::Sender<ScanEvent>>,
) -> ScanOutput {
    run_with_candidates(ctx, cancel, events, false)
}

/// Run the full scan with optional candidate capture for `clean` planning.
pub fn run_with_candidates(
    ctx: &Ctx,
    cancel: Arc<AtomicBool>,
    events: Option<mpsc::Sender<ScanEvent>>,
    capture_candidates: bool,
) -> ScanOutput {
    let started = SystemTime::now();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
        )
        .thread_name(|i| format!("sweep-scan-{i}"))
        .build()
        .unwrap_or_else(|_| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .expect("rayon single-thread fallback pool")
        });
    let exclude_paths = if !ctx.scan_excludes.is_empty() {
        ctx.scan_excludes.clone()
    } else if !ctx.config.scan.exclude_paths.is_empty() {
        crate::config::resolve_scan_excludes(&ctx.home, &ctx.config.scan.exclude_paths)
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let svc = ScanService {
        cancel,
        events,
        pool: Arc::new(pool),
        now: SystemTime::now(),
        capture_candidates,
        exclude_paths,
        follow_mounts: ctx.config.scan.follow_mounts,
        walk_cache: Default::default(),
    };

    let registry = crate::rules::scan_registry_with_custom(&ctx.config.custom);
    let total_rules = registry.len();

    // Detect phase (main thread, sequential, trivial cost).
    let mut ready: Vec<Option<Box<dyn crate::rules::Rule>>> = Vec::with_capacity(total_rules);
    let mut results: Vec<Option<RuleResult>> = Vec::with_capacity(total_rules);
    for rule in registry {
        match rule.detect(ctx) {
            crate::rules::Detect::Ready => {
                ready.push(Some(rule));
                results.push(None);
            }
            crate::rules::Detect::Guarded { reason } => {
                results.push(Some(RuleResult {
                    id: rule.id(),
                    title: rule.title(),
                    category: rule.category(),
                    tier: rule.tier(),
                    applied: false,
                    reason: None,
                    needs_sudo: rule.needs_sudo(),
                    location: rule.location(ctx),
                    info: ScanInfo::default(),
                    net_of: Vec::new(),
                    skipped: BTreeMap::new(),
                    report_only: rule.report_only(),
                    action: None,
                    guarded: Some(reason),
                }));
                ready.push(None);
            }
            crate::rules::Detect::NotApplicable { reason } => {
                results.push(Some(RuleResult {
                    id: rule.id(),
                    title: rule.title(),
                    category: rule.category(),
                    tier: rule.tier(),
                    applied: false,
                    reason: Some(reason),
                    needs_sudo: rule.needs_sudo(),
                    location: rule.location(ctx),
                    info: ScanInfo::default(),
                    net_of: Vec::new(),
                    skipped: BTreeMap::new(),
                    report_only: rule.report_only(),
                    action: None,
                    guarded: None,
                }));
                ready.push(None);
            }
        }
    }

    // `RuleDone` total = rules that will actually RUN. NotApplicable rules
    // never emit RuleDone, so the registry length would pin the spinner at
    // e.g. `3/4 rules` until it clears (critic finding); the spinner takes
    // its length from this field, not from its spawn-time registry guess.
    let ready_total = ready.iter().filter(|r| r.is_some()).count();

    // Scan phase: one scoped thread per Ready rule (consumers never block
    // pool workers, no jwalk busy-deadlock). Results collected indexed by
    // registry position: parallel completion, deterministic output order.
    let done_counter = Arc::new(AtomicU64::new(0));
    let scans: Vec<Option<Result<RuleScan, String>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = ready
            .iter()
            .zip(results.iter())
            .map(|(rule_slot, _result_slot)| {
                let rule = rule_slot.as_ref()?;
                // Ready rules have a `None` results slot until assembly
                // fills it, take the id from the rule itself.
                let id = rule.id();
                let svc = &svc;
                let done_counter = &done_counter;
                Some(scope.spawn(move || {
                    let r = rule.scan(ctx, svc).map_err(|e| e.to_string());
                    let done = done_counter.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Some(tx) = &svc.events {
                        let _ = tx.send(ScanEvent::RuleDone {
                            id,
                            done: done as usize,
                            total: ready_total,
                        });
                    }
                    r
                }))
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.map(|handle| {
                    handle
                        .join()
                        .unwrap_or_else(|_| Err("rule panicked".to_string()))
                })
            })
            .collect()
    });

    // Assemble in registry order (parallel completion, deterministic output
    // order). `newest_age` is already an age (rules compute now − newest
    // with the shared svc.now clock).
    let mut results: Vec<RuleResult> = results
        .into_iter()
        .zip(ready.iter())
        .zip(scans.iter())
        .map(|((slot, rule_slot), scan)| {
            if let Some(done) = slot {
                return done; // NotApplicable, already assembled
            }
            let rule = rule_slot.as_ref().expect("Ready slot present");
            let (applied, reason, info, skipped) = match scan {
                Some(Ok(rs)) => (true, None, rs.info.clone(), rs.skipped.clone()),
                Some(Err(e)) => (
                    false,
                    Some(format!("{e} (rule degraded)")),
                    ScanInfo::default(),
                    BTreeMap::new(),
                ),
                None => (
                    false,
                    Some("rule slot missing".to_string()),
                    ScanInfo::default(),
                    BTreeMap::new(),
                ),
            };
            let action = clean_action_for(ctx, rule.id(), &info);
            RuleResult {
                id: rule.id(),
                title: rule.title(),
                category: rule.category(),
                tier: rule.tier(),
                applied,
                reason,
                needs_sudo: rule.needs_sudo(),
                location: rule.location(ctx),
                info,
                net_of: Vec::new(),
                skipped,
                report_only: rule.report_only(),
                action,
                guarded: None,
            }
        })
        .collect();

    // Rule-specific notes + overlap subtraction (registry order known).
    // tmp: kept-newer note.
    if let Some(tmp) = results.iter_mut().find(|r| r.id == "tmp") {
        let kept_newer = tmp.skipped.get(&SkipKind::KeptNewer).copied().unwrap_or(0);
        if kept_newer > 0 && ctx.keep_days() > 0 {
            tmp.info.note = Some(format!("{kept_newer} newer than keep-days kept"));
        }
    }
    let mut net_of = Vec::new();
    for (id, path) in crate::rules::cache::overlap_paths(ctx) {
        let applied = results.iter().any(|r| r.id == id && r.applied);
        let exists = std::fs::symlink_metadata(path).is_ok();
        if applied && exists && !net_of.contains(&id) {
            net_of.push(id);
        }
    }
    if let Some(user_cache) = results.iter_mut().find(|r| r.id == "user-cache") {
        user_cache.net_of = net_of.clone();
        if !net_of.is_empty() {
            user_cache.net_of = net_of;
            let labels = user_cache
                .net_of
                .iter()
                .map(|id| {
                    if *id == "thumbnails" {
                        "thumbnails"
                    } else {
                        id
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            user_cache.info.note = Some(format!("(excl. {labels})"));
        }
    }

    // Totals: reclaimable = Σ applied non-destructive bytes (destructive rules
    // are supersets of safe/caution rules and locked outside `full`);
    // regular reflects the configured regular-preset defaults.
    let reclaimable_bytes: u64 = results
        .iter()
        .filter(|r| r.applied && r.tier != Tier::Destructive)
        .map(|r| r.info.bytes)
        .sum();
    let regular_preset = ctx.config.presets.for_preset(crate::cli::Preset::Regular);
    let regular_bytes: u64 = results
        .iter()
        .filter(|r| selected_by_preset(r.id, r.tier, r.applied, r.report_only, regular_preset))
        .map(|r| r.info.bytes)
        .sum();
    let scan_ms = started.elapsed().map(|d| d.as_millis() as u64).unwrap_or(0);

    ScanOutput {
        results,
        totals: Totals {
            reclaimable_bytes,
            regular_bytes,
            scan_ms,
        },
    }
}

fn selected_by_preset(
    id: &str,
    tier: Tier,
    applied: bool,
    report_only: bool,
    config: &crate::config::PresetRuleConfig,
) -> bool {
    if !applied || report_only || tier == Tier::Destructive {
        return false;
    }
    if config.exclude.iter().any(|excluded| excluded == id) {
        return false;
    }
    config.include.iter().any(|included| included == id) || tier == Tier::Safe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_preset_total_respects_config_and_gates() {
        let config = crate::config::PresetRuleConfig {
            include: vec!["caution".into(), "safe".into()],
            exclude: vec!["safe".into()],
        };
        assert!(selected_by_preset(
            "caution",
            Tier::Caution,
            true,
            false,
            &config
        ));
        assert!(!selected_by_preset(
            "safe",
            Tier::Safe,
            true,
            false,
            &config
        ));
        assert!(!selected_by_preset(
            "disabled",
            Tier::Safe,
            false,
            false,
            &config
        ));
        assert!(!selected_by_preset(
            "report",
            Tier::Safe,
            true,
            true,
            &config
        ));
        assert!(!selected_by_preset(
            "destructive",
            Tier::Destructive,
            true,
            false,
            &crate::config::PresetRuleConfig {
                include: vec!["destructive".into()],
                exclude: Vec::new(),
            }
        ));
    }

    #[test]
    fn walk_cached_memoizes_unpruned_walks_and_bypasses_pruned_or_gated() {
        let dir = tempfile::tempdir().expect("dir");
        std::fs::write(dir.path().join("a.bin"), b"hello").expect("write");

        let pool = Arc::new(
            rayon::ThreadPoolBuilder::new()
                .num_threads(1)
                .build()
                .expect("pool"),
        );
        let svc = ScanService {
            cancel: Arc::new(AtomicBool::new(false)),
            events: None,
            pool: pool.clone(),
            now: SystemTime::now(),
            capture_candidates: false,
            exclude_paths: Vec::new(),
            follow_mounts: false,
            walk_cache: Default::default(),
        };

        let unpruned = WalkOptions::new(pool.clone());
        let first = svc.walk_cached(dir.path(), &unpruned).expect("first walk");
        assert_eq!(first.bytes, 5);
        assert_eq!(svc.walk_cache.lock().expect("cache").len(), 1);

        let second = svc.walk_cached(dir.path(), &unpruned).expect("second walk");
        assert_eq!(second.bytes, 5);
        assert_eq!(svc.walk_cache.lock().expect("cache").len(), 1);

        // Pruned walk must bypass the unpruned cache entry and never store into it.
        let mut pruned = WalkOptions::new(pool);
        pruned.prune = Some(Arc::new(|_, info| {
            if info.is_dir() {
                walker::Prune::Keep
            } else {
                walker::Prune::Drop(SkipKind::Protected)
            }
        }));
        let third = svc.walk_cached(dir.path(), &pruned).expect("pruned walk");
        assert_eq!(third.bytes, 0);
        assert_eq!(svc.walk_cache.lock().expect("cache").len(), 1);
    }
}
