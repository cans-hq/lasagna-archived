# AGENTS.md — LASAGNA Self-Hosted Kernel Protocol

> **Zero-Context Rule:** `lasagna-cli` eats its own dogfood. Follow L0–L6 rules literally. Zero direct imports between `domains/*` or between `plugins/*`.

<!-- lasagna:begin -->
- **Active Phase:** `P3` (Behavioral Build). `contracts/*`, `apps/cli`, `domains/{containment,pipeline,plugin-registry}`, `platform/{cache,telemetry}`, `plugins/{ctx-bpe,lang-rust,lifecycle-sdd,rule-dag-purity,rule-topology}` at `P3` (complete `flow/`, `core/`, `ports/`, `adapters/`; zero stubs); `apps/mcp-server`, `domains/sandbox`, `plugins/{cmd-scaffolder,codegen-idl,lang-go,lang-python,lang-typescript,sync-harnesses}` at `P2` (complete `flow/` only; typed signatures + loud `todo!()`/`NotImplemented` stubs across all non-`flow/` executable layers); `frontend/*`, `infra/*` remain `P0`.
- **Writable in P3:** `{unit_root}/**` and `apps/**` Writable; `contracts/{unit}/**` Writable (per `lifecycle.phase_overrides.P3.write_rules`).
- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.
- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).
<!-- lasagna:end -->

## Negative Invariants
- **NEVER** hand-edit `lasagna.yaml`, `lasagna.lock`, or `.lasagna/**` once initialized.
- **NEVER** create empty files (`0-LOC`) or `.gitkeep`.
- **NEVER** author tests of any kind (`tests/**`, `*.smoke.*`, `*.unit.*`, `#[test]`) in `P0–P2` or domain-internal `tests/` below `P4`.
- **NEVER** write business logic, I/O, or non-sentinel bodies outside `flow/` during `P0–P2` (`core/`, `adapters/`, `routes/`, `workers/`, `wiring/` MUST be typed signatures + loud `todo!()` / `Err(NotImplemented)` only).
- **NEVER** add dependencies between two `domains/*` crates or two `plugins/*` crates.
- **NEVER** leak `core/` or `ports/` as `pub mod` in `domains/*/lib.rs` (only `flow` and `adapters`).
