#[path = "cli.wiring.rs"]
mod wiring;

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use kernel_ir::idl::telemetry::ExecutionScope;

/// `--scope` grammar (ARCH §4): `global` | `<domain-id>` | `app:<id>` |
/// `wave:<phase>`. Bare values default to a domain scope.
pub fn parse_scope(raw: Option<&str>) -> ExecutionScope {
    let Some(raw) = raw else { return ExecutionScope::Global };
    let raw = raw.trim();
    if raw.is_empty() || raw == "global" {
        return ExecutionScope::Global;
    }
    if let Some(target) = raw.strip_prefix("wave:") {
        return ExecutionScope::Wave { target: target.to_string() };
    }
    if let Some(target) = raw.strip_prefix("app:") {
        return ExecutionScope::App { target: target.to_string() };
    }
    ExecutionScope::Domain { target: raw.to_string() }
}

#[derive(Parser)]
#[command(
    name = "lasagna",
    version,
    about = "Self-hosting governance check for the lasagna monorepo",
    long_about = "L0–L6 lifecycle, topology and purity gate engine (ARCH §4)."
)]
struct Cli {
    /// Scope: global | <domain-id> | app:<id> | wave:<phase>
    #[arg(long, global = true)]
    scope: Option<String>,

    /// Report format: tty | agent-json | sarif
    #[arg(long, global = true)]
    format: Option<String>,

    /// Write the report to <path> instead of stdout
    #[arg(long, global = true)]
    output: Option<String>,

    /// Allow --output outside reporting.output_dir
    #[arg(long, global = true)]
    allow_out_of_scope: bool,

    /// Diagnostics page number (1-based)
    #[arg(long, global = true)]
    page: Option<u32>,

    /// Diagnostics page size
    #[arg(long, global = true)]
    limit: Option<u32>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run the full L0–L6 governance pipeline (ARCH §3)
    Check {
        /// Continue past failing layers (default: fail fast)
        #[arg(long)]
        no_fail_fast: bool,
        /// Strict mode: byte-parity REPO_MAP + no harness sync + escalation
        #[arg(long)]
        strict: bool,
        /// Git base ref for affected-unit pruning (e.g. origin/development)
        #[arg(long)]
        base_ref: Option<String>,
        /// Emit the per-file token budget breakdown
        #[arg(long)]
        tokens: bool,
        /// Prune resolved diagnostics from the baseline ratchet
        #[arg(long)]
        prune_baseline: bool,
        /// Reason recorded with --prune-baseline
        #[arg(long)]
        prune_reason: Option<String>,
        /// Skip harness/REPO_MAP post-pass artifacts
        #[arg(long)]
        no_sync: bool,
        /// Fail on unpinned external contracts and floating plugins
        #[arg(long)]
        frozen: bool,
        /// Show all units (no pagination of the unit table)
        #[arg(long)]
        all: bool,
        /// Unit table page (1-based)
        #[arg(long, default_value_t = 1)]
        units_page: u32,
    },
    /// Quarantine / restore out-of-scope and tampered artifacts
    Sweep {
        /// Restore from a quarantine id instead of sweeping
        #[arg(long)]
        restore: Option<String>,
        /// Override the clean-tree guard
        #[arg(long)]
        force: bool,
        /// Reason recorded in the sweep audit
        #[arg(long)]
        reason: Option<String>,
    },
    /// Promote a unit (or --wave) to a target phase
    Promote {
        /// Unit id (omit with --wave)
        unit: Option<String>,
        /// Target phase (P1..P4)
        phase: Option<String>,
        /// Promote every unit below <phase> in one wave
        #[arg(long)]
        wave: Option<String>,
        /// Plan without mutating manifests
        #[arg(long)]
        dry_run: bool,
        /// Request signature verification
        #[arg(long)]
        sign: bool,
        /// Detached signature path for signed approvals
        #[arg(long)]
        sig: Option<String>,
    },
    /// Demote a unit to a lower phase
    Demote {
        unit: String,
        phase: String,
        /// Reason (required by the audit contract)
        #[arg(long)]
        reason: String,
        /// Soft demotion (no restore checkout)
        #[arg(long)]
        soft: bool,
        /// Cascade to dependent consumers
        #[arg(long)]
        cascade: bool,
        /// Override gate blockers
        #[arg(long)]
        forced: bool,
        #[arg(long)]
        sign: bool,
        #[arg(long)]
        sig: Option<String>,
    },
    /// Emit a bounded agent context pack for a unit
    Ctx {
        /// Target unit id
        #[arg(long)]
        unit: Option<String>,
        /// Include every contract in the pack
        #[arg(long)]
        contracts_all: bool,
        /// Target app id
        #[arg(long)]
        app: Option<String>,
        /// Layer filter (flow|core|ports|adapters|...)
        #[arg(long)]
        layer: Option<String>,
        /// Tier: auto | full | sigs | used
        #[arg(long, default_value = "auto")]
        tier: String,
        /// Budget-only: report token counts without file bodies
        #[arg(long)]
        budget: bool,
        /// Resume from a pack cursor
        #[arg(long)]
        cursor: Option<String>,
    },
    /// Bootstrap a lasagna workspace (cmd-scaffolder)
    Init {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
        /// Accept defaults without prompting
        #[arg(long)]
        yes: bool,
    },
    /// Generate units/contracts (cmd-scaffolder)
    Scaffold {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Domain add/list (cmd-scaffolder)
    Domain {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Preset add/validate (plugin-registry + presets)
    Preset {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Contract diff/pin (rule-dag-purity diff hook)
    Contract {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Plugin doctor / list / add (plugin-registry)
    Plugin {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Mount the MCP server transport
    Mcp {
        /// stdio transport
        #[arg(long)]
        stdio: bool,
        /// SSE bind address
        #[arg(long)]
        sse: Option<String>,
    },
    /// Route an external cmd-* plugin verb
    #[command(external_subcommand)]
    External(Vec<String>),
}


fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let scope = parse_scope(cli.scope.as_deref());
    let format = cli.format.as_deref();
    let output = cli.output.as_deref();
    let allow_out = cli.allow_out_of_scope;
    let page = cli.page.unwrap_or(1);
    let limit = cli.limit;

    // Parse-time rejections exit 1 (ARCH §9.3 sink table).
    if page == 0 || limit == Some(0) {
        eprintln!("error: --page and --limit must be >= 1");
        return ExitCode::from(1);
    }

    match cli.command {
        Commands::Check {
            no_fail_fast, strict, base_ref, tokens, prune_baseline, prune_reason,
            no_sync, frozen, all, units_page,
        } => wiring::run_check_command(
            &root, scope, !no_fail_fast, strict, base_ref, tokens, prune_baseline,
            prune_reason, no_sync, frozen, all, units_page, format, output, allow_out,
            page, limit,
        ),
        Commands::Sweep { restore, force, reason } => wiring::run_sweep_command(
            &root, scope, restore.as_deref(), force, reason.as_deref(), format, output, allow_out,
        ),
        Commands::Promote { unit, phase, wave, dry_run, sign, sig } => wiring::run_promote_command(
            &root, unit.as_deref(), phase.as_deref(), wave.as_deref(), dry_run, sign,
            sig.as_deref(), format, output, allow_out,
        ),
        Commands::Demote { unit, phase, reason, soft, cascade, forced, sign, sig } => {
            wiring::run_demote_command(
                &root, &unit, &phase, &reason, soft, cascade, forced, sign, sig.as_deref(),
                format, output, allow_out,
            )
        }
        Commands::Ctx { unit, contracts_all, app, layer, tier, budget, cursor } => {
            wiring::run_ctx_command(
                &root, unit.as_deref(), contracts_all, app.as_deref(), layer.as_deref(), &tier,
                budget, cursor.as_deref(), format, output, allow_out,
            )
        }
        Commands::Init { args, yes } => {
            let is_tty = true;
            wiring::run_init_command(&root, &args, yes, is_tty, format, output, allow_out)
        }
        Commands::Scaffold { args } => wiring::run_scaffold_command(&root, &args, format, output, allow_out),
        Commands::Domain { args } => wiring::run_domain_command(&root, &args, format, output, allow_out),
        Commands::Preset { args } => wiring::run_preset_command(&root, &args, format, output, allow_out),
        Commands::Contract { args } => wiring::run_contract_command(&root, &args, format, output, allow_out),
        Commands::Plugin { args } => wiring::run_plugin_command(&root, &args, format, output, allow_out),
        Commands::Mcp { stdio, sse } => wiring::run_mcp_command(stdio, sse.as_deref()),
        Commands::External(args) => wiring::run_external_command(&root, &args),
    }
}
