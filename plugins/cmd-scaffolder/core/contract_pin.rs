use std::path::PathBuf;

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
    let new_hash = state.abi_hash.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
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

/// YAML-aware splice: replace the `pinned_abi_hash` paired with
/// `contract_id: contracts.<id>` in a consumer manifest, preserving file
/// format. The `contract_id` scalar may be bare or quoted (single/double)
/// and the pair may sit in a block mapping or an inline flow mapping
/// (`- { contract_id: ..., pinned_abi_hash: "..." }`). The document is
/// parsed with `serde_yml` before and after the edit so a splice that
/// would break YAML is refused instead of committed.
pub fn splice_pinned_hash(text: &str, contract_id: &str, new_hash: &str) -> Result<String, PluginErr> {
    parse_yaml(text)?;
    let mut out: Vec<String> = Vec::new();
    let mut lines = text.lines().peekable();
    let mut spliced = false;
    while let Some(line) = lines.next() {
        if contract_id_on_line(line).as_deref() != Some(contract_id) {
            out.push(line.to_string());
            continue;
        }
        if line.contains("pinned_abi_hash:") {
            out.push(splice_hash_on_line(line, new_hash));
            spliced = true;
            continue;
        }
        let next_is_pin = lines
            .peek()
            .is_some_and(|next| next.trim_start().starts_with("pinned_abi_hash:"));
        if next_is_pin {
            let next = lines.next().unwrap_or_default();
            out.push(line.to_string());
            out.push(splice_hash_on_line(next, new_hash));
            spliced = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !spliced {
        return Err(PluginErr {
            code: "SCAFFOLD_PIN_FAULT".into(),
            message: format!("no `pinned_abi_hash` pair found for `{contract_id}`"),
        });
    }
    let mut result = out.join("\n");
    if text.ends_with('\n') {
        result.push('\n');
    }
    parse_yaml(&result)?;
    Ok(result)
}

fn parse_yaml(text: &str) -> Result<(), PluginErr> {
    serde_yml::from_str::<serde_yml::Value>(text).map_err(|err| PluginErr {
        code: "SCAFFOLD_PIN_FAULT".into(),
        message: format!("manifest is not valid YAML: {err}"),
    })?;
    Ok(())
}

/// The `contract_id` scalar on a line, unquoted: `contract_id:
/// "contracts.x"` and `{ contract_id: contracts.x, ... }` both yield
/// `contracts.x`. Returns `None` when the line carries no `contract_id:`
/// key.
fn contract_id_on_line(line: &str) -> Option<String> {
    let key = line.find("contract_id:")?;
    let rest = line[key + "contract_id:".len()..].trim_start();
    scalar_value(rest)
}

/// A YAML scalar at the start of `rest`: quoted (single/double) or bare
/// (terminated by `,`, `}`, or whitespace).
fn scalar_value(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    let first = rest.chars().next()?;
    if first == '"' || first == '\'' {
        let end = rest[1..].find(first)?;
        return Some(rest[1..1 + end].to_string());
    }
    let end = rest
        .find(|c: char| c == ',' || c == '}' || c.is_whitespace())
        .unwrap_or(rest.len());
    let value = &rest[..end];
    if value.is_empty() {
        return None;
    }
    Some(value.to_string())
}

/// Replace the hash literal on a `pinned_abi_hash:` line while preserving
/// the leading indent and any trailing tail (inline `}` form). Handles
/// quoted and bare old values; a missing value gets a quoted one appended.
fn splice_hash_on_line(line: &str, new_hash: &str) -> String {
    let Some(start) = line.find("pinned_abi_hash:") else { return line.to_string() };
    let head = &line[..start];
    let rest = &line[start + "pinned_abi_hash:".len()..];
    let value_start = rest.len() - rest.trim_start().len();
    let value_rest = &rest[value_start..];
    if value_rest.is_empty() {
        return format!("{head}pinned_abi_hash: \"{new_hash}\"");
    }
    let first = value_rest.chars().next().unwrap_or('"');
    if first == '"' || first == '\'' {
        let Some(close) = value_rest[1..].find(first) else {
            return format!("{head}pinned_abi_hash: \"{new_hash}\"");
        };
        let tail = &value_rest[1 + close + 1..];
        return format!("{head}pinned_abi_hash: \"{new_hash}\"{tail}");
    }
    let end = value_rest
        .find(|c: char| c == ',' || c == '}' || c.is_whitespace())
        .unwrap_or(value_rest.len());
    let tail = &value_rest[end..];
    format!("{head}pinned_abi_hash: \"{new_hash}\"{tail}")
}

/// Pure text splice: append a `depends_on` entry binding the owner to a
/// newly extracted contract (block form when expanding `[]`).
pub fn splice_new_contract_dep(text: &str, contract_id: &str, hash: &str) -> Result<String, PluginErr> {
    if text.lines().any(|line| contract_id_on_line(line).as_deref() == Some(contract_id)) {
        return splice_pinned_hash(text, contract_id, hash);
    }
    let entry = format!("  - {{ contract_id: {contract_id}, pinned_abi_hash: \"{hash}\" }}");
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut spliced = false;
    if let Some(idx) = lines.iter().position(|line| line.trim() == "depends_on: []") {
        lines[idx] = "depends_on:".into();
        lines.insert(idx + 1, entry);
        spliced = true;
    } else if let Some(idx) = lines.iter().position(|line| line.trim_end() == "depends_on:") {
        lines.insert(idx + 1, entry);
        spliced = true;
    }
    if !spliced {
        return Err(PluginErr {
            code: "SCAFFOLD_PIN_FAULT".into(),
            message: format!("no `depends_on:` block found to bind `{contract_id}`"),
        });
    }
    let mut result = lines.join("\n");
    if text.ends_with('\n') {
        result.push('\n');
    }
    Ok(result)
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

