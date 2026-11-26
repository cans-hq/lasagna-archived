pub mod idl {
    pub mod audit;
    pub mod config;
    pub mod lifecycle;
    pub mod module_ir;
    pub mod reports;
    pub mod telemetry;
    pub mod workspace;
}

pub fn current_branch(root: &std::path::Path) -> Option<String> {
    let dot_git = root.join(".git");
    let head_path = if dot_git.is_dir() {
        dot_git.join("HEAD")
    } else {
        let gitdir = std::fs::read_to_string(&dot_git).ok()?;
        let dir = gitdir.lines().find_map(|line| line.strip_prefix("gitdir:"))?.trim().to_string();
        let base = if std::path::Path::new(&dir).is_absolute() {
            std::path::PathBuf::from(dir)
        } else {
            root.join(dir)
        };
        base.join("HEAD")
    };
    let head = std::fs::read_to_string(&head_path).ok()?;
    head.trim().strip_prefix("ref: refs/heads/").map(str::trim).map(str::to_string)
}

pub fn repo_map_rel_for_branch(branch: Option<&str>) -> &'static str {
    match branch {
        Some("main") | Some("master") | Some("development") => "REPO_MAP.md",
        _ => ".lasagna/cache/REPO_MAP.md",
    }
}
