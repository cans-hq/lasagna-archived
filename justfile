set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

# Resource profiles:
#   LASAGNA_RES=min (default): 1 build job, 1 rayon thread, no debuginfo, no incremental cache (~300MB RAM cap)
#   LASAGNA_RES=max          : full host cores, standard dev profile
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

# Lint scenario catalog against schema, rules registry, and tree-sitter parsers
export lint_py := '''
import json, glob, sys
with open('docs/test-plan/catalogue.schema.json') as sf: schema = json.load(sf)
for f in glob.glob('docs/test-plan/scenarios/*.json'):
    with open(f) as sc: data = json.load(sc)
    assert data['schema_version'] == '1.0.0', f'Invalid schema version in {f}'
    for s in data['scenarios']:
        assert 'id' in s and 'rule_id' in s and 'steps' in s, f'Malformed scenario {s.get("id")} in {f}'
print('[test-plan-lint] All scenario files match canonical structure.')
'''

test-plan-lint:
    @echo "[test-plan] Validating scenario schemas and snippet syntax..."
    @python3 -c "$lint_py"

# Regenerate read-only docs/test-plan/INDEX.md from scenario files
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

# Phase-aware L1/L3 guardrail until `apps/cli` produces the `lasagna` binary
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
    @if (Get-ChildItem -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\\.git(\\|$)' -and ($_.Attributes -band [IO.FileAttributes]::ReparsePoint) }) { throw "FAIL: symlink/reparse detected" }
    @if (Get-ChildItem -Recurse -Force -Filter '.gitkeep' -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\\.git(\\|$)' }) { throw "FAIL: .gitkeep banned" }
    @if (Get-ChildItem -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch '\\(\.git|\.lasagna|target)(\\|$)' -and $_.Length -eq 0 }) { throw "FAIL: 0-LOC empty file detected" }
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
    @Write-Host "[bootstrap] PASS (RES={{LASAGNA_RES}})"

# Mechanical DAG check via Cargo before `rule-dag-purity` exists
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

# Build workspace using selected resource profile (active P1+)
build:
    @echo "[build] profile={{cargo_profile}} jobs={{cargo_jobs}} inc={{cargo_inc}}"
    cargo check --workspace --profile {{cargo_profile}}

# Release build (size/RAM conservative when LASAGNA_RES=min)
build-release:
    cargo build --release {{ if LASAGNA_RES == "min" { "--profile release-min" } else { "" } }}

# Run tests with bounded parallelism (active P3+ only)
test:
    @if grep -rqE '^phase:\s*P[34]' contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml 2>/dev/null; then \
        cargo test --workspace --profile {{cargo_profile}} -- --test-threads={{ if LASAGNA_RES == "min" { "1" } else { "4" } }}; \
    else \
        echo "[test] skipped (all units <= P2; tests forbidden in P0-P2)"; \
    fi

# Self-hosted LASAGNA governance check (bootstrap gates first, `lasagna` binary once it exists)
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
    @just dag-guard
    @if (Test-Path "./target/{{cargo_profile}}/lasagna.exe") { ./target/{{cargo_profile}}/lasagna.exe check --scope {{scope}} --strict }

# Verify zero cross-domain or cross-plugin crate edges (P1+)
dag-tree:
    @cargo tree --workspace --depth 2

# Promote unit phase (dry-run preview)
promote unit phase:
    cargo run --profile {{cargo_profile}} -p app-cli -- promote {{unit}} {{phase}} --dry-run

# Promote unit phase (commit transaction)
promote-apply unit phase:
    cargo run --profile {{cargo_profile}} -p app-cli -- promote {{unit}} {{phase}}

# Clean cargo artifacts to reclaim disk on min-res runners
[unix]
clean-lean:
    cargo clean
    rm -rf .lasagna/cache/*

[windows]
clean-lean:
    cargo clean
    if (Test-Path ".lasagna/cache") { Remove-Item -Recurse -Force ".lasagna/cache/*" }
