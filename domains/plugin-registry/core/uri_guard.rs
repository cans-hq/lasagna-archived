use kernel_ir::idl::workspace::SourceUri;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegistryFault {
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

pub fn is_reserved_verb(_name: &str) -> bool {
    todo!("check whether verb is reserved")
}

pub(crate) fn parse_immutable_uri(_raw: &str) -> Result<SourceUri, RegistryFault> {
    todo!("parse github:/git+https:/https:/local: and reject floating refs") // stub-until: P3
}

pub(crate) fn validate_source_uri(_uri: &SourceUri) -> Result<(), RegistryFault> {
    todo!("validate immutable commit sha or digest on SourceUri")
}
