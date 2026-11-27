#[path = "cli.wiring.rs"]
mod wiring;
use std::process::ExitCode;
use clap::{Parser, Subcommand};
use kernel_ir::idl::telemetry::ExecutionScope;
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
    #[arg(long, global = true)]
    scope: Option<String>,
    #[arg(long, global = true)]
    format: Option<String>,
    #[arg(long, global = true)]
    output: Option<String>,
    #[arg(long, global = true)]
    allow_out_of_scope_write: bool,
    #[arg(long, global = true)]
    page: Option<u32>,
    #[arg(long, global = true)]
    limit: Option<u32>,
    #[command(subcommand)]
    command: Commands,
}
#[derive(Subcommand)]
enum Commands {
    Check {
        #[arg(long)]
        no_fail_fast: bool,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        base: Option<String>,
        #[arg(long)]
        affected: bool,
        #[arg(long)]
        tokens: bool,
        #[arg(long)]
        prune_baseline: bool,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long)]
        no_sync: bool,
        #[arg(long)]
        frozen: bool,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value_t = 1)]
        units_page: u32,
    },
    Sweep {
        #[arg(long)]
        restore: Option<String>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        reason: Option<String>,
    },
    Promote {
        unit: Option<String>,
        phase: Option<String>,
        #[arg(long)]
        wave: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        sign: bool,
        #[arg(long)]
        sig: Option<String>,
    },
    Demote {
        unit: String,
        phase: String,
        #[arg(long)]
        reason: String,
        #[arg(long, conflicts_with_all = ["soft", "cascade"])]
        restore: bool,
        #[arg(long)]
        soft: bool,
        #[arg(long)]
        cascade: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        sign: bool,
        #[arg(long)]
        sig: Option<String>,
    },
    Ctx {
        dom: Option<String>,
        #[arg(long)]
        contracts_all: bool,
        #[arg(long)]
        app: Option<String>,
        #[arg(long)]
        layer: Option<String>,
        #[arg(long, default_value = "auto")]
        tier: String,
        #[arg(long)]
        budget: bool,
        #[arg(long)]
        cursor: Option<String>,
    },
    Init {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
        #[arg(long)]
        yes: bool,
    },
    Scaffold {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    Domain {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    Preset {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    Contract {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    Plugin {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    Mcp {
        #[arg(long)]
        stdio: bool,
        #[arg(long)]
        sse: Option<String>,
    },
    #[command(external_subcommand)]
    External(Vec<String>),
}
fn main() -> ExitCode {
    let cli = Cli::parse();
    let root = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let scope = parse_scope(cli.scope.as_deref());
    let format = cli.format.as_deref();
    let output = cli.output.as_deref();
    let allow_out = cli.allow_out_of_scope_write;
    let page = cli.page.unwrap_or(1);
    let limit = cli.limit;
    if page == 0 || limit == Some(0) {
        return wiring::die(1, "--page and --limit must be >= 1");
    }
    // Parse-time flag rejections (Exit 1, never silent no-ops): `mcp`
    // rejects every report/pagination flag (JSON-RPC is the sink), `ctx`
    // is not paginated.
    let (page_set, limit_set) = (cli.page.is_some(), cli.limit.is_some());
    match &cli.command {
        Commands::Mcp { .. } => {
            if output.is_some() || page_set || limit_set {
                return wiring::die(1, "`mcp` rejects --output/--page/--limit (JSON-RPC is the sink)");
            }
        }
        Commands::Ctx { .. } => {
            if page_set || limit_set {
                return wiring::die(1, "`ctx` is not paginated; --page/--limit are rejected (Exit 1)");
            }
        }
        _ => {}
    }
    match cli.command {
        Commands::Check {
            no_fail_fast, strict, base, affected, tokens, prune_baseline, reason,
            no_sync, frozen, all, units_page,
        } => wiring::run_check_command(
            &root, scope, !no_fail_fast, strict, base, tokens, prune_baseline,
            reason, no_sync, frozen, all, units_page, format, output, allow_out,
            page, limit, affected,
        ),
        Commands::Sweep { restore, force, reason } => wiring::run_sweep_command(
            &root, scope, restore.as_deref(), force, reason.as_deref(), format, output, allow_out,
        ),
        Commands::Promote { unit, phase, wave, dry_run, sign, sig } => wiring::run_promote_command(
            &root, unit.as_deref(), phase.as_deref(), wave.as_deref(), dry_run, sign,
            sig.as_deref(), format, output, allow_out, page, limit,
        ),
        Commands::Demote { unit, phase, reason, restore, soft, cascade, force, sign, sig } => {
            wiring::run_demote_command(
                &root, &unit, &phase, &reason, restore, soft, cascade, force, sign, sig.as_deref(),
                format, output, allow_out, page, limit,
            )
        }
        Commands::Ctx { dom, contracts_all, app, layer, tier, budget, cursor } => {
            wiring::run_ctx_command(
                &root, dom.as_deref(), contracts_all, app.as_deref(), layer.as_deref(), &tier,
                budget, cursor.as_deref(), format, output, allow_out,
            )
        }
        Commands::Init { args, yes } => {
            let is_tty = true;
            wiring::run_init_command(&root, &args, yes, is_tty, format, output, allow_out)
        }
        Commands::Scaffold { args } => wiring::run_scaffold_command(&root, &args, format, output, allow_out),
        Commands::Domain { args } => wiring::run_domain_command(&root, &args, format, output, allow_out),
        Commands::Preset { args } => wiring::run_preset_command(&root, &args, format, output, allow_out, page, limit),
        Commands::Contract { args } => wiring::run_contract_command(&root, &args, format, output, allow_out, page, limit),
        Commands::Plugin { args } => wiring::run_plugin_command(&root, &args, format, output, allow_out, page, limit),
        Commands::Mcp { stdio, sse } => wiring::run_mcp_command(stdio, sse.as_deref()),
        Commands::External(args) => wiring::run_external_command(&root, &args, scope, output),
    }
}
