### 1. Low-Level Git Index/Checkout Reimplementation (`domains/containment/adapters/gix_worktree.rs`)
- **Bloat:** ~250 lines manually calling `gix::index::File::dangerously_push_entry`, `worktree_stat`, `anchor_tree_paths`, `prune_post_anchor_leftovers`, `write_blob_file`, `write_symlink`, and `move_file` cross-device fallback.
- **Replace with:** System `git` (`git checkout <sha> -- <path>`, `git clean`, `git status --porcelain=v1 -z`) — your own `AGENT.md` already says mutations go to `git`. Keep `gix` strictly for read-only `head_sha` / `diff_names`, or drop `gix` entirely if `git status -z` fits your SLA.

### 2. Custom Static-Analysis Engine Reimplementing Linters (`plugins/rule-dag-purity`, `plugins/rule-topology`, `plugins/lang-*/assets/*.scm`)
- **Bloat:** Maintaining 4 custom `.scm` query suites + ~1,000 lines of naive substring/regex heuristics:
  - `sql_verb_table()` splitting SQL strings on `' '` → breaks on CTEs, subqueries, multiline strings.
  - `cognitive_complexity()` counting `+ - * / %` binary expressions.
  - `error_erasure()` / `silent_slop()` doing `.contains(".ok()")` / `let _ =`.
  - `rule_of_three_clones()` stripping `//` comments and counting whitespace-split words `>= 40`.
  - `unpinned_dependency_gate()` and `stale_feature_flag_gate()` hand-parsing `Cargo.toml`, `pyproject.toml`, `go.mod` line-by-line with `split_once('=')`.
- **Replace with:**
  - **SQL parsing:** `sqlparser` crate (proper AST table & DDL extraction).
  - **Manifests & semver:** `cargo_toml` / `toml` + `semver` crates (kills all 4 hand-rolled manifest/dependency parsers).
  - **Lints & complexity:** Delegate to native linters you *already spawn* in L4 (`clippy`, `ruff`, `eslint`, `golangci-lint` with `depguard` / `gocognit` / `errcheck` / `unused`) instead of duplicating weak regex copies in L2/L3.
  - **Contract diffing:** `buf breaking` (Proto) / `oasdiff` (OpenAPI) / `rustdoc` JSON diff instead of `compute_contract_diff`'s byte-level diff.
  - **AST matching:** `ast-grep-core` if you keep custom structural rules.

### 3. Bespoke YAML Strict Validator (`apps/cli/cli.wiring.rs`)
- **Bloat:** `enforce_yaml_strict()` and `find_duplicate_key()` hand-parsing indentation stacks, `#` comments, `-` lists, and `{k: v}` flow maps. Easily fooled by multiline strings or quoted colons.
- **Replace with:** `saphyr` / `saphyr-parser` (streaming YAML 1.2 parser emitting `Alias`, `Anchor`, and mapping events) or `serde_yaml_ng` + `serde_ignored`.

### 4. Reimplemented Workspace Primitives Across Crates
You already depend on or specify several crates in `docs/lasagna-cli.architecture.md §1.2` that aren't actually wired up yet:

| Hand-Rolled Code | Where | Replace With |
|---|---|---|
| Tarjan SCC + BFS reachability over `Vec<Vec<usize>>` | `plugins/rule-dag-purity/core/dag.rs` (`has_domain_cycles`) | `petgraph` (`tarjan_scc`, `Bfs`, `DiGraphMap`) |
| Exponential backtracking glob matcher (`lit_go`) | `contracts/plugin-abi/idl/hooks.rs` (`glob_match`) | `globset` (already in `Cargo.toml`) |
| 4× copy-pasted `walk_manifests` / `collect_unit_files` BFS walkers | `lang-{go,python,typescript,rust}/adapters/`, `cli.wiring.rs` | `ignore` crate (`WalkBuilder` — `.gitignore`-aware, parallel, depth-bounded) |
| 4× copy-pasted `atomic_write` + `rename_with_backoff` | `file_stage.rs`, `gix_worktree.rs`, `audit_jsonl.rs`, `fs_registry.rs` | `tempfile::NamedTempFile::persist` + `backon` (if retry needed) |
| Raw `unsafe { libc::flock(...) }` + Windows `create_new` lock | `gix_worktree.rs` | `std::fs::File::try_lock` (stable in Rust 1.89) or `fs4` / `fd-lock` |
| 6× copy-pasted hex encode/decode functions | `module_ir.rs`, `abi_verifier.rs`, `screens.rs`, `footer.rs`, `cli.wiring.rs`, `dag.rs` | `hex` crate (or `blake3::Hash::to_hex`) |
| Manual `{var}` string replacement (`synthesize_filename`, `{unit_root}`) | `cli.wiring.rs`, `guard_scope.rs`, `cmd-scaffolder` | `minijinja` (already planned in §1.2) |
| Child process timeout polling + `kill()` loops | `stdio_sandbox.rs`, `gix_worktree.rs` | `wait-timeout` crate (or `tokio::process` + `timeout`) |
| `bincode` + manual size-cap + 3-dir cache sharding | `platform/cache/adapters/fs_store.rs` | `cacache` or `redb` (atomic, bounded, zero-boilerplate KV/CAS) |

### 5. Hand-Rolled Telemetry, Tables & ANSI Stripping (`platform/telemetry/`)
- **Bloat:**
  - `strip_ansi_escapes()` state machine in `footer.rs` (~40 lines of byte-scanning).
  - `screens.rs` (~650 lines of manual `{:<44}` padding, `group_thousands`, `k_label`, border drawing).
  - Manual SARIF 2.1.0 `serde_json::json!` assembly in `sarif.rs` and `audit_jsonl.rs`.
- **Replace with:**
  - `strip-ansi-escapes` (or `anstyle`)
  - `comfy-table` or `tabled`
  - `serde-sarif` (typed SARIF 2.1.0 schema structs instead of untyped `json!({})`)
  - `tracing` + `tracing-subscriber` (JSON layer) instead of hand-rolled `TraceSpan` / `AuditEvent` JSONL appenders.

### 6. Custom Stdio JSON-RPC Sandbox & MCP Server (`domains/sandbox/`, `apps/mcp-server/`)
- **Bloat:** Custom `wire_codec.rs`, `Session` thread-reader + `mpsc` timeout framing, custom `apps/mcp-server` JSON-RPC loop, and custom URI/lockfile/binary-downloader scheme (`domains/plugin-registry`).
- **Replace with:**
  - `rmcp` (official Rust MCP SDK) for `apps/mcp-server`.
  - `wait-timeout` + `serde_json::Deserializer::from_reader` for stdio plugin RPC (if you even need external stdio plugins at all — currently `plugins: {}` in `lasagna.lock`).
  - Consider `jsonschema` crate for validating plugin/config schemas instead of custom validator functions.

### 7. Custom Test-Plan Linter & Mutation Harness (`justfile`, `docs/test-plan/`)
- **Bloat:** ~100-line embedded Python validator in `justfile` cross-checking JSON fields, plus a planned custom `--features deslopify-mutants` mutant runner (`harness.json`).
- **Replace with:**
  - `jsonschema` (CLI or crate) against `catalogue.schema.json` instead of duplicating schema checks in Python.
  - `cargo-mutants` instead of maintaining manual mutant kill-switches.
  - `assert_cmd` + `insta` + `tempfile` for E2E/screen snapshot tests.

### Quick Architectural Cut
The single biggest bloat multiplier isn't a missing crate — it's **11 internal crates (`plugins/*`, `domains/*`) communicating via a hand-rolled JSON-RPC/Value-bag ABI (`cfg: &serde_json::Value` parsed redundantly in every plugin)** while statically compiled into the same binary. Calling `serde_json::to_value(&snap)` in `global_rule_config()` just so `rule-dag-purity` and `rule-topology` can `.get("units").and_then(Value::as_object)` it back out is pure serialization tax and glue code. Passing typed `&WorkspaceSnapshot` directly (or flattening built-in plugins into modules until external ABI stability is actually needed) deletes thousands of lines of `Value` unpacking.
