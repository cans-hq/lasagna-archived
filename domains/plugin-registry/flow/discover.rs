use std::path::Path;

use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

use crate::core::abi_verifier::{find_command, validate_command_index, verify_abi_major};
use crate::core::uri_guard::RegistryError;
use crate::ports::registry_io::LockfileStorePort;

pub fn load_verified_index(
    store: &dyn LockfileStorePort,
    index_path: &Path,
) -> Result<PluginIndex, RegistryError> {
    let index = store.read_index(index_path)?;
    validate_command_index(&index)?;
    Ok(index)
}

pub fn route_external_command<'a>(
    index: &'a PluginIndex,
    verb: &str,
) -> Option<&'a IndexedCommandSpec> {
    find_command(index, verb)
}

pub fn check_plugin_abi(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryError> {
    verify_abi_major(host_abi, plugin_abi)
}
