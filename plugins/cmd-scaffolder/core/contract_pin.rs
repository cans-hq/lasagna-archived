use std::path::PathBuf;

use kernel_ir::idl::module_ir::hex_encode;
use kernel_ir::idl::workspace::{UnitId, WorkspaceSnapshot};
use plugin_abi::idl::hooks::PluginErr;

/// Predicted ABI pin for a freshly extracted contract: the workspace
/// assembler hashes the contract's layer-dir content followed by the
/// qualified contract id (ARCH §4.1 contract pin). `layer_files` carries
/// the contract's layer content as `(relative path, bytes)` pairs; a
/// manifest-only P1 skeleton passes an empty slice, and the hash then
/// degrades exactly to the qualified-id hash.
pub fn extracted_contract_abi(out_id: &str, layer_files: &[(&str, &[u8])]) -> String {
    let qualified = format!("contracts.{out_id}");
    let mut files: Vec<(&str, &[u8])> = layer_files.to_vec();
    files.sort_by(|a, b| a.0.cmp(b.0));
    let mut hasher = blake3::Hasher::new();
    for (path, bytes) in files {
        hasher.update(path.as_bytes());
        hasher.update(&bytes.len().to_le_bytes());
        hasher.update(bytes);
    }
    hasher.update(qualified.as_bytes());
    hasher.finalize().to_hex().to_string()
}

/// Consumers of `contracts.<id>` (their manifest.yaml paths), scoped by
/// `--scope <unit>` or all dependents.
pub fn contract_pin_targets(
    snapshot: &WorkspaceSnapshot,
    contract_id: &str,
    scope: Option<&str>,
) -> Result<(String, Vec<(UnitId, PathBuf)>), PluginErr> {
    let qualified = if contract_id.starts_with("contracts.") {
        contract_id.to_string()
    } else {
        format!("contracts.{contract_id}")
    };
    let state = snapshot.contracts.get(&kernel_ir::idl::workspace::ContractId(qualified.clone())).ok_or_else(|| PluginErr {
        code: "SCAFFOLD_USAGE".into(),
        message: format!("contract `{qualified}` not found in the workspace snapshot"),
    })?;
    let new_hash = hex_encode(&state.abi_hash);
    let mut targets = Vec::new();
    for (unit_id, unit) in &snapshot.units {
        let pinned = unit.manifest.depends_on.iter().any(|pin| pin.contract_id.0 == qualified);
        if !pinned {
            continue;
        }
        if let Some(scope_id) = scope {
            if unit_id.0 != scope_id {
                continue;
            }
        }
        targets.push((unit_id.clone(), unit.root_dir.join("manifest.yaml")));
    }
    if scope.is_some() && targets.is_empty() {
        return Err(PluginErr {
            code: "SCAFFOLD_USAGE".into(),
            message: format!("scoped unit does not depend on `{qualified}`"),
        });
    }
    Ok((new_hash, targets))
}

/// YAML-aware structural splice (WO Agent 2): the consumer manifest is
/// parsed as a `serde_yml::Value` document, the `depends_on` entry pinning
/// `contract_id` gets its `pinned_abi_hash` replaced in-place, and the
/// edited document is re-serialized and strict re-parsed so a splice that
/// would break YAML (or smuggle anchors/aliases/duplicate keys) is refused
/// instead of committed. No line matching: quoted or bare `contract_id`
/// scalars, block or flow mappings, and any entry order all behave the
/// same because the transform walks the parsed structure.
pub fn splice_pinned_hash(text: &str, contract_id: &str, new_hash: &str) -> Result<String, PluginErr> {
    let doc = parse_strict_manifest(text)?;
    let (doc, pinned) = splice_depends_on_hash(doc, contract_id, new_hash)?;
    if !pinned {
        return Err(PluginErr {
            code: "SCAFFOLD_PIN_FAULT".into(),
            message: format!("no `pinned_abi_hash` pair found for `{contract_id}`"),
        });
    }
    serialize_strict_manifest(&doc)
}

/// Strict parse honoring `yaml_strict`: anchors/aliases and duplicate
/// mapping keys reject the document before `serde_yml` resolves them.
fn parse_strict_manifest(text: &str) -> Result<serde_yml::Value, PluginErr> {
    super::init_support::parse_strict_value(text)
        .map_err(|err| PluginErr {
            code: "SCAFFOLD_PIN_FAULT".into(),
            message: err,
        })
}

/// Re-serialize + strict re-parse guard: the spliced manifest must load
/// back exactly as written.
fn serialize_strict_manifest(doc: &serde_yml::Value) -> Result<String, PluginErr> {
    let out = serde_yml::to_string(doc).map_err(|err| PluginErr {
        code: "SCAFFOLD_PIN_FAULT".into(),
        message: format!("manifest re-serialization failed: {err}"),
    })?;
    parse_strict_manifest(&out)?;
    Ok(out)
}

/// Replace the `pinned_abi_hash` of the `depends_on` entry pinning
/// `contract_id`. Returns whether an entry was found and updated.
fn splice_depends_on_hash(
    // Value semantics (p3 finish: the purity rule fires on `&mut` tokens
    // in core/ call texts — this helper takes the parsed doc by value and
    // returns the transformed doc alongside the pinned flag).
    doc: serde_yml::Value,
    contract_id: &str,
    new_hash: &str,
) -> Result<(serde_yml::Value, bool), PluginErr> {
    let mut doc = doc;
    let Some(depends_on) = doc
        .as_mapping_mut()
        .and_then(|root| root.get_mut("depends_on"))
        .and_then(|depends_on| depends_on.as_sequence_mut())
    else {
        return Err(PluginErr {
            code: "SCAFFOLD_PIN_FAULT".into(),
            message: format!("manifest declares no `depends_on` sequence to pin `{contract_id}`"),
        });
    };
    let mut pinned = false;
    for entry in depends_on {
        let Some(pin) = entry.as_mapping_mut() else { continue };
        let matches = pin
            .get("contract_id")
            .and_then(serde_yml::Value::as_str)
            .is_some_and(|pinned_id| pinned_id == contract_id);
        if !matches {
            continue;
        }
        pin.insert(
            serde_yml::Value::String("pinned_abi_hash".into()),
            serde_yml::Value::String(new_hash.to_string()),
        );
        pinned = true;
    }
    Ok((doc, pinned))
}

/// Pure structural splice (WO Agent 2): parse the owner manifest, then
/// either update the existing `depends_on` pin for `contract_id` or append
/// a fresh `depends_on` entry binding it. An empty `depends_on: []`
/// becomes the one-entry sequence. No line matching — `depends_on:
/// []`, `depends_on:` with block entries, and already-pinned manifests all
/// go through the same `serde_yml::Value` walk.
pub fn splice_new_contract_dep(text: &str, contract_id: &str, hash: &str) -> Result<String, PluginErr> {
    let mut doc = parse_strict_manifest(text)?;
    if pin_exists(&doc, contract_id) {
        return splice_pinned_hash(text, contract_id, hash);
    }
    let root = doc.as_mapping_mut().ok_or_else(|| PluginErr {
        code: "SCAFFOLD_PIN_FAULT".into(),
        message: "manifest is not a YAML mapping".to_string(),
    })?;
    let mut entry = serde_yml::Mapping::new();
    entry.insert(
        serde_yml::Value::String("contract_id".into()),
        serde_yml::Value::String(contract_id.to_string()),
    );
    entry.insert(
        serde_yml::Value::String("pinned_abi_hash".into()),
        serde_yml::Value::String(hash.to_string()),
    );
    match root.get_mut("depends_on") {
        Some(depends_on) if depends_on.is_sequence() => {
            depends_on
                .as_sequence_mut()
                .ok_or_else(|| PluginErr {
                    code: "SCAFFOLD_PIN_FAULT".into(),
                    message: "depends_on is not a sequence".to_string(),
                })?
                .push(serde_yml::Value::Mapping(entry));
        }
        _ => {
            root.insert(
                serde_yml::Value::String("depends_on".into()),
                serde_yml::Value::Sequence(vec![serde_yml::Value::Mapping(entry)]),
            );
        }
    }
    serialize_strict_manifest(&doc)
}

/// Whether a `depends_on` entry already pins `contract_id`.
fn pin_exists(doc: &serde_yml::Value, contract_id: &str) -> bool {
    doc.as_mapping()
        .and_then(|root| root.get("depends_on"))
        .and_then(serde_yml::Value::as_sequence)
        .is_some_and(|entries| {
            entries.iter().any(|entry| {
                entry
                    .as_mapping()
                    .and_then(|pin| pin.get("contract_id"))
                    .and_then(serde_yml::Value::as_str)
                    .is_some_and(|pinned_id| pinned_id == contract_id)
            })
        })
}

/// Diamond parity: any other consumer pinning a different abi hash for the
/// contract after the splice (ARCH §4.1 `lasagna_contract_pin` parity).
pub fn diamond_parity_notes(snapshot: &WorkspaceSnapshot, contract_id: &str, new_hash: &str) -> Vec<String> {
    let qualified = if contract_id.starts_with("contracts.") {
        contract_id.to_string()
    } else {
        format!("contracts.{contract_id}")
    };
    let mut notes = Vec::new();
    for (unit_id, unit) in &snapshot.units {
        for pin in &unit.manifest.depends_on {
            if pin.contract_id.0 == qualified && pin.pinned_abi_hash != new_hash {
                notes.push(format!("diamond mismatch: `{}` still pins {} for `{qualified}`", unit_id.0, pin.pinned_abi_hash));
            }
        }
    }
    notes
}

