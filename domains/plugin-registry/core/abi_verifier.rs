use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};
use sha2::{Digest, Sha256};
use super::uri_guard::{is_reserved_verb, RegistryFault};
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(HEX[(byte >> 4) as usize] as char);
        text.push(HEX[(byte & 0x0f) as usize] as char);
    }
    text
}
pub(crate) fn decode_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    fn nibble(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = text.as_bytes();
    if bytes.len() != N * 2 {
        return None;
    }
    let mut out = [0u8; N];
    for (slot, pair) in out.iter_mut().zip(bytes.chunks_exact(2)) {
        let high = nibble(pair[0])?;
        let low = nibble(pair[1])?;
        *slot = (high << 4) | low;
    }
    Some(out)
}
pub(crate) fn sha256_digest(message: &[u8]) -> [u8; 32] {
    let digest = Sha256::digest(message);
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}
pub fn verify_digest_hex(actual: &[u8; 32], expected_hex: &str) -> bool {
    let Some(expected) = decode_hex::<32>(expected_hex) else {
        return false;
    };
    let mut difference = 0u8;
    for (actual_byte, expected_byte) in actual.iter().zip(expected.iter()) {
        difference |= actual_byte ^ expected_byte;
    }
    difference == 0
}
pub fn find_command<'a>(index: &'a PluginIndex, verb: &str) -> Option<&'a IndexedCommandSpec> {
    index.commands.iter().find(|command| command.name == verb)
}
pub(crate) fn validate_command_index(index: &PluginIndex) -> Result<(), RegistryFault> {
    let mut names: Vec<&str> = index.commands.iter().map(|command| command.name.as_str()).collect();
    names.sort_unstable();
    for pair in names.windows(2) {
        if pair[0] == pair[1] {
            return Err(RegistryFault::IoFault(format!(
                "duplicate indexed command name `{}`",
                pair[0]
            )));
        }
    }
    for command in &index.commands {
        if command.name.is_empty() {
            return Err(RegistryFault::IoFault(
                "indexed command with empty name".into(),
            ));
        }
        if is_reserved_verb(&command.name) {
            return Err(RegistryFault::ReservedVerbShadowed(command.name.clone()));
        }
        if command.plugin_id.is_empty() {
            return Err(RegistryFault::IoFault(format!(
                "indexed command `{}` has empty plugin_id",
                command.name
            )));
        }
    }
    Ok(())
}
pub(crate) fn verify_abi_major(host_abi: &str, plugin_abi: &str) -> Result<(), RegistryFault> {
    let mismatch = || RegistryFault::AbiMajorMismatch {
        expected: host_abi.to_string(),
        actual: plugin_abi.to_string(),
    };
    match (semver_major(host_abi), semver_major(plugin_abi)) {
        (Some(host_major), Some(plugin_major)) if host_major == plugin_major => Ok(()),
        _ => Err(mismatch()),
    }
}
fn semver_major(version: &str) -> Option<u64> {
    version.split('.').next().unwrap_or(version).parse().ok()
}
