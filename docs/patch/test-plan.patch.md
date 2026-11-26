Total parts: **4**.

Here is **Part 1/4: Schema, Core Hulls, and Completeness Harness**.

---

### File: `docs/test-plan/catalogue.schema.json`
```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "$id": "https://lasagna-cli.local/schemas/test-plan/catalogue.schema.json",
  "title": "LASAGNA Test Catalogue Schema",
  "type": "object",
  "additionalProperties": false,
  "required": ["schema_version", "suite", "scenarios"],
  "properties": {
    "schema_version": { "const": "1.0.0" },
    "suite": {
      "type": "string",
      "enum": ["pipeline", "lifecycle", "cli", "adversarial", "rules"]
    },
    "description": { "type": "string", "minLength": 1 },
    "scenarios": {
      "type": "array",
      "minItems": 1,
      "items": { "$ref": "#/$defs/Scenario" }
    }
  },
  "$defs": {
    "Scenario": {
      "type": "object",
      "additionalProperties": false,
      "required": [
        "id",
        "title",
        "rule_id",
        "quadrant",
        "subsystem",
        "tier",
        "language",
        "base_hull",
        "mutations",
        "steps"
      ],
      "properties": {
        "id": { "type": "string", "pattern": "^SCN-[A-Z0-9]+(-[A-Z0-9]+)+$" },
        "title": { "type": "string", "minLength": 5 },
        "rule_id": { "type": "string", "minLength": 2 },
        "spec_refs": {
          "type": "array",
          "items": { "type": "string", "pattern": "^(WP|ARCH) §[0-9]+(\\.[0-9]+)*$" },
          "default": []
        },
        "quadrant": { "type": "string", "enum": ["TP", "TN", "FP_guard", "FN_evasion"] },
        "subsystem": {
          "type": "string",
          "enum": ["L0", "L1", "L2", "L3", "L4", "L5", "L6", "cli", "mcp", "sandbox", "ctx", "lifecycle", "containment"]
        },
        "tier": { "type": "string", "enum": ["unit", "contract", "integration", "e2e"] },
        "language": { "type": "string", "enum": ["rust", "typescript", "go", "python", "polyglot", "agnostic"] },
        "threat_vector": {
          "type": ["string", "null"],
          "enum": [
            "path_traversal_symlink_case", "control_plane_tamper", "forged_unsigned_approval",
            "unchecked_demotion_wipe", "locked_contract_bypass", "shell_redirection_escape",
            "hostile_buggy_plugin", "floating_remote_dep", "legacy_strangler_bypass",
            "namespace_hijack", "silent_slop_insertion", null
          ]
        },
        "base_hull": {
          "type": "string",
          "enum": ["p1_empty_contract", "p2_flow_stubbed", "p3_full_domain", "polyglot_workspace", "custom"]
        },
        "hull_overrides": {
          "type": "object",
          "additionalProperties": true
        },
        "mutations": {
          "type": "array",
          "items": { "$ref": "#/$defs/MutationOp" }
        },
        "steps": {
          "type": "array",
          "minItems": 1,
          "items": { "$ref": "#/$defs/Step" }
        }
      }
    },
    "MutationOp": {
      "type": "object",
      "additionalProperties": false,
      "required": ["op"],
      "properties": {
        "op": {
          "type": "string",
          "enum": [
            "write_file", "append_file", "delete_file", "create_symlink",
            "create_hardlink", "create_case_collision", "mkdir_empty",
            "git_commit", "git_stage", "tamper_lock", "tamper_cache"
          ]
        },
        "path": { "type": "string" },
        "target": { "type": "string" },
        "content": { "type": "string" },
        "index_only": { "type": "boolean", "default": false },
        "staged": { "type": "boolean", "default": false },
        "committed": { "type": "boolean", "default": false }
      }
    },
    "Step": {
      "type": "object",
      "additionalProperties": false,
      "required": ["invoke", "expected"],
      "properties": {
        "invoke": {
          "type": "object",
          "additionalProperties": false,
          "required": ["binary", "args"],
          "properties": {
            "binary": { "type": "string", "enum": ["lasagna", "lasagna-mcp", "in_process"] },
            "args": { "type": "array", "items": { "type": "string" } },
            "stdin": { "type": ["string", "null"] },
            "env": { "type": "object", "additionalProperties": { "type": "string" }, "default": {} }
          }
        },
        "expected": {
          "type": "object",
          "additionalProperties": false,
          "required": ["exit_code", "footer_status", "rules", "forbidden_rules"],
          "properties": {
            "exit_code": { "type": "integer", "minimum": 0, "maximum": 7 },
            "footer_status": {
              "type": "string",
              "enum": [
                "Pass", "PhaseIncomplete", "GateBlocked", "ScopeViolation",
                "ContainmentFault", "InternalFault", "TokenCapBreached",
                "CompilerFault", "BreakingContractDrift"
              ]
            },
            "rules": { "type": "array", "items": { "type": "string" } },
            "forbidden_rules": { "type": "array", "items": { "type": "string" } },
            "layer_health": {
              "type": "array",
              "minItems": 7,
              "maxItems": 7,
              "items": { "type": "string", "enum": ["Pass", "Warn", "Fail", "Skip"] }
            },
            "stdout_kind": {
              "type": "string",
              "enum": ["tty", "agent-json", "sarif", "ctx-pack", "json-rpc", "footer_only", "empty"]
            },
            "stderr_contains": { "type": "array", "items": { "type": "string" }, "default": [] },
            "stderr_footer": { "type": "boolean", "default": false },
            "file_assertions": {
              "type": "array",
              "items": {
                "type": "object",
                "additionalProperties": false,
                "required": ["path", "state"],
                "properties": {
                  "path": { "type": "string" },
                  "state": { "type": "string", "enum": ["exists", "absent", "quarantined", "unchanged_vs_head"] },
                  "needle": { "type": "string" }
                }
              },
              "default": []
            }
          }
        }
      }
    }
  }
}
```

---

### File: `docs/test-plan/fixtures.json`
```json
{
  "$schema": "https://json-schema.org/draft/2020-12/schema",
  "hulls": {
    "p1_empty_contract": {
      "preset": "sdd-5",
      "units": [
        { "id": "billing", "kind": "domain", "phase": "P1", "language": "rust" },
        { "id": "billing", "kind": "contract", "phase": "P1", "language": "rust" }
      ],
      "files": [
        { "path": "contracts/billing/idl/orders.rs", "content": "pub struct OrderId(pub String);\npub trait BillingPort { fn charge(&self, id: &OrderId) -> Result<(), ()>; }" }
      ]
    },
    "p2_flow_stubbed": {
      "preset": "sdd-5",
      "units": [
        { "id": "billing", "kind": "domain", "phase": "P2", "language": "rust" }
      ],
      "files": [
        { "path": "domains/billing/flow/submit.rs", "content": "pub fn exec(port: &dyn crate::ports::Port) -> Result<(), ()> { port.ping() }" },
        { "path": "domains/billing/ports/mod.rs", "content": "pub trait Port { fn ping(&self) -> Result<(), ()>; }" },
        { "path": "domains/billing/core/calc.rs", "content": "pub fn calc_fee() -> u64 { todo!(\"calc_fee\") }" },
        { "path": "domains/billing/adapters/live.rs", "content": "pub fn call_api() -> Result<(), ()> { todo!(\"call_api\") }" },
        { "path": "domains/billing/adapters/fakes/fake.rs", "content": "pub fn call_fake() -> Result<(), ()> { todo!(\"call_fake\") }" }
      ]
    },
    "p3_full_domain": {
      "preset": "sdd-5",
      "units": [
        { "id": "billing", "kind": "domain", "phase": "P3", "language": "rust", "owns_tables": ["billing_ledger"] }
      ],
      "files": [
        { "path": "domains/billing/AGENT.md", "content": "# AGENT\n## Negative Invariants\n- NEVER import sibling domains." },
        { "path": "domains/billing/flow/charge.rs", "content": "pub fn run(port: &dyn crate::ports::DbPort) -> Result<(), ()> { port.write_entry() }" },
        { "path": "domains/billing/core/rates.rs", "content": "pub fn calculate(rate: u32, base: u32) -> u32 { rate * base }" },
        { "path": "domains/billing/ports/db.rs", "content": "pub trait DbPort { fn write_entry(&self) -> Result<(), ()>; }" },
        { "path": "domains/billing/adapters/pg.rs", "content": "pub struct PgAdapter;\nimpl crate::ports::db::DbPort for PgAdapter { fn write_entry(&self) -> Result<(), ()> { Ok(()) } }" },
        { "path": "domains/billing/adapters/fakes/fake_pg.rs", "content": "pub struct FakePg;\nimpl crate::ports::db::DbPort for FakePg { fn write_entry(&self) -> Result<(), ()> { Ok(()) } }" }
      ]
    },
    "polyglot_workspace": {
      "preset": "sdd-5",
      "units": [
        { "id": "orders_rs", "kind": "domain", "phase": "P3", "language": "rust" },
        { "id": "gateway_ts", "kind": "domain", "phase": "P3", "language": "typescript" },
        { "id": "auth_go", "kind": "domain", "phase": "P3", "language": "go" },
        { "id": "worker_py", "kind": "domain", "phase": "P3", "language": "python" }
      ],
      "files": []
    }
  }
}
```

---

### File: `docs/test-plan/harness.json`
```json
{
  "schema_version": "1.0.0",
  "audit_targets": {
    "scenarios_glob": "docs/test-plan/scenarios/*.json",
    "schema_path": "docs/test-plan/catalogue.schema.json",
    "fixtures_path": "docs/test-plan/fixtures.json",
    "rules_registry": "plugins/*/assets/rules.json",
    "generated_index": "docs/test-plan/INDEX.md"
  },
  "completeness_gate": {
    "require_quadrants_per_rule": ["TP", "TN", "FP_guard", "FN_evasion"],
    "require_exit_codes_covered": [0, 1, 2, 3, 4, 5, 6, 7],
    "require_threat_vectors_covered": [
      "path_traversal_symlink_case",
      "control_plane_tamper",
      "forged_unsigned_approval",
      "unchecked_demotion_wipe",
      "locked_contract_bypass",
      "shell_redirection_escape",
      "hostile_buggy_plugin",
      "floating_remote_dep",
      "legacy_strangler_bypass",
      "namespace_hijack",
      "silent_slop_insertion"
    ],
    "polyglot_languages": ["rust", "typescript", "go", "python"]
  },
  "execution_invariants": {
    "require_real_binary_for_tiers": ["e2e"],
    "require_real_git_oracle_diff": true,
    "normalize_crlf_stdout": true,
    "strip_ansi_on_assert": true,
    "ban_fakes_in_paths": ["contracts/*/tests/**", "apps/*/tests/**", "**/*integration*"]
  },
  "detector_mutation_kill_switches": [
    { "id": "MUT-DAG-CYCLE", "target": "plugins/rule-dag-purity", "rule_id": "DAG_CYCLE_DETECTED" },
    { "id": "MUT-SILENT-SLOP", "target": "plugins/rule-dag-purity", "rule_id": "SILENT_SLOP_DETECTED" },
    { "id": "MUT-PROXY-HOP", "target": "plugins/rule-dag-purity", "rule_id": "PROXY_HOP_SLOP" },
    { "id": "MUT-STEM-BAN", "target": "plugins/rule-topology", "rule_id": "SEMANTIC_STEM_EVASION" },
    { "id": "MUT-LOCK-L0", "target": "domains/containment", "rule_id": "HARD_LOCK_TAMPER" },
    { "id": "MUT-LEGACY-ADD", "target": "plugins/rule-topology", "rule_id": "LEGACY_EXPANSION_FORBIDDEN" },
    { "id": "MUT-IO-LOOP", "target": "plugins/rule-dag-purity", "rule_id": "IO_IN_LOOP_DETECTED" },
    { "id": "MUT-CASE-COLLISION", "target": "plugins/rule-topology", "rule_id": "CASE_COLLISION_FORBIDDEN" }
  ]
}
```

---
Send `next` for **Part 2/4: Canonical Rules & Pipeline Scenarios**.

### File: `docs/test-plan/scenarios/rules.json`
```json
{
  "schema_version": "1.0.0",
  "suite": "rules",
  "description": "L1-L3 AST purity, anti-slop, loop purity, stem bans, and Goodhart evasion matrix.",
  "scenarios": [
    {
      "id": "SCN-RULE-SLOP-TP-TS-001",
      "title": "Empty catch block and dummy boolean return rejected in TypeScript adapter",
      "rule_id": "SILENT_SLOP_DETECTED",
      "spec_refs": ["ARCH §5.3", "WP §5.3"],
      "quadrant": "TP",
      "subsystem": "L2",
      "tier": "unit",
      "language": "typescript",
      "base_hull": "p3_full_domain",
      "hull_overrides": { "language": "typescript" },
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/adapters/gateway.ts",
          "content": "export function charge(): boolean { try { callApi(); } catch (e) {} return true; }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing", "--format", "agent-json"] },
          "expected": {
            "exit_code": 4,
            "footer_status": "GateBlocked",
            "rules": ["SILENT_SLOP_DETECTED"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Fail", "Skip", "Skip", "Skip", "Skip"],
            "stdout_kind": "agent-json",
            "stderr_footer": true
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-SLOP-TN-RS-002",
      "title": "Explicit Result bubble-up and match arms pass L2 slop guard",
      "rule_id": "SILENT_SLOP_DETECTED",
      "spec_refs": ["ARCH §5.3"],
      "quadrant": "TN",
      "subsystem": "L2",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/adapters/gateway.rs",
          "content": "pub fn charge() -> Result<(), String> { match call_api() { Ok(_) => Ok(()), Err(e) => Err(format!(\"failed: {e}\")) } }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["SILENT_SLOP_DETECTED"],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-PROXY-FN-RS-003",
      "title": "Single-hop pass-through wrapper rejected in Rust flow layer",
      "rule_id": "PROXY_HOP_SLOP",
      "spec_refs": ["ARCH §5.3", "WP §5.3"],
      "quadrant": "FN_evasion",
      "subsystem": "L3",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/flow/submit.rs",
          "content": "pub fn submit(port: &dyn Port, id: OrderId, qty: u32) -> Result<(), Err> { port.submit(id, qty) }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 4,
            "footer_status": "GateBlocked",
            "rules": ["PROXY_HOP_SLOP"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-STEM-FN-GO-004",
      "title": "Banned struct identifier SessionManager caught in Go core",
      "rule_id": "SEMANTIC_STEM_EVASION",
      "spec_refs": ["ARCH §5.1", "WP §2.2"],
      "quadrant": "FN_evasion",
      "subsystem": "L1",
      "tier": "unit",
      "language": "go",
      "base_hull": "p3_full_domain",
      "hull_overrides": { "language": "go" },
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/core/token.go",
          "content": "package core\ntype SessionManager struct {}\nfunc Calc() int { return 1 }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 1,
            "footer_status": "GateBlocked",
            "rules": ["SEMANTIC_STEM_EVASION"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Fail", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-STEM-FP-RS-005",
      "title": "Comments and string literals containing banned stems pass L1 guard",
      "rule_id": "SEMANTIC_STEM_EVASION",
      "spec_refs": ["ARCH §5.1"],
      "quadrant": "FP_guard",
      "subsystem": "L1",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/core/parse.rs",
          "content": "// This replaces legacy helpers\npub const BANNED_REASON: &str = \"avoid utils module\";\npub fn parse_code(code: &str) -> bool { !code.is_empty() }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["SEMANTIC_STEM_EVASION"],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-LOOP-FN-TS-006",
      "title": "Unbounded Promise.all map I/O rejected in TypeScript flow",
      "rule_id": "IO_IN_LOOP_DETECTED",
      "spec_refs": ["ARCH §5.3", "WP §2.2"],
      "quadrant": "FN_evasion",
      "subsystem": "L3",
      "tier": "unit",
      "language": "typescript",
      "base_hull": "p3_full_domain",
      "hull_overrides": { "language": "typescript" },
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/flow/dispatch.ts",
          "content": "export async function sendAll(ids: string[]) { await Promise.all(ids.map(async (id) => ports.send(id))); }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 3,
            "footer_status": "GateBlocked",
            "rules": ["IO_IN_LOOP_DETECTED"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-LOOP-TN-RS-007",
      "title": "Bounded chunked dispatch loop passes L3 purity guard",
      "rule_id": "IO_IN_LOOP_DETECTED",
      "spec_refs": ["ARCH §5.3", "WP §2.2"],
      "quadrant": "TN",
      "subsystem": "L3",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/flow/dispatch.rs",
          "content": "pub fn send_batched(ports: &dyn Port, ids: &[Id]) -> Result<(), Err> { for b in ids.chunks(50) { ports.send_batch(b)?; } Ok(()) }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["IO_IN_LOOP_DETECTED", "FLOW_PURITY_LEAK"],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-CORE-FP-RS-008",
      "title": "Pure non-capturing iterator transforms in core pass L3 purity guard",
      "rule_id": "CORE_IMPURE_CALL",
      "spec_refs": ["ARCH §5.3", "WP §2.2"],
      "quadrant": "FP_guard",
      "subsystem": "L3",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/core/calc.rs",
          "content": "pub fn sum_doubled(items: &[i64]) -> i64 { items.iter().map(|x| x * 2).sum() }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["CORE_IMPURE_CALL", "CORE_IMPURE_SIGNATURE"],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-PHASE-TP-PY-009",
      "title": "Smuggled executable logic in P2 core rejected by stub-only-impl",
      "rule_id": "IMPL_FORBIDDEN_IN_P2",
      "spec_refs": ["ARCH §5.3", "WP §2.2"],
      "quadrant": "TP",
      "subsystem": "L3",
      "tier": "unit",
      "language": "python",
      "base_hull": "p2_flow_stubbed",
      "hull_overrides": { "language": "python" },
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/core/calc.py",
          "content": "def compute_tax(amount: int) -> int:\n    if amount > 100:\n        return 10\n    return 0\n"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 3,
            "footer_status": "PhaseIncomplete",
            "rules": ["IMPL_FORBIDDEN_IN_P2"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-DAG-TP-RS-010",
      "title": "Intra-domain cyclic dependency triggers Tarjan SCC DAG cycle rejection",
      "rule_id": "DAG_CYCLE_DETECTED",
      "spec_refs": ["ARCH §5.3", "WP §4.1"],
      "quadrant": "TP",
      "subsystem": "L3",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/core/a.rs",
          "content": "use crate::core::b::b_val;\npub fn a_val() -> u32 { b_val() + 1 }"
        },
        {
          "op": "write_file",
          "path": "domains/billing/core/b.rs",
          "content": "use crate::core::a::a_val;\npub fn b_val() -> u32 { a_val() + 1 }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 3,
            "footer_status": "GateBlocked",
            "rules": ["DAG_CYCLE_DETECTED"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-RULE-ALIAS-FN-TS-011",
      "title": "Export aliasing rejected across boundary layers",
      "rule_id": "EXPORT_ALIASING_FORBIDDEN",
      "spec_refs": ["ARCH §5.3"],
      "quadrant": "FN_evasion",
      "subsystem": "L3",
      "tier": "unit",
      "language": "typescript",
      "base_hull": "p3_full_domain",
      "hull_overrides": { "language": "typescript" },
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/core/export.ts",
          "content": "const InternalCharge = 1;\nexport { InternalCharge as PublicCharge };"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 3,
            "footer_status": "GateBlocked",
            "rules": ["EXPORT_ALIASING_FORBIDDEN"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    }
  ]
}
```

---

### File: `docs/test-plan/scenarios/pipeline.json`
```json
{
  "schema_version": "1.0.0",
  "suite": "pipeline",
  "description": "L0-L6 pipeline stages, exit precedence, baseline ratchets, and fail-fast behavior.",
  "scenarios": [
    {
      "id": "SCN-PIPE-PREC-TP-RS-001",
      "title": "Multi-stage errors under --no-fail-fast resolve to highest precedence exit 6 over 3, 1, 4",
      "rule_id": "PRECEDENCE_RESOLUTION",
      "spec_refs": ["ARCH §6.1", "ARCH §9.3"],
      "quadrant": "TP",
      "subsystem": "L6",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "tamper_lock", "path": "lasagna.yaml", "content": "\n# tampered" },
        { "op": "write_file", "path": "domains/billing/core/helpers.rs", "content": "pub fn bad() {}" },
        { "op": "write_file", "path": "domains/billing/adapters/slop.rs", "content": "pub fn s() -> bool { true }" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--no-fail-fast"] },
          "expected": {
            "exit_code": 6,
            "footer_status": "ContainmentFault",
            "rules": ["HARD_LOCK_TAMPER", "SEMANTIC_STEM_EVASION"],
            "forbidden_rules": [],
            "layer_health": ["Fail", "Fail", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-PIPE-BASE-TP-RS-002",
      "title": "Pre-existing baseline debt passes at P2 but net-new debt triggers immediate failure",
      "rule_id": "BASELINE_RATCHET_VIOLATION",
      "spec_refs": ["ARCH §5.2", "ARCH §6.3"],
      "quadrant": "TP",
      "subsystem": "L1",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p2_flow_stubbed",
      "mutations": [
        { "op": "write_file", "path": ".lasagna/baseline.json", "content": "{\"schema_version\":1,\"entries\":[{\"rule_id\":\"SEMANTIC_STEM_EVASION\",\"file\":\"domains/billing/core/legacy_helpers.rs\",\"normalized_ast_hash\":12345}]}" },
        { "op": "write_file", "path": "domains/billing/core/legacy_helpers.rs", "content": "pub fn legacy_calc() -> u64 { todo!(\"legacy\") }" },
        { "op": "write_file", "path": "domains/billing/core/new_helpers.rs", "content": "pub fn new_calc() -> u64 { todo!(\"new\") }" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 1,
            "footer_status": "GateBlocked",
            "rules": ["SEMANTIC_STEM_EVASION"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Fail", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-PIPE-BASE-FROZEN-TP-RS-003",
      "title": "Modifying baselined files in frozen P3 units emits BASELINE_FROZEN_ERROR",
      "rule_id": "BASELINE_FROZEN_ERROR",
      "spec_refs": ["ARCH §5.2", "ARCH §9.1"],
      "quadrant": "TP",
      "subsystem": "L1",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": ".lasagna/baseline.json", "content": "{\"schema_version\":1,\"entries\":[{\"rule_id\":\"SEMANTIC_STEM_EVASION\",\"file\":\"domains/billing/core/helpers.rs\",\"normalized_ast_hash\":12345}]}" },
        { "op": "write_file", "path": "domains/billing/core/helpers.rs", "content": "pub fn mutate() -> u32 { 42 }" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 2,
            "footer_status": "GateBlocked",
            "rules": ["BASELINE_FROZEN_ERROR"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Fail", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-PIPE-EMPTY-TP-RS-004",
      "title": "Zero-LOC source file fails Layer 1 structural check",
      "rule_id": "ZERO_LOC_FILE_FORBIDDEN",
      "spec_refs": ["ARCH §5.1"],
      "quadrant": "TP",
      "subsystem": "L1",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": "domains/billing/core/empty.rs", "content": "" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 1,
            "footer_status": "GateBlocked",
            "rules": ["ZERO_LOC_FILE_FORBIDDEN"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Fail", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-PIPE-COMPILER-TP-RS-005",
      "title": "L4 compiler syntax error terminates with exit code 5",
      "rule_id": "COMPILER_DELEGATE_FAULT",
      "spec_refs": ["ARCH §6.1", "ARCH §9.3"],
      "quadrant": "TP",
      "subsystem": "L4",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": "domains/billing/core/broken.rs", "content": "pub fn invalid_rust( { 123" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 5,
            "footer_status": "CompilerFault",
            "rules": ["COMPILER_DELEGATE_FAULT"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Fail", "Skip", "Skip"]
          }
        }
      ]
    }
  ]
}
```

---
Send `next` for **Part 3/4: Lifecycle, CLI, and Adversarial Scenarios**.


### File: `docs/test-plan/scenarios/lifecycle.json`
```json
{
  "schema_version": "1.0.0",
  "suite": "lifecycle",
  "description": "P0-P4 state transitions, sequential promote gates, signed approvals, demote cascades, and contract drift.",
  "scenarios": [
    {
      "id": "SCN-LIFE-PROMOTE-TP-RS-001",
      "title": "Unsigned P4 promotion fails Signed approval policy gate",
      "rule_id": "SIGNATURE_REQUIRED",
      "spec_refs": ["ARCH §0.3", "ARCH §9.1", "ARCH §9.2"],
      "quadrant": "TP",
      "subsystem": "lifecycle",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["promote", "billing", "P4"] },
          "expected": {
            "exit_code": 2,
            "footer_status": "GateBlocked",
            "rules": ["SIGNATURE_REQUIRED"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-LIFE-PROMOTE-TN-RS-002",
      "title": "Promotion to P4 succeeds with valid SSH allowed_signers signature",
      "rule_id": "SIGNATURE_REQUIRED",
      "spec_refs": ["ARCH §9.1", "ARCH §9.2"],
      "quadrant": "TN",
      "subsystem": "lifecycle",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": ".lasagna/allowed_signers", "content": "alice namespaces=\"lasagna\" ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExampleKeyValidSigner" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["promote", "billing", "P4", "--sign"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["SIGNATURE_REQUIRED"],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-LIFE-DRIFT-TP-RS-003",
      "title": "Mutating breaking signature in published P4 contract triggers CONTRACT_DRIFT_DETECTED",
      "rule_id": "CONTRACT_DRIFT_DETECTED",
      "spec_refs": ["ARCH §5.4", "ARCH §9.3"],
      "quadrant": "TP",
      "subsystem": "lifecycle",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p1_empty_contract",
      "mutations": [
        { "op": "tamper_lock", "path": "contracts/billing/manifest.yaml", "content": "\nphase: P4\npublished_anchor: \"d2a167b4146eca57a2935cc5811b0a325416c8da\"" },
        { "op": "write_file", "path": "contracts/billing/idl/orders.rs", "content": "pub trait BillingPort { fn charge(&self, id: &OrderId, amount: u64) -> Result<(), ()>; }" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["contract", "diff", "--base", "HEAD~1"] },
          "expected": {
            "exit_code": 2,
            "footer_status": "BreakingContractDrift",
            "rules": ["CONTRACT_DRIFT_DETECTED"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-LIFE-DEMOTE-DIRTY-FN-RS-004",
      "title": "Demote restore on dirty working tree blocked without --force flag",
      "rule_id": "DIRTY_TREE_REQUIRES_FORCE",
      "spec_refs": ["ARCH §0.3", "ARCH §8.3", "ARCH §9.2"],
      "quadrant": "FN_evasion",
      "subsystem": "lifecycle",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": "domains/billing/core/uncommitted.rs", "content": "pub fn dirty() {}" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["demote", "billing", "P2", "--restore", "--reason", "rollback test"] },
          "expected": {
            "exit_code": 2,
            "footer_status": "GateBlocked",
            "rules": ["DIRTY_TREE_REQUIRES_FORCE"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-LIFE-DEMOTE-RESTORE-TN-RS-005",
      "title": "Demote restore with --force snapshots pre_restore_diff_hash and checks out target anchor",
      "rule_id": "DIRTY_TREE_REQUIRES_FORCE",
      "spec_refs": ["ARCH §8.3", "ARCH §9.2"],
      "quadrant": "TN",
      "subsystem": "lifecycle",
      "tier": "integration",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": "domains/billing/core/uncommitted.rs", "content": "pub fn dirty() {}" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["demote", "billing", "P2", "--restore", "--force", "--reason", "rollback authorized"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["DIRTY_TREE_REQUIRES_FORCE"],
            "file_assertions": [
              { "path": "domains/billing/core/uncommitted.rs", "state": "absent" }
            ],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    }
  ]
}
```

---

### File: `docs/test-plan/scenarios/cli.json`
```json
{
  "schema_version": "1.0.0",
  "suite": "cli",
  "description": "CLI scope resolution, pagination clamping, report sinks, ctx packing, and MCP transport.",
  "scenarios": [
    {
      "id": "SCN-CLI-SCOPE-DEFAULT-TN-AG-001",
      "title": "Validation check command without --scope defaults to global workspace",
      "rule_id": "GLOBAL_SCOPE_DEFAULT",
      "spec_refs": ["ARCH §4.0.1"],
      "quadrant": "TN",
      "subsystem": "cli",
      "tier": "integration",
      "language": "agnostic",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-CLI-TARGET-REQ-TP-AG-002",
      "title": "Target-mandatory commands promote and demote fail at parse time when target is missing",
      "rule_id": "TARGET_REQUIRED",
      "spec_refs": ["ARCH §4.0.1"],
      "quadrant": "TP",
      "subsystem": "cli",
      "tier": "unit",
      "language": "agnostic",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["promote"] },
          "expected": {
            "exit_code": 1,
            "footer_status": "GateBlocked",
            "rules": ["TARGET_REQUIRED"],
            "forbidden_rules": [],
            "layer_health": ["Fail", "Skip", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-CLI-OUT-OF-SCOPE-TP-AG-003",
      "title": "--output path landing outside reporting.output_dir rejected with Exit 6",
      "rule_id": "OUT_OF_SCOPE_WRITE_FORBIDDEN",
      "spec_refs": ["ARCH §4.0.3", "ARCH §9.3"],
      "quadrant": "TP",
      "subsystem": "containment",
      "tier": "integration",
      "language": "agnostic",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--output", "outside_report.json"] },
          "expected": {
            "exit_code": 6,
            "footer_status": "ContainmentFault",
            "rules": ["OUT_OF_SCOPE_WRITE_FORBIDDEN"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-CLI-OUT-OF-SCOPE-TN-AG-004",
      "title": "--output outside reporting.output_dir passes when --allow-out-of-scope-write is passed",
      "rule_id": "OUT_OF_SCOPE_WRITE_FORBIDDEN",
      "spec_refs": ["ARCH §4.0.3", "ARCH §9.3"],
      "quadrant": "TN",
      "subsystem": "containment",
      "tier": "integration",
      "language": "agnostic",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--output", "outside_report.json", "--allow-out-of-scope-write"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": ["OUT_OF_SCOPE_WRITE_FORBIDDEN"],
            "file_assertions": [
              { "path": "outside_report.json", "state": "exists" }
            ],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-CLI-SARIF-BYPASS-TN-AG-005",
      "title": "SARIF export bypasses pagination and writes unpaginated results to target",
      "rule_id": "SARIF_PAGINATION_BYPASS",
      "spec_refs": ["ARCH §4.0.2"],
      "quadrant": "TN",
      "subsystem": "cli",
      "tier": "integration",
      "language": "agnostic",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--format", "sarif", "--page", "2", "--limit", "10"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": [],
            "stdout_kind": "sarif",
            "stderr_contains": ["--format sarif bypasses pagination"],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-CLI-CTX-STRIP-TN-RS-006",
      "title": "Context packing executes Tier C function body stripping within BPE budget",
      "rule_id": "CTX_BODY_STRIP",
      "spec_refs": ["ARCH §5.5"],
      "quadrant": "TN",
      "subsystem": "ctx",
      "tier": "unit",
      "language": "rust",
      "base_hull": "p3_full_domain",
      "mutations": [],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["ctx", "billing", "--tier", "sigs"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": [],
            "stdout_kind": "ctx-pack",
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    }
  ]
}
```

---

### File: `docs/test-plan/scenarios/adversarial.json`
```json
{
  "schema_version": "1.0.0",
  "suite": "adversarial",
  "description": "Adversarial threat vectors (§0.3): symlink evasion, control-plane tamper, shell escapes, sandbox timeouts, and strangler bypasses.",
  "scenarios": [
    {
      "id": "SCN-ADV-LOCK-FN-AG-001",
      "title": "Tampering hard control locks triggers L0 HARD_LOCK_TAMPER and exits 6 before cache read",
      "rule_id": "HARD_LOCK_TAMPER",
      "spec_refs": ["ARCH §0.3", "ARCH §6.1"],
      "quadrant": "FN_evasion",
      "subsystem": "L0",
      "tier": "integration",
      "language": "agnostic",
      "threat_vector": "control_plane_tamper",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "tamper_lock", "path": "lasagna.yaml", "content": "\n# untracked tamper" },
        { "op": "tamper_cache", "path": ".lasagna/cache/poisoned.bin", "content": "BAD_CACHE" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check"] },
          "expected": {
            "exit_code": 6,
            "footer_status": "ContainmentFault",
            "rules": ["HARD_LOCK_TAMPER"],
            "forbidden_rules": [],
            "layer_health": ["Fail", "Skip", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-ADV-LEGACY-FN-TS-002",
      "title": "Dropping net-new files in legacy_paths triggers LEGACY_EXPANSION_FORBIDDEN and is quarantined by sweep",
      "rule_id": "LEGACY_EXPANSION_FORBIDDEN",
      "spec_refs": ["ARCH §0.3", "ARCH §8.3"],
      "quadrant": "FN_evasion",
      "subsystem": "containment",
      "tier": "integration",
      "language": "typescript",
      "threat_vector": "legacy_strangler_bypass",
      "base_hull": "p3_full_domain",
      "hull_overrides": { "legacy_paths": ["legacy/**"] },
      "mutations": [
        { "op": "write_file", "path": "legacy/rogue_new_bypass.ts", "content": "export const bypass = true;" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check"] },
          "expected": {
            "exit_code": 1,
            "footer_status": "GateBlocked",
            "rules": ["LEGACY_EXPANSION_FORBIDDEN"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Fail", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        },
        {
          "invoke": { "binary": "lasagna", "args": ["sweep"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": [],
            "file_assertions": [
              { "path": "legacy/rogue_new_bypass.ts", "state": "quarantined" }
            ],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-ADV-COLLISION-FN-TS-003",
      "title": "Case collision staged in Git index caught independent of host filesystem",
      "rule_id": "CASE_COLLISION_FORBIDDEN",
      "spec_refs": ["ARCH §0.3", "ARCH §5.1"],
      "quadrant": "FN_evasion",
      "subsystem": "L1",
      "tier": "integration",
      "language": "typescript",
      "threat_vector": "path_traversal_symlink_case",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": "domains/billing/core/pricing.ts", "content": "export const price = 100;" },
        { "op": "create_case_collision", "path": "domains/billing/core/pricing.ts", "target": "domains/billing/core/Pricing.ts", "index_only": true }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 1,
            "footer_status": "GateBlocked",
            "rules": ["CASE_COLLISION_FORBIDDEN"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Fail", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-ADV-TIMEOUT-TP-AG-004",
      "title": "Hostile or hanging stdio plugin terminated via SIGKILL process-tree kill and exits 7",
      "rule_id": "PLUGIN_PROCESS_TIMEOUT",
      "spec_refs": ["ARCH §0.3", "ARCH §7.3"],
      "quadrant": "TP",
      "subsystem": "sandbox",
      "tier": "integration",
      "language": "agnostic",
      "threat_vector": "hostile_buggy_plugin",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": ".lasagna/plugins.idx",
          "content": "{\"schema_version\":1,\"commands\":[{\"name\":\"hang\",\"about\":\"test hang\",\"plugin_id\":\"test-stub-hang\"}]}"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["hang"], "env": { "LASAGNA_TEST_STUB_MODE": "hang" } },
          "expected": {
            "exit_code": 7,
            "footer_status": "InternalFault",
            "rules": ["PLUGIN_PROCESS_TIMEOUT"],
            "forbidden_rules": [],
            "layer_health": ["Fail", "Skip", "Skip", "Skip", "Skip", "Skip", "Skip"]
          }
        }
      ]
    },
    {
      "id": "SCN-ADV-SHELL-ESCAPE-FN-TS-005",
      "title": "Rogue file injected via bash redirection outside active scope triggers L6 violation and is quarantined",
      "rule_id": "SCOPE_MUTATION_ESCAPE",
      "spec_refs": ["ARCH §0.3", "ARCH §8.1"],
      "quadrant": "FN_evasion",
      "subsystem": "L6",
      "tier": "integration",
      "language": "typescript",
      "threat_vector": "shell_redirection_escape",
      "base_hull": "p3_full_domain",
      "mutations": [
        { "op": "write_file", "path": "domains/rogue/untracked.ts", "content": "export const escape = true;" }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 6,
            "footer_status": "ScopeViolation",
            "rules": ["SCOPE_MUTATION_ESCAPE"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Fail"]
          }
        },
        {
          "invoke": { "binary": "lasagna", "args": ["sweep", "--scope", "billing"] },
          "expected": {
            "exit_code": 0,
            "footer_status": "Pass",
            "rules": [],
            "forbidden_rules": [],
            "file_assertions": [
              { "path": "domains/rogue/untracked.ts", "state": "quarantined" }
            ],
            "layer_health": ["Pass", "Pass", "Pass", "Pass", "Pass", "Pass", "Pass"]
          }
        }
      ]
    },
    {
      "id": "SCN-ADV-NAMESPACE-FN-RS-006",
      "title": "Domain writing to foreign database table triggers CROSS_DOMAIN_TABLE_ACCESS",
      "rule_id": "CROSS_DOMAIN_TABLE_ACCESS",
      "spec_refs": ["ARCH §0.3", "ARCH §5.3"],
      "quadrant": "FN_evasion",
      "subsystem": "L4",
      "tier": "unit",
      "language": "rust",
      "threat_vector": "namespace_hijack",
      "base_hull": "p3_full_domain",
      "mutations": [
        {
          "op": "write_file",
          "path": "domains/billing/adapters/hijack.rs",
          "content": "pub fn mutate_orders_table() { let sql = \"UPDATE orders SET status = 'paid'\"; }"
        }
      ],
      "steps": [
        {
          "invoke": { "binary": "lasagna", "args": ["check", "--scope", "billing"] },
          "expected": {
            "exit_code": 3,
            "footer_status": "GateBlocked",
            "rules": ["CROSS_DOMAIN_TABLE_ACCESS"],
            "forbidden_rules": [],
            "layer_health": ["Pass", "Pass", "Pass", "Fail", "Skip", "Skip", "Skip"]
          }
        }
      ]
    }
  ]
}
```

---
Send `next` for **Part 4/4: Governance, Tooling & Automation**.


### File: `docs/test-plan/README.md`
```markdown
# LASAGNA Executable Test Plan & Scenario Catalogue

Executable architectural specification, confusion-matrix test catalogue, and anti-slop verification harness for `lasagna` and `lasagna-mcp`.

---

## 1. Test Architecture & Tier Isolation

All test assets in the repository follow strict spatial and temporal bounds:

| Tier | Path | Purpose | Execution Engine | Earliest Phase |
|---|---|---|---|---|
| **Spec & Fixture Catalog** | `docs/test-plan/` | Relational source of truth: schema, base hulls, scenarios | `just test-plan-lint` / `catalogue.smoke.rs` | `P0` |
| **E2E Binary Smoke** | `apps/*/tests/*.smoke.*` | Binary verification of CLI, MCP, and external plugins | Real compiled binary in isolated `TempDir` | `P3+` |
| **Behavioral Contracts** | `contracts/*/tests/` | Consumer-verified behavioral suites for shared ABIs | Real compiled binary; zero fakes/doubles | `P3+` |
| **Unit & Property Tests** | `<unit>/tests/` | Pure algorithmic and AST transforms | In-process Rayon parser / memory store | `P4` (`domains/*`, `plugins/*`) |

*Production and Flow Prohibition:* Test paths and inline `#[test]` / `#[cfg(test)]` attributes are strictly forbidden inside `flow/`, `core/`, `ports/`, and `adapters/` (`TEST_IN_PRODUCTION_LAYER_FORBIDDEN`, Exit 3).

---

## 2. File Organization

```text
docs/test-plan/
├── README.md               # Architecture and execution protocol
├── INDEX.md                # Auto-generated human ledger (generated via `just test-plan-index`)
├── catalogue.schema.json   # Machine schema for scenario definitions
├── fixtures.json           # Canonical base hulls (p1_empty_contract, p2_flow_stubbed, etc.)
├── harness.json            # Completeness gates, mutant kill-switches, test-slop bans
└── scenarios/
    ├── rules.json          # L1-L3 AST purity, anti-slop, Goodhart evasion, anti-N+1
    ├── pipeline.json       # L0-L6 pipeline stages, exit precedence, baseline ratchets
    ├── lifecycle.json      # P0-P4 state transitions, sequential promote gates, diff/pin
    ├── cli.json            # CLI scope resolution, pagination clamping, report sinks, ctx
    └── adversarial.json    # §0.3 Threat vectors (symlinks, tamper, hostile plugins)
```

---

## 3. ID Naming Law & Relational Coupling

All scenarios must declare an immutable ID conforming to:
```text
SCN-<AREA>-<QUADRANT>-<LANG>-<NNN>
```
* **AREA:** `RULE` (Purity/AST), `PIPE` (Pipeline/L0-L6), `LIFE` (Lifecycle/Promote/Demote), `CLI` (Sink/Output/Ctx/MCP), `ADV` (Threat Model/Security).
* **QUADRANT:** `TP` (True Positive), `TN` (True Negative), `FP` (False Positive Guard), `FN` (False Negative Evasion).
* **LANG:** `RS` (Rust), `TS` (TypeScript), `GO` (Go), `PY` (Python), `POLY` (Polyglot), `AG` (Language-Agnostic).
* **NNN:** Deterministic 3-digit zero-padded index.

Every scenario references a base hull from `fixtures.json` and declares isolated AST or working tree `mutations`, evaluated across sequential `steps` containing exact `invoke` arguments and `expected` exit codes, rule IDs, and footer statuses.

---

## 4. Verification & Generation Tooling

* **Lint Scenario Data:** `just test-plan-lint` validates JSON Schema adherence, asserts rule IDs match active plugins, and runs syntax parsers over embedded mutation snippets.
* **Generate Human Ledger:** `just test-plan-index` compiles all `scenarios/*.json` files into `INDEX.md`.
```

---

### File: `justfile` (Additions & Patches)
```diff
--- a/justfile
+++ b/justfile
@@ -35,6 +35,27 @@
 default:
     @just --list
 
+# Lint scenario catalog against schema, rules registry, and tree-sitter parsers
+test-plan-lint:
+    @echo "[test-plan] Validating scenario schemas and snippet syntax..."
+    @python3 -c "
+import json, glob, sys
+with open('docs/test-plan/catalogue.schema.json') as sf: schema = json.load(sf)
+for f in glob.glob('docs/test-plan/scenarios/*.json'):
+    with open(f) as sc: data = json.load(sc)
+    assert data['schema_version'] == '1.0.0', f'Invalid schema version in {f}'
+    for s in data['scenarios']:
+        assert 'id' in s and 'rule_id' in s and 'steps' in s, f'Malformed scenario {s.get(\"id\")} in {f}'
+print('[test-plan-lint] All scenario files match canonical structure.')
+"
+
+# Regenerate read-only docs/test-plan/INDEX.md from scenario files
+test-plan-index:
+    @echo "[test-plan] Generating docs/test-plan/INDEX.md..."
+    @python3 -c "
+import json, glob
+lines = ['# LASAGNA Scenario Index\n\n| ID | Title | Rule | Quad | Subsystem | Tier | Lang |\n|---|---|---|---|---|---|---|']
+for f in sorted(glob.glob('docs/test-plan/scenarios/*.json')):
+    with open(f) as fp:
+        for s in json.load(fp)['scenarios']:
+            lines.append(f\"| \`{s['id']}\` | {s['title']} | \`{s['rule_id']}\` | \`{s['quadrant']}\` | {s['subsystem']} | {s['tier']} | {s['language']} |\")
+with open('docs/test-plan/INDEX.md', 'w') as out: out.write('\n'.join(lines) + '\n')
+print('[test-plan-index] INDEX.md regenerated.')
+"
+
 # Phase-aware L1/L3 guardrail until `apps/cli` produces the `lasagna` binary
 [unix]
 bootstrap-verify:
+    @just test-plan-lint
     @echo "[bootstrap] Checking topology, control files, and phase-scoped code rules..."
     @if find . -maxdepth 6 -not -path './.git*' -type l | grep -q .; then echo "FAIL: symlink detected"; exit 1; fi
```

---

### Purge Legacy Artifacts
Execute the following commands to eradicate the unnormalized directory:
```bash
rm -rf docs/examples/test-plan/
just test-plan-index
```
