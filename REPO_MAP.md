# REPO_MAP.md (Phase: P0 Discovery)

| Unit | Kind | Phase | Mode | Depends On |
|---|---|---|---|---|
| `contracts/kernel-ir` | `contract` | `P0` | `owned` | — |
| `contracts/plugin-abi` | `contract` | `P0` | `owned` | `contracts.kernel-ir` |
| `domains/pipeline` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/plugin-registry` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/sandbox` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/containment` | `kernel` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/cli` | `app` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/mcp-server` | `app` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `platform/cache` | `platform` | `P0` | `consumer` | `contracts.kernel-ir` |
| `platform/telemetry` | `platform` | `P0` | `consumer` | `contracts.kernel-ir` |
| `frontend/web` | `frontend` | `P0` | `consumer` | `contracts.kernel-ir` |
| `infra/runtime` | `infra` | `P0` | `consumer` | — |
| `plugins/*` (11 units) | `plugin` | `P0` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
