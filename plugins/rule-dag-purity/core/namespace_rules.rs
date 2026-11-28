// lasagna-ignore: ctx-bpe/token-budget (reason: purity detector family split; further per-family decomposition at P4, until: P4, approved_by: p3-boot-slice)
//! Namespace ownership detector family (WO A2 task 3): SQL table
//! ownership (mutation vs read evidence), events, routes, env vars and
//! cache prefixes observed in adapters/ sinks, gated by
//! `namespaces.locks`.

use kernel_ir::idl::module_ir::ParsedModule;
use kernel_ir::idl::telemetry::Diagnostic;

use super::context::{emit_with_code, hit_text, snippet_of, RuleCtx};



pub(crate) fn namespace_ownership(
    ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for (sql, span) in sql_statements(m) {
        let (verb, tables, masked) = match sql_verb_table(&sql) {
            SqlAudit::Parsed(verb, tables, masked) => (verb, tables, masked),
            // WO A2 task 3: interpolated SQL can never be ownership-checked
            // (the table names are built at runtime) — report it instead
            // of silently returning None.
            SqlAudit::Dynamic => {
                diags.push(emit_with_code(
                    def,
                    "DYNAMIC_SQL_OWNERSHIP_UNVERIFIABLE".into(),
                    format!(
                        "interpolated SQL statement hides its table names from ownership audit: {}",
                        snippet_of(&sql)
                    ),
                    "extract the statement into a static string so owns_tables/reads_tables can be verified",
                    kernel_ir::idl::telemetry::Severity::Error,
                    &m.path,
                    span,
                    m.domain.as_ref(),
                    unit.map(|u| u.id.as_str()),
                    phase,
                    None,
                    Some(snippet_of(&sql)),
                ));
                continue;
            }
            SqlAudit::NotSql => continue,
        };
        let check_table = |table: &str, masked: bool| -> Option<Diagnostic> {
            let owned = unit
                .map(|u| u.owns_tables.iter().any(|t| t.to_ascii_lowercase() == *table))
                .unwrap_or(false);
            let readable = owned
                || unit
                    .map(|u| u.reads_tables.iter().any(|t| t.to_ascii_lowercase() == *table))
                    .unwrap_or(false);
            let violation = match verb.as_str() {
                "insert" | "update" | "delete" | "drop" | "alter" => !owned,
                "select" => !readable,
                _ => false,
            };
            if !violation {
                return None;
            }
            let code = if masked { "NO_SQL_ALIAS_MASKING" } else { "CROSS_DOMAIN_TABLE_ACCESS" };
            let detail = if masked {
                format!("{verb} on table `{table}` hidden behind an alias, not declared in owns_tables/reads_tables")
            } else {
                format!("{verb} on table `{table}` not declared in owns_tables/reads_tables")
            };
            Some(emit_with_code(
                def,
                code.into(),
                detail,
                "declare the table in manifest.owns_tables (mutations) or reads_tables (reads), or move the sink to the owning unit",
                kernel_ir::idl::telemetry::Severity::Error,
                &m.path,
                span,
                m.domain.as_ref(),
                unit.map(|u| u.id.as_str()),
                phase,
                None,
                None,
            ))
        };
        if tables.is_empty() && masked.is_empty() {
            continue;
        }
        for table in &tables {
            if let Some(d) = check_table(table, false) {
                diags.push(d);
            }
        }
        for table in &masked {
            if let Some(d) = check_table(table, true) {
                diags.push(d);
            }
        }
    }
    diags.extend(namespace_claims(ctx, m, def, unit, phase));
    diags
}


fn namespace_claims(
    ctx: &RuleCtx<'_>,
    m: &ParsedModule,
    def: &'static super::context::RuleDef,
    unit: Option<&super::context::UnitInfo>,
    phase: Option<&str>,
) -> Vec<Diagnostic> {
    let Some(unit) = unit else { return Vec::new() };
    let check_events = ctx.namespaces_lock("events");
    let check_routes = ctx.namespaces_lock("routes");
    let check_env = ctx.namespaces_lock("env");
    let check_cache = ctx.namespaces_lock("cache_prefix");
    if !check_events && !check_routes && !check_env && !check_cache {
        return Vec::new();
    }
    let mut diags = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for hits in m.captures.values() {
        for hit in hits {
            texts.extend(hit.metadata.values().cloned());
            if let Some(symbol) = &hit.symbol {
                texts.push(symbol.clone());
            }
            if let Some(payload) = &hit.payload {
                texts.push(payload.clone());
            }
        }
    }
    let mut seen: std::collections::BTreeSet<(String, String)> = std::collections::BTreeSet::new();
    let mut report = |kind: &str, name: &str, declared: &str| -> Option<Diagnostic> {
        if !seen.insert((kind.to_string(), name.to_string())) {
            return None;
        }
        Some(emit_with_code(
            def,
            "CROSS_DOMAIN_NAMESPACE_ACCESS".into(),
            format!("{kind} `{name}` used but not declared in manifest.{declared}"),
            "declare the namespace in the manifest or move the sink to the owning unit",
            kernel_ir::idl::telemetry::Severity::Error,
            &m.path,
            None,
            m.domain.as_ref(),
            Some(unit.id.as_str()),
            phase,
            None,
            None,
        ))
    };
    for text in &texts {
        if check_events {
            for name in emitted_events(text) {
                if !owns_match(&unit.owns_events, &name) {
                    if let Some(d) = report("event", &name, "owns_events") {
                        diags.push(d);
                    }
                }
            }
            for name in subscribed_events(text) {
                if !owns_match(&unit.owns_events, &name) && !owns_match(&unit.subscribes_events, &name) {
                    if let Some(d) = report("event", &name, "subscribes_events") {
                        diags.push(d);
                    }
                }
            }
        }
        if check_routes {
            for name in observed_routes(text) {
                if !owns_match(&unit.owns_routes, &name) {
                    if let Some(d) = report("route", &name, "owns_routes") {
                        diags.push(d);
                    }
                }
            }
        }
        if check_env {
            for name in observed_env(text) {
                if !owns_match(&unit.owns_env, &name) {
                    if let Some(d) = report("env var", &name, "owns_env") {
                        diags.push(d);
                    }
                }
            }
        }
        if check_cache {
            for prefix in observed_cache_prefixes(text) {
                if !owns_match(&unit.owns_cache_prefixes, &prefix) {
                    if let Some(d) = report("cache prefix", &prefix, "owns_cache_prefixes") {
                        diags.push(d);
                    }
                }
            }
        }
    }
    diags
}


/// Outcome of one `sql_tables` capture's SQL audit.
enum SqlAudit {
    /// Parsed cleanly: verb, owned-verb-visible tables, alias-masked tables.
    Parsed(String, Vec<String>, Vec<String>),
    /// Interpolated/dynamic SQL (a `format!` brace hole, a `${...}`/`%s`
    /// placeholder, or string concatenation inside the statement): the
    /// parser cannot see the table names, so ownership can never be
    /// verified — the caller emits a dynamic-SQL diagnostic instead of
    /// silently skipping.
    Dynamic,
    /// Not SQL at all (prose captured by the statement-shaped query):
    /// parse failed AND no interpolation markers are present.
    NotSql,
}

/// Does a parse-failed statement carry interpolation markers?
fn looks_dynamic(sql: &str) -> bool {
    sql.contains("format!")
        || sql.contains("${")
        || sql.contains("%s")
        || (sql.contains('{') && sql.contains('}'))
}

fn sql_verb_table(text: &str) -> SqlAudit {
    use sqlparser::ast::{visit_relations, Statement};
    use sqlparser::dialect::GenericDialect;
    use sqlparser::parser::Parser;

    let statements = match Parser::parse_sql(&GenericDialect {}, text) {
        Ok(statements) => statements,
        Err(_) => {
            return if looks_dynamic(text) {
                SqlAudit::Dynamic
            } else {
                SqlAudit::NotSql
            }
        }
    };
    let Some(first) = statements.first() else {
        return SqlAudit::NotSql;
    };
    let verb = match first {
        Statement::Query(_) => "select",
        Statement::Insert { .. } => "insert",
        Statement::Delete { .. } => "delete",
        Statement::Update { .. } => "update",
        Statement::CreateTable { .. } => "create",
        Statement::Drop { .. } => "drop",
        Statement::AlterTable { .. } => "alter",
        _ => return SqlAudit::NotSql,
    };
    let mut cte_names: Vec<String> = Vec::new();
    for statement in &statements {
        if let Statement::Query(query) = statement {
            if let Some(with) = &query.with {
                for cte in &with.cte_tables {
                    cte_names.push(cte.alias.name.value.to_ascii_lowercase());
                }
            }
        }
    }
    let mut tables: Vec<String> = Vec::new();
    let mut push_table = |name: &str| {
        let rendered = name.to_ascii_lowercase();
        let table = rendered
            .rsplit('.')
            .next()
            .unwrap_or(rendered.as_str())
            .trim_matches('"')
            .to_string();
        let is_local = table.is_empty() || cte_names.iter().any(|cte| cte == &table);
        if !is_local && !tables.contains(&table) {
            tables.push(table);
        }
    };
    for statement in &statements {
        if let sqlparser::ast::Statement::Drop {
            object_type: sqlparser::ast::ObjectType::Table,
            names,
            ..
        } = statement
        {
            for name in names {
                push_table(&name.to_string());
            }
        }
        let mut visit =
            |relation: &sqlparser::ast::ObjectName| {
                push_table(&relation.to_string());
                std::ops::ControlFlow::<()>::Continue(())
            };
        let visitor = &mut visit;
        let _traversed = visit_relations(statement, visitor);
    }
    // Alias masking: a table hidden behind a CTE alias (or any construct
    // the relation walk does not visit) must not escape the ownership
    // check. A raw FROM/JOIN scan finds those tables; anything it finds
    // that the walk missed is a masked table.
    let masked: Vec<String> = raw_from_tables(text)
        .into_iter()
        .filter(|t| !tables.contains(t))
        .collect();
    SqlAudit::Parsed(verb.to_string(), tables, masked)
}


fn raw_from_tables(sql: &str) -> Vec<String> {
    // Words plus `(` / `)` tokens (needed to spot `WITH x AS (` aliases).
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in sql.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '"' {
            current.push(c);
        } else {
            if !current.is_empty() {
                words.push(current.clone());
                current.clear();
            }
            if c == '(' || c == ')' {
                words.push(c.to_string());
            }
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    let mut cte_aliases: Vec<String> = Vec::new();
    for window in words.windows(3) {
        if window[1].eq_ignore_ascii_case("as") && window[2] == "(" {
            cte_aliases.push(window[0].to_ascii_lowercase());
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < words.len() {
        if words[i].eq_ignore_ascii_case("from") || words[i].eq_ignore_ascii_case("join") {
            if let Some(next) = words.get(i + 1) {
                if next != "(" && !next.eq_ignore_ascii_case("select") {
                    let table = next
                        .rsplit('.')
                        .next()
                        .unwrap_or(next.as_str())
                        .trim_matches('"')
                        .to_ascii_lowercase();
                    if !table.is_empty()
                        && !cte_aliases.iter().any(|cte| cte == &table)
                        && !out.contains(&table)
                    {
                        out.push(table);
                    }
                }
            }
        }
        i += 1;
    }
    out
}


pub(crate) fn sql_statements(m: &ParsedModule) -> Vec<(String, Option<kernel_ir::idl::module_ir::LineColSpan>)> {
    m.captures
        .get("sql_tables")
        .into_iter()
        .flatten()
        .map(|h| {
            let text = h
                .metadata
                .get("sql_stmt")
                .cloned()
                .unwrap_or_else(|| hit_text(h).to_string());
            (text, Some(h.span))
        })
        .collect()
}


fn owns_match(patterns: &[String], name: &str) -> bool {
    patterns.iter().any(|p| {
        if let Some(prefix) = p.strip_suffix('*') {
            name.starts_with(prefix)
        } else {
            p == name
        }
    })
}


fn first_quoted(text: &str) -> Option<String> {
    first_quoted_from(text, 0)
}


fn first_quoted_from(text: &str, from: usize) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = from.min(bytes.len());
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' || q == b'`' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != q {
                if bytes[j] == b'\\' {
                    j += 1;
                }
                j += 1;
            }
            if let Some(name) = text.get(start..j.min(text.len())) {
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    None
}


fn emitted_events(text: &str) -> Vec<String> {
    const VERBS: [&str; 6] = [".emit(", ".publish(", ".dispatch(", ".broadcast(", "send_event(", "emit_event("];
    if !VERBS.iter().any(|v| text.contains(v)) {
        return Vec::new();
    }
    first_quoted(text).into_iter().collect()
}


fn subscribed_events(text: &str) -> Vec<String> {
    const VERBS: [&str; 4] = [".subscribe(", "subscribe(", ".on(", "add_listener("];
    if !VERBS.iter().any(|v| text.contains(v)) {
        return Vec::new();
    }
    first_quoted(text).into_iter().collect()
}


fn observed_routes(text: &str) -> Vec<String> {
    // Router-registration contexts only (WO A2 task 3): a path-shaped
    // string literal riding a `.get(`/`.post(`/`.put(`/`.patch(`/
    // `.delete(`/`.route(`/`.handle(`/`route(` registration whose argument
    // list opens right into the literal, a `@app.`/`@router.` decorator,
    // or a `HandleFunc` registration — not every string literal that
    // merely starts with `/` (regexes and file paths used to
    // false-positive).
    const REGISTRATION: [&str; 12] = [
        ".get(\"", ".post(\"", ".put(\"", ".patch(\"", ".delete(\"", ".route(\"", ".handle(\"",
        "route(\"", "@app.", "@router.", "HandleFunc", "handleRequest(\"",
    ];
    if !REGISTRATION.iter().any(|marker| text.contains(marker)) {
        return Vec::new();
    }
    match first_quoted(text) {
        Some(name) if name.starts_with('/') => vec![name],
        _ => Vec::new(),
    }
}


fn observed_env(text: &str) -> Vec<String> {
    if text.contains("process.env.") {
        if let Some(after) = text.split("process.env.").nth(1) {
            let end = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(after.len());
            if !after[..end].is_empty() {
                return vec![after[..end].to_string()];
            }
        }
    }
    // Python bracket access: `os.environ["KEY"]` / `os.environ['KEY']`.
    if let Some(idx) = text.find("os.environ[") {
        let rest = &text[idx + "os.environ[".len()..];
        if let Some(name) = first_quoted_from(rest, 0) {
            return vec![name];
        }
    }
    // The env var name is the first quoted string in the env-access
    // call's own argument list, not the first quoted string anywhere in
    // the capture: a capture spanning `std::env::vars_os()` plus an
    // unrelated `format!` string used to report the format string as an
    // env var. Bare enumeration (`vars()` / `vars_os()`) names no var,
    // so it observes nothing. The argument scan crosses newlines (a
    // multi-line `getenv(\n  "KEY"\n)` call reads its name), bounded to
    // the call's closing paren.
    let at = ["env::var", "getenv", "os.environ", "os.getenv"]
        .iter()
        .filter_map(|m| text.find(m).map(|i| (i, m.len())))
        .min_by_key(|(i, _)| *i);
    let Some((i, len)) = at else {
        return Vec::new();
    };
    let rest = &text[i + len..];
    let end = rest.find(')').map(|p| &rest[..p]).unwrap_or(rest);
    first_quoted_from(end, 0).into_iter().collect()
}


fn observed_cache_prefixes(text: &str) -> Vec<String> {
    let lowered = text.to_ascii_lowercase();
    if !lowered.contains("cache") && !lowered.contains("redis") {
        return Vec::new();
    }
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let q = bytes[i];
        if q == b'"' || q == b'\'' || q == b'`' {
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != q {
                j += 1;
            }
            let literal = &text[start..j.min(text.len())];
            if let Some(colon) = literal.find(':') {
                let prefix = &literal[..colon + 1];
                let head_ok = !prefix.is_empty()
                    && prefix[..prefix.len() - 1]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
                let tail_ok = literal[colon + 1..]
                    .chars()
                    .next()
                    .is_none_or(|c| c != ' ' && c != '/');
                if head_ok
                    && tail_ok
                    && !literal.contains("://")
                    && !out.contains(&prefix.to_string())
                {
                    out.push(prefix.to_string());
                }
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }
    out
}

