#[path = "cli.wiring.rs"]
mod wiring;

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
    },
    Sweep {
        #[command(flatten)]
        scope: ScopeArgs,
    },
    Ctx {
        unit: Option<String>,
        #[arg(long)]
        contracts_all: bool,
    },
    Promote {
        unit: Option<String>,
        phase: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        sign: bool,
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
    },
    Init,
    Domain,
    Contract,
    Preset,
    Plugin,
    Mcp,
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
    let limit = cli.pagination.limit.unwrap_or(50);

    match cli.command {
        Commands::Check { scope, strict, no_fail_fast } => wiring::run_check_command(
            Path::new("."),
            parse_scope(scope.scope.as_deref()),
            !no_fail_fast,
            strict,
            cli.pagination.page,
            limit,
        ),
        Commands::Sweep { scope } => {
            wiring::run_sweep_command(Path::new("."), parse_scope(scope.scope.as_deref()))
        }
        _ => {
            eprintln!("command adapter pending P3 implementation");
            ExitCode::from(7)
        }
    }
}
