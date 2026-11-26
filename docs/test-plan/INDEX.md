# LASAGNA Scenario Index

| ID | Title | Rule | Quad | Subsystem | Tier | Lang |
|---|---|---|---|---|---|---|
| `SCN-ADV-LOCK-FN-AG-001` | Tampering hard control locks triggers L0 HARD_LOCK_TAMPER and exits 6 before cache read | `HARD_LOCK_TAMPER` | `FN_evasion` | L0 | integration | agnostic |
| `SCN-ADV-LEGACY-FN-TS-002` | Dropping net-new files in legacy_paths triggers LEGACY_EXPANSION_FORBIDDEN and is quarantined by sweep | `LEGACY_EXPANSION_FORBIDDEN` | `FN_evasion` | containment | integration | typescript |
| `SCN-ADV-COLLISION-FN-TS-003` | Case collision staged in Git index caught independent of host filesystem | `CASE_COLLISION_FORBIDDEN` | `FN_evasion` | L1 | integration | typescript |
| `SCN-ADV-TIMEOUT-TP-AG-004` | Hostile hanging stdio plugin terminated via SIGKILL process-tree kill and exits 7 (locked registry entry) | `PLUGIN_PROCESS_TIMEOUT` | `TP` | sandbox | integration | agnostic |
| `SCN-ADV-SHELL-ESCAPE-FN-TS-005` | Rogue file injected via bash redirection outside active scope triggers L6 violation and is quarantined | `SCOPE_MUTATION_ESCAPE` | `FN_evasion` | L6 | integration | typescript |
| `SCN-ADV-NAMESPACE-FN-RS-006` | Domain writing to a foreign database table triggers CROSS_DOMAIN_TABLE_ACCESS at L3 | `CROSS_DOMAIN_TABLE_ACCESS` | `FN_evasion` | L3 | unit | rust |
| `SCN-CLI-SCOPE-DEFAULT-TN-AG-001` | Validation check command without --scope defaults to global workspace | `GLOBAL_SCOPE_DEFAULT` | `TN` | cli | integration | agnostic |
| `SCN-CLI-TARGET-REQ-TP-AG-002` | Target-mandatory commands promote and demote fail at parse time when target is missing | `TARGET_REQUIRED` | `TP` | cli | unit | agnostic |
| `SCN-CLI-OUT-OF-SCOPE-TP-AG-003` | --output path landing outside reporting.output_dir rejected with Exit 6 | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `TP` | containment | integration | agnostic |
| `SCN-CLI-OUT-OF-SCOPE-TN-AG-004` | --output outside reporting.output_dir passes when --allow-out-of-scope-write is passed | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `TN` | containment | integration | agnostic |
| `SCN-CLI-SARIF-BYPASS-TN-AG-005` | SARIF export bypasses pagination and writes unpaginated results to target | `SARIF_PAGINATION_BYPASS` | `TN` | cli | integration | agnostic |
| `SCN-CLI-CTX-STRIP-TN-RS-006` | Context packing executes Tier C function body stripping within BPE budget | `CTX_BODY_STRIP` | `TN` | ctx | unit | rust |
| `SCN-CMP-TP-CROSS_DOMAIN_IMPORT-RS` | CROSS_DOMAIN_IMPORT TP completeness cell | `CROSS_DOMAIN_IMPORT` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-CROSS_DOMAIN_IMPORT-RS` | CROSS_DOMAIN_IMPORT TN completeness cell | `CROSS_DOMAIN_IMPORT` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-CROSS_DOMAIN_IMPORT-RS` | CROSS_DOMAIN_IMPORT FP_guard completeness cell | `CROSS_DOMAIN_IMPORT` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-CROSS_DOMAIN_IMPORT-RS` | CROSS_DOMAIN_IMPORT FN_evasion completeness cell | `CROSS_DOMAIN_IMPORT` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-DAG_CYCLE_DETECTED-RS` | DAG_CYCLE_DETECTED TP completeness cell | `DAG_CYCLE_DETECTED` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-DAG_CYCLE_DETECTED-RS` | DAG_CYCLE_DETECTED TN completeness cell | `DAG_CYCLE_DETECTED` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-DAG_CYCLE_DETECTED-RS` | DAG_CYCLE_DETECTED FP_guard completeness cell | `DAG_CYCLE_DETECTED` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-DAG_CYCLE_DETECTED-RS` | DAG_CYCLE_DETECTED FN_evasion completeness cell | `DAG_CYCLE_DETECTED` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-LEGACY_IMPORT_CONTAGION-RS` | LEGACY_IMPORT_CONTAGION TP completeness cell | `LEGACY_IMPORT_CONTAGION` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-LEGACY_IMPORT_CONTAGION-RS` | LEGACY_IMPORT_CONTAGION TN completeness cell | `LEGACY_IMPORT_CONTAGION` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-LEGACY_IMPORT_CONTAGION-RS` | LEGACY_IMPORT_CONTAGION FP_guard completeness cell | `LEGACY_IMPORT_CONTAGION` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-LEGACY_IMPORT_CONTAGION-RS` | LEGACY_IMPORT_CONTAGION FN_evasion completeness cell | `LEGACY_IMPORT_CONTAGION` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-PRE_SHIP_COMPAT_SHIM-RS` | PRE_SHIP_COMPAT_SHIM TP completeness cell | `PRE_SHIP_COMPAT_SHIM` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-PRE_SHIP_COMPAT_SHIM-RS` | PRE_SHIP_COMPAT_SHIM TN completeness cell | `PRE_SHIP_COMPAT_SHIM` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-PRE_SHIP_COMPAT_SHIM-RS` | PRE_SHIP_COMPAT_SHIM FP_guard completeness cell | `PRE_SHIP_COMPAT_SHIM` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-PRE_SHIP_COMPAT_SHIM-RS` | PRE_SHIP_COMPAT_SHIM FN_evasion completeness cell | `PRE_SHIP_COMPAT_SHIM` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-PRE_SHIP_WIRE_ALIAS-RS` | PRE_SHIP_WIRE_ALIAS TP completeness cell | `PRE_SHIP_WIRE_ALIAS` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-PRE_SHIP_WIRE_ALIAS-RS` | PRE_SHIP_WIRE_ALIAS TN completeness cell | `PRE_SHIP_WIRE_ALIAS` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-PRE_SHIP_WIRE_ALIAS-RS` | PRE_SHIP_WIRE_ALIAS FP_guard completeness cell | `PRE_SHIP_WIRE_ALIAS` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-PRE_SHIP_WIRE_ALIAS-RS` | PRE_SHIP_WIRE_ALIAS FN_evasion completeness cell | `PRE_SHIP_WIRE_ALIAS` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-SILENT_SLOP_DETECTED-RS` | SILENT_SLOP_DETECTED TP completeness cell | `SILENT_SLOP_DETECTED` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-SILENT_SLOP_DETECTED-RS` | SILENT_SLOP_DETECTED TN completeness cell | `SILENT_SLOP_DETECTED` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-SILENT_SLOP_DETECTED-RS` | SILENT_SLOP_DETECTED FP_guard completeness cell | `SILENT_SLOP_DETECTED` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-SILENT_SLOP_DETECTED-RS` | SILENT_SLOP_DETECTED FN_evasion completeness cell | `SILENT_SLOP_DETECTED` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-PROXY_HOP_SLOP-RS` | PROXY_HOP_SLOP TP completeness cell | `PROXY_HOP_SLOP` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-PROXY_HOP_SLOP-RS` | PROXY_HOP_SLOP TN completeness cell | `PROXY_HOP_SLOP` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-PROXY_HOP_SLOP-RS` | PROXY_HOP_SLOP FP_guard completeness cell | `PROXY_HOP_SLOP` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-PROXY_HOP_SLOP-RS` | PROXY_HOP_SLOP FN_evasion completeness cell | `PROXY_HOP_SLOP` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-EXPORT_ALIASING_FORBIDDE-RS` | EXPORT_ALIASING_FORBIDDEN TP completeness cell | `EXPORT_ALIASING_FORBIDDEN` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-EXPORT_ALIASING_FORBIDDE-RS` | EXPORT_ALIASING_FORBIDDEN TN completeness cell | `EXPORT_ALIASING_FORBIDDEN` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-EXPORT_ALIASING_FORBIDDE-RS` | EXPORT_ALIASING_FORBIDDEN FP_guard completeness cell | `EXPORT_ALIASING_FORBIDDEN` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-EXPORT_ALIASING_FORBIDDE-RS` | EXPORT_ALIASING_FORBIDDEN FN_evasion completeness cell | `EXPORT_ALIASING_FORBIDDEN` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-COGNITIVE_COMPLEXITY_EXC-RS` | COGNITIVE_COMPLEXITY_EXCEEDED TP completeness cell | `COGNITIVE_COMPLEXITY_EXCEEDED` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-COGNITIVE_COMPLEXITY_EXC-RS` | COGNITIVE_COMPLEXITY_EXCEEDED TN completeness cell | `COGNITIVE_COMPLEXITY_EXCEEDED` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-COGNITIVE_COMPLEXITY_EXC-RS` | COGNITIVE_COMPLEXITY_EXCEEDED FP_guard completeness cell | `COGNITIVE_COMPLEXITY_EXCEEDED` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-COGNITIVE_COMPLEXITY_EXC-RS` | COGNITIVE_COMPLEXITY_EXCEEDED FN_evasion completeness cell | `COGNITIVE_COMPLEXITY_EXCEEDED` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-ERROR_ERASURE-RS` | ERROR_ERASURE TP completeness cell | `ERROR_ERASURE` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-ERROR_ERASURE-RS` | ERROR_ERASURE TN completeness cell | `ERROR_ERASURE` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-ERROR_ERASURE-RS` | ERROR_ERASURE FP_guard completeness cell | `ERROR_ERASURE` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-ERROR_ERASURE-RS` | ERROR_ERASURE FN_evasion completeness cell | `ERROR_ERASURE` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-IO_IN_LOOP_DETECTED-RS` | IO_IN_LOOP_DETECTED TP completeness cell | `IO_IN_LOOP_DETECTED` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-IO_IN_LOOP_DETECTED-RS` | IO_IN_LOOP_DETECTED TN completeness cell | `IO_IN_LOOP_DETECTED` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-IO_IN_LOOP_DETECTED-RS` | IO_IN_LOOP_DETECTED FP_guard completeness cell | `IO_IN_LOOP_DETECTED` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-IO_IN_LOOP_DETECTED-RS` | IO_IN_LOOP_DETECTED FN_evasion completeness cell | `IO_IN_LOOP_DETECTED` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-PREMATURE_TESTS-RS` | PREMATURE_TESTS TP completeness cell | `PREMATURE_TESTS` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-PREMATURE_TESTS-RS` | PREMATURE_TESTS TN completeness cell | `PREMATURE_TESTS` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-PREMATURE_TESTS-RS` | PREMATURE_TESTS FP_guard completeness cell | `PREMATURE_TESTS` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-PREMATURE_TESTS-RS` | PREMATURE_TESTS FN_evasion completeness cell | `PREMATURE_TESTS` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-PREMATURE_DOMAIN_TESTS-RS` | PREMATURE_DOMAIN_TESTS TP completeness cell | `PREMATURE_DOMAIN_TESTS` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-PREMATURE_DOMAIN_TESTS-RS` | PREMATURE_DOMAIN_TESTS TN completeness cell | `PREMATURE_DOMAIN_TESTS` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-PREMATURE_DOMAIN_TESTS-RS` | PREMATURE_DOMAIN_TESTS FP_guard completeness cell | `PREMATURE_DOMAIN_TESTS` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-PREMATURE_DOMAIN_TESTS-RS` | PREMATURE_DOMAIN_TESTS FN_evasion completeness cell | `PREMATURE_DOMAIN_TESTS` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-CORE_IMPURE_CALL-RS` | CORE_IMPURE_CALL TP completeness cell | `CORE_IMPURE_CALL` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-CORE_IMPURE_CALL-RS` | CORE_IMPURE_CALL TN completeness cell | `CORE_IMPURE_CALL` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-CORE_IMPURE_CALL-RS` | CORE_IMPURE_CALL FP_guard completeness cell | `CORE_IMPURE_CALL` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-CORE_IMPURE_CALL-RS` | CORE_IMPURE_CALL FN_evasion completeness cell | `CORE_IMPURE_CALL` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-CORE_IMPURE_SIGNATURE-RS` | CORE_IMPURE_SIGNATURE TP completeness cell | `CORE_IMPURE_SIGNATURE` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-CORE_IMPURE_SIGNATURE-RS` | CORE_IMPURE_SIGNATURE TN completeness cell | `CORE_IMPURE_SIGNATURE` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-CORE_IMPURE_SIGNATURE-RS` | CORE_IMPURE_SIGNATURE FP_guard completeness cell | `CORE_IMPURE_SIGNATURE` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-CORE_IMPURE_SIGNATURE-RS` | CORE_IMPURE_SIGNATURE FN_evasion completeness cell | `CORE_IMPURE_SIGNATURE` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-PREMATURE_CACHING-RS` | PREMATURE_CACHING TP completeness cell | `PREMATURE_CACHING` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-PREMATURE_CACHING-RS` | PREMATURE_CACHING TN completeness cell | `PREMATURE_CACHING` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-PREMATURE_CACHING-RS` | PREMATURE_CACHING FP_guard completeness cell | `PREMATURE_CACHING` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-PREMATURE_CACHING-RS` | PREMATURE_CACHING FN_evasion completeness cell | `PREMATURE_CACHING` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-SILENT_RESILIENCE-RS` | SILENT_RESILIENCE TP completeness cell | `SILENT_RESILIENCE` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-SILENT_RESILIENCE-RS` | SILENT_RESILIENCE TN completeness cell | `SILENT_RESILIENCE` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-SILENT_RESILIENCE-RS` | SILENT_RESILIENCE FP_guard completeness cell | `SILENT_RESILIENCE` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-SILENT_RESILIENCE-RS` | SILENT_RESILIENCE FN_evasion completeness cell | `SILENT_RESILIENCE` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-LOSSY_PRIMITIVE_TYPE-RS` | LOSSY_PRIMITIVE_TYPE TP completeness cell | `LOSSY_PRIMITIVE_TYPE` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-LOSSY_PRIMITIVE_TYPE-RS` | LOSSY_PRIMITIVE_TYPE TN completeness cell | `LOSSY_PRIMITIVE_TYPE` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-LOSSY_PRIMITIVE_TYPE-RS` | LOSSY_PRIMITIVE_TYPE FP_guard completeness cell | `LOSSY_PRIMITIVE_TYPE` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-LOSSY_PRIMITIVE_TYPE-RS` | LOSSY_PRIMITIVE_TYPE FN_evasion completeness cell | `LOSSY_PRIMITIVE_TYPE` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-IN_MEMORY_PORT_FORBIDDEN-RS` | IN_MEMORY_PORT_FORBIDDEN TP completeness cell | `IN_MEMORY_PORT_FORBIDDEN` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-IN_MEMORY_PORT_FORBIDDEN-RS` | IN_MEMORY_PORT_FORBIDDEN TN completeness cell | `IN_MEMORY_PORT_FORBIDDEN` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-IN_MEMORY_PORT_FORBIDDEN-RS` | IN_MEMORY_PORT_FORBIDDEN FP_guard completeness cell | `IN_MEMORY_PORT_FORBIDDEN` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-IN_MEMORY_PORT_FORBIDDEN-RS` | IN_MEMORY_PORT_FORBIDDEN FN_evasion completeness cell | `IN_MEMORY_PORT_FORBIDDEN` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-CROSS_DOMAIN_TABLE_ACCES-RS` | CROSS_DOMAIN_TABLE_ACCESS TP completeness cell | `CROSS_DOMAIN_TABLE_ACCESS` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-CROSS_DOMAIN_TABLE_ACCES-RS` | CROSS_DOMAIN_TABLE_ACCESS TN completeness cell | `CROSS_DOMAIN_TABLE_ACCESS` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-CROSS_DOMAIN_TABLE_ACCES-RS` | CROSS_DOMAIN_TABLE_ACCESS FP_guard completeness cell | `CROSS_DOMAIN_TABLE_ACCESS` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-CROSS_DOMAIN_TABLE_ACCES-RS` | CROSS_DOMAIN_TABLE_ACCESS FN_evasion completeness cell | `CROSS_DOMAIN_TABLE_ACCESS` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-UNBOUNDED_IO-RS` | UNBOUNDED_IO TP completeness cell | `UNBOUNDED_IO` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-UNBOUNDED_IO-RS` | UNBOUNDED_IO TN completeness cell | `UNBOUNDED_IO` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-UNBOUNDED_IO-RS` | UNBOUNDED_IO FP_guard completeness cell | `UNBOUNDED_IO` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-UNBOUNDED_IO-RS` | UNBOUNDED_IO FN_evasion completeness cell | `UNBOUNDED_IO` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-UNBOUNDED_QUERY-RS` | UNBOUNDED_QUERY TP completeness cell | `UNBOUNDED_QUERY` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-UNBOUNDED_QUERY-RS` | UNBOUNDED_QUERY TN completeness cell | `UNBOUNDED_QUERY` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-UNBOUNDED_QUERY-RS` | UNBOUNDED_QUERY FP_guard completeness cell | `UNBOUNDED_QUERY` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-UNBOUNDED_QUERY-RS` | UNBOUNDED_QUERY FN_evasion completeness cell | `UNBOUNDED_QUERY` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-NON_IDEMPOTENT_MUTATION-RS` | NON_IDEMPOTENT_MUTATION TP completeness cell | `NON_IDEMPOTENT_MUTATION` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-NON_IDEMPOTENT_MUTATION-RS` | NON_IDEMPOTENT_MUTATION TN completeness cell | `NON_IDEMPOTENT_MUTATION` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-NON_IDEMPOTENT_MUTATION-RS` | NON_IDEMPOTENT_MUTATION FP_guard completeness cell | `NON_IDEMPOTENT_MUTATION` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-NON_IDEMPOTENT_MUTATION-RS` | NON_IDEMPOTENT_MUTATION FN_evasion completeness cell | `NON_IDEMPOTENT_MUTATION` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-HIGH_CARDINALITY_TELEMET-RS` | HIGH_CARDINALITY_TELEMETRY TP completeness cell | `HIGH_CARDINALITY_TELEMETRY` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-HIGH_CARDINALITY_TELEMET-RS` | HIGH_CARDINALITY_TELEMETRY TN completeness cell | `HIGH_CARDINALITY_TELEMETRY` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-HIGH_CARDINALITY_TELEMET-RS` | HIGH_CARDINALITY_TELEMETRY FP_guard completeness cell | `HIGH_CARDINALITY_TELEMETRY` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-HIGH_CARDINALITY_TELEMET-RS` | HIGH_CARDINALITY_TELEMETRY FN_evasion completeness cell | `HIGH_CARDINALITY_TELEMETRY` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-INSECURE_DEV_SHORTCUT-RS` | INSECURE_DEV_SHORTCUT TP completeness cell | `INSECURE_DEV_SHORTCUT` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-INSECURE_DEV_SHORTCUT-RS` | INSECURE_DEV_SHORTCUT TN completeness cell | `INSECURE_DEV_SHORTCUT` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-INSECURE_DEV_SHORTCUT-RS` | INSECURE_DEV_SHORTCUT FP_guard completeness cell | `INSECURE_DEV_SHORTCUT` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-INSECURE_DEV_SHORTCUT-RS` | INSECURE_DEV_SHORTCUT FN_evasion completeness cell | `INSECURE_DEV_SHORTCUT` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-ZERO_STUBS_VIOLATED-RS` | ZERO_STUBS_VIOLATED TP completeness cell | `ZERO_STUBS_VIOLATED` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-ZERO_STUBS_VIOLATED-RS` | ZERO_STUBS_VIOLATED TN completeness cell | `ZERO_STUBS_VIOLATED` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-ZERO_STUBS_VIOLATED-RS` | ZERO_STUBS_VIOLATED FP_guard completeness cell | `ZERO_STUBS_VIOLATED` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-ZERO_STUBS_VIOLATED-RS` | ZERO_STUBS_VIOLATED FN_evasion completeness cell | `ZERO_STUBS_VIOLATED` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-DEBUG_NOISE-RS` | DEBUG_NOISE TP completeness cell | `DEBUG_NOISE` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-DEBUG_NOISE-RS` | DEBUG_NOISE TN completeness cell | `DEBUG_NOISE` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-DEBUG_NOISE-RS` | DEBUG_NOISE FP_guard completeness cell | `DEBUG_NOISE` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-DEBUG_NOISE-RS` | DEBUG_NOISE FN_evasion completeness cell | `DEBUG_NOISE` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-SHARED_MUTABLE_TEST_STAT-RS` | SHARED_MUTABLE_TEST_STATE TP completeness cell | `SHARED_MUTABLE_TEST_STATE` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-SHARED_MUTABLE_TEST_STAT-RS` | SHARED_MUTABLE_TEST_STATE TN completeness cell | `SHARED_MUTABLE_TEST_STATE` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-SHARED_MUTABLE_TEST_STAT-RS` | SHARED_MUTABLE_TEST_STATE FP_guard completeness cell | `SHARED_MUTABLE_TEST_STATE` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-SHARED_MUTABLE_TEST_STAT-RS` | SHARED_MUTABLE_TEST_STATE FN_evasion completeness cell | `SHARED_MUTABLE_TEST_STATE` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-RESIDUAL_ZOMBIE_FILE-RS` | RESIDUAL_ZOMBIE_FILE TP completeness cell | `RESIDUAL_ZOMBIE_FILE` | `TP` | L5 | unit | rust |
| `SCN-CMP-TN-RESIDUAL_ZOMBIE_FILE-RS` | RESIDUAL_ZOMBIE_FILE TN completeness cell | `RESIDUAL_ZOMBIE_FILE` | `TN` | L5 | unit | rust |
| `SCN-CMP-FPGUARD-RESIDUAL_ZOMBIE_FILE-RS` | RESIDUAL_ZOMBIE_FILE FP_guard completeness cell | `RESIDUAL_ZOMBIE_FILE` | `FP_guard` | L5 | unit | rust |
| `SCN-CMP-FNEVASION-RESIDUAL_ZOMBIE_FILE-RS` | RESIDUAL_ZOMBIE_FILE FN_evasion completeness cell | `RESIDUAL_ZOMBIE_FILE` | `FN_evasion` | L5 | unit | rust |
| `SCN-CMP-TP-DEAD_EXPORT-RS` | DEAD_EXPORT TP completeness cell | `DEAD_EXPORT` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-DEAD_EXPORT-RS` | DEAD_EXPORT TN completeness cell | `DEAD_EXPORT` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-DEAD_EXPORT-RS` | DEAD_EXPORT FP_guard completeness cell | `DEAD_EXPORT` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-DEAD_EXPORT-RS` | DEAD_EXPORT FN_evasion completeness cell | `DEAD_EXPORT` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-UNUSED_DEPENDENCY-RS` | UNUSED_DEPENDENCY TP completeness cell | `UNUSED_DEPENDENCY` | `TP` | L4 | unit | rust |
| `SCN-CMP-TN-UNUSED_DEPENDENCY-RS` | UNUSED_DEPENDENCY TN completeness cell | `UNUSED_DEPENDENCY` | `TN` | L4 | unit | rust |
| `SCN-CMP-FPGUARD-UNUSED_DEPENDENCY-RS` | UNUSED_DEPENDENCY FP_guard completeness cell | `UNUSED_DEPENDENCY` | `FP_guard` | L4 | unit | rust |
| `SCN-CMP-FNEVASION-UNUSED_DEPENDENCY-RS` | UNUSED_DEPENDENCY FN_evasion completeness cell | `UNUSED_DEPENDENCY` | `FN_evasion` | L4 | unit | rust |
| `SCN-CMP-TP-UNPINNED_DEPENDENCY_ERRO-RS` | UNPINNED_DEPENDENCY_ERROR TP completeness cell | `UNPINNED_DEPENDENCY_ERROR` | `TP` | L4 | unit | rust |
| `SCN-CMP-TN-UNPINNED_DEPENDENCY_ERRO-RS` | UNPINNED_DEPENDENCY_ERROR TN completeness cell | `UNPINNED_DEPENDENCY_ERROR` | `TN` | L4 | unit | rust |
| `SCN-CMP-FPGUARD-UNPINNED_DEPENDENCY_ERRO-RS` | UNPINNED_DEPENDENCY_ERROR FP_guard completeness cell | `UNPINNED_DEPENDENCY_ERROR` | `FP_guard` | L4 | unit | rust |
| `SCN-CMP-FNEVASION-UNPINNED_DEPENDENCY_ERRO-RS` | UNPINNED_DEPENDENCY_ERROR FN_evasion completeness cell | `UNPINNED_DEPENDENCY_ERROR` | `FN_evasion` | L4 | unit | rust |
| `SCN-CMP-TP-STALE_FEATURE_FLAG-RS` | STALE_FEATURE_FLAG TP completeness cell | `STALE_FEATURE_FLAG` | `TP` | L4 | unit | rust |
| `SCN-CMP-TN-STALE_FEATURE_FLAG-RS` | STALE_FEATURE_FLAG TN completeness cell | `STALE_FEATURE_FLAG` | `TN` | L4 | unit | rust |
| `SCN-CMP-FPGUARD-STALE_FEATURE_FLAG-RS` | STALE_FEATURE_FLAG FP_guard completeness cell | `STALE_FEATURE_FLAG` | `FP_guard` | L4 | unit | rust |
| `SCN-CMP-FNEVASION-STALE_FEATURE_FLAG-RS` | STALE_FEATURE_FLAG FN_evasion completeness cell | `STALE_FEATURE_FLAG` | `FN_evasion` | L4 | unit | rust |
| `SCN-CMP-TP-BEHAVIORAL_CONTRACT_FAIL-RS` | BEHAVIORAL_CONTRACT_FAILED TP completeness cell | `BEHAVIORAL_CONTRACT_FAILED` | `TP` | L5 | unit | rust |
| `SCN-CMP-TN-BEHAVIORAL_CONTRACT_FAIL-RS` | BEHAVIORAL_CONTRACT_FAILED TN completeness cell | `BEHAVIORAL_CONTRACT_FAILED` | `TN` | L5 | unit | rust |
| `SCN-CMP-FPGUARD-BEHAVIORAL_CONTRACT_FAIL-RS` | BEHAVIORAL_CONTRACT_FAILED FP_guard completeness cell | `BEHAVIORAL_CONTRACT_FAILED` | `FP_guard` | L5 | unit | rust |
| `SCN-CMP-FNEVASION-BEHAVIORAL_CONTRACT_FAIL-RS` | BEHAVIORAL_CONTRACT_FAILED FN_evasion completeness cell | `BEHAVIORAL_CONTRACT_FAILED` | `FN_evasion` | L5 | unit | rust |
| `SCN-CMP-TP-EXPAND_AND_CONTRACT_DDL-RS` | EXPAND_AND_CONTRACT_DDL TP completeness cell | `EXPAND_AND_CONTRACT_DDL` | `TP` | L4 | unit | rust |
| `SCN-CMP-TN-EXPAND_AND_CONTRACT_DDL-RS` | EXPAND_AND_CONTRACT_DDL TN completeness cell | `EXPAND_AND_CONTRACT_DDL` | `TN` | L4 | unit | rust |
| `SCN-CMP-FPGUARD-EXPAND_AND_CONTRACT_DDL-RS` | EXPAND_AND_CONTRACT_DDL FP_guard completeness cell | `EXPAND_AND_CONTRACT_DDL` | `FP_guard` | L4 | unit | rust |
| `SCN-CMP-FNEVASION-EXPAND_AND_CONTRACT_DDL-RS` | EXPAND_AND_CONTRACT_DDL FN_evasion completeness cell | `EXPAND_AND_CONTRACT_DDL` | `FN_evasion` | L4 | unit | rust |
| `SCN-CMP-TP-CONTRACT_FUNCTION_BODY-RS` | CONTRACT_FUNCTION_BODY TP completeness cell | `CONTRACT_FUNCTION_BODY` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-CONTRACT_FUNCTION_BODY-RS` | CONTRACT_FUNCTION_BODY TN completeness cell | `CONTRACT_FUNCTION_BODY` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-CONTRACT_FUNCTION_BODY-RS` | CONTRACT_FUNCTION_BODY FP_guard completeness cell | `CONTRACT_FUNCTION_BODY` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-CONTRACT_FUNCTION_BODY-RS` | CONTRACT_FUNCTION_BODY FN_evasion completeness cell | `CONTRACT_FUNCTION_BODY` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-CONTRACT_BRANCH_FORBIDDE-RS` | CONTRACT_BRANCH_FORBIDDEN TP completeness cell | `CONTRACT_BRANCH_FORBIDDEN` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-CONTRACT_BRANCH_FORBIDDE-RS` | CONTRACT_BRANCH_FORBIDDEN TN completeness cell | `CONTRACT_BRANCH_FORBIDDEN` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-CONTRACT_BRANCH_FORBIDDE-RS` | CONTRACT_BRANCH_FORBIDDEN FP_guard completeness cell | `CONTRACT_BRANCH_FORBIDDEN` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-CONTRACT_BRANCH_FORBIDDE-RS` | CONTRACT_BRANCH_FORBIDDEN FN_evasion completeness cell | `CONTRACT_BRANCH_FORBIDDEN` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-UNTYPED_ESCAPE_HATCH-RS` | UNTYPED_ESCAPE_HATCH TP completeness cell | `UNTYPED_ESCAPE_HATCH` | `TP` | L1 | unit | rust |
| `SCN-CMP-TN-UNTYPED_ESCAPE_HATCH-RS` | UNTYPED_ESCAPE_HATCH TN completeness cell | `UNTYPED_ESCAPE_HATCH` | `TN` | L1 | unit | rust |
| `SCN-CMP-FPGUARD-UNTYPED_ESCAPE_HATCH-RS` | UNTYPED_ESCAPE_HATCH FP_guard completeness cell | `UNTYPED_ESCAPE_HATCH` | `FP_guard` | L1 | unit | rust |
| `SCN-CMP-FNEVASION-UNTYPED_ESCAPE_HATCH-RS` | UNTYPED_ESCAPE_HATCH FN_evasion completeness cell | `UNTYPED_ESCAPE_HATCH` | `FN_evasion` | L1 | unit | rust |
| `SCN-CMP-TP-IMPL_FORBIDDEN_IN_P2-RS` | IMPL_FORBIDDEN_IN_P2 TP completeness cell | `IMPL_FORBIDDEN_IN_P2` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-IMPL_FORBIDDEN_IN_P2-RS` | IMPL_FORBIDDEN_IN_P2 TN completeness cell | `IMPL_FORBIDDEN_IN_P2` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-IMPL_FORBIDDEN_IN_P2-RS` | IMPL_FORBIDDEN_IN_P2 FP_guard completeness cell | `IMPL_FORBIDDEN_IN_P2` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-IMPL_FORBIDDEN_IN_P2-RS` | IMPL_FORBIDDEN_IN_P2 FN_evasion completeness cell | `IMPL_FORBIDDEN_IN_P2` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-STUB_WITHOUT_SENTINEL-RS` | STUB_WITHOUT_SENTINEL TP completeness cell | `STUB_WITHOUT_SENTINEL` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-STUB_WITHOUT_SENTINEL-RS` | STUB_WITHOUT_SENTINEL TN completeness cell | `STUB_WITHOUT_SENTINEL` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-STUB_WITHOUT_SENTINEL-RS` | STUB_WITHOUT_SENTINEL FP_guard completeness cell | `STUB_WITHOUT_SENTINEL` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-STUB_WITHOUT_SENTINEL-RS` | STUB_WITHOUT_SENTINEL FN_evasion completeness cell | `STUB_WITHOUT_SENTINEL` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-MAX_STUBS_PER_FILE-RS` | MAX_STUBS_PER_FILE TP completeness cell | `MAX_STUBS_PER_FILE` | `TP` | L2 | unit | rust |
| `SCN-CMP-TN-MAX_STUBS_PER_FILE-RS` | MAX_STUBS_PER_FILE TN completeness cell | `MAX_STUBS_PER_FILE` | `TN` | L2 | unit | rust |
| `SCN-CMP-FPGUARD-MAX_STUBS_PER_FILE-RS` | MAX_STUBS_PER_FILE FP_guard completeness cell | `MAX_STUBS_PER_FILE` | `FP_guard` | L2 | unit | rust |
| `SCN-CMP-FNEVASION-MAX_STUBS_PER_FILE-RS` | MAX_STUBS_PER_FILE FN_evasion completeness cell | `MAX_STUBS_PER_FILE` | `FN_evasion` | L2 | unit | rust |
| `SCN-CMP-TP-SEMANTIC_STEM_EVASION-RS` | SEMANTIC_STEM_EVASION TP completeness cell | `SEMANTIC_STEM_EVASION` | `TP` | L1 | unit | rust |
| `SCN-CMP-TN-SEMANTIC_STEM_EVASION-RS` | SEMANTIC_STEM_EVASION TN completeness cell | `SEMANTIC_STEM_EVASION` | `TN` | L1 | unit | rust |
| `SCN-CMP-FPGUARD-SEMANTIC_STEM_EVASION-RS` | SEMANTIC_STEM_EVASION FP_guard completeness cell | `SEMANTIC_STEM_EVASION` | `FP_guard` | L1 | unit | rust |
| `SCN-CMP-FNEVASION-SEMANTIC_STEM_EVASION-RS` | SEMANTIC_STEM_EVASION FN_evasion completeness cell | `SEMANTIC_STEM_EVASION` | `FN_evasion` | L1 | unit | rust |
| `SCN-CMP-TP-RULE_OF_THREE_CLONE-RS` | RULE_OF_THREE_CLONE TP completeness cell | `RULE_OF_THREE_CLONE` | `TP` | L3 | unit | rust |
| `SCN-CMP-TN-RULE_OF_THREE_CLONE-RS` | RULE_OF_THREE_CLONE TN completeness cell | `RULE_OF_THREE_CLONE` | `TN` | L3 | unit | rust |
| `SCN-CMP-FPGUARD-RULE_OF_THREE_CLONE-RS` | RULE_OF_THREE_CLONE FP_guard completeness cell | `RULE_OF_THREE_CLONE` | `FP_guard` | L3 | unit | rust |
| `SCN-CMP-FNEVASION-RULE_OF_THREE_CLONE-RS` | RULE_OF_THREE_CLONE FN_evasion completeness cell | `RULE_OF_THREE_CLONE` | `FN_evasion` | L3 | unit | rust |
| `SCN-CMP-TP-PRECEDENCE_RESOLUTION-RU` | PRECEDENCE_RESOLUTION TP completeness cell | `PRECEDENCE_RESOLUTION` | `TP` | L6 | integration | rust |
| `SCN-CMP-TN-PRECEDENCE_RESOLUTION-RU` | PRECEDENCE_RESOLUTION TN completeness cell | `PRECEDENCE_RESOLUTION` | `TN` | L6 | integration | rust |
| `SCN-CMP-FPGUARD-PRECEDENCE_RESOLUTION-RU` | PRECEDENCE_RESOLUTION FP_guard completeness cell | `PRECEDENCE_RESOLUTION` | `FP_guard` | L6 | integration | rust |
| `SCN-CMP-FNEVASION-PRECEDENCE_RESOLUTION-RU` | PRECEDENCE_RESOLUTION FN_evasion completeness cell | `PRECEDENCE_RESOLUTION` | `FN_evasion` | L6 | integration | rust |
| `SCN-CMP-TP-BASELINE_RATCHET_VIOLATI-RU` | BASELINE_RATCHET_VIOLATION TP completeness cell | `BASELINE_RATCHET_VIOLATION` | `TP` | L6 | integration | rust |
| `SCN-CMP-TN-BASELINE_RATCHET_VIOLATI-RU` | BASELINE_RATCHET_VIOLATION TN completeness cell | `BASELINE_RATCHET_VIOLATION` | `TN` | L6 | integration | rust |
| `SCN-CMP-FPGUARD-BASELINE_RATCHET_VIOLATI-RU` | BASELINE_RATCHET_VIOLATION FP_guard completeness cell | `BASELINE_RATCHET_VIOLATION` | `FP_guard` | L6 | integration | rust |
| `SCN-CMP-FNEVASION-BASELINE_RATCHET_VIOLATI-RU` | BASELINE_RATCHET_VIOLATION FN_evasion completeness cell | `BASELINE_RATCHET_VIOLATION` | `FN_evasion` | L6 | integration | rust |
| `SCN-CMP-TP-BASELINE_FROZEN_ERROR-RU` | BASELINE_FROZEN_ERROR TP completeness cell | `BASELINE_FROZEN_ERROR` | `TP` | L6 | integration | rust |
| `SCN-CMP-TN-BASELINE_FROZEN_ERROR-RU` | BASELINE_FROZEN_ERROR TN completeness cell | `BASELINE_FROZEN_ERROR` | `TN` | L6 | integration | rust |
| `SCN-CMP-FPGUARD-BASELINE_FROZEN_ERROR-RU` | BASELINE_FROZEN_ERROR FP_guard completeness cell | `BASELINE_FROZEN_ERROR` | `FP_guard` | L6 | integration | rust |
| `SCN-CMP-FNEVASION-BASELINE_FROZEN_ERROR-RU` | BASELINE_FROZEN_ERROR FN_evasion completeness cell | `BASELINE_FROZEN_ERROR` | `FN_evasion` | L6 | integration | rust |
| `SCN-CMP-TP-ZERO_LOC_FILE_FORBIDDEN-RU` | ZERO_LOC_FILE_FORBIDDEN TP completeness cell | `ZERO_LOC_FILE_FORBIDDEN` | `TP` | L1 | integration | rust |
| `SCN-CMP-TN-ZERO_LOC_FILE_FORBIDDEN-RU` | ZERO_LOC_FILE_FORBIDDEN TN completeness cell | `ZERO_LOC_FILE_FORBIDDEN` | `TN` | L1 | integration | rust |
| `SCN-CMP-FPGUARD-ZERO_LOC_FILE_FORBIDDEN-RU` | ZERO_LOC_FILE_FORBIDDEN FP_guard completeness cell | `ZERO_LOC_FILE_FORBIDDEN` | `FP_guard` | L1 | integration | rust |
| `SCN-CMP-FNEVASION-ZERO_LOC_FILE_FORBIDDEN-RU` | ZERO_LOC_FILE_FORBIDDEN FN_evasion completeness cell | `ZERO_LOC_FILE_FORBIDDEN` | `FN_evasion` | L1 | integration | rust |
| `SCN-CMP-TP-COMPILER_DELEGATE_FAULT-RU` | COMPILER_DELEGATE_FAULT TP completeness cell | `COMPILER_DELEGATE_FAULT` | `TP` | L4 | integration | rust |
| `SCN-CMP-TN-COMPILER_DELEGATE_FAULT-RU` | COMPILER_DELEGATE_FAULT TN completeness cell | `COMPILER_DELEGATE_FAULT` | `TN` | L4 | integration | rust |
| `SCN-CMP-FPGUARD-COMPILER_DELEGATE_FAULT-RU` | COMPILER_DELEGATE_FAULT FP_guard completeness cell | `COMPILER_DELEGATE_FAULT` | `FP_guard` | L4 | integration | rust |
| `SCN-CMP-FNEVASION-COMPILER_DELEGATE_FAULT-RU` | COMPILER_DELEGATE_FAULT FN_evasion completeness cell | `COMPILER_DELEGATE_FAULT` | `FN_evasion` | L4 | integration | rust |
| `SCN-CMP-TP-GLOBAL_SCOPE_DEFAULT-RU` | GLOBAL_SCOPE_DEFAULT TP completeness cell | `GLOBAL_SCOPE_DEFAULT` | `TP` | cli | integration | rust |
| `SCN-CMP-TN-GLOBAL_SCOPE_DEFAULT-RU` | GLOBAL_SCOPE_DEFAULT TN completeness cell | `GLOBAL_SCOPE_DEFAULT` | `TN` | cli | integration | rust |
| `SCN-CMP-FPGUARD-GLOBAL_SCOPE_DEFAULT-RU` | GLOBAL_SCOPE_DEFAULT FP_guard completeness cell | `GLOBAL_SCOPE_DEFAULT` | `FP_guard` | cli | integration | rust |
| `SCN-CMP-FNEVASION-GLOBAL_SCOPE_DEFAULT-RU` | GLOBAL_SCOPE_DEFAULT FN_evasion completeness cell | `GLOBAL_SCOPE_DEFAULT` | `FN_evasion` | cli | integration | rust |
| `SCN-CMP-TP-TARGET_REQUIRED-RU` | TARGET_REQUIRED TP completeness cell | `TARGET_REQUIRED` | `TP` | cli | integration | rust |
| `SCN-CMP-TN-TARGET_REQUIRED-RU` | TARGET_REQUIRED TN completeness cell | `TARGET_REQUIRED` | `TN` | cli | integration | rust |
| `SCN-CMP-FPGUARD-TARGET_REQUIRED-RU` | TARGET_REQUIRED FP_guard completeness cell | `TARGET_REQUIRED` | `FP_guard` | cli | integration | rust |
| `SCN-CMP-FNEVASION-TARGET_REQUIRED-RU` | TARGET_REQUIRED FN_evasion completeness cell | `TARGET_REQUIRED` | `FN_evasion` | cli | integration | rust |
| `SCN-CMP-TP-OUT_OF_SCOPE_WRITE_FORBI-RU` | OUT_OF_SCOPE_WRITE_FORBIDDEN TP completeness cell | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `TP` | cli | integration | rust |
| `SCN-CMP-TN-OUT_OF_SCOPE_WRITE_FORBI-RU` | OUT_OF_SCOPE_WRITE_FORBIDDEN TN completeness cell | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `TN` | cli | integration | rust |
| `SCN-CMP-FPGUARD-OUT_OF_SCOPE_WRITE_FORBI-RU` | OUT_OF_SCOPE_WRITE_FORBIDDEN FP_guard completeness cell | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `FP_guard` | cli | integration | rust |
| `SCN-CMP-FNEVASION-OUT_OF_SCOPE_WRITE_FORBI-RU` | OUT_OF_SCOPE_WRITE_FORBIDDEN FN_evasion completeness cell | `OUT_OF_SCOPE_WRITE_FORBIDDEN` | `FN_evasion` | cli | integration | rust |
| `SCN-CMP-TP-SARIF_PAGINATION_BYPASS-RU` | SARIF_PAGINATION_BYPASS TP completeness cell | `SARIF_PAGINATION_BYPASS` | `TP` | cli | integration | rust |
| `SCN-CMP-TN-SARIF_PAGINATION_BYPASS-RU` | SARIF_PAGINATION_BYPASS TN completeness cell | `SARIF_PAGINATION_BYPASS` | `TN` | cli | integration | rust |
| `SCN-CMP-FPGUARD-SARIF_PAGINATION_BYPASS-RU` | SARIF_PAGINATION_BYPASS FP_guard completeness cell | `SARIF_PAGINATION_BYPASS` | `FP_guard` | cli | integration | rust |
| `SCN-CMP-FNEVASION-SARIF_PAGINATION_BYPASS-RU` | SARIF_PAGINATION_BYPASS FN_evasion completeness cell | `SARIF_PAGINATION_BYPASS` | `FN_evasion` | cli | integration | rust |
| `SCN-CMP-TP-CTX_BODY_STRIP-RU` | CTX_BODY_STRIP TP completeness cell | `CTX_BODY_STRIP` | `TP` | cli | integration | rust |
| `SCN-CMP-TN-CTX_BODY_STRIP-RU` | CTX_BODY_STRIP TN completeness cell | `CTX_BODY_STRIP` | `TN` | cli | integration | rust |
| `SCN-CMP-FPGUARD-CTX_BODY_STRIP-RU` | CTX_BODY_STRIP FP_guard completeness cell | `CTX_BODY_STRIP` | `FP_guard` | cli | integration | rust |
| `SCN-CMP-FNEVASION-CTX_BODY_STRIP-RU` | CTX_BODY_STRIP FN_evasion completeness cell | `CTX_BODY_STRIP` | `FN_evasion` | cli | integration | rust |
| `SCN-CMP-TP-SIGNATURE_REQUIRED-RU` | SIGNATURE_REQUIRED TP completeness cell | `SIGNATURE_REQUIRED` | `TP` | lifecycle | integration | rust |
| `SCN-CMP-TN-SIGNATURE_REQUIRED-RU` | SIGNATURE_REQUIRED TN completeness cell | `SIGNATURE_REQUIRED` | `TN` | lifecycle | integration | rust |
| `SCN-CMP-FPGUARD-SIGNATURE_REQUIRED-RU` | SIGNATURE_REQUIRED FP_guard completeness cell | `SIGNATURE_REQUIRED` | `FP_guard` | lifecycle | integration | rust |
| `SCN-CMP-FNEVASION-SIGNATURE_REQUIRED-RU` | SIGNATURE_REQUIRED FN_evasion completeness cell | `SIGNATURE_REQUIRED` | `FN_evasion` | lifecycle | integration | rust |
| `SCN-CMP-TP-CONTAINMENT_VIOLATION-RU` | CONTAINMENT_VIOLATION TP completeness cell | `CONTAINMENT_VIOLATION` | `TP` | containment | integration | rust |
| `SCN-CMP-TN-CONTAINMENT_VIOLATION-RU` | CONTAINMENT_VIOLATION TN completeness cell | `CONTAINMENT_VIOLATION` | `TN` | containment | integration | rust |
| `SCN-CMP-FPGUARD-CONTAINMENT_VIOLATION-RU` | CONTAINMENT_VIOLATION FP_guard completeness cell | `CONTAINMENT_VIOLATION` | `FP_guard` | containment | integration | rust |
| `SCN-CMP-FNEVASION-CONTAINMENT_VIOLATION-RU` | CONTAINMENT_VIOLATION FN_evasion completeness cell | `CONTAINMENT_VIOLATION` | `FN_evasion` | containment | integration | rust |
| `SCN-CMP-TP-HARD_LOCK_TAMPER-RU` | HARD_LOCK_TAMPER TP completeness cell | `HARD_LOCK_TAMPER` | `TP` | L0 | integration | rust |
| `SCN-CMP-TN-HARD_LOCK_TAMPER-RU` | HARD_LOCK_TAMPER TN completeness cell | `HARD_LOCK_TAMPER` | `TN` | L0 | integration | rust |
| `SCN-CMP-FPGUARD-HARD_LOCK_TAMPER-RU` | HARD_LOCK_TAMPER FP_guard completeness cell | `HARD_LOCK_TAMPER` | `FP_guard` | L0 | integration | rust |
| `SCN-CMP-FNEVASION-HARD_LOCK_TAMPER-RU` | HARD_LOCK_TAMPER FN_evasion completeness cell | `HARD_LOCK_TAMPER` | `FN_evasion` | L0 | integration | rust |
| `SCN-CMP-TP-PLUGIN_PROCESS_TIMEOUT-AG` | PLUGIN_PROCESS_TIMEOUT TP completeness cell | `PLUGIN_PROCESS_TIMEOUT` | `TP` | sandbox | integration | agnostic |
| `SCN-CMP-TN-PLUGIN_PROCESS_TIMEOUT-AG` | PLUGIN_PROCESS_TIMEOUT TN completeness cell | `PLUGIN_PROCESS_TIMEOUT` | `TN` | sandbox | integration | agnostic |
| `SCN-CMP-FPGUARD-PLUGIN_PROCESS_TIMEOUT-AG` | PLUGIN_PROCESS_TIMEOUT FP_guard completeness cell | `PLUGIN_PROCESS_TIMEOUT` | `FP_guard` | sandbox | integration | agnostic |
| `SCN-CMP-FNEVASION-PLUGIN_PROCESS_TIMEOUT-AG` | PLUGIN_PROCESS_TIMEOUT FN_evasion completeness cell | `PLUGIN_PROCESS_TIMEOUT` | `FN_evasion` | sandbox | integration | agnostic |
| `SCN-CMP-TP-LEGACY_EXPANSION_FORBIDD-RU` | LEGACY_EXPANSION_FORBIDDEN TP completeness cell | `LEGACY_EXPANSION_FORBIDDEN` | `TP` | L1 | integration | rust |
| `SCN-CMP-TN-LEGACY_EXPANSION_FORBIDD-RU` | LEGACY_EXPANSION_FORBIDDEN TN completeness cell | `LEGACY_EXPANSION_FORBIDDEN` | `TN` | L1 | integration | rust |
| `SCN-CMP-FPGUARD-LEGACY_EXPANSION_FORBIDD-RU` | LEGACY_EXPANSION_FORBIDDEN FP_guard completeness cell | `LEGACY_EXPANSION_FORBIDDEN` | `FP_guard` | L1 | integration | rust |
| `SCN-CMP-FNEVASION-LEGACY_EXPANSION_FORBIDD-RU` | LEGACY_EXPANSION_FORBIDDEN FN_evasion completeness cell | `LEGACY_EXPANSION_FORBIDDEN` | `FN_evasion` | L1 | integration | rust |
| `SCN-CMP-TP-CASE_COLLISION_FORBIDDEN-RU` | CASE_COLLISION_FORBIDDEN TP completeness cell | `CASE_COLLISION_FORBIDDEN` | `TP` | L1 | integration | rust |
| `SCN-CMP-TN-CASE_COLLISION_FORBIDDEN-RU` | CASE_COLLISION_FORBIDDEN TN completeness cell | `CASE_COLLISION_FORBIDDEN` | `TN` | L1 | integration | rust |
| `SCN-CMP-FPGUARD-CASE_COLLISION_FORBIDDEN-RU` | CASE_COLLISION_FORBIDDEN FP_guard completeness cell | `CASE_COLLISION_FORBIDDEN` | `FP_guard` | L1 | integration | rust |
| `SCN-CMP-FNEVASION-CASE_COLLISION_FORBIDDEN-RU` | CASE_COLLISION_FORBIDDEN FN_evasion completeness cell | `CASE_COLLISION_FORBIDDEN` | `FN_evasion` | L1 | integration | rust |
| `SCN-CMP-TP-SCOPE_MUTATION_ESCAPE-RU` | SCOPE_MUTATION_ESCAPE TP completeness cell | `SCOPE_MUTATION_ESCAPE` | `TP` | L6 | integration | rust |
| `SCN-CMP-TN-SCOPE_MUTATION_ESCAPE-RU` | SCOPE_MUTATION_ESCAPE TN completeness cell | `SCOPE_MUTATION_ESCAPE` | `TN` | L6 | integration | rust |
| `SCN-CMP-FPGUARD-SCOPE_MUTATION_ESCAPE-RU` | SCOPE_MUTATION_ESCAPE FP_guard completeness cell | `SCOPE_MUTATION_ESCAPE` | `FP_guard` | L6 | integration | rust |
| `SCN-CMP-FNEVASION-SCOPE_MUTATION_ESCAPE-RU` | SCOPE_MUTATION_ESCAPE FN_evasion completeness cell | `SCOPE_MUTATION_ESCAPE` | `FN_evasion` | L6 | integration | rust |
| `SCN-CMP-TP-CONTRACT_DRIFT_DETECTED-RU` | CONTRACT_DRIFT_DETECTED TP completeness cell | `CONTRACT_DRIFT_DETECTED` | `TP` | L3 | integration | rust |
| `SCN-CMP-TN-CONTRACT_DRIFT_DETECTED-RU` | CONTRACT_DRIFT_DETECTED TN completeness cell | `CONTRACT_DRIFT_DETECTED` | `TN` | L3 | integration | rust |
| `SCN-CMP-FPGUARD-CONTRACT_DRIFT_DETECTED-RU` | CONTRACT_DRIFT_DETECTED FP_guard completeness cell | `CONTRACT_DRIFT_DETECTED` | `FP_guard` | L3 | integration | rust |
| `SCN-CMP-FNEVASION-CONTRACT_DRIFT_DETECTED-RU` | CONTRACT_DRIFT_DETECTED FN_evasion completeness cell | `CONTRACT_DRIFT_DETECTED` | `FN_evasion` | L3 | integration | rust |
| `SCN-CMP-TP-DIRTY_TREE_REQUIRES_FORC-RU` | DIRTY_TREE_REQUIRES_FORCE TP completeness cell | `DIRTY_TREE_REQUIRES_FORCE` | `TP` | containment | integration | rust |
| `SCN-CMP-TN-DIRTY_TREE_REQUIRES_FORC-RU` | DIRTY_TREE_REQUIRES_FORCE TN completeness cell | `DIRTY_TREE_REQUIRES_FORCE` | `TN` | containment | integration | rust |
| `SCN-CMP-FPGUARD-DIRTY_TREE_REQUIRES_FORC-RU` | DIRTY_TREE_REQUIRES_FORCE FP_guard completeness cell | `DIRTY_TREE_REQUIRES_FORCE` | `FP_guard` | containment | integration | rust |
| `SCN-CMP-FNEVASION-DIRTY_TREE_REQUIRES_FORC-RU` | DIRTY_TREE_REQUIRES_FORCE FN_evasion completeness cell | `DIRTY_TREE_REQUIRES_FORCE` | `FN_evasion` | containment | integration | rust |
| `SCN-ADV-FORGED-TN-AG-005` | Forged unsigned approval rejected at signed phase gate | `SIGNATURE_REQUIRED` | `TN` | lifecycle | integration | rust |
| `SCN-ADV-WIPE-TP-AG-006` | Unchecked demotion wiping worktree files is blocked without --force | `CONTAINMENT_VIOLATION` | `TP` | containment | integration | rust |
| `SCN-ADV-BYPASS-TN-AG-007` | Locked contract cannot be hand-edited around the publish anchor | `HARD_LOCK_TAMPER` | `TN` | containment | integration | rust |
| `SCN-ADV-FLOATING-TP-AG-008` | Floating remote dependency refused by offline runtime | `CONTAINMENT_VIOLATION` | `TP` | cli | integration | rust |
| `SCN-ADV-SLOP-TP-TS-009` | Silent slop inserted between honest commits is caught by the diff scan | `SILENT_SLOP_DETECTED` | `TP` | L2 | integration | typescript |
| `SCN-E2E-SELFHOST-TN-RS-001` | lasagna self-host global check passes end to end | `PRECEDENCE_RESOLUTION` | `TN` | e2e | e2e | rust |
| `SCN-E2E-MCP-TN-AG-002` | lasagna-mcp stdio server answers initialize handshake | `PLUGIN_PROCESS_TIMEOUT` | `TN` | e2e | e2e | agnostic |
| `SCN-E2E-BASELINE-TP-RS-003` | Net-new baselined-rule violation fails the frozen ratchet end to end | `BASELINE_FROZEN_ERROR` | `TP` | e2e | e2e | rust |
| `SCN-LIFE-PROMOTE-TP-RS-001` | Unsigned P4 promotion fails Signed approval policy gate | `SIGNATURE_REQUIRED` | `TP` | lifecycle | integration | rust |
| `SCN-LIFE-PROMOTE-TN-RS-002` | Promotion to P4 without a verifiable signature is blocked | `SIGNATURE_REQUIRED` | `TP` | lifecycle | integration | rust |
| `SCN-LIFE-DRIFT-TP-RS-003` | Mutating breaking signature in published P4 contract triggers CONTRACT_DRIFT_DETECTED | `CONTRACT_DRIFT_DETECTED` | `TP` | lifecycle | integration | rust |
| `SCN-LIFE-DEMOTE-DIRTY-FN-RS-004` | Demote restore on dirty working tree blocked without --force flag | `DIRTY_TREE_REQUIRES_FORCE` | `FN_evasion` | lifecycle | integration | rust |
| `SCN-LIFE-DEMOTE-RESTORE-TN-RS-005` | Demote restore with --force snapshots pre_restore_diff_hash and checks out target anchor | `DIRTY_TREE_REQUIRES_FORCE` | `TN` | lifecycle | integration | rust |
| `SCN-PIPE-PREC-TP-RS-001` | Tampered control plane: L0/L1/L2 all fail under --no-fail-fast, compiler/test/containment stages skip, exit 6 wins by precedence | `PRECEDENCE_RESOLUTION` | `TP` | L6 | integration | rust |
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
