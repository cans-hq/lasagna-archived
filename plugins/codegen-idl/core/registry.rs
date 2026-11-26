use std::path::Path;

pub const SUPPORTED: &[&str] = &["proto", "openapi", "jsonschema"];

/// IDL kind for a contract file, keyed by extension (the same table the
/// `assets/supported.json` fixture publishes).
pub fn kind_of(idl_path: &Path) -> Option<&'static str> {
    match idl_path.extension().and_then(|e| e.to_str())? {
        "proto" => Some("proto"),
        "yaml" | "yml" | "json" => {
            let name = idl_path.file_name().and_then(|n| n.to_str())?.to_ascii_lowercase();
            if name.contains("openapi") {
                Some("openapi")
            } else if name.contains("schema") {
                Some("jsonschema")
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn is_supported(kind: &str) -> bool {
    SUPPORTED.contains(&kind)
}
