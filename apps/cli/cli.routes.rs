#[path = "cli.wiring.rs"]
mod wiring;
#[path = "cli.workers.rs"]
mod workers;
use workers::run_check_command;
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
        #[arg(long)]
        soft: bool,
        #[arg(long)]
        cascade: bool,
        /// p3stab A4-T1: demote to a previously-anchored phase, rewinding
        /// the unit tree to that phase anchor (refused with ANCHOR_MISSING
        /// when the target phase has no recorded anchor).
        #[arg(long)]
        restore: bool,
        /// Skips the restore path's clean-unit gate (dirty-tree restore).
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
    /// Plugin control surface (p3stab A4-T4): `list` / `doctor` are local;
    /// `fetch` / `add` / `update` / `remove` enforce offline/immutable pins.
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
    // and the unpaginated scaffolder commands are refused `--page` /
    // `--limit` instead of silently dropping them (codegendrop: consistent
    // reject). ARCH §4.2 (p3 Agent 4 D2 drift fix): the paginated surface
    // is `check`, `promote`, `demote`, `contract`, `preset`, `plugin` —
    // the transition reports and list-shaped screens honor the window;
    // `ctx`, `sweep`, `init`, `domain`, `scaffold` are not paginated.
    let (page_set, limit_set) = (cli.page.is_some(), cli.limit.is_some());
    let paginated = matches!(
        cli.command,
        Commands::Check { .. }
            | Commands::Promote { .. }
            | Commands::Demote { .. }
            | Commands::Contract { .. }
            | Commands::Preset { .. }
            | Commands::Plugin { .. }
    );
    if matches!(cli.command, Commands::Mcp { .. }) && (output.is_some() || page_set || limit_set) {
        return wiring::die(1, "`mcp` rejects --output/--page/--limit (JSON-RPC is the sink)");
    }
    if !paginated && (page_set || limit_set) {
        return wiring::die(1, "--page/--limit paginate list-shaped reports only (check, promote, demote, contract, preset, plugin); this command is not paginated");
    }
    match cli.command {
        Commands::Check {
            no_fail_fast, strict, base, affected, tokens, prune_baseline, reason,
            no_sync, frozen, all, units_page,
        } => run_check_command(
            &root, scope, !no_fail_fast, strict, base, tokens, prune_baseline,
            reason, no_sync, frozen, all, units_page, format, output, allow_out,
            page, limit, affected,
        ),
        Commands::Sweep { restore, force, reason } => workers::run_sweep_command(
            &root, scope, restore.as_deref(), force, reason.as_deref(), format, output, allow_out,
        ),
        Commands::Promote { unit, phase, wave, dry_run, sign, sig } => workers::run_promote_command(
            &root, unit.as_deref(), phase.as_deref(), wave.as_deref(), dry_run, sign,
            sig.as_deref(), format, output, allow_out, page, limit,
        ),
        Commands::Demote { unit, phase, reason, soft, cascade, restore, force, sign, sig } => {
            workers::run_demote_command(
                &root, &unit, &phase, &reason, soft, cascade, restore, force, sign, sig.as_deref(),
                format, output, allow_out, page, limit,
            )
        }
        Commands::Ctx { dom, contracts_all, app, layer, tier, budget, cursor } => {
            workers::run_ctx_command(
                &root, dom.as_deref(), contracts_all, app.as_deref(), layer.as_deref(), &tier,
                budget, cursor.as_deref(), format, output, allow_out,
            )
        }
        Commands::Init { args, yes } => {
            let is_tty = true;
            workers::run_init_command(&root, &args, yes, is_tty, format, output, allow_out)
        }
        Commands::Scaffold { args } => workers::run_scaffold_command(&root, &args, format, output, allow_out),
        Commands::Domain { args } => workers::run_domain_command(&root, &args, format, output, allow_out),
        Commands::Preset { args } => workers::run_preset_command(&root, &args, format, output, allow_out, page, limit),
        Commands::Contract { args } => workers::run_contract_command(&root, &args, format, output, allow_out, page, limit),
        Commands::Plugin { args } => workers::run_plugin_command(&root, &args, format, output, allow_out, page, limit),
        Commands::Mcp { stdio, sse } => workers::run_mcp_command(stdio, sse.as_deref()),
        Commands::External(args) => workers::run_external_command(&root, &args, scope, output, format),
    }
}
