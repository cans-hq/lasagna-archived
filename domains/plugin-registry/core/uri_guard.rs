use kernel_ir::idl::workspace::SourceUri;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryError {
    NotImplemented,
    FloatingSourceRejected(String),
    DigestMismatch { plugin_id: String },
    AbiMajorMismatch { expected: String, actual: String },
    ReservedVerbShadowed(String),
    OfflineNetworkForbidden,
    IoFault(String),
}

pub const RESERVED_VERBS: &[&str] = &[
    "init", "domain", "contract", "check", "ctx", "promote", "demote", "sweep", "preset",
    "plugin", "mcp", "x",
];

pub fn is_reserved_verb(name: &str) -> bool {
    RESERVED_VERBS.contains(&name)
}

pub fn parse_immutable_uri(_raw: &str) -> Result<SourceUri, RegistryError> {
    todo!("parse github:/git+https:/https:/local: and reject floating refs") // stub-until: P3
}

pub fn validate_source_uri(uri: &SourceUri) -> Result<(), RegistryError> {
    match uri {
        SourceUri::Local { .. } | SourceUri::Https { .. } => Ok(()),
        SourceUri::GitHub { commit_sha, .. } | SourceUri::GitHttps { commit_sha, .. } => {
            if commit_sha == &[0u8; 20] {
                return Err(RegistryError::FloatingSourceRejected("zero commit sha".into()));
            }
            Ok(())
        }
    }
}
