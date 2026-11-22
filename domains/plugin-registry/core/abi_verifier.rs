use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

use super::uri_guard::RegistryError;

pub fn verify_abi_major(_host_abi: &str, _plugin_abi: &str) -> Result<(), RegistryError> {
    todo!("verify SemVer major ABI compatibility")
}

pub fn validate_command_index(_index: &PluginIndex) -> Result<(), RegistryError> {
    todo!("reject command names shadowing reserved CLI verbs")
}

pub fn find_command<'a>(_index: &'a PluginIndex, _verb: &str) -> Option<&'a IndexedCommandSpec> {
    todo!("lookup IndexedCommandSpec by verb")
}

pub fn verify_digest_hex(_actual: &[u8; 32], _expected_hex: &str) -> bool {
    todo!("constant-time hex sha256 verification") // stub-until: P3
}
