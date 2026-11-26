pub const ZERO_EPOCH: [u8; 32] = [0u8; 32];
pub fn epoch_from_trigger_bytes(trigger_parts: &[&[u8]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for part in trigger_parts {
        hasher.update(part);
    }
    *hasher.finalize().as_bytes()
}
pub fn mix_epoch(key: &[u8; 32], epoch: &[u8; 32]) -> [u8; 32] {
    if *epoch == ZERO_EPOCH {
        return *key;
    }
    let mixed = {
        let mut hasher = blake3::Hasher::new();
        hasher.update(key);
        hasher.update(epoch);
        *hasher.finalize().as_bytes()
    };
    mixed
}
