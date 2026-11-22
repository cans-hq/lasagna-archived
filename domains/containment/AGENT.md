# AGENT.md — `domains/containment`

Owns L0 hard-lock integrity, L6 `--scope` diff verification, `legacy_paths` expansion blocks, non-destructive `.lasagna/quarantine/` sweeps, `.lasagna/.lock` transactional `promote`/`demote`, and `ssh-keygen -Y verify` signature checks.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **Read vs Mutate:** Use in-process `gix` for read-only diff/status; delegate checkout/commit mutations to system `git`.
- **Non-destructive sweep:** Capture `pre_blake3` and move violating/debris files to `.lasagna/quarantine/<ts>/` (never hard-delete).

## Negative Invariants
- **NEVER** import `domains/pipeline`, `domains/plugin-registry`, `domains/sandbox`, or `plugins/*`.
- **NEVER** execute `promote`/`demote` to or from a `Signed` phase without valid `.lasagna/allowed_signers` verification.
- **NEVER** run `demote --restore` without capturing `pre_restore_diff_hash`, `ArtifactRef`s, and preserving `manifest.yaml`.
- **NEVER** allow net-new files inside `legacy_paths` or out-of-scope `--output` writes without `--allow-out-of-scope-write`.
