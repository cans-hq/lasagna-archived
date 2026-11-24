use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

use super::uri_guard::{is_reserved_verb, RegistryError};

pub fn verify_abi_major(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
    let host_major = host_abi.split('.').next().unwrap_or("");
    let plugin_major = plugin_abi.split('.').next().unwrap_or("");
    if host_major.is_empty() || host_major != plugin_major {
        return Err(RegistryError::AbiMajorMismatch {
            expected: host_abi.to_string(),
            actual: plugin_abi.to_string(),
        });
    }
    Ok(())
}

pub fn validate_command_index(index: &PluginIndex) -> Result<(), RegistryError> {
    for cmd in &index.commands {
        if is_reserved_verb(&cmd.name) {
            return Err(RegistryError::ReservedVerbShadowed(cmd.name.clone()));
        }
    }
    Ok(())
}

pub fn find_command<'a>(index: &'a PluginIndex, verb: &str) -> Option<&'a IndexedCommandSpec> {
    index.commands.iter().find(|c| c.name == verb)
}

pub fn verify_digest_hex(_actual: &[u8; 32], _expected_hex: &str) -> bool {
    todo!("constant-time hex sha256 verification") // stub-until: P3
}
