pub mod idl {
    pub mod audit;
    pub mod config;
    pub mod lifecycle;
    pub mod module_ir;
    pub mod reports;
    pub mod telemetry;
    pub mod workspace;
}

pub fn repo_map_rel_for_branch(branch: Option<&str>) -> &'static str {
    match branch {
        Some("main") | Some("master") | Some("development") => "REPO_MAP.md",
        _ => ".lasagna/cache/REPO_MAP.md",
    }
}
