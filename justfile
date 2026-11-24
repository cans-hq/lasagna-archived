set shell := ["bash", "-euo", "pipefail", "-c"]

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

# Phase-aware L1/L3 guardrail until `apps/cli` produces the `lasagna` binary
bootstrap-verify:
    @echo "[bootstrap] Checking topology, control files, and phase-scoped code rules..."
    @if find . -maxdepth 6 -not -path './.git*' -type l | grep -q .; then echo "FAIL: symlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -type f -links +1 | grep -q .; then echo "FAIL: hardlink detected"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -name '.gitkeep' | grep -q .; then echo "FAIL: .gitkeep banned"; exit 1; fi
    @if find . -maxdepth 6 -not -path './.git*' -not -path './.lasagna*' -type f -empty | grep -q .; then echo "FAIL: 0-LOC empty file detected"; exit 1; fi
    @dups=$$(find . -maxdepth 6 -not -path './.git*' -not -path './target*' | tr '[:upper:]' '[:lower:]' | sort | uniq -d); test -z "$$dups" || { echo "FAIL: case collision: $$dups"; exit 1; }
    @grep -q "<!-- lasagna:begin -->" AGENTS.md && grep -q "<!-- lasagna:end -->" AGENTS.md && grep -q "## Negative Invariants" AGENTS.md || { echo "FAIL: AGENTS.md missing fence or Negative Invariants"; exit 1; }
    @for u in contracts/* domains/* plugins/* apps/* platform/* frontend/* infra/*; do \
        test -f "$$u/manifest.yaml" || { echo "FAIL: missing manifest.yaml in $$u"; exit 1; }; \
        phase=$$(awk '/^phase:/{print $$2}' "$$u/manifest.yaml"); \
        test -n "$$phase" || { echo "FAIL: missing phase in $$u/manifest.yaml"; exit 1; }; \
        if [ "$$phase" = "P0" ] && find "$$u" -type f \( -name '*.rs' -o -name '*.ts' -o -name '*.tsx' -o -name '*.go' -o -name '*.py' \) | grep -q .; then \
            echo "FAIL: $$u is P0 but contains code files"; exit 1; \
        fi; \
    done
    @for u in domains/*; do \
        test -f "$$u/AGENT.md" || { echo "FAIL: missing AGENT.md in $$u"; exit 1; }; \
        grep -q "## Negative Invariants" "$$u/AGENT.md" || { echo "FAIL: missing Negative Invariants in $$u/AGENT.md"; exit 1; }; \
        words=$$(wc -w < "$$u/AGENT.md"); test "$$words" -le 450 || { echo "FAIL: $$u/AGENT.md likely >600 BPE ($$words words)"; exit 1; }; \
    done
    @for u in contracts/* infra/*; do \
        ! test -f "$$u/AGENT.md" || { echo "FAIL: $$u forbids AGENT.md"; exit 1; }; \
    done
    @if grep -rnE '(^|\s)[&*][a-zA-Z0-9_-]+' lasagna.yaml lasagna.lock contracts/*/manifest.yaml domains/*/manifest.yaml plugins/*/manifest.yaml apps/*/manifest.yaml platform/*/manifest.yaml frontend/*/manifest.yaml infra/*/manifest.yaml; then \
        echo "FAIL: YAML anchors/aliases banned"; exit 1; \
    fi
    @echo "[bootstrap] PASS (RES={{LASAGNA_RES}})"

# Mechanical DAG check via Cargo before `rule-dag-purity` exists
dag-guard:
    @for f in domains/*/Cargo.toml plugins/*/Cargo.toml; do \
        [ -f "$$f" ] || continue; \
        if grep -qE '(domains/|plugins/)' "$$f"; then \
            echo "FAIL: illegal cross-domain/plugin dep in $$f"; exit 1; \
        fi; \
    done
    @echo "[dag-guard] PASS"

# Build workspace using selected resource profile (active P1+)
build:
    @echo "[build] profile={{cargo_profile}} jobs={{cargo_jobs}} inc={{cargo_inc}}"
    cargo check --workspace --profile {{cargo_profile}}

# Release build (size/RAM conservative when LASAGNA_RES=min)
build-release:
    cargo build --release {{ if LASAGNA_RES == "min" { "--profile release-min" } else { "" } }}

# Run tests with bounded parallelism
test:
    cargo test --workspace --profile {{cargo_profile}} -- --test-threads={{ if LASAGNA_RES == "min" { "1" } else { "4" } }}

# Self-hosted LASAGNA governance check (bootstrap gates first, `lasagna` binary once it exists)
check scope="global":
    @just bootstrap-verify
    @just dag-guard
    @if [ -x ./target/{{cargo_profile}}/lasagna ] || command -v lasagna >/dev/null 2>&1; then \
        LASAGNA_BIN=$$(command -v lasagna || echo "./target/{{cargo_profile}}/lasagna"); \
        $$LASAGNA_BIN check --scope {{scope}} --strict; \
    fi

# Verify zero cross-domain or cross-plugin crate edges (P1+)
dag-tree:
    @cargo tree --workspace --depth 2

# Promote unit phase
promote unit phase:
    cargo run --profile {{cargo_profile}} -p cli -- promote {{unit}} {{phase}} --dry-run

# Clean cargo artifacts to reclaim disk on min-res runners
clean-lean:
    cargo clean
    rm -rf .lasagna/cache/*
