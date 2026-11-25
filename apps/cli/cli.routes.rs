#[path = "cli.wiring.rs"]
mod wiring;

use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use kernel_ir::idl::telemetry::ExecutionScope;

#[derive(Args, Debug, Clone)]
pub struct OutputArgs {
    #[arg(long, value_name = "PATH", global = true)]
    pub output: Option<String>,

    #[arg(long, global = true)]
    pub allow_out_of_scope_write: bool,
}

#[derive(Args, Debug, Clone)]
pub struct PaginationArgs {
    #[arg(long, default_value_t = 1, global = true)]
    pub page: u32,

    #[arg(long, value_name = "N", global = true)]
    pub limit: Option<u32>,
}

#[derive(Args, Debug, Clone)]
pub struct ScopeArgs {
    #[arg(long, value_name = "TARGET")]
    pub scope: Option<String>,
}

#[derive(Parser, Debug)]
#[command(name = "lasagna", version, about = "Zero-runtime LASAGNA governance kernel")]
struct Cli {
    #[command(flatten)]
    output: OutputArgs,

    #[command(flatten)]
    pagination: PaginationArgs,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    Check {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        no_fail_fast: bool,
        #[arg(long)]
        base: Option<String>,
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
        #[arg(long, default_value = "tty")]
        format: String,
        #[arg(long)]
        all: bool,
        #[arg(long, default_value_t = 1)]
        units_page: u32,
    },
    Sweep {
        #[command(flatten)]
        scope: ScopeArgs,
        #[arg(long)]
        restore: Option<String>,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        reason: Option<String>,
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Ctx {
        unit: Option<String>,
        #[arg(long)]
        contracts_all: bool,
        #[arg(long)]
        layer: Option<String>,
        #[arg(long, default_value = "auto")]
        tier: String,
        #[arg(long)]
        budget: bool,
        #[arg(long)]
        cursor: Option<String>,
        #[arg(long, default_value = "tty")]
        format: String,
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
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Demote {
        unit: String,
        phase: String,
        #[arg(long)]
        reason: String,
        #[arg(long)]
        soft: bool,
        #[arg(long)]
        restore: bool,
        #[arg(long)]
        cascade: bool,
        #[arg(long)]
        force: bool,
        #[arg(long)]
        sign: bool,
        #[arg(long)]
        sig: Option<String>,
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Init {
        #[arg(long)]
        preset: Option<String>,
        #[arg(long)]
        lang: Option<String>,
        #[arg(long)]
        unit_root: Option<String>,
        #[arg(long)]
        allow: Option<String>,
        #[arg(long)]
        legacy: Option<String>,
        #[arg(long)]
        adopt: Option<String>,
        #[arg(long)]
        domain: Option<String>,
        #[arg(long)]
        yes: bool,
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Domain {
        args: Vec<String>,
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Contract {
        args: Vec<String>,
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Preset {
        args: Vec<String>,
        #[arg(long, default_value = "tty")]
        format: String,
    },
    Plugin {
        args: Vec<String>,
        #[arg(long, default_value = "tty")]
        format: String,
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

fn parse_scope(raw: Option<&str>) -> ExecutionScope {
    match raw {
        None | Some("global") => ExecutionScope::Global,
        Some(s) if s.starts_with("app:") => ExecutionScope::App { target: s[4..].into() },
        Some(s) if s.starts_with("wave:") => ExecutionScope::Wave { target: s[5..].into() },
        Some(s) => ExecutionScope::Domain { target: s.into() },
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.pagination.page == 0 || cli.pagination.limit == Some(0) {
        eprintln!("parse error: --page and --limit must be >= 1");
        return ExitCode::from(1);
    }

    match cli.command {
        Commands::Check { scope, strict, no_fail_fast, base, tokens, prune_baseline, reason, no_sync, frozen, format, all, units_page } => {
            if prune_baseline && reason.as_deref().is_none_or(|r| r.trim().is_empty()) {
                eprintln!("parse error: --prune-baseline requires non-empty --reason");
                return ExitCode::from(1);
            }
            wiring::run_check_command(
            Path::new("."),
            parse_scope(scope.scope.as_deref()),
            !no_fail_fast,
            strict,
            base,
            tokens,
            prune_baseline,
            reason,
            no_sync,
            frozen,
            all,
            units_page,
            &format,
            cli.output.output.as_deref(),
            cli.output.allow_out_of_scope_write,
            cli.pagination.page,
            cli.pagination.limit,
            )
        }
        Commands::Sweep { scope, restore, force, reason, format } => wiring::run_sweep_command(
            Path::new("."),
            parse_scope(scope.scope.as_deref()),
            restore.as_deref(),
            force,
            reason.as_deref(),
            &format,
            cli.output.output.as_deref(),
            cli.output.allow_out_of_scope_write,
        ),
        Commands::Ctx { unit, contracts_all, layer, tier, budget, cursor, format } => {
            if cli.pagination.page != 1 || cli.pagination.limit.is_some() {
                eprintln!("parse error: --page and --limit are rejected on `lasagna ctx`");
                return ExitCode::from(1);
            }
            wiring::run_ctx_command(
                Path::new("."),
                unit.as_deref(),
                contracts_all,
                layer.as_deref(),
                &tier,
                budget,
                cursor.as_deref(),
                &format,
                cli.output.output.as_deref(),
                cli.output.allow_out_of_scope_write,
            )
        }
        Commands::Promote { unit, phase, wave, dry_run, sign, sig, format } => wiring::run_promote_command(
            Path::new("."),
            unit.as_deref(),
            phase.as_deref(),
            wave.as_deref(),
            dry_run,
            sign,
            sig.as_deref(),
            &format,
            cli.output.output.as_deref(),
            cli.output.allow_out_of_scope_write,
        ),
        Commands::Demote { unit, phase, reason, soft, cascade, force, sign, sig, format, .. } => wiring::run_demote_command(
            Path::new("."),
            &unit,
            &phase,
            &reason,
            soft,
            cascade,
            force,
            sign,
            sig.as_deref(),
            &format,
            cli.output.output.as_deref(),
            cli.output.allow_out_of_scope_write,
        ),
        Commands::Init { preset, lang, unit_root, allow, legacy, adopt, domain, yes, format } => {
            let mut args = vec!["init".into()];
            if let Some(v) = preset { args.extend(["--preset".into(), v]); }
            if let Some(v) = lang { args.extend(["--lang".into(), v]); }
            if let Some(v) = unit_root { args.extend(["--unit-root".into(), v]); }
            if let Some(v) = allow { args.extend(["--allow".into(), v]); }
            if let Some(v) = legacy { args.extend(["--legacy".into(), v]); }
            if let Some(v) = adopt { args.extend(["--adopt".into(), v]); }
            if let Some(v) = domain { args.extend(["--domain".into(), v]); }
            if yes { args.push("--yes".into()); }
            wiring::run_init_command(
                Path::new("."),
                &args,
                yes,
                std::io::stdout().is_terminal(),
                &format,
                cli.output.output.as_deref(),
                cli.output.allow_out_of_scope_write,
            )
        }
        Commands::Domain { args, format } => {
            let mut full = vec!["domain".into()];
            full.extend(args);
            wiring::run_scaffold_command(
                Path::new("."),
                &full,
                &format,
                cli.output.output.as_deref(),
                cli.output.allow_out_of_scope_write,
            )
        }
        Commands::Contract { args, format } => wiring::run_contract_command(
            Path::new("."),
            &args,
            &format,
            cli.output.output.as_deref(),
            cli.output.allow_out_of_scope_write,
        ),
        Commands::Preset { args, format } => {
            let mut full = vec!["preset".into()];
            full.extend(args);
            wiring::run_scaffold_command(Path::new("."), &full, &format, cli.output.output.as_deref(), cli.output.allow_out_of_scope_write)
        }
        Commands::Plugin { args, format } => wiring::run_plugin_command(Path::new("."), &args, &format, cli.output.output.as_deref(), cli.output.allow_out_of_scope_write),
        Commands::Mcp { stdio, sse } => {
            if cli.output.output.is_some() || cli.pagination.page != 1 || cli.pagination.limit.is_some() {
                eprintln!("parse error: report/pagination flags are rejected on `lasagna mcp`");
                return ExitCode::from(1);
            }
            wiring::run_mcp_command(stdio, sse.as_deref())
        }
        Commands::External(args) => wiring::run_external_command(Path::new("."), &args),
    }
}
