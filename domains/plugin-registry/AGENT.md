# AGENT.md — `domains/plugin-registry`

Owns plugin/preset `SourceUri` validation, `.lasagna/plugins.idx` indexing, `lasagna.lock` SHA-256 + SemVer ABI verification, and `cmd-*` / hook dispatch.

- **Public surface (`lib.rs`):** Export `pub mod flow;` and `pub mod adapters;` ONLY. Keep `core/` and `ports/` crate-private.
- **URI law:** Require 40-char commit SHA (`github:`, `git+https:`) or `sha256:` (`https:`). Reject floating refs (`main`, `latest`, tags) with Exit 7.
- **Offline check law:** Network fetches allowed ONLY in `plugin add|fetch` and `preset add|update`. Verification pipelines run strictly offline.

## Negative Invariants
- **NEVER** import `domains/pipeline`, `domains/sandbox`, `domains/containment`, or `plugins/*`.
- **NEVER** load or execute a plugin whose SHA-256 or ABI major version mismatches `lasagna.lock` (Exit 7).
- **NEVER** allow plugin `cmd-*` registration to shadow reserved CLI verbs (`check`, `ctx`, `promote`, `demote`, `sweep`, `init`, `mcp`).
- **NEVER** put `std::fs`, `std::net`, or `unsafe` inside `core/`.
