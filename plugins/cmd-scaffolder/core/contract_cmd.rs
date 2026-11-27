use std::path::PathBuf;

use kernel_ir::idl::lifecycle::PhaseId;
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::ExitCode;

use super::repo_map::render_repo_map;
use super::scaffold_plan::{
    augment_snapshot, flag_value, lang_flag, manifest_yaml_for, plan_new_unit, usage_exit,
    REPO_MAP_REL,
};

/// `lasagna contract add <ids>... [--language <l>] [--idl <type>]`: batch-scaffold owned
/// contract units (ARCH §4.1); `extract` plans the P1 contract + the owner
/// re-pin (splice targets resolved by the flow via the IO port).
pub fn plan_contract_cmd(args: &[String], snapshot: &WorkspaceSnapshot) -> Result<Vec<(PathBuf, String)>, ExitCode> {
    let verb = args.first().map(String::as_str).unwrap_or_default();
    match verb {
        "add" => {
            // Positional ids only: skip `--flag value` pairs (a value such
            // as `proto` must never be read as a contract id).
            let mut ids: Vec<String> = Vec::new();
            let mut skip_next = false;
            for arg in &args[1..] {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if matches!(arg.as_str(), "--language" | "--lang" | "--idl") {
                    skip_next = true;
                    continue;
                }
                if arg.starts_with("--") {
                    continue;
                }
                ids.push(arg.clone());
            }
            if ids.is_empty() {
                return Err(usage_exit("contract add requires <ids>... (lasagna contract add billing-events)"));
            }
            let language = match lang_flag(args) {
                Ok(lang) => lang,
                Err(err) => return Err(usage_exit(&err.message)),
            };
            let idl = match idl_flag(args) {
                Ok(idl) => idl,
                Err(code) => return Err(code),
            };
            let mut writes = Vec::new();
            for id in &ids {
                let unit = plan_new_unit(snapshot, "contract", id, language.as_deref()).map_err(|err| usage_exit(&err.message))?;
                writes.push((unit.root_dir.join("manifest.yaml"), manifest_yaml_for(snapshot, &unit).map_err(|err| usage_exit(&err.message))?));
                if let Some(kind) = idl {
                    writes.push(idl_stub_write(id, kind));
                }
            }
            Ok(writes)
        }
        "extract" => {
            let (from, out) = (match flag_value(args, "--from") {
                Ok(value) => value,
                Err(err) => return Err(usage_exit(&err.message)),
            }, match flag_value(args, "--out") {
                Ok(value) => value,
                Err(err) => return Err(usage_exit(&err.message)),
            });
            let (Some(from_dom), Some(out_id)) = (from, out) else {
                return Err(usage_exit("contract extract requires --from <dom> --out <id> (ARCH §4.1)"));
            };
            let owner = UnitId(from_dom.clone());
            if !snapshot.units.contains_key(&owner) {
                return Err(usage_exit(&format!("contract extract source unit `{from_dom}` not found")));
            }
            let mut unit = plan_new_unit(snapshot, "contract", &out_id, None).map_err(|err| usage_exit(&err.message))?;
            unit.manifest.phase = PhaseId("P1".into());
            let mut writes = vec![(unit.root_dir.join("manifest.yaml"), manifest_yaml_for(snapshot, &unit).map_err(|err| usage_exit(&err.message))?)];
            if let Some(kind) = match idl_flag(args) {
                Ok(idl) => idl,
                Err(code) => return Err(code),
            } {
                writes.push(idl_stub_write(&out_id, kind));
            }
            let augmented = augment_snapshot(snapshot, &[unit]);
            writes.push((PathBuf::from(REPO_MAP_REL), render_repo_map(&augmented)));
            Ok(writes)
        }
        "pin" => Err(usage_exit("contract pin is dispatched by the flow (consumer pin splices)")),
        other => Err(usage_exit(&format!("unknown contract subcommand `{other}` (add|extract|pin)"))),
    }
}


/// IDL kind for a scaffolded contract stub (`--idl <type>`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IdlKind {
    Proto,
    OpenApi,
    JsonSchema,
}

impl IdlKind {
    fn file_name(&self, id: &str) -> String {
        match self {
            IdlKind::Proto => format!("{id}.proto"),
            IdlKind::OpenApi => format!("{id}-openapi.yaml"),
            IdlKind::JsonSchema => format!("{id}-schema.json"),
        }
    }

    /// Minimal valid stub for the kind, named so `codegen-idl`'s
    /// `registry::kind_of` recognises it.
    fn stub(&self, id: &str) -> String {
        match self {
            IdlKind::Proto => {
                let package = id.replace('-', "_");
                let message = id
                    .split('-')
                    .map(|part| {
                        let mut chars = part.chars();
                        match chars.next() {
                            Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                            None => String::new(),
                        }
                    })
                    .collect::<String>();
                format!(
                    "syntax = \"proto3\";\n\npackage {package};\n\n// Scaffolded contract IDL for contracts.{id}.\nmessage {message} {{}}\n"
                )
            }
            IdlKind::OpenApi => format!(
                "openapi: 3.0.3\ninfo:\n  title: {id}\n  version: 0.1.0\npaths: {{}}\n"
            ),
            IdlKind::JsonSchema => format!(
                "{{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n  \"title\": \"{id}\",\n  \"type\": \"object\",\n  \"properties\": {{}}\n}}\n"
            ),
        }
    }
}

/// `--idl <proto|openapi|jsonschema>`: selects the IDL stub scaffolded
/// alongside a new contract unit (`contracts/<id>/idl/<file>`).
pub fn idl_flag(args: &[String]) -> Result<Option<IdlKind>, ExitCode> {
    match flag_value(args, "--idl") {
        Ok(None) => Ok(None),
        Ok(Some(raw)) => match raw.as_str() {
            "proto" => Ok(Some(IdlKind::Proto)),
            "openapi" => Ok(Some(IdlKind::OpenApi)),
            "jsonschema" => Ok(Some(IdlKind::JsonSchema)),
            other => Err(usage_exit(&format!("--idl must be proto|openapi|jsonschema (got `{other}`)"))),
        },
        Err(err) => Err(usage_exit(&err.message)),
    }
}

pub fn idl_stub_write(id: &str, kind: IdlKind) -> (PathBuf, String) {
    (
        PathBuf::from(format!("contracts/{id}/idl/{}", kind.file_name(id))),
        kind.stub(id),
    )
}
