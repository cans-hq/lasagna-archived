# AGENTS.md — LASAGNA Self-Hosted Kernel Protocol

> **Zero-Context Rule:** `lasagna-cli` eats its own dogfood. Follow L0–L6 rules literally. Zero direct imports between `domains/*` or between `plugins/*`.

<!-- lasagna:begin -->
- **Active Phase:** `P1` (Contract). `contracts/kernel-ir` + `contracts/plugin-abi` crates live (IDL types, 7 plugin traits, JSON-RPC wire); `domains/*`, `plugins/*`, `apps/*`, `platform/*`, `frontend/*`, `infra/*` remain P0 with zero code files.
- **Writable in P1:** `contracts/{unit}/**` and root `Cargo.toml` (per `lifecycle.phase_overrides.P1.write_rules`); `domains/**`, `apps/**`, `plugins/**` Forbidden.
- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.
- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).
<!-- lasagna:end -->

## Negative Invariants
- **NEVER** hand-edit `lasagna.yaml`, `lasagna.lock`, or `.lasagna/**` once initialized.
- **NEVER** create empty files (`0-LOC`) or `.gitkeep`.
- **NEVER** add dependencies between two `domains/*` crates or two `plugins/*` crates.
- **NEVER** leak `core/` or `ports/` as `pub mod` in `domains/*/lib.rs` (only `flow` and `adapters`).
