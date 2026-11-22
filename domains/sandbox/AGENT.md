# AGENT.md — `domains/sandbox`

Owns default-deny plugin capability enforcement (`fs_read`, `fs_write`, `exec`, `net`), single-spawn batch JSON-RPC 2.0 over stdio, `env_scrub`, and `SIGKILL` timeout supervision.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **Single-spawn batching:** Send all target `ParsedModule`s in one JSON-RPC batch per plugin invocation.
- **Timeout:** Kill lingering stdio child processes at `stdio_process_timeout_ms` (`10000ms` default) and exit `7`.

## Negative Invariants
- **NEVER** import `domains/pipeline`, `domains/plugin-registry`, `domains/containment`, or `plugins/*`.
- **NEVER** spawn one stdio plugin process per file.
- **NEVER** invoke `sh -c` or pass unscrubbed `LD_*`, `DYLD_*`, `NODE_OPTIONS`, `PYTHONPATH`, `RUSTFLAGS`.
- **NEVER** allow `rule-*` or `ctx-*` hooks write, exec, or network capabilities.
