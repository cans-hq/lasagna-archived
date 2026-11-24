# REPO_MAP.md (Phase: P2 Skeleton & Flow)

| Unit | Kind | Phase | Mode | Depends On |
|---|---|---|---|---|
| `contracts/kernel-ir` | `contract` | `P1` | `owned` | — |
| `contracts/plugin-abi` | `contract` | `P1` | `owned` | `contracts.kernel-ir` |
| `domains/pipeline` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/plugin-registry` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/sandbox` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `domains/containment` | `kernel` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/cli` | `app` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `apps/mcp-server` | `app` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
| `platform/cache` | `platform` | `P2` | `consumer` | `contracts.kernel-ir` |
| `platform/telemetry` | `platform` | `P2` | `consumer` | `contracts.kernel-ir` |
| `frontend/web` | `frontend` | `P0` | `consumer` | `contracts.kernel-ir` |
| `infra/runtime` | `infra` | `P0` | `consumer` | — |
| `plugins/*` (11 units) | `plugin` | `P2` | `consumer` | `contracts.kernel-ir`, `contracts.plugin-abi` |
