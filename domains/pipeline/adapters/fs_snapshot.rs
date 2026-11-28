// lasagna-ignore: rule-dag-purity/no-io-in-loops (reason: tree-walking snapshot assembler does per-directory read_dir/stat by design; batched per-dir I/O is the loop, until: P4, approved_by: p3stab-agents-3-4)
// lasagna-ignore: ctx-bpe/token-budget (reason: snapshot assembler moved out of apps/cli per WO-3.3.1; split manifest scanning at P4, until: P4, approved_by: p3-snapshot-move)
//! Worktree snapshot assembly (WO-3.3.1): moved out of `apps/cli` so every
//! composition root (cli, mcp-server) shares one assembler + atomic cache
//! writer behind `SnapshotAssemblerPort`.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use gix::bstr::BStr;
use gix::status::index_worktree::iter::Item as StatusItem;
use kernel_ir::idl::config::{ResolvedGlobalConfig, UnitRootRule};
use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::workspace::{
    ContractId, ContractMode, ContractState, ControlFiles, DomainId, DomainManifest,
    DiscoveryMode, LayerKind, LayoutOverride, LayoutStyle, LockedPlugin, LockedPreset,
    ReachabilitySpec, TopologyLayout, UnitId, UnitState, WorkspaceSnapshot,
};
use plugin_abi::idl::abi_hash::{abi_side_of, contract_abi_hash, ContractAbiSide};
use plugin_abi::idl::hooks::glob_match;

use crate::ports::workspace_io::{SnapshotAssemblerPort, WorkspaceIoError};

const RESOLVER_CONFIG_FILES: [&str; 5] =
    ["Cargo.toml", "Cargo.lock", "tsconfig.json", "go.mod", "pyproject.toml"];

/// Strict YAML gate for control-plane files (rejects anchors/aliases and
/// duplicate keys; ARCH §5.1 Strict Control-Plane Parsing).
pub fn enforce_yaml_strict(raw: &str, origin: &str) -> Result<(), String> {
    enum Frame {
        Map { seen: Vec<String>, expecting_key: bool, is_value: bool },
        Seq { is_value: bool },
    }
    fn frame_is_value(frame: &Frame) -> bool {
        match frame {
            Frame::Map { is_value, .. } | Frame::Seq { is_value } => *is_value,
        }
    }
    let mut parser = saphyr_parser::Parser::new_from_str(raw);
    let mut stack: Vec<Frame> = Vec::new();
    while let Some(item) = parser.next() {
        let (event, span) = item
            .map_err(|err| format!("{origin}: yaml_strict parse error: {err}"))?;
        let line = span.start.line();
        let reject_anchor = |origin: &str| -> String {
            let text = raw.lines().nth(line.saturating_sub(1)).unwrap_or_default();
            format!(
                "{origin}: yaml_strict rejects anchor/alias syntax at line {line} ({text}:) — plain values only"
            )
        };
        match event {
            saphyr_parser::Event::Alias(_) => return Err(reject_anchor(origin)),
            saphyr_parser::Event::Scalar(value, _style, anchor, _tag) => {
                if anchor != 0 {
                    return Err(reject_anchor(origin));
                }
                if let Some(Frame::Map { seen, expecting_key, .. }) = stack.last_mut() {
                    if *expecting_key {
                        if seen.iter().any(|known| known == value.as_ref()) {
                            return Err(format!(
                                "{origin}: yaml_strict rejects duplicate key `{value}` at line {line}",
                            ));
                        }
                        seen.push(value.into_owned());
                        *expecting_key = false;
                    } else {
                        *expecting_key = true;
                    }
                }
            }
            saphyr_parser::Event::MappingStart(anchor, _tag) => {
                if anchor != 0 {
                    return Err(reject_anchor(origin));
                }
                let is_value = matches!(
                    stack.last(),
                    Some(Frame::Map { expecting_key: false, .. })
                );
                stack.push(Frame::Map { seen: Vec::new(), expecting_key: true, is_value });
            }
            saphyr_parser::Event::SequenceStart(anchor, _tag) => {
                if anchor != 0 {
                    return Err(reject_anchor(origin));
                }
                let is_value = matches!(
                    stack.last(),
                    Some(Frame::Map { expecting_key: false, .. })
                );
                stack.push(Frame::Seq { is_value });
            }
            saphyr_parser::Event::MappingEnd | saphyr_parser::Event::SequenceEnd => {
                let popped = stack.pop();
                if popped.as_ref().is_some_and(frame_is_value) {
                    if let Some(Frame::Map { expecting_key, .. }) = stack.last_mut() {
                        *expecting_key = true;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub fn layer_kind_of(name: &str) -> Option<LayerKind> {
    Some(match name {
        "flow" => LayerKind::Flow,
        "core" => LayerKind::Core,
        "ports" => LayerKind::Ports,
        "adapters" => LayerKind::Adapters,
        "assets" => LayerKind::Assets,
        "tests" => LayerKind::Tests,
        "idl" => LayerKind::Idl,
        "gen" => LayerKind::Gen,
        "routes" => LayerKind::Routes,
        "workers" => LayerKind::Workers,
        "wiring" => LayerKind::Wiring,
        "components" => LayerKind::Components,
        "hooks" => LayerKind::Hooks,
        "manifests" => LayerKind::Manifests,
        "charts" => LayerKind::Charts,
        _ => return None,
    })
}

fn topology_of(manifest: &DomainManifest) -> TopologyLayout {
    match &manifest.layout {
        Some(LayoutOverride::Uniform(LayoutStyle::Flat)) => TopologyLayout::Flat,
        Some(LayoutOverride::PerLayer(per)) => TopologyLayout::Hybrid(per.clone()),
        _ => TopologyLayout::Dir,
    }
}

/// Layer walk depth for one unit kind (P3 WO A1 task 2):
/// `topology.defaults.<kind>.max_depth` wins, falling back to
/// `cfg.topology.max_depth` — the old hardcoded `3` truncated units
/// (e.g. `apps/*` / `frontend/*` configured with `max_depth: 5`) and the
/// hardcoded `1` truncated nested contract files
/// (`contracts/<id>/idl/v1/*.rs`).
fn unit_max_depth(cfg: &ResolvedGlobalConfig, kind: Option<kernel_ir::idl::workspace::UnitKind>) -> usize {
    let kind_key = kind.map(|k| match k {
        kernel_ir::idl::workspace::UnitKind::Domain => "domain",
        kernel_ir::idl::workspace::UnitKind::Kernel => "kernel",
        kernel_ir::idl::workspace::UnitKind::Plugin => "plugin",
        kernel_ir::idl::workspace::UnitKind::Contract => "contract",
        kernel_ir::idl::workspace::UnitKind::App => "app",
        kernel_ir::idl::workspace::UnitKind::Frontend => "frontend",
        kernel_ir::idl::workspace::UnitKind::Platform => "platform",
        kernel_ir::idl::workspace::UnitKind::Package => "package",
        kernel_ir::idl::workspace::UnitKind::Infra => "infra",
    });
    kind_key
        .and_then(|key| cfg.topology.defaults.get(key))
        .and_then(|default| default.max_depth)
        .map(|depth| depth.max(0) as usize)
        .unwrap_or(cfg.topology.max_depth.max(0) as usize)
}

fn collect_unit_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>, max_depth: usize) {
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .git_ignore(false)
        .git_global(false)
        .git_exclude(false)
        .ignore(false)
        .parents(false)
        .follow_links(false)
        .max_depth(Some(max_depth))
        .sort_by_file_path(|a, b| a.cmp(b))
        .build();
    for entry in walker.flatten() {
        if entry.file_type().is_some_and(|kind| kind.is_file()) {
            let rel = entry.path().strip_prefix(root).unwrap_or(entry.path());
            out.push(rel.to_path_buf());
        }
    }
}

pub fn unit_root_rules(cfg: &ResolvedGlobalConfig) -> BTreeMap<String, UnitRootRule> {
    let mut roots: BTreeMap<String, UnitRootRule> = BTreeMap::new();
    let manifest_required = UnitRootRule { kind: None, from_manifest: true };
    for name in &cfg.topology.units.core {
        roots.insert(name.clone(), manifest_required.clone());
    }
    if let Some(ext) = &cfg.topology.units.extensions {
        if !ext.is_empty() {
            roots.insert(ext.clone(), manifest_required.clone());
        }
    }
    for (glob, rule) in &cfg.topology.units.unit_roots {
        let Some(root) = glob.strip_suffix("/*") else { continue };
        roots.insert(root.to_string(), rule.clone());
    }
    roots
}

fn synthesized_manifest(
    name: &str,
    kind: Option<kernel_ir::idl::workspace::UnitKind>,
    initial_phase: &PhaseId,
) -> DomainManifest {
    let unit_kind = kind;
    DomainManifest {
        id: DomainId(name.to_string()),
        kind: unit_kind,
        language: String::from("rust"),
        contract_mode: if unit_kind == Some(kernel_ir::idl::workspace::UnitKind::Contract) {
            ContractMode::Owned
        } else {
            ContractMode::Consumer
        },
        implements: None,
        reachability: ReachabilitySpec { discovery: DiscoveryMode::Static, entrypoint: None },
        allowed_layers: None,
        layout: None,
        phase: initial_phase.clone(),
        published_anchor: None,
        token_budget: None,
        layer_caps: None,
        owns: Vec::new(),
        owns_tables: Vec::new(),
        reads_tables: Vec::new(),
        owns_cache_prefixes: Vec::new(),
        owns_events: Vec::new(),
        subscribes_events: Vec::new(),
        owns_routes: Vec::new(),
        owns_env: Vec::new(),
        depends_on: Vec::new(),
        quarantined_fakes: BTreeMap::new(),
        phase_anchors: BTreeMap::new(),
    }
}

fn read_unit_manifest(
    unit_dir: &Path,
    rule: &UnitRootRule,
    initial_phase: &PhaseId,
) -> Result<DomainManifest, String> {
    if unit_dir.join("manifest.yaml").is_file() {
        let path = unit_dir.join("manifest.yaml");
        let raw = fs::read_to_string(&path)
            .map_err(|err| format!("missing manifest.yaml in {} ({err})", unit_dir.display()))?;
        enforce_yaml_strict(&raw, &path.display().to_string())?;
        return serde_yml::from_str(&raw).map_err(|err| format!("{} malformed: {err}", path.display()));
    }
    if !rule.from_manifest {
        let name = unit_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string();
        return Ok(synthesized_manifest(&name, rule.kind, initial_phase));
    }
    Err(format!(
        "missing manifest.yaml in {} (unit_root rule requires from_manifest)",
        unit_dir.display()
    ))
}

fn contract_layer_files(
    root: &Path,
    contract_dir: &Path,
    cfg: &ResolvedGlobalConfig,
) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let Ok(entries) = fs::read_dir(contract_dir) else { return files };
    let mut layer_dirs: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    layer_dirs.sort();
    // Nested contract files (`contracts/<id>/idl/v1/*.rs`) ride the
    // contract-kind depth budget: the old hardcoded depth `1` saw only
    // the first level below each layer directory.
    let depth = unit_max_depth(cfg, Some(kernel_ir::idl::workspace::UnitKind::Contract));
    for dir in layer_dirs {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if layer_kind_of(&name).is_none() {
            continue;
        }
        let mut rels: Vec<PathBuf> = Vec::new();
        collect_unit_files(root, &dir, &mut rels, depth);
        for rel in rels {
            if let Ok(bytes) = fs::read(root.join(&rel)) {
                files.push((rel, bytes));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

/// `gix::bstr::BStr` (a git path) to a `PathBuf` without round-tripping
/// through lossy UTF-8 on Unix.
fn bstr_to_path(path: &BStr) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes: &[u8] = path.as_ref();
        return PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(path.to_string_lossy().into_owned())
    }
}

/// Worktree inventory for `collect_unmapped_files` (WO Agent 3 task 1):
/// the union of the git index and the untracked non-ignored worktree
/// files, read in-process through `gix` (the L0–L2 SLA forbids spawning
/// the `git` CLI). The HEAD-tree pass the old version also ran is
/// redundant work: in every real repo state the index already carries
/// every tracked file that exists, and a blob removed from both the index
/// and the worktree no longer exists as a file — unmapped-file detection
/// is about what is on disk, so it is skipped. Falls back to an empty
/// inventory when `root` is not (inside) a git repository — the same
/// graceful degradation the old `git`-subprocess path had when the CLI
/// was missing.
fn git_inventory_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let Ok(repo) = gix::discover(root) else {
        // Not (inside) a git repository: the same graceful degradation
        // the old `git`-subprocess path had when the CLI was missing.
        return Ok(Vec::new());
    };
    // Index: tracked + staged paths (`git ls-files`). A corrupt or
    // unreadable index inside a repository is a hard fault (P3 WO A1
    // task 2): emptying `unmapped_files` on a broken git state silently
    // freed every phantom path from detection.
    let index = repo
        .index_or_empty()
        .map_err(|err| format!("git index unreadable in {}: {err}", root.display()))?;
    {
        let state: &gix::index::State = &index;
        for entry in state.entries() {
            seen.insert(bstr_to_path(entry.path(state)));
        }
    }
    // Untracked, non-ignored worktree files (`ls-files --others
    // --exclude-standard`): surfaced by the status walk as directory
    // contents whose dirwalk entry is Untracked. A status-walk fault is
    // a hard fault too — silently skipping it would empty the untracked
    // half of the inventory.
    let platform = repo
        .status(gix::progress::Discard)
        .map_err(|err| format!("git status walk fault in {}: {err}", root.display()))?;
    {
        let platform = platform.untracked_files(gix::status::UntrackedFiles::Files);
        let iterator = platform
            .into_index_worktree_iter(Vec::<gix::bstr::BString>::new())
            .map_err(|err| format!("git status iteration fault in {}: {err}", root.display()))?;
        for item in iterator.flatten() {
            if let StatusItem::DirectoryContents { entry, .. } = &item {
                if matches!(entry.status, gix::dir::entry::Status::Untracked) {
                    seen.insert(bstr_to_path(item.rela_path()));
                }
            }
        }
    }
    Ok(seen.into_iter().collect())
}

fn external_contract_state(
    contract_id: &ContractId,
    owner: &str,
    alias: &str,
    files: &[(PathBuf, Vec<u8>)],
    cfg: &ResolvedGlobalConfig,
    top_phase: &PhaseId,
) -> ContractState {
    let content: Vec<u8> = files.iter().flat_map(|(_, b)| b.iter().copied()).collect();
    // Structural ABI hash (P3 WO A1 task 1): same exported-declaration
    // algorithm as the owned-contract path, via the shared plugin-abi
    // helper — the old raw-byte hash (content + id bytes) moved on every
    // comment/whitespace change.
    let sides: Vec<ContractAbiSide> = files
        .iter()
        .map(|(rel, bytes)| abi_side_of(rel, bytes))
        .collect();
    ContractState {
        id: contract_id.clone(),
        owner_domain: DomainId(owner.to_string()),
        topology_mode: cfg.contracts.default_mode,
        max_dependents: Some(cfg.contracts.default_max_dependents),
        external_root: Some(alias.to_string()),
        version: String::from("0.1.0"),
        content_hash: hash_bytes(&[&content]),
        abi_hash: contract_abi_hash(&sides),
        exported_types: Vec::new(),
        const_decls: Vec::new(),
        phase: top_phase.clone(),
        published_anchor: None,
    }
}

fn collect_unmapped_files(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    unit_roots: &BTreeSet<String>,
) -> Result<Vec<PathBuf>, String> {
    // Unit roots may sit at ANY depth (`a/b/c`, not only `root/unit`), so
    // the membership test is a plain prefix match against the discovered
    // unit roots — the old two-segment (`first/second`) split silently
    // flagged every file below a nested unit root as unmapped.
    let owned_prefixes: Vec<String> = {
        let mut roots: Vec<String> = unit_roots
            .iter()
            .map(|root| {
                let text = root.replace('\\', "/").trim_matches('/').to_string();
                format!("{text}/")
            })
            .filter(|prefix| prefix != "/")
            .collect();
        roots.sort();
        roots.dedup();
        roots
    };
    let inventory = git_inventory_files(root)?;
    let filtered = inventory
        .into_iter()
        .filter(|rel| {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let rel_str = rel_str.trim_start_matches("./");
            let under_unit_root = owned_prefixes
                .iter()
                .any(|prefix| rel_str.starts_with(prefix.as_str()));
            let allowlisted = cfg
                .topology
                .root_allowlist
                .iter()
                .any(|glob| glob_match(glob, rel_str));
            let legacy = cfg
                .topology
                .legacy_paths
                .iter()
                .any(|glob| glob_match(glob, rel_str));
            let hard_locked = cfg
                .containment
                .hard_control_locks
                .iter()
                .any(|glob| glob_match(glob, rel_str));
            !(under_unit_root || allowlisted || legacy || hard_locked)
        })
        .collect::<Vec<PathBuf>>();
    Ok(filtered)
}

/// One git-tracked link violation surfaced during snapshot/L1 discovery
/// (P3 WO A1 task 2, `topology.reject_symlinks_and_hardlinks`): the
/// path and which law it broke.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkViolation {
    Symlink(PathBuf),
    HardLink { path: PathBuf, links: u32 },
}

impl LinkViolation {
    pub fn path(&self) -> &Path {
        match self {
            LinkViolation::Symlink(path) => path,
            LinkViolation::HardLink { path, .. } => path,
        }
    }
}

/// Git-tracked symlink/hardlink discovery: walk the repository index (the
/// tracked surface, per the config's `git_tracked_only` scope) and flag
/// paths whose on-disk file type is a symlink or whose link count exceeds
/// one. Not-a-repo degrades to an empty list (the same graceful
/// degradation the inventory walk carries); a corrupt index is a hard
/// fault via `git_inventory_files`.
pub fn git_link_violations(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
) -> Result<Vec<LinkViolation>, String> {
    if !cfg.topology.reject_symlinks_and_hardlinks.enabled {
        return Ok(Vec::new());
    }
    let inventory = git_inventory_files(root)?;
    let mut out = Vec::new();
    for rel in inventory {
        let abs = root.join(&rel);
        let Ok(meta) = std::fs::symlink_metadata(&abs) else { continue };
        if meta.file_type().is_symlink() {
            out.push(LinkViolation::Symlink(rel));
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let links = meta.nlink();
            if links > 1 {
                let links = u32::try_from(links).unwrap_or(u32::MAX);
                out.push(LinkViolation::HardLink { path: rel, links });
            }
        }
        #[cfg(not(unix))]
        {
            let _ = &meta;
        }
    }
    out.sort_by(|a, b| a.path().cmp(b.path()));
    out.dedup_by(|a, b| a.path() == b.path());
    Ok(out)
}

pub(crate) fn hash_bytes(parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}

#[derive(Debug, Default)]
pub struct FsSnapshotAssembler;

impl SnapshotAssemblerPort for FsSnapshotAssembler {
    fn assemble_snapshot(
        &self,
        root: &Path,
        cfg: &ResolvedGlobalConfig,
        locked_presets: &BTreeMap<String, LockedPreset>,
        locked_plugins: &BTreeMap<String, LockedPlugin>,
    ) -> Result<WorkspaceSnapshot, WorkspaceIoError> {
        assemble_snapshot(root, cfg, locked_presets, locked_plugins)
            .map_err(WorkspaceIoError::SnapshotFault)
    }

    fn persist_snapshot(&self, root: &Path, snap: &WorkspaceSnapshot) -> Result<(), WorkspaceIoError> {
        persist_snapshot(root, snap).map_err(WorkspaceIoError::SnapshotFault)
    }
}

fn assemble_snapshot(
    root: &Path,
    cfg: &ResolvedGlobalConfig,
    locked_presets: &BTreeMap<String, LockedPreset>,
    locked_plugins: &BTreeMap<String, LockedPlugin>,
) -> Result<WorkspaceSnapshot, String> {
    let mut units: BTreeMap<UnitId, UnitState> = BTreeMap::new();
    let mut contracts: BTreeMap<ContractId, ContractState> = BTreeMap::new();
    let mut owned_contract_roots: BTreeSet<String> = BTreeSet::new();
    // The lifecycle ladder's entry phase comes from config: the first key
    // of `lifecycle.phase_overrides` in the config's own (sorted) ladder
    // order. The assembled schema is a placeholder until
    // `LifecycleSddPlugin.describe` replaces it, but the value must already
    // be the configured initial phase — it feeds the malformed-pragma
    // fallback horizon (file_stage) and manifest-less units synthesized
    // below. No phase id is ever parsed for its rank here; a config with
    // no overrides at all yields an empty placeholder phase, which the
    // describe-time schema replaces.
    let initial_phase = cfg
        .lifecycle
        .phase_overrides
        .keys()
        .next()
        .cloned()
        .unwrap_or_else(|| PhaseId(String::new()));
    // External contracts sit at the top of the configured ladder (the last
    // override key) — consumption-grade by construction, without a
    // hardcoded phase literal.
    let ladder_top = cfg
        .lifecycle
        .phase_overrides
        .keys()
        .next_back()
        .cloned()
        .unwrap_or_else(|| PhaseId(String::new()));
    let macro_roots = unit_root_rules(cfg);
    // Owner macro roots are processed before `contracts` (WO Agent 3 task 2):
    // an `owned` unit's real `UnitState` must already be in `units` when the
    // `contracts/*` root synthesizes manifest-less contract units, so the
    // synthetic duplicate can be detected and skipped instead of clobbering
    // the owning unit's state.
    let ordered_roots: Vec<(&String, &UnitRootRule)> = {
        let mut roots: Vec<(&String, &UnitRootRule)> = macro_roots.iter().collect();
        roots.sort_by_key(|(root, _)| root.as_str() == "contracts");
        roots
    };
    for (macro_root, rule) in ordered_roots {
        let base = root.join(macro_root);
        if !base.is_dir() {
            continue;
        }
        let mut dirs: Vec<PathBuf> = fs::read_dir(&base)
            .map_err(|err| format!("cannot list {}: {err}", base.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for unit_dir in dirs {
            let manifest = read_unit_manifest(&unit_dir, rule, &initial_phase)?;
            let root_dir = PathBuf::from(format!("{}/{}", macro_root, unit_dir.file_name().and_then(|n| n.to_str()).unwrap_or_default()));
            let mut layers: BTreeMap<LayerKind, Vec<PathBuf>> = BTreeMap::new();
            let mut root_files = Vec::new();
            let mut entries: Vec<PathBuf> = fs::read_dir(&unit_dir)
                .map_err(|err| format!("cannot list {}: {err}", unit_dir.display()))?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .collect();
            entries.sort();
            // Layer walk depth is the unit-kind budget (P3 WO A1 task 2):
            // `topology.defaults.<kind>.max_depth` with the global
            // `topology.max_depth` fallback — the hardcoded `3` truncated
            // every unit kind configured deeper (apps/frontend at 5).
            let layer_depth = unit_max_depth(cfg, manifest.kind);
            for entry in entries {
                let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
                if entry.is_dir() {
                    if let Some(kind) = layer_kind_of(&name) {
                        let mut files = Vec::new();
                        collect_unit_files(root, &entry, &mut files, layer_depth);
                        layers.insert(kind, files);
                    }
                } else if entry.is_file() {
                    root_files.push(root_dir.join(&name));
                }
            }
            let control_files = if macro_root == "domains" {
                let agent_abs = unit_dir.join("AGENT.md");
                let bytes = fs::metadata(&agent_abs).map(|m| m.len()).unwrap_or(0);
                let has_negative = fs::read_to_string(&agent_abs)
                    .map(|body| body.contains(&cfg.containment.negative_invariants.anchor))
                    .unwrap_or(false);
                if bytes > 0 {
                    Some(ControlFiles {
                        agent_md_path: root_dir.join("AGENT.md"),
                        agent_md_bytes: bytes,
                        has_negative_invariants: has_negative,
                    })
                } else {
                    None
                }
            } else {
                None
            };
            let unit_id = UnitId(manifest.id.0.clone());
            // Manifest-less `contracts/<id>` synthesis must not clobber the
            // real unit that owns the `contracts.<id>` contract: when an
            // owned unit (under `domains/`, `plugins/`, …) already claims
            // `<id>`, the synthetic `UnitState` is dropped — `contracts` and
            // `owned_contract_roots` below still get populated.
            let synthesized_contract_root =
                macro_root.as_str() == "contracts" && !unit_dir.join("manifest.yaml").is_file();
            let owned_elsewhere = synthesized_contract_root
                && units
                    .get(&unit_id)
                    .is_some_and(|owner| owner.manifest.contract_mode == ContractMode::Owned);
            let state = UnitState {
                manifest: manifest.clone(),
                root_dir: root_dir.clone(),
                layers,
                root_files,
                control_files,
                topology_mode: topology_of(&manifest),
            };
            if manifest.contract_mode == ContractMode::Owned {
                let contract_dir = if macro_root.as_str() == "contracts" {
                    owned_contract_roots.insert(manifest.id.0.clone());
                    Some(unit_dir.clone())
                } else {
                    let sibling = root.join("contracts").join(&manifest.id.0);
                    if sibling.is_dir() && !owned_contract_roots.contains(&manifest.id.0) {
                        Some(sibling)
                    } else {
                        None
                    }
                };
                if let Some(source_dir) = contract_dir {
                    let contract_files = contract_layer_files(root, &source_dir, cfg);
                    let content: Vec<u8> = contract_files.iter().flat_map(|(_, b)| b.iter().copied()).collect();
                    let content_hash = hash_bytes(&[&content]);
                    let contract_id = ContractId(format!("contracts.{}", manifest.id.0));
                    // Structural ABI hash (P3 WO A1 task 1): exported
                    // declarations per file — comments/whitespace/body churn
                    // no longer moves the hash, matching `contract diff`
                    // semantics through the shared plugin-abi algorithm.
                    let sides: Vec<ContractAbiSide> = contract_files
                        .iter()
                        .map(|(rel, bytes)| abi_side_of(rel, bytes))
                        .collect();
                    let abi_hash = contract_abi_hash(&sides);
                    // Owned elsewhere: the owning unit's richer
                    // `ContractState` (its phase / published anchor) wins;
                    // only fill the slot when the owner did not populate it.
                    if owned_elsewhere && contracts.contains_key(&contract_id) {
                        continue;
                    }
                    contracts.insert(
                        contract_id.clone(),
                        ContractState {
                            id: contract_id,
                            owner_domain: DomainId(manifest.id.0.clone()),
                            topology_mode: cfg.contracts.default_mode,
                            max_dependents: Some(cfg.contracts.default_max_dependents),
                            external_root: None,
                            version: String::from("0.1.0"),
                            content_hash,
                            abi_hash,
                            exported_types: Vec::new(),
                            const_decls: Vec::new(),
                            phase: manifest.phase.clone(),
                            published_anchor: manifest.published_anchor.clone(),
                        },
                    );
                }
            }
            if owned_elsewhere {
                continue;
            }
            units.insert(unit_id, state);
        }
    }
    let mut contract_bytes: Vec<u8> = Vec::new();
    for contract in contracts.values() {
        contract_bytes.extend_from_slice(&contract.abi_hash);
    }
    let mut external_roots: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (alias, rel) in &cfg.reachability.external_roots {
        let resolved = if rel.is_absolute() { rel.clone() } else { root.join(rel) };
        if !resolved.is_dir() {
            continue;
        }
        let canonical = fs::canonicalize(&resolved).unwrap_or(resolved);
        let mut subdirs: Vec<PathBuf> = fs::read_dir(&canonical)
            .map_err(|err| format!("cannot list {}: {err}", canonical.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        subdirs.sort();
        let contracts_on_root: Vec<String> = if subdirs.is_empty() {
            vec![alias.clone()]
        } else {
            subdirs
                .iter()
                .map(|sub| {
                    sub.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string()
                })
                .collect()
        };
        external_roots.insert(alias.clone(), canonical.clone());
        for owner in contracts_on_root {
            let contract_dir = if subdirs.is_empty() {
                canonical.clone()
            } else {
                canonical.join(&owner)
            };
            // Bounded external-root walk via the canonical
            // `core::stage_plan::collect_root_files` (WO A1 task 7): the
            // old local recursion carried an unbounded duplicate copy.
            let mut root_paths: Vec<PathBuf> = Vec::new();
            crate::core::stage_plan::collect_root_files(&contract_dir, 0, &mut root_paths);
            let files: Vec<(PathBuf, Vec<u8>)> = root_paths
                .into_iter()
                .filter_map(|path| fs::read(&path).ok().map(|bytes| (path, bytes)))
                .collect();
            if files.is_empty() {
                continue;
            }
            for (path, bytes) in &files {
                contract_bytes.extend_from_slice(path.to_string_lossy().as_bytes());
                contract_bytes.extend_from_slice(bytes);
            }
            let contract_id = ContractId(format!("contracts.{}", owner));
            if contracts.contains_key(&contract_id) {
                continue;
            }
            contracts.insert(
                contract_id.clone(),
                external_contract_state(&contract_id, &owner, alias, &files, cfg, &ladder_top),
            );
        }
    }
    let cfg_bytes = serde_json::to_vec(cfg).map_err(|err| format!("config serialize: {err}"))?;
    let mut resolver_parts: Vec<Vec<u8>> = vec![cfg_bytes];
    for name in RESOLVER_CONFIG_FILES {
        if let Ok(bytes) = fs::read(root.join(name)) {
            resolver_parts.push(bytes);
        }
    }
    let resolver_refs: Vec<&[u8]> = resolver_parts.iter().map(|bytes| bytes.as_slice()).collect();
    let unit_roots: BTreeSet<String> = units
        .values()
        .map(|unit| unit.root_dir.to_string_lossy().into_owned())
        .collect();
    Ok(WorkspaceSnapshot {
        schema_version: cfg.schema_version,
        repo_root: root.to_path_buf(),
        config: cfg.clone(),
        legacy_paths: cfg.topology.legacy_paths.iter().map(PathBuf::from).collect(),
        lifecycle_schema: kernel_ir::idl::lifecycle::LifecycleSchema {
            plugin_id: cfg.lifecycle.plugin.clone(),
            initial_phase: initial_phase.clone(),
            phases: Vec::new(),
        },
        resolver_configs_hash: hash_bytes(&resolver_refs),
        external_contracts_hash: hash_bytes(&[&contract_bytes]),
        external_roots,
        units,
        contracts,
        locked_presets: locked_presets.clone(),
        locked_plugins: locked_plugins.clone(),
        unmapped_files: collect_unmapped_files(root, cfg, &unit_roots)?,
    })
}

/// Atomic snapshot cache write via `file_stage::atomic_write` (tempfile
/// staging + `sync_all` + rename with Windows lock backoff, ARCH §9.2; the
/// hand-rolled `.tmp.{pid}` staging was replaced in WO Agent 3 task 5).
fn persist_snapshot(root: &Path, snap: &WorkspaceSnapshot) -> Result<(), String> {
    let path = root
        .join(&snap.config.platform.cache_dir)
        .join("snapshot.json");
    let bytes = serde_json::to_vec(snap).map_err(|err| format!("snapshot serialize: {err}"))?;
    crate::adapters::file_stage::atomic_write(&path, &bytes)
        .map_err(|err| format!("persist {}: {err}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The repo's own control plane (tests ride the real preset: the
    /// `defaults` table carries `app`/`frontend` `max_depth: 5` and a
    /// depth-less `contract` entry falling back to `topology.max_depth`).
    fn repo_cfg() -> ResolvedGlobalConfig {
        let raw = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../lasagna.yaml"
        ))
        .expect("repo lasagna.yaml readable");
        serde_yml::from_str(&raw).expect("repo lasagna.yaml parses into ResolvedGlobalConfig")
    }

    fn assemble(root: &Path) -> WorkspaceSnapshot {
        let cfg = repo_cfg();
        assemble_snapshot(root, &cfg, &BTreeMap::new(), &BTreeMap::new())
            .expect("snapshot assembly succeeds")
    }

    #[test]
    fn nested_contract_files_reach_the_snapshot() {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path();
        // Nested below the contract layer dir: `idl/v1/*.rs` — the old
        // hardcoded depth `1` never saw it.
        std::fs::create_dir_all(root.join("contracts/kernel-ir/idl/v1")).unwrap();
        std::fs::write(
            root.join("contracts/kernel-ir/idl/v1/mod.rs"),
            "pub fn surface(a: u32) -> u32 { a + 1 }\n",
        )
        .unwrap();
        let snap = assemble(root);
        let state = snap
            .contracts
            .get(&ContractId("contracts.kernel-ir".to_string()))
            .expect("kernel-ir contract state assembled");
        assert!(!state.abi_hash.iter().all(|b| *b == 0));
    }

    #[test]
    fn contract_abi_hash_is_structural_not_raw_bytes() {
        let mk = |body: &str| {
            let dir = tempfile::tempdir().expect("tempdir");
            let root = dir.path();
            std::fs::create_dir_all(root.join("contracts/kernel-ir/idl/v1")).unwrap();
            std::fs::write(root.join("contracts/kernel-ir/idl/v1/mod.rs"), body).unwrap();
            let snap = assemble(root);
            let state = snap
                .contracts
                .get(&ContractId("contracts.kernel-ir".to_string()))
                .expect("contract state");
            (state.content_hash, state.abi_hash)
        };
        let plain = mk("pub fn surface(a: u32) -> u32 { a + 1 }\n");
        // Comment and whitespace churn only: content hash moves, ABI hash
        // must not (the old raw-byte hash moved on both).
        let churned = mk("pub  fn   surface(a: u32) -> u32 { a + 2 }  // churn\n\n// trivia\n");
        assert_ne!(plain.0, churned.0, "raw content hash must move on churn");
        assert_eq!(plain.1, churned.1, "structural ABI hash must be churn-proof");
        // Export-shape change must move the ABI hash.
        let reshaped = mk("pub fn surface(a: u64) -> u32 { a + 1 }\n");
        assert_ne!(plain.1, reshaped.1, "ABI hash must move on export shape change");
    }

    #[test]
    fn unit_max_depth_honors_kind_defaults() {
        let cfg = repo_cfg();
        // Repo preset: apps/frontend default to 5; contracts fall back to
        // the global topology.max_depth (3).
        assert_eq!(
            unit_max_depth(&cfg, Some(kernel_ir::idl::workspace::UnitKind::App)),
            5
        );
        assert_eq!(
            unit_max_depth(&cfg, Some(kernel_ir::idl::workspace::UnitKind::Frontend)),
            5
        );
        assert_eq!(
            unit_max_depth(&cfg, Some(kernel_ir::idl::workspace::UnitKind::Contract)),
            cfg.topology.max_depth as usize
        );
        assert_eq!(unit_max_depth(&cfg, None), cfg.topology.max_depth as usize);
    }
}
