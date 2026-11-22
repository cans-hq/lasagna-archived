# AGENTS.md — LASAGNA Self-Hosted Kernel Protocol

> **Zero-Context Rule:** `lasagna-cli` eats its own dogfood. Follow L0–L6 rules literally. Zero direct imports between `domains/*` or between `plugins/*`.

<!-- lasagna:begin -->
- **Active Phase:** `P2` (Skeleton & Flow). `contracts/*` at `P1`; `domains/*`, `plugins/*`, `apps/*`, `platform/*` at `P2` (complete `flow/`, typed signatures + loud `todo!()`/`NotImplemented` stubs only in `core/`, concrete + fake `adapters/`, zero tests anywhere); `frontend/*`, `infra/*` remain `P0`.
- **Writable in P2:** `{unit_root}/**` and `apps/**` Writable; `contracts/{unit}/**` AdditiveContractOnly (per `lifecycle.phase_overrides.P2.write_rules`).
- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.
- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).
<!-- lasagna:end -->

## Negative Invariants
- **NEVER** hand-edit `lasagna.yaml`, `lasagna.lock`, or `.lasagna/**` once initialized.
- **NEVER** create empty files (`0-LOC`) or `.gitkeep`.
- **NEVER** author tests of any kind (`tests/**`, `*.smoke.*`, `*.unit.*`, `#[test]`) in `P0–P2` or domain-internal `tests/` below `P4`.
- **NEVER** write business logic or non-sentinel bodies inside `core/` during `P0–P2` (typed signatures + loud `todo!()` / `Err(NotImplemented)` only).
- **NEVER** add dependencies between two `domains/*` crates or two `plugins/*` crates.
- **NEVER** leak `core/` or `ports/` as `pub mod` in `domains/*/lib.rs` (only `flow` and `adapters`).
