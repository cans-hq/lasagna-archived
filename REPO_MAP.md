# REPO_MAP.md (Phase: P3)

| Unit | Kind | Phase | Mode | Depends On |
|---|---|---|---|---|
| `cache` | `platform` | `P3` | `consumer` | contracts.kernel-ir |
| `cli` | `app` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `cmd-scaffolder` | `plugin` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `codegen-idl` | `plugin` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `containment` | `kernel` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `ctx-bpe` | `plugin` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `kernel-ir` | `contract` | `P3` | `owned` | — |
| `lang-go` | `plugin` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `lang-python` | `plugin` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `lang-rust` | `plugin` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `lang-typescript` | `plugin` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `lifecycle-sdd` | `plugin` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `mcp-server` | `app` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `pipeline` | `kernel` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `plugin-abi` | `contract` | `P3` | `owned` | contracts.kernel-ir |
| `plugin-registry` | `kernel` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `rule-dag-purity` | `plugin` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `rule-topology` | `plugin` | `P3` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `runtime` | `infra` | `P0` | `consumer` | — |
| `sandbox` | `kernel` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `sync-harnesses` | `plugin` | `P2` | `consumer` | contracts.kernel-ir, contracts.plugin-abi |
| `telemetry` | `platform` | `P3` | `consumer` | contracts.kernel-ir |
| `web` | `frontend` | `P0` | `consumer` | contracts.kernel-ir |
