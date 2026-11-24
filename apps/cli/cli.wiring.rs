use std::path::{Path, PathBuf};
use std::process::ExitCode;

use domain_containment::adapters::gix_worktree::GixWorktreeAdapter;
use domain_containment::flow::guard_scope::run_sweep_batch;
use domain_pipeline::adapters::fs_workspace::{
    CheckOptions, FsWorkspaceReader, HookBundle, OsDelegateRunner,
};
use domain_pipeline::flow::run_check::execute_check;
use domain_plugin_registry::adapters::fs_registry::FsRegistryStore;
use domain_plugin_registry::flow::discover::load_verified_index;
use domain_sandbox::adapters::stdio_sandbox::OsStdioSandbox;
use kernel_ir::idl::telemetry::{CheckStateFooter, ExecutionScope, FooterStatus};
use platform_cache::adapters::fs_store::FsCacheStore;
use platform_telemetry::adapters::audit_jsonl::JsonlTelemetrySink;
use plugin_abi::idl::hooks::{
    CodegenPlugin, CommandPlugin, ContextPlugin, LanguagePlugin, LifecyclePlugin, RulePlugin,
    SyncPlugin,
};
use plugin_cmd_scaffolder::CmdScaffolderPlugin;
use plugin_codegen_idl::CodegenIdlPlugin;
use plugin_ctx_bpe::CtxBpePlugin;
use plugin_lang_go::LangGoPlugin;
use plugin_lang_python::LangPythonPlugin;
use plugin_lang_rust::LangRustPlugin;
use plugin_lang_typescript::LangTypeScriptPlugin;
use plugin_lifecycle_sdd::LifecycleSddPlugin;
use plugin_rule_dag_purity::RuleDagPurityPlugin;
use plugin_rule_topology::RuleTopologyPlugin;
use plugin_sync_harnesses::SyncHarnessesPlugin;

pub struct BuiltinPlugins {
    pub lang_rust: LangRustPlugin,
    pub lang_ts: LangTypeScriptPlugin,
    pub lang_go: LangGoPlugin,
    pub lang_python: LangPythonPlugin,
    pub rule_topology: RuleTopologyPlugin,
    pub rule_dag_purity: RuleDagPurityPlugin,
    pub lifecycle: LifecycleSddPlugin,
    pub ctx: CtxBpePlugin,
    pub sync: SyncHarnessesPlugin,
    pub scaffolder: CmdScaffolderPlugin,
    pub codegen: CodegenIdlPlugin,
}

impl Default for BuiltinPlugins {
    fn default() -> Self {
        Self {
            lang_rust: LangRustPlugin,
            lang_ts: LangTypeScriptPlugin,
            lang_go: LangGoPlugin,
            lang_python: LangPythonPlugin,
            rule_topology: RuleTopologyPlugin,
            rule_dag_purity: RuleDagPurityPlugin,
            lifecycle: LifecycleSddPlugin,
            ctx: CtxBpePlugin,
            sync: SyncHarnessesPlugin,
            scaffolder: CmdScaffolderPlugin,
            codegen: CodegenIdlPlugin,
        }
    }
}

impl BuiltinPlugins {
    pub fn language_count(&self) -> usize {
        let langs: [&dyn LanguagePlugin; 4] =
            [&self.lang_rust, &self.lang_ts, &self.lang_go, &self.lang_python];
        langs.len()
    }

    pub fn other_hooks_registered(&self) -> bool {
        let _: &dyn LifecyclePlugin = &self.lifecycle;
        let _: &dyn ContextPlugin = &self.ctx;
        let _: &dyn SyncPlugin = &self.sync;
        let _: &dyn CommandPlugin = &self.scaffolder;
        let _: &dyn CodegenPlugin = &self.codegen;
        true
    }
}

pub fn run_check_command(
    root: &Path,
    scope: ExecutionScope,
    fail_fast: bool,
    strict: bool,
    page: u32,
    limit: u32,
) -> ExitCode {
    let _cache = FsCacheStore::new(root.join(".lasagna/cache"));
    let _sandbox = OsStdioSandbox;
    let _ = load_verified_index(&FsRegistryStore, &root.join(".lasagna/plugins.idx"));

    let builtins = BuiltinPlugins::default();
    let langs: [&dyn LanguagePlugin; 4] = [
        &builtins.lang_rust,
        &builtins.lang_ts,
        &builtins.lang_go,
        &builtins.lang_python,
    ];
    let rules: [&dyn RulePlugin; 2] = [&builtins.rule_topology, &builtins.rule_dag_purity];
    let sink = JsonlTelemetrySink::new(root.join(".lasagna/audit/events.jsonl"));
    let hooks = HookBundle {
        languages: &langs,
        rules: &rules,
        lifecycle: Some(&builtins.lifecycle),
        telemetry: Some(&sink),
    };
    let opts = CheckOptions { scope, fail_fast, strict, base_ref: None, page, limit };

    match execute_check(root, &opts, &FsWorkspaceReader, &OsDelegateRunner, &hooks) {
        Ok(report) => {
            if let Ok(json) = serde_json::to_string(&report.footer) {
                eprintln!("{json}");
            }
            ExitCode::from(report.exit_code)
        }
        Err(_) => {
            let footer = CheckStateFooter {
                exit_code: 7,
                status: FooterStatus::InternalFault,
                token_count: 0,
                next_actions: Vec::new(),
            };
            if let Ok(json) = serde_json::to_string(&footer) {
                eprintln!("{json}");
            }
            ExitCode::from(7)
        }
    }
}

pub fn run_sweep_command(root: &Path, scope: ExecutionScope) -> ExitCode {
    let worktree = GixWorktreeAdapter;
    let qdir = root.join(".lasagna/quarantine");
    match run_sweep_batch(root, &qdir, &[] as &[PathBuf], &scope, &worktree) {
        Ok(_) => ExitCode::from(0),
        Err(_) => ExitCode::from(7),
    }
}
