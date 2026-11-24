use kernel_ir::idl::module_ir::{DomainGraph, ParsedModule};
use kernel_ir::idl::telemetry::Diagnostic;
use petgraph::algo::tarjan_scc;
use serde_json::Value;

pub fn has_domain_cycles(graph: &DomainGraph) -> bool {
    tarjan_scc(&graph.0).into_iter().any(|scc| scc.len() > 1)
}

pub fn evaluate_batch(_batch: &[ParsedModule], _cfg: &Value) -> Vec<Diagnostic> {
    todo!("evaluate cross-domain imports, DAG cycles, and BFS reachability") // stub-until: P3
}
