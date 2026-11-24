# AGENT.md — `domains/pipeline`

Owns the L0–L6 fail-fast verification pipeline, `WorkspaceSnapshot` assembly, `rayon` worker orchestration, and native `tree-sitter` CST query pool.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **Zero hardcoded stacks:** Never hardcode language syntax, lifecycle phase names, or rule logic; dispatch via `contracts/plugin-abi`.
- **Latency SLA:** L0–L2 `< 35ms`, L3 warm `< 50ms` (50k LOC). Use `gix` for read-only repo state, thread-local `tree-sitter::Parser`s, and bounded `l4_l5_max_workers`.

## Negative Invariants
- **NEVER** import `domains/plugin-registry`, `domains/sandbox`, `domains/containment`, or `plugins/*`.
- **NEVER** execute `sh -c` / `bash -c` for compiler or test delegates.
- **NEVER** run `std::fs`, `std::net`, `std::env`, `unsafe`, or `unwrap()` inside `core/`.
- **NEVER** leak next-phase lookahead rules into `check`; evaluate strictly `manifest.phase` (cumulative `P0..P_k`).
