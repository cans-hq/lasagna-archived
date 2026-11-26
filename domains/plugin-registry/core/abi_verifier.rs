//! Pure ABI + digest verification: SemVer-major ABI compatibility, command
//! index integrity, and SHA-256 digest comparison for locked plugin artifacts.
//!
//! `lasagna.lock` pins artifacts by SHA-256, and this crate deliberately
//! carries no hash dependency besides `blake3` (the platform cache), so the
//! SHA-256 compression below is hand-rolled and pure — it was checked against
//! the FIPS 180-4 test vectors (`""`, `"abc"`, …) and python-generated
//! padding-edge inputs. Everything here is deterministic: no IO, no clock,
//! no environment reads, no panics.

use kernel_ir::idl::workspace::{IndexedCommandSpec, PluginIndex};

use super::uri_guard::{is_reserved_verb, RegistryFault};

/// SHA-256 round constants (FIPS 180-4 §4.2.2).
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Lowercase hex encoding (lockfile digests and canonical URIs).
pub(crate) fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push(HEX[(byte >> 4) as usize] as char);
        text.push(HEX[(byte & 0x0f) as usize] as char);
    }
    text
}

/// Decode exactly `N * 2` hex characters (case-insensitive) into `N` bytes;
/// `None` for wrong length or non-hex input.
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

/// SHA-256 message digest over arbitrary bytes (pure; FIPS 180-4).
pub(crate) fn sha256_digest(message: &[u8]) -> [u8; 32] {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (message.len() as u64).wrapping_mul(8);
    let mut padded: Vec<u8> = Vec::with_capacity(message.len() + 72);
    padded.extend_from_slice(message);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.chunks_exact(64) {
        compress_block(block, &mut state);
    }
    let mut digest = [0u8; 32];
    for (chunk, word) in digest.chunks_exact_mut(4).zip(state.iter()) {
        chunk.copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// One SHA-256 compression round over a 64-byte big-endian block.
fn compress_block(block: &[u8], state: &mut [u32; 8]) {
    let mut w = [0u32; 64];
    for (i, word) in w.iter_mut().take(16).enumerate() {
        let offset = i * 4;
        *word = u32::from_be_bytes([
            block[offset],
            block[offset + 1],
            block[offset + 2],
            block[offset + 3],
        ]);
    }
    for i in 16..64 {
        let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
        let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
        w[i] = w[i - 16]
            .wrapping_add(s0)
            .wrapping_add(w[i - 7])
            .wrapping_add(s1);
    }
    let mut a = state[0];
    let mut b = state[1];
    let mut c = state[2];
    let mut d = state[3];
    let mut e = state[4];
    let mut f = state[5];
    let mut g = state[6];
    let mut h = state[7];
    for i in 0..64 {
        let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choose = (e & f) ^ (!e & g);
        let temp1 = h
            .wrapping_add(s1)
            .wrapping_add(choose)
            .wrapping_add(SHA256_K[i])
            .wrapping_add(w[i]);
        let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = s0.wrapping_add(majority);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }
    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

/// Verify a computed 32-byte digest against a `sha256:<hex>`-style pin in
/// constant time over the compared bytes: the XOR-difference is folded before
/// the single equality test. Malformed pins (wrong length, non-hex) simply
/// fail — parse errors are not secret-dependent.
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

/// Look up a registered external command spec by verb (exact match — the
/// reserved-verb guard keeps kernel verbs out of the index, so a miss is a
/// miss, not a fallback into core commands).
pub fn find_command<'a>(index: &'a PluginIndex, verb: &str) -> Option<&'a IndexedCommandSpec> {
    index.commands.iter().find(|command| command.name == verb)
}

/// Reject a command index that would corrupt CLI dispatch:
/// duplicate command names, empty names or `plugin_id`s (malformed index
/// data → `IoFault`), and any command shadowing a reserved kernel verb
/// (`check`, `ctx`, `promote`, … → `ReservedVerbShadowed`, Exit 7).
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

/// Verify SemVer **major** ABI compatibility between host and plugin
/// (`abi_version` strings such as `1.0.0`, `1.x`, `0.9.0`): the majors must
/// match numerically. Unparseable majors (empty, non-numeric prefix) are
/// mismatches, never silently accepted.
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

/// Leading numeric segment of a SemVer string (`1.x` → `1`).
fn semver_major(version: &str) -> Option<u64> {
    version.split('.').next().unwrap_or(version).parse().ok()
}
