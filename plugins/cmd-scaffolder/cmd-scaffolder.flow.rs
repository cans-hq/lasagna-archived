use std::path::PathBuf;

use kernel_ir::idl::telemetry::ExecutionScope;
use kernel_ir::idl::workspace::WorkspaceSnapshot;
use plugin_abi::idl::hooks::{CommandSpec, ExitCode, ReportSink};

use crate::core::repo_map;
use crate::core::contract_pin;
use crate::core::preset_plan;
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
    let (mut report, writes) = match repo_map::build_init_report(args, snap) {
        Ok(pair) => pair,
        Err(err) => return plan_die(&err.message),
    };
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
        _ => commit_plan(scaffold_plan::plan_contract_cmd(args, snap), snap, port, "contract add"),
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
    let mut writes = match splice_pin_writes(snap, contract_id, &targets, &new_hash, port) {
        Ok(writes) => writes,
        Err(fault) => return plan_die(&fault),
    };
    for note in contract_pin::diamond_parity_notes(snap, contract_id, &new_hash) {
        eprintln!("lasagna: {note}");
    }
    writes.push((PathBuf::from(scaffold_plan::REPO_MAP_REL), repo_map::render_repo_map(snap)));
    commit_plan(Ok(writes), snap, port, "contract pin")
}

fn run_contract_extract(args: &[String], snap: &WorkspaceSnapshot, port: &dyn ScaffoldIoPort) -> ExitCode {
    let mut plan_args = vec!["extract".to_string()];
    plan_args.extend_from_slice(args);
    let writes = match scaffold_plan::plan_contract_cmd(&plan_args, snap) {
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
    let abi = contract_pin::extracted_contract_abi(&out_id);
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
