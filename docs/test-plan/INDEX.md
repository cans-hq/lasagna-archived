# LASAGNA Scenario Index

| ID | Title | Rule | Quad | Subsystem | Tier | Lang |
|---|---|---|---|---|---|---|
| `SCN-ADV-LOCK-FN-AG-001` | Tampering hard control locks triggers L0 HARD_LOCK_TAMPER and exits 6 before cache read | `HARD_LOCK_TAMPER` | `FN_evasion` | L0 | integration | agnostic |
| `SCN-ADV-LEGACY-FN-TS-002` | Dropping net-new files in legacy_paths triggers LEGACY_EXPANSION_FORBIDDEN and is quarantined by sweep | `LEGACY_EXPANSION_FORBIDDEN` | `FN_evasion` | containment | integration | typescript |
| `SCN-ADV-COLLISION-FN-TS-003` | Case collision staged in Git index caught independent of host filesystem | `CASE_COLLISION_FORBIDDEN` | `FN_evasion` | L1 | integration | typescript |
| `SCN-ADV-TIMEOUT-TP-AG-004` | Hostile or hanging stdio plugin terminated via SIGKILL process-tree kill and exits 7 | `PLUGIN_PROCESS_TIMEOUT` | `TP` | sandbox | integration | agnostic |
| `SCN-ADV-SHELL-ESCAPE-FN-TS-005` | Rogue file injected via bash redirection outside active scope triggers L6 violation and is quarantined | `SCOPE_MUTATION_ESCAPE` | `FN_evasion` | L6 | integration | typescript |
| `SCN-ADV-NAMESPACE-FN-RS-006` | Domain writing to foreign database table triggers CROSS_DOMAIN_TABLE_ACCESS | `CROSS_DOMAIN_TABLE_ACCESS` | `FN_evasion` | L4 | unit | rust |
| `SCN-CLI-SCOPE-DEFAULT-TN-AG-001` | Validation check command without --scope defaults to global workspace | `GLOBAL_SCOPE_DEFAULT` | `TN` | cli | integration | agnostic |
| `SCN-CLI-TARGET-REQ-TP-AG-002` | Target-mandatory commands promote and demote fail at parse time when target is missing | `TARGET_REQUIRED` | `TP` | cli | unit | agnostic |
| `SCN-CLI-OUT-OF-SCOPE-TP-AG-003` | --output path landing outside reporting.output_dir rejected with Exit 6 | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `TP` | containment | integration | agnostic |
| `SCN-CLI-OUT-OF-SCOPE-TN-AG-004` | --output outside reporting.output_dir passes when --allow-out-of-scope-write is passed | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `TN` | containment | integration | agnostic |
| `SCN-CLI-SARIF-BYPASS-TN-AG-005` | SARIF export bypasses pagination and writes unpaginated results to target | `SARIF_PAGINATION_BYPASS` | `TN` | cli | integration | agnostic |
| `SCN-CLI-CTX-STRIP-TN-RS-006` | Context packing executes Tier C function body stripping within BPE budget | `CTX_BODY_STRIP` | `TN` | ctx | unit | rust |
| `SCN-LIFE-PROMOTE-TP-RS-001` | Unsigned P4 promotion fails Signed approval policy gate | `SIGNATURE_REQUIRED` | `TP` | lifecycle | integration | rust |
| `SCN-LIFE-PROMOTE-TN-RS-002` | Promotion to P4 succeeds with valid SSH allowed_signers signature | `SIGNATURE_REQUIRED` | `TN` | lifecycle | integration | rust |
| `SCN-LIFE-DRIFT-TP-RS-003` | Mutating breaking signature in published P4 contract triggers CONTRACT_DRIFT_DETECTED | `CONTRACT_DRIFT_DETECTED` | `TP` | lifecycle | integration | rust |
| `SCN-LIFE-DEMOTE-DIRTY-FN-RS-004` | Demote restore on dirty working tree blocked without --force flag | `DIRTY_TREE_REQUIRES_FORCE` | `FN_evasion` | lifecycle | integration | rust |
| `SCN-LIFE-DEMOTE-RESTORE-TN-RS-005` | Demote restore with --force snapshots pre_restore_diff_hash and checks out target anchor | `DIRTY_TREE_REQUIRES_FORCE` | `TN` | lifecycle | integration | rust |
| `SCN-PIPE-PREC-TP-RS-001` | Multi-stage errors under --no-fail-fast resolve to highest precedence exit 6 over 3, 1, 4 | `PRECEDENCE_RESOLUTION` | `TP` | L6 | integration | rust |
| `SCN-PIPE-BASE-TP-RS-002` | Pre-existing baseline debt passes at P2 but net-new debt triggers immediate failure | `BASELINE_RATCHET_VIOLATION` | `TP` | L1 | integration | rust |
| `SCN-PIPE-BASE-FROZEN-TP-RS-003` | Modifying baselined files in frozen P3 units emits BASELINE_FROZEN_ERROR | `BASELINE_FROZEN_ERROR` | `TP` | L1 | integration | rust |
| `SCN-PIPE-EMPTY-TP-RS-004` | Zero-LOC source file fails Layer 1 structural check | `ZERO_LOC_FILE_FORBIDDEN` | `TP` | L1 | unit | rust |
| `SCN-PIPE-COMPILER-TP-RS-005` | L4 compiler syntax error terminates with exit code 5 | `COMPILER_DELEGATE_FAULT` | `TP` | L4 | integration | rust |
| `SCN-RULE-SLOP-TP-TS-001` | Empty catch block and dummy boolean return rejected in TypeScript adapter | `SILENT_SLOP_DETECTED` | `TP` | L2 | unit | typescript |
| `SCN-RULE-SLOP-TN-RS-002` | Explicit Result bubble-up and match arms pass L2 slop guard | `SILENT_SLOP_DETECTED` | `TN` | L2 | unit | rust |
| `SCN-RULE-PROXY-FN-RS-003` | Single-hop pass-through wrapper rejected in Rust flow layer | `PROXY_HOP_SLOP` | `FN_evasion` | L3 | unit | rust |
| `SCN-RULE-STEM-FN-GO-004` | Banned struct identifier SessionManager caught in Go core | `SEMANTIC_STEM_EVASION` | `FN_evasion` | L1 | unit | go |
| `SCN-RULE-STEM-FP-RS-005` | Comments and string literals containing banned stems pass L1 guard | `SEMANTIC_STEM_EVASION` | `FP_guard` | L1 | unit | rust |
| `SCN-RULE-LOOP-FN-TS-006` | Unbounded Promise.all map I/O rejected in TypeScript flow | `IO_IN_LOOP_DETECTED` | `FN_evasion` | L3 | unit | typescript |
| `SCN-RULE-LOOP-TN-RS-007` | Bounded chunked dispatch loop passes L3 purity guard | `IO_IN_LOOP_DETECTED` | `TN` | L3 | unit | rust |
| `SCN-RULE-CORE-FP-RS-008` | Pure non-capturing iterator transforms in core pass L3 purity guard | `CORE_IMPURE_CALL` | `FP_guard` | L3 | unit | rust |
| `SCN-RULE-PHASE-TP-PY-009` | Smuggled executable logic in P2 core rejected by stub-only-impl | `IMPL_FORBIDDEN_IN_P2` | `TP` | L3 | unit | python |
| `SCN-RULE-DAG-TP-RS-010` | Intra-domain cyclic dependency triggers Tarjan SCC DAG cycle rejection | `DAG_CYCLE_DETECTED` | `TP` | L3 | unit | rust |
| `SCN-RULE-ALIAS-FN-TS-011` | Export aliasing rejected across boundary layers | `EXPORT_ALIASING_FORBIDDEN` | `FN_evasion` | L3 | unit | typescript |
