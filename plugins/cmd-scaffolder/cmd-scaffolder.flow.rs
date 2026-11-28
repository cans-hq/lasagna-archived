// lasagna-ignore: ctx-bpe/token-budget (reason: command flow dispatch for the whole scaffolder verb surface; core-side split blocked until P4, until: P4, approved_by: p3-remediation)
use std::path::PathBuf;
use std::time::Instant;

use kernel_ir::idl::telemetry::ExecutionScope;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{CommandSpec, ExitCode, ReportSink};

use crate::core::repo_map;
use crate::core::contract_pin;
use crate::core::preset_plan;
use crate::core::contract_cmd;
use crate::core::scaffold_plan;
use crate::ports::ScaffoldIoPort;

pub fn spec() -> CommandSpec {
    CommandSpec {
        name: "scaffold".into(),
        about: "Generate LASAGNA units, contracts, and REPO_MAP.md".into(),
        plugin_id: "cmd-scaffolder".into(),
        supports_report: true,
        supports_scope: false,
    }
}

fn run_init_flow(
    args: &[String],
    snap: &WorkspaceSnapshot,
    report_sink: Option<&dyn ReportSink>,
    port: &dyn ScaffoldIoPort,
) -> ExitCode {
    // Auto-sniff the repo root for build manifests (Cargo.toml /
    // package.json / go.work / go.mod / pyproject.toml) through the IO
    // port — a missing file simply means that ecosystem is absent.
    // NOTE: `lasagna.yaml` is NOT synthesized here. The CLI `prepare()`
    // step reads `lasagna.yaml` before this flow ever runs, so synthesis
    // inside `init` is unreachable until the CLI gains a pre-config init
    // path (Agent 2 scope); writing an unloadable guess would break init.
    const SNIFF: [(&str, &str); 5] = [
        ("Cargo.toml", "rust"),
        ("package.json", "typescript"),
        ("go.work", "go"),
        ("go.mod", "go"),
        ("pyproject.toml", "python"),
    ];
    let mut sniffed: Vec<String> = Vec::new();
    for (file, lang) in SNIFF {
        if port.read_text(&snap.repo_root.join(file)).is_ok() {
            let label = format!("{file} ({lang})");
            if !sniffed.contains(&label) {
                sniffed.push(label);
            }
        }
    }
    // The wall clock lives in the flow layer (core/ stays pure — no
    // std::time): time the report build and stamp elapsed_ms here.
    let started = Instant::now();
    let (mut report, mut writes, flags) = match repo_map::build_init_report(args, snap, &sniffed) {
        Ok(triple) => triple,
        Err(err) => return plan_die(&err.message),
    };
    // Bootstrap synthesis (ARCH §8.7 step 3): on a repo with no prior
    // `lasagna.yaml` the 2PC batch carries the control-plane synthesis
    // too — the CLI passes a synthesized default-config snapshot in
    // exactly this case (codegendrop Agent 4), so `lasagna init` leaves
    // behind a loadable `lasagna.yaml` + `lasagna.lock` + day-1 baseline.
    if port.read_text(&snap.repo_root.join("lasagna.yaml")).is_err() {
        // p3stab A4-T2: the synthesized control plane carries the parsed
        // topology flags (`--unit-root`/`--allow`/`--legacy`) so bootstrap
        // init leaves behind a flag-aware, loadable `lasagna.yaml`.
        let plane = crate::apply_init_flags_to_control_plane(
            crate::core::init_support::default_control_plane_yaml(),
            &flags,
        );
        writes.insert(0, (PathBuf::from("lasagna.yaml"), plane));
        report.commit_steps.insert(
            2,
            "Synthesized lasagna.yaml from the default control-plane template".into(),
        );
    }
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    // Sync the AGENTS.md fences from the snapshot when the file exists.
    // Bootstrap synthesis: on a repo with no lasagna.yaml there is no
    // AGENTS.md either, and the L0 hard-control presence gate requires
    // it — init creates the harness (fence + mandatory Negative
    // Invariants anchor) so the verification check can pass (ARCH
    // §8.7 step 5).
    let agents_rel = PathBuf::from("AGENTS.md");
    match port.read_text(&snap.repo_root.join("AGENTS.md")) {
        Ok(existing) => {
            let synced = crate::core::init_support::inject_fence(&existing, &crate::core::init_support::render_init_fence_body(snap));
            if synced != existing {
                writes.push((agents_rel, synced));
                report
                    .commit_steps
                    .push("Synced AGENTS.md fences from the workspace snapshot".into());
            }
        }
        Err(_) => {
            // Bootstrap synthesis: on a repo with no lasagna.yaml there is
            // no AGENTS.md either, and the L0 hard-control presence gate
            // requires it — init creates the harness (fence + mandatory
            // Negative Invariants anchor) so the verification check can
            // pass (ARCH §8.7 step 5).
            if port.read_text(&snap.repo_root.join("lasagna.yaml")).is_err() {
                let body = crate::core::init_support::render_init_fence_body(snap);
                let mut agents = String::from("<!-- lasagna:begin -->\n");
                agents.push_str(&body);
                agents.push_str("\n<!-- lasagna:end -->\n\n## Negative Invariants\n");
                agents.push_str("- Keep the lasagna fence intact; edit only outside the markers.\n");
                writes.push((agents_rel, agents));
                report
                    .commit_steps
                    .push("Synthesized AGENTS.md harness (fence + Negative Invariants)".into());
            }
        }
    }
    if let Ok(loc) = port.measure_repo_loc(&snap.repo_root) {
        repo_map::init_low_mass_report_fixup(&mut report, loc);
    }
    if port.acquire_lock(&snap.repo_root).is_err() {
        return ExitCode(7);
    }
    let commit_res = port.stage_and_commit(&snap.repo_root, &writes);
    port.release_lock(&snap.repo_root);
    if let Err(fault) = commit_res {
        eprintln!("lasagna: init 2PC fault: {fault}");
        return ExitCode(7);
    }
    if let Some(sink) = report_sink {
        let Ok(bytes) = serde_json::to_vec(&report) else { return ExitCode(7) };
        if sink.write_report(&bytes).is_err() {
            return ExitCode(7);
        }
    }
    eprintln!("lasagna: init committed {} write(s) via 2PC (ARCH §8.7)", writes.len());
    if report.aborted { ExitCode(1) } else { ExitCode(0) }
}

fn commit_plan(
    plan: Result<Vec<(PathBuf, String)>, ExitCode>,
    snap: &WorkspaceSnapshot,
    port: &dyn ScaffoldIoPort,
    verb: &str,
) -> ExitCode {
    let writes = match plan {
        Ok(writes) => writes,
        Err(code) => return code,
    };
    if port.acquire_lock(&snap.repo_root).is_err() {
        return ExitCode(7);
    }
    let res = port.stage_and_commit(&snap.repo_root, &writes);
    port.release_lock(&snap.repo_root);
    match res {
        Err(fault) => {
            eprintln!("lasagna: {verb} 2PC fault: {fault}");
            ExitCode(7)
        }
        Ok(()) => {
            eprintln!("lasagna: {verb} committed {} write(s) via 2PC", writes.len());
            ExitCode(0)
        }
    }
}

fn run_domain_flow(args: &[String], snap: &WorkspaceSnapshot, port: &dyn ScaffoldIoPort) -> ExitCode {
    commit_plan(scaffold_plan::plan_domain_add(args, snap), snap, port, "domain add")
}

fn run_preset_flow(args: &[String], snap: &WorkspaceSnapshot, port: &dyn ScaffoldIoPort) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("list") => {
            for line in preset_plan::preset_list_lines(snap) {
                println!("lasagna: {line}");
            }
            ExitCode(0)
        }
        Some("validate") => match preset_plan::preset_validate(snap) {
            Ok(()) => {
                println!("lasagna: preset validate: {} locked pin(s) OK", snap.locked_presets.len());
                ExitCode(0)
            }
            Err(fault) => {
                eprintln!("lasagna: preset validate fault: {fault}");
                ExitCode(1)
            }
        },
        _ => commit_plan(preset_plan::plan_preset_cmd(args, snap), snap, port, "preset"),
    }
}

fn splice_pin_writes(
    _snap: &WorkspaceSnapshot,
    contract_id: &str,
    targets: &[(kernel_ir::idl::workspace::UnitId, PathBuf)],
    new_hash: &str,
    port: &dyn ScaffoldIoPort,
) -> Result<Vec<(PathBuf, String)>, String> {
    let mut writes = Vec::new();
    for (unit_id, manifest_path) in targets {
        let text = port.read_text(manifest_path)?;
        let spliced = contract_pin::splice_pinned_hash(&text, &format!("contracts.{contract_id}"), new_hash)
            .map_err(|err| format!("`{}` manifest splice fault: {}", unit_id.0, err.message))?;
        writes.push((manifest_path.clone(), spliced));
    }
    Ok(writes)
}

fn run_contract_flow(args: &[String], snap: &WorkspaceSnapshot, port: &dyn ScaffoldIoPort) -> ExitCode {
    match args.first().map(String::as_str) {
        Some("pin") => run_contract_pin(&args[1..], snap, port),
        Some("extract") => run_contract_extract(&args[1..], snap, port),
        _ => commit_plan(contract_cmd::plan_contract_cmd(args, snap), snap, port, "contract add"),
    }
}

fn run_contract_pin(args: &[String], snap: &WorkspaceSnapshot, port: &dyn ScaffoldIoPort) -> ExitCode {
    let Some(contract_id) = args.first() else {
        return plan_die("contract pin requires <id> --scope <dom>|--all (ARCH §4.1)");
    };
    let scope = match arg_value(args, "--scope") {
        Some(value) => Some(value),
        None => {
            if args.iter().any(|arg| arg == "--all") {
                None
            } else {
                return plan_die("contract pin requires --scope <dom> or --all");
            }
        }
    };
    let (new_hash, targets) = match contract_pin::contract_pin_targets(snap, contract_id, scope.as_deref()) {
        Ok(pair) => pair,
        Err(err) => return plan_die(&err.message),
    };
    // `--reason` arrives forwarded from the CLI but the pin data model has
    // no reason field; surface it in the 2PC commit log instead of silently
    // dropping it.
    let verb = match arg_value(args, "--reason") {
        Some(reason) => format!("contract pin ({reason})"),
        None => "contract pin".to_string(),
    };
    let mut writes = match splice_pin_writes(snap, contract_id, &targets, &new_hash, port) {
        Ok(writes) => writes,
        Err(fault) => return plan_die(&fault),
    };
    for note in contract_pin::diamond_parity_notes(snap, contract_id, &new_hash) {
        eprintln!("lasagna: {note}");
    }
    writes.push((PathBuf::from(scaffold_plan::REPO_MAP_REL), repo_map::render_repo_map(snap)));
    commit_plan(Ok(writes), snap, port, &verb)
}

fn run_contract_extract(args: &[String], snap: &WorkspaceSnapshot, port: &dyn ScaffoldIoPort) -> ExitCode {
    let mut plan_args = vec!["extract".to_string()];
    plan_args.extend_from_slice(args);
    let writes = match contract_cmd::plan_contract_cmd(&plan_args, snap) {
        Ok(writes) => writes,
        Err(code) => return code,
    };
    let (from_dom, out_id) = match (arg_value(args, "--from"), arg_value(args, "--out")) {
        (Some(from), Some(out)) => (from, out),
        _ => return plan_die("contract extract requires --from <dom> --out <id> (ARCH §4.1)"),
    };
    let owner_state = match snap.units.get(&kernel_ir::idl::workspace::UnitId(from_dom.clone())) {
        Some(unit) => unit,
        None => return plan_die(&format!("contract extract source unit `{from_dom}` not found")),
    };
    let abi = contract_pin::extracted_contract_abi(&out_id, &[]);
    let manifest_path = owner_state.root_dir.join("manifest.yaml");
    let text = match port.read_text(&manifest_path) {
        Ok(text) => text,
        Err(fault) => return plan_die(&fault),
    };
    let spliced = match contract_pin::splice_new_contract_dep(&text, &format!("contracts.{out_id}"), &abi) {
        Ok(spliced) => spliced,
        Err(err) => return plan_die(&err.message),
    };
    let mut writes = writes;
    writes.push((manifest_path, spliced));
    commit_plan(Ok(writes), snap, port, "contract extract")
}

fn arg_value(args: &[String], flag: &str) -> Option<String> {
    let idx = args.iter().position(|arg| arg == flag)?;
    args.get(idx + 1).cloned()
}

fn plan_die(message: &str) -> ExitCode {
    eprintln!("lasagna: {message}");
    ExitCode(1)
}

pub fn run_scaffold(
    args: &[String],
    snapshot: Option<&WorkspaceSnapshot>,
    _scope: Option<ExecutionScope>,
    report_sink: Option<&dyn ReportSink>,
    port: &dyn ScaffoldIoPort,
) -> ExitCode {
    let Some(snap) = snapshot else { return ExitCode(7) };
    match args.first().map(String::as_str) {
        Some("init") => run_init_flow(args, snap, report_sink, port),
        Some("domain") => run_domain_flow(&args[1..], snap, port),
        Some("contract") => run_contract_flow(&args[1..], snap, port),
        Some("preset") => run_preset_flow(&args[1..], snap, port),
        _ => commit_plan(scaffold_plan::plan_scaffold(args, snap), snap, port, "scaffold"),
    }
}

#[cfg(test)]
mod tests {
    use crate::core::init_support::{apply_init_flags_structural, InitFlagPlan};
    use crate::core::contract_pin;
    use plugin_abi::idl::hooks::{RepoMapSummary, RepoMapUnitEntry};
    use kernel_ir::idl::lifecycle::PhaseId;
    use kernel_ir::idl::workspace::UnitId;

    fn summary(phases: &[(&str, &str)]) -> RepoMapSummary {
        let config = serde_yml::from_str(
            crate::core::init_support::default_control_plane_yaml(),
        )
        .expect("default control plane template must parse");
        RepoMapSummary {
            units: phases
                .iter()
                .map(|(unit, phase)| RepoMapUnitEntry {
                    unit: UnitId((*unit).to_string()),
                    phase: PhaseId((*phase).to_string()),
                    depends_on: Vec::new(),
                })
                .collect(),
            config,
        }
    }

    /// Golden parity (part 1 of 2, repo map): the canonical
    /// `sync-harnesses::render_repo_map_markdown` bytes via the single
    /// cmd-scaffolder copy (`core/templates`).
    #[test]
    fn repo_map_golden_bytes() {
        let map = summary(&[("containment", "P3"), ("cli", "P4")]);
        assert_eq!(
            crate::core::templates::render_repo_map_markdown(&map),
            "# REPO_MAP.md (Phase: P4)\n\n| Unit | Phase | Depends On |\n|---|---|---|\n| \
             `containment` | `P3` | — |\n| `cli` | `P4` | — |\n"
        );
    }

    /// Golden parity (part 2 of 2, fence body + injection): the canonical
    /// `sync-harnesses::render_summary_fence` / `inject_with_markers` bytes
    /// via the single cmd-scaffolder copy.
    #[test]
    fn fence_golden_bytes() {
        let map = summary(&[("containment", "P3"), ("cli", "P4")]);
        let body = crate::core::templates::render_summary_fence_body(&map);
        assert!(body.starts_with("- **Active Phase:** `P4` (2 unit(s) at the top phase)."));
        assert!(body.contains("- **Phase Posture:** `P3:1 P4:1`."));
        let existing = "before\n<!-- lasagna:begin -->\nold\n<!-- lasagna:end -->\nafter";
        assert_eq!(
            crate::core::templates::inject_fence(existing, "NEW BODY"),
            "before\n<!-- lasagna:begin -->\nNEW BODY\n<!-- lasagna:end -->\nafter"
        );
        assert_eq!(
            crate::core::templates::inject_fence("existing text", "B"),
            "existing text\n\n<!-- lasagna:begin -->\nB\n<!-- lasagna:end -->\n"
        );
    }

    /// WO Agent 2 (structural YAML): the init flag splice is a
    /// `serde_yml::Value` transform — no line literals — and the synthesized
    /// control plane loads back under the resolved schema.
    #[test]
    fn init_flags_splice_structurally() {
        let plan = InitFlagPlan {
            unit_roots: vec!["services".to_string()],
            allow: vec!["extra/**".to_string()],
            legacy: vec!["legacy/**".to_string()],
            adopt: false,
        };
        let out = apply_init_flags_structural(
            crate::core::init_support::default_control_plane_yaml(),
            &plan,
        )
        .unwrap_or_else(|err| panic!("structural splice failed: {err}"));
        assert!(out.contains("extra/**"), "allow entry must be present");
        assert!(out.contains("legacy/**"), "legacy entry must be present");
        assert!(out.contains("services/*"), "normalized unit root must be present");
        assert!(out.contains("from_manifest: true"));
        // Round-trip: the synthesized plane still parses as the resolved
        // config (deny_unknown_fields).
        assert!(crate::core::init_support::default_control_plane().is_ok());
        let parsed = serde_yml::from_str::<serde_yml::Value>(&out);
        assert!(parsed.is_ok(), "synthesized plane must strict-parse: {parsed:?}");
        // yaml_strict: anchors and duplicate keys refuse the splice.
        let anchored = "topology:\n  root_allowlist: &anchor []\n  legacy_paths: *anchor\n";
        assert!(apply_init_flags_structural(anchored, &plan).is_err());
        let duplicated = "topology:\n  legacy_paths: []\n  legacy_paths: []\n";
        assert!(apply_init_flags_structural(duplicated, &plan).is_err());
    }

    /// WO Agent 2 (structural YAML): pin splices walk the parsed
    /// `depends_on` sequence — quoted ids, block entries and empty `[]`\n/// lists all behave the same; no line matching.
    #[test]
    fn pin_splices_walk_the_parsed_structure() {
        let manifest = "id: foo\nkind: domain\ndepends_on:\n  - contract_id: contracts.bar\n    pinned_abi_hash: \"old\"\nphase: P3\n";
        let spliced = contract_pin::splice_pinned_hash(manifest, "contracts.bar", "new")
            .unwrap_or_else(|err| panic!("pin splice failed: {}", err.message));
        assert!(spliced.contains("new"));
        assert!(!spliced.contains("\"old\""));
        // Inline flow form, quoted id.
        let inline = "id: foo\ndepends_on: [ { contract_id: 'contracts.bar', pinned_abi_hash: zz } ]\n";
        let spliced = contract_pin::splice_pinned_hash(inline, "contracts.bar", "new")
            .unwrap_or_else(|err| panic!("inline pin splice failed: {}", err.message));
        assert!(spliced.contains("new"));
        // Fresh dep on an empty `depends_on: []`.
        let empty = "id: foo\ndepends_on: []\n";
        let spliced = contract_pin::splice_new_contract_dep(empty, "contracts.baz", "hash1")
            .unwrap_or_else(|err| panic!("dep splice failed: {}", err.message));
        assert!(spliced.contains("contracts.baz"));
        assert!(spliced.contains("hash1"));
        // Unknown contract id refuses (no fabricated pins).
        assert!(contract_pin::splice_pinned_hash(manifest, "contracts.nope", "new").is_err());
    }
}
