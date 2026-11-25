use kernel_ir::idl::config::PluginsConfig;
use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::{LockfileManifest, LockfilePluginEntry, PlatformTriple, PluginHookKind, PluginIndex, SourceUri};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RegistryFault {
    NotImplemented,
    FloatingSourceRejected(String),
    DigestMismatch { plugin_id: String },
    AbiMajorMismatch { expected: String, actual: String },
    ReservedVerbShadowed(String),
    OfflineNetworkForbidden,
    CapabilityDenied(String),
    MissingPlatformBinary { plugin_id: String, triple: PlatformTriple },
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

pub(crate) fn host_platform_triple() -> PlatformTriple {
    todo!("map std::env::consts::{ARCH, OS} to canonical PlatformTriple")
}

pub(crate) fn resolve_plugin_binary_uri(
    _id: &str,
    _entry: &LockfilePluginEntry,
    _triple: PlatformTriple,
) -> Result<SourceUri, RegistryFault> {
    todo!("resolve host PlatformTriple URL from platform_binaries or fallback to entry.source")
}

pub(crate) fn expected_plugin_sha256(_entry: &LockfilePluginEntry, _triple: PlatformTriple) -> String {
    todo!("extract host PlatformTriple #sha256:<hex> or entry.sha256")
}

pub(crate) fn validate_entry_capabilities(
    _hooks: &[PluginHookKind],
    _caps: &CapabilitySpec,
) -> Result<(), RegistryFault> {
    todo!("enforce default-deny CapabilitySpec per PluginHookKind")
}

pub(crate) fn reconcile_external_plugins(
    _cfg: &PluginsConfig,
    _lock: &LockfileManifest,
    _index: &PluginIndex,
) -> Result<(), RegistryFault> {
    todo!("verify external_enabled matches lockfile hooks, runtime, and PluginIndex commands")
}
