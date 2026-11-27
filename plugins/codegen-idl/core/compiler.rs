use std::path::Path;
use kernel_ir::idl::reports::{CodegenReport, CodegenViolationRow};
use kernel_ir::idl::telemetry::AgentAction;
use kernel_ir::idl::workspace::ContractId;
use plugin_abi::idl::hooks::PluginErr;
use super::registry;

fn contract_of(idl_path: &Path) -> ContractId {
    // contracts/<unit>/idl/<file> -> contracts.<unit>
    let mut segments = idl_path.iter();
    let _contracts = segments.next();
    let unit = segments.next().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    ContractId(format!("contracts.{unit}"))
}

pub fn build_report(
    idl_path: &Path,
    strict: bool,
    idl_blake3: &str,
    fresh_gen_blake3: &str,
    committed_gen: Option<String>,
) -> Result<CodegenReport, PluginErr> {
    if idl_blake3.is_empty() || fresh_gen_blake3.is_empty() {
        return Err(PluginErr {
            code: "CODEGEN_EMPTY_HASH".into(),
            message: "generator returned an empty blake3 digest".into(),
        });
    }
    let target = contract_of(idl_path);
    let idl_kind = registry::kind_of(idl_path).unwrap_or("unknown").to_string();
    let mut violations = Vec::new();
    let parity_ok = match committed_gen.as_deref() {
        None => true,
        Some(committed) if committed == fresh_gen_blake3 => true,
        Some(_) => {
            violations.push(CodegenViolationRow {
                file: registry::gen_dir_of(idl_path).join("drift"),
                line: 1,
                col: 1,
                rule_id: "CODEGEN_PARITY_MISMATCH".into(),
                detail: "committed `contracts/*/gen/**` artifacts drift from a clean                          regeneration of the IDL"
                    .into(),
            });
            false
        }
    };
    if strict && !parity_ok {
        violations.push(CodegenViolationRow {
            file: idl_path.to_path_buf(),
            line: 1,
            col: 1,
            rule_id: "CODEGEN_STRICT_DRIFT".into(),
            detail: "strict mode: any generated-artifact drift fails the gate".into(),
        });
    }
    let fix_hint = (!parity_ok).then(|| {
        "Discard manual edits in `contracts/*/gen/**` and regenerate cleanly.".to_string()
    });
    let next_actions = vec![AgentAction {
        id: "regen".into(),
        kind: kernel_ir::idl::telemetry::AgentActionKind::Remediate,
        label: Some("regenerate cleanly".into()),
        safe_auto: false,
        requires_approval: None,
        argv: vec![
            "lasagna".into(),
            "contract".into(),
            "codegen".into(),
            target.0.trim_start_matches("contracts.").to_string(),
        ],
        mcp: None,
    }];
    Ok(CodegenReport {
        trace_id: blake3::hash(idl_blake3.as_bytes()).as_bytes().get(0..16)
            .map(|slice| slice.try_into().unwrap_or([0u8; 16]))
            .unwrap_or([0u8; 16]),
        // The wall clock lives in the flow layer: core/ stays pure (no
        // std::time), so the flow stamps elapsed_ms around this call.
        elapsed_ms: 0,
        target,
        strict,
        idl_kind,
        idl_blake3: idl_blake3.to_string(),
        gen_blake3: fresh_gen_blake3.to_string(),
        parity_ok,
        violations,
        fix_hint,
        exit_code: if parity_ok { 0 } else { 1 },
        next_actions,
    })
}
