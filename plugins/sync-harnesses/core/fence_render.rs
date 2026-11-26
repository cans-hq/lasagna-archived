use plugin_abi::idl::hooks::RepoMapSummary;

/// Fenced AGENTS.md summary block (<400 BPE): active phase matrix, unit
/// inventory, and the L0–L6 rule surface. Deterministic render — identical
/// summaries byte-equal so `--strict` parity checks are stable.
pub fn render_summary_fence(map: &RepoMapSummary) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut phases: Vec<(String, usize)> = Vec::new();
    for unit in &map.units {
        match phases.iter_mut().find(|(p, _)| *p == unit.phase.0) {
            Some((_, count)) => *count += 1,
            None => phases.push((unit.phase.0.clone(), 1)),
        }
    }
    phases.sort();
    let posture: Vec<String> = phases
        .iter()
        .map(|(p, c)| format!("{p}:{c}"))
        .collect();
    let top = posture
        .last()
        .map(|p| p.split(':').next().unwrap_or("P0").to_string())
        .unwrap_or_else(|| "P0".into());
    lines.push(format!("- **Active Phase:** `{top}` ({} unit(s) at the top phase).", phases.iter().map(|(_, c)| c).sum::<usize>()));
    lines.push(format!("- **Phase Posture:** `{}`.", posture.join(" ")));
    lines.push("- **DAG Law:** `domains/*` and `plugins/*` bind ONLY via `contracts/kernel-ir` and `contracts/plugin-abi`.".into());
    lines.push("- **Resource Profile:** Default `LASAGNA_RES=min` (`just check`, `just build`).".into());
    lines.join("\n")
}

/// Deterministic `REPO_MAP.md` body from the summary (matches the pipeline's
/// strict-parity format: phase header, unit table).
pub fn render_repo_map_markdown(map: &RepoMapSummary) -> String {
    let top = map
        .units
        .iter()
        .map(|u| u.phase.0.as_str())
        .max()
        .unwrap_or("P0");
    let mut lines: Vec<String> = vec![
        format!("# REPO_MAP.md (Phase: {top})"),
        String::new(),
        "| Unit | Phase | Depends On |".to_string(),
        "|---|---|---|".to_string(),
    ];
    for unit in &map.units {
        let deps: Vec<String> = unit
            .depends_on
            .iter()
            .map(|d| format!("`{}`", d.0))
            .collect();
        lines.push(format!(
            "| `{}` | `{}` | {} |",
            unit.unit.0,
            unit.phase.0,
            if deps.is_empty() { "—".to_string() } else { deps.join(", ") }
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}
