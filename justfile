set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]
export LASAGNA_RES := env("LASAGNA_RES", "min")
cargo_profile := if LASAGNA_RES == "min" { "min-res" } else { "dev" }
cargo_jobs    := if LASAGNA_RES == "min" { "1" } else { "0" }
rayon_threads := if LASAGNA_RES == "min" { "1" } else { "0" }
cargo_inc     := if LASAGNA_RES == "min" { "0" } else { "1" }
export CARGO_BUILD_JOBS := cargo_jobs
export CARGO_INCREMENTAL := cargo_inc
export RAYON_NUM_THREADS := rayon_threads
default:
    @just --list
export lint_py := '''
import json
import glob
import sys

REQUIRED = ["id", "title", "rule_id", "quadrant", "subsystem", "tier", "language", "base_hull", "mutations", "steps"]
QUADRANTS = {"TP", "TN", "FP_guard", "FN_evasion"}
TIERS = {"unit", "integration", "e2e", "perf"}
LANGS = {"rust", "typescript", "go", "python", "agnostic"}
VECTORS = {"path_traversal_symlink_case", "control_plane_tamper", "forged_unsigned_approval",
           "unchecked_demotion_wipe", "locked_contract_bypass", "shell_redirection_escape",
           "hostile_buggy_plugin", "floating_remote_dep", "legacy_strangler_bypass",
           "namespace_hijack", "silent_slop_insertion"}

# accepted rule ids: registry kebab ids + registry codes + kernel codes
accepted = set()
for reg in glob.glob("plugins/*/assets/rules.json"):
    doc = json.load(open(reg))
    for r in doc["rules"]:
        if isinstance(r, dict):
            accepted.add(r["id"])
            accepted.add(r.get("code", ""))
        else:
            accepted.add(r)
KERNEL_CODES = {"SEMANTIC_STEM_EVASION", "RULE_OF_THREE_CLONE", "ZERO_LOC_FILE_FORBIDDEN", "OUT_OF_ALLOWLIST", "MAX_PRAGMAS_PER_UNIT", "DIR_LAYER_FILE_LIMIT", "TOPOLOGY_SINGLE_FILE_DIR", "CONTRACT_FILE_LIMIT", "TESTS_FILE_LIMIT", "BARREL_POLICY_VIOLATED", "PHANTOM_OWNERSHIP_CLAIM", "PRECEDENCE_RESOLUTION", "BASELINE_RATCHET_VIOLATION", "BASELINE_FROZEN_ERROR",
                "COMPILER_DELEGATE_FAULT", "GLOBAL_SCOPE_DEFAULT", "TARGET_REQUIRED",
                "OUT_OF_SCOPE_WRITE_FORBIDDEN", "SARIF_PAGINATION_BYPASS", "CTX_BODY_STRIP",
                "SIGNATURE_REQUIRED", "CONTAINMENT_VIOLATION", "HARD_LOCK_TAMPER",
                "PLUGIN_PROCESS_TIMEOUT", "LEGACY_EXPANSION_FORBIDDEN", "CASE_COLLISION_FORBIDDEN",
                "SCOPE_MUTATION_ESCAPE", "CONTRACT_DRIFT_DETECTED", "DIRTY_TREE_REQUIRES_FORCE",
                "FLOW_PURITY_LEAK", "TRANSPARENT_PRIMITIVE_ALIAS", "NONDETERMINISTIC_TEST",
                "CONTRACT_BLAST_RADIUS_EXCEEDED", "DIAMOND_CONFLICT", "REDUNDANT_AGENT_SPEC",
                "AGENT_MD_NEGATIVE_INVARIANTS_MISSING", "AGENT_SPEC_BUDGET", "SILENT_SLOP_DETECTED",
                "PRE_SHIP_WIRE_ALIAS", "RESIDUAL_ZOMBIE_FILE"}
accepted |= KERNEL_CODES
accepted.discard("")

fail = []
quads, vectors, exits, langs, tiers = {}, set(), set(), set(), set()
count = 0
for f in sorted(glob.glob("docs/test-plan/scenarios/*.json")):
    doc = json.load(open(f))
    if doc.get("schema_version") != "1.0.0":
        fail.append(f"{f}: schema_version must be 1.0.0")
    if "suite" not in doc:
        fail.append(f"{f}: missing suite")
    for s in doc.get("scenarios", []):
        count += 1
        sid = s.get("id", "<no id>")
        for key in REQUIRED:
            if key not in s:
                fail.append(f"{sid}: missing required field `{key}`")
        if s.get("quadrant") not in QUADRANTS:
            fail.append(f"{sid}: quadrant `{s.get('quadrant')}` not in {sorted(QUADRANTS)}")
        if s.get("tier") not in TIERS:
            fail.append(f"{sid}: tier `{s.get('tier')}` not in {sorted(TIERS)}")
        if s.get("language") not in LANGS:
            fail.append(f"{sid}: language `{s.get('language')}` not in {sorted(LANGS)}")
        rid = s.get("rule_id", "")
        if rid and rid not in accepted:
            fail.append(f"{sid}: rule_id `{rid}` not declared in any plugins/*/assets/rules.json registry or kernel code table")
        quads.setdefault(rid, set()).add(s.get("quadrant"))
        if s.get("threat_vector"):
            if s["threat_vector"] not in VECTORS:
                fail.append(f"{sid}: unknown threat_vector `{s['threat_vector']}`")
            vectors.add(s["threat_vector"])
        for step in s.get("steps", []):
            exp = step.get("expected", {})
            exits.add(exp.get("exit_code"))
        langs.add(s.get("language"))
        tiers.add(s.get("tier"))
        for m in s.get("mutations", []):
            if m.get("op") not in {"write_file", "append_file", "delete_file", "create_symlink", "create_hardlink", "create_case_collision", "mkdir_empty", "git_commit", "git_stage", "tamper_lock", "tamper_cache"}:
                fail.append(f"{sid}: unknown mutation op `{m.get('op')}`")

# completeness gate (docs/test-plan/harness.json)
missing_quads = {r: sorted(QUADRANTS - q) for r, q in quads.items() if q != QUADRANTS}
for r, missing in list(missing_quads.items())[:8]:
    fail.append(f"completeness: rule `{r}` missing quadrants {missing}")
if len(missing_quads) > 8:
    fail.append(f"completeness: ...and {len(missing_quads) - 8} more rules with missing quadrants")
missing_vectors = VECTORS - vectors
if missing_vectors:
    fail.append(f"completeness: threat vectors with zero scenarios: {sorted(missing_vectors)}")
missing_exits = {0, 1, 2, 3, 4, 5, 6, 7} - {e for e in exits if e is not None}
if missing_exits:
    fail.append(f"completeness: exit codes with zero scenarios: {sorted(missing_exits)}")
missing_langs = {"rust", "typescript", "go", "python"} - langs
if missing_langs:
    fail.append(f"completeness: languages with zero scenarios: {sorted(missing_langs)}")
if "e2e" not in tiers:
    fail.append("completeness: e2e tier has zero scenarios (require_real_binary_for_tiers)")

if fail:
    print("[test-plan-lint] FAIL:")
    for line in fail:
        print("  -", line)
    sys.exit(1)
print(f"[test-plan-lint] {count} scenarios across {len(quads)} rules: schema, registry cross-check, and completeness gate PASS.")
'''
test-plan-lint:
    @echo "[test-plan] Validating scenario schemas and snippet syntax..."
    @python3 -c "$lint_py"
export index_py := '''
import json, glob
lines = ['# LASAGNA Scenario Index\n\n| ID | Title | Rule | Quad | Subsystem | Tier | Lang |\n|---|---|---|---|---|---|---|']
for f in sorted(glob.glob('docs/test-plan/scenarios/*.json')):
    with open(f) as fp:
        for s in json.load(fp)['scenarios']:
            lines.append(f"| `{s['id']}` | {s['title']} | `{s['rule_id']}` | `{s['quadrant']}` | {s['subsystem']} | {s['tier']} | {s['language']} |")
with open('docs/test-plan/INDEX.md', 'w') as out: out.write('\n'.join(lines) + '\n')
print('[test-plan-index] INDEX.md regenerated.')
'''
test-plan-index:
    @echo "[test-plan] Generating docs/test-plan/INDEX.md..."
    @python3 -c "$index_py"
[unix]
bootstrap-verify:
    @just test-plan-lint
    @echo "[bootstrap] Checking topology, control files, and phase-scoped code rules..."
    @if find . -maxdepth 6 -not -path './.git*' -not -path './target*' -type l | grep -q .; then echo "FAIL: symlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -not -path './target*' -type f -links +1 | grep -q .; then echo "FAIL: hardlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -not -path './target*' -name '.gitkeep' | grep -q .; then echo "FAIL: .gitkeep banned"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -not -path './.lasagna*' -not -path './target*' -type f -empty | grep -q .; then echo "FAIL: 0-LOC empty file detected"; exit 1; fi
    @dups=$(find . -maxdepth 6 -not -path './.git*' -not -path './target*' | tr '[:upper:]' '[:lower:]' | sort | uniq -d); test -z "$dups" || { echo "FAIL: case collision: $dups"; exit 1; }
    @grep -q "<!-- lasagna:begin -->" AGENTS.md && grep -q "<!-- lasagna:end -->" AGENTS.md && grep -q "## Negative Invariants" AGENTS.md || { echo "FAIL: AGENTS.md missing fence or Negative Invariants"; exit 1; }
    @for u in contracts/* domains/* plugins/* apps/* platform/* frontend/* infra/*; do \
        test -f "$u/manifest.yaml" || { echo "FAIL: missing manifest.yaml in $u"; exit 1; }; \
        phase=$(awk '/^phase:/{print $2}' "$u/manifest.yaml"); \
        test -n "$phase" || { echo "FAIL: missing phase in $u/manifest.yaml"; exit 1; }; \
        if [ "$phase" = "P0" ] && find "$u" -type f \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' -o -name '*.go' -o -name '*.py' \) | grep -q .; then \
            echo "FAIL: $u is P0 but contains code files"; exit 1; \
        fi; \
        if [ "$phase" = "P0" ] || [ "$phase" = "P1" ] || [ "$phase" = "P2" ]; then \
            if find "$u" -type f \( -path '*/tests/*' -o -name '*.test.*' -o -name '*.tests.*' -o -name '*.smoke.*' -o -name '*.unit.*' -o -name '*.prop.*' -o -name '*.integration.*' -o -name '*_test.*' \) | grep -q .; then \
                echo "FAIL: $u is $phase (P0-P2 forbids tests)"; exit 1; \
            fi; \
        fi; \
        if [ "$phase" != "P4" ] && echo "$u" | grep -qE '^(domains|plugins)/' && [ -d "$u/tests" ]; then \
            echo "FAIL: $u is $phase (unit tests/ forbidden below P4)"; exit 1; \
        fi; \
    done
    @for u in domains/*; do \
        test -f "$u/AGENT.md" || { echo "FAIL: missing AGENT.md in $u"; exit 1; }; \
        grep -q "## Negative Invariants" "$u/AGENT.md" || { echo "FAIL: missing Negative Invariants in $u/AGENT.md"; exit 1; }; \
        words=$(wc -w < "$u/AGENT.md"); test "$words" -le 450 || { echo "FAIL: $u/AGENT.md likely >600 BPE ($words words)"; exit 1; }; \
    done
    @for u in contracts/* infra/*; do \
        ! test -f "$u/AGENT.md" || { echo "FAIL: $u forbids AGENT.md"; exit 1; }; \
    done
    @if grep -rnE '(^|\s)[&*][a-zA-Z0-9_-]+' lasagna.yaml lasagna.lock contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml infra/*/manifest.yaml; then \
        echo "FAIL: YAML anchors/aliases banned"; exit 1; \
    fi
    @echo "[bootstrap] PASS (RES={{LASAGNA_RES}})"
[windows]
bootstrap-verify:
    @Write-Host "[bootstrap] Checking topology, control files, and phase-scoped code rules..."
    @just test-plan-lint
    @if (Get-ChildItem -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\\.git(\\|$)' -and ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) }) { throw "FAIL: symlink/reparse detected" }
    @if (Get-ChildItem -Recurse -Force -Filter '.gitkeep' -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\\.git(\\|$)' }) { throw "FAIL: .gitkeep banned" }
    @if (Get-ChildItem -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\(\.git|\.lasagna|target)(\\|$)' -and $_.Length -eq 0 }) { throw "FAIL: 0-LOC empty file detected" }
    @if (Get-ChildItem -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.LinkType -eq 'HardLink' }) { throw "FAIL: hardlink detected" }
    @$dups = Get-ChildItem -Recurse -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\(\.git|target)(\\|$)' } | Group-Object { $_.FullName.ToLowerInvariant() } | Where-Object { $_.Count -gt 1 }; if ($dups) { throw "FAIL: case collision" }
    @$ag = Get-Content -Raw AGENTS.md; if ($ag -notmatch '<!-- lasagna:begin -->' -or $ag -notmatch '<!-- lasagna:end -->' -or $ag -notmatch '## Negative Invariants') { throw "FAIL: AGENTS.md missing fence or Negative Invariants" }
    @foreach ($u in Get-ChildItem -Directory contracts,domains,plugins,apps,platform,frontend,infra) { \
        $m = Join-Path $u.FullName 'manifest.yaml'; if (-not (Test-Path $m)) { throw "FAIL: missing manifest.yaml in $($u.FullName)" }; \
        $raw = Get-Content -Raw $m; if ($raw -notmatch '(?m)^phase:\s*(\S+)') { throw "FAIL: missing phase in $m" }; \
        if ($Matches[1] -eq 'P0' -and (Get-ChildItem -Path $u.FullName -Recurse -File -Include *.rs,*.ts,*.tsx,*.go,*.py)) { throw "FAIL: $($u.FullName) is P0 but contains code files" }; \
        if ($Matches[1] -in @('P0','P1','P2') -and (Get-ChildItem -Path $u.FullName -Recurse -File | Where-Object { $_.FullName -match '[/\\]tests[/\\]|\.(test|tests|smoke|unit|prop|integration)\.|_test\.' })) { throw "FAIL: $($u.FullName) is $($Matches[1]) (P0-P2 forbids tests)" }; \
        if ($Matches[1] -ne 'P4' -and ($u.Parent.Name -in @('domains','plugins')) -and (Test-Path (Join-Path $u.FullName 'tests'))) { throw "FAIL: $($u.FullName) forbids unit tests/ below P4" }; \
    }
    @foreach ($d in Get-ChildItem -Directory domains) { \
        $a = Join-Path $d.FullName 'AGENT.md'; if (-not (Test-Path $a)) { throw "FAIL: missing AGENT.md in $($d.FullName)" }; \
        if ((Get-Content -Raw $a) -notmatch '## Negative Invariants') { throw "FAIL: missing Negative Invariants in $a" }; \
    }
    @foreach ($u in Get-ChildItem -Directory contracts,infra) { if (Test-Path (Join-Path $u.FullName 'AGENT.md')) { throw "FAIL: $($u.FullName) forbids AGENT.md" } }
    @if (Select-String -Path lasagna.yaml,lasagna.lock -Pattern '[&*][a-zA-Z0-9_-]+' -Quiet) { throw "FAIL: YAML anchors/aliases banned" }
    @if (Select-String -Path (Get-ChildItem contracts/*/manifest.yaml,domains/*/manifest.yaml,plugins/*/manifest.yaml,apps/*/manifest.yaml,platform/*/manifest.yaml) -Pattern '[&*][a-zA-Z0-9_-]+' -Quiet) { throw "FAIL: YAML anchors/aliases banned" }
    @Write-Host "[bootstrap] PASS (RES={{LASAGNA_RES}})"
[unix]
dag-guard:
    @for f in domains/*/Cargo.toml plugins/*/Cargo.toml; do \
        [ -f "$f" ] || continue; \
        if grep -qE '(domains/|plugins/)' "$f"; then \
            echo "FAIL: illegal cross-domain/plugin dep in $f"; exit 1; \
        fi; \
    done
    @echo "[dag-guard] PASS"
[windows]
dag-guard:
    @Get-ChildItem -Path domains/*/Cargo.toml,plugins/*/Cargo.toml | ForEach-Object { \
        if (Select-String -Path $_.FullName -Pattern '(domains/|plugins/)' -Quiet) { throw "FAIL: illegal cross-domain/plugin dep in $($_.FullName)" } \
    }
    @Write-Host "[dag-guard] PASS"
build:
    @echo "[build] profile={{cargo_profile}} jobs={{cargo_jobs}} inc={{cargo_inc}}"
    cargo check --workspace --profile {{cargo_profile}}
build-release:
    cargo build --release {{ if LASAGNA_RES == "min" { "--profile release-min" } else { "" } }}
test:
    @if grep -rqE '^phase:\s*P[34]' contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml 2>/dev/null; then \
        cargo test --workspace --profile {{cargo_profile}} -- --test-threads={{ if LASAGNA_RES == "min" { "1" } else { "4" } }}; \
    else \
        echo "[test] skipped (all units <= P2; tests forbidden in P0-P2)"; \
    fi
[unix]
check scope="global":
    @just bootstrap-verify
    @just dag-guard
    @if [ -x ./target/{{cargo_profile}}/lasagna ] || command -v lasagna >/dev/null 2>&1; then \
        LASAGNA_BIN=$(command -v lasagna || echo "./target/{{cargo_profile}}/lasagna"); \
        "$LASAGNA_BIN" check --scope {{scope}} --strict; \
    fi
[windows]
check scope="global":
    @just bootstrap-verify
    @just dag-guard
    @if (Test-Path "./target/{{cargo_profile}}/lasagna.exe") { ./target/{{cargo_profile}}/lasagna.exe check --scope {{scope}} --strict }
dag-tree:
    @cargo tree --workspace --depth 2
promote unit phase:
    cargo run --profile {{cargo_profile}} -p app-cli -- promote {{unit}} {{phase}} --dry-run
promote-apply unit phase:
    cargo run --profile {{cargo_profile}} -p app-cli -- promote {{unit}} {{phase}}
[unix]
clean-lean:
    cargo clean
    rm -rf .lasagna/cache/*
[windows]
clean-lean:
    cargo clean
    if (Test-Path ".lasagna/cache") { Remove-Item -Recurse -Force ".lasagna/cache/*" }
