use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use serde_json::Value;
use super::resolver::{PackageEntry, with_ts_extension};

#[derive(Debug, Clone, Default)]
pub(crate) struct Tsconfig {
    pub base_url: Option<String>,
    pub paths: Vec<(String, Vec<String>)>,
    pub imports: BTreeMap<String, String>,
}

pub(crate) fn unquote(value: &str) -> Option<String> {
    let trimmed = value.trim();
    let inner = trimmed
        .strip_prefix('"')
        .or_else(|| trimmed.strip_prefix('\''))
        .unwrap_or(trimmed);
    let inner = inner
        .strip_suffix('"')
        .or_else(|| inner.strip_suffix('\''))
        .unwrap_or(inner);
    if inner.is_empty() {
        None
    } else {
        Some(inner.to_string())
    }
}

pub(crate) fn lenient_json(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(ch) = chars.next() {
        if in_string {
            out.push(ch);
            if ch == '\\' {
                if let Some(escaped) = chars.next() {
                    out.push(escaped);
                }
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
            }
            '/' if chars.peek() == Some(&'/') => {
                for skipped in chars.by_ref() {
                    if skipped == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut prev = '\0';
                for skipped in chars.by_ref() {
                    if prev == '*' && skipped == '/' {
                        break;
                    }
                    prev = skipped;
                }
            }
            ',' => {
                let mut look = chars.clone();
                while let Some(&ws) = look.peek() {
                    if ws.is_whitespace() {
                        look.next();
                    } else {
                        break;
                    }
                }
                if !matches!(look.peek().copied(), Some('}') | Some(']')) {
                    out.push(',');
                }
            }
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn import_target_of(spec: &serde_json::Value) -> Option<String> {
    match spec {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(items) => {
            items.iter().find_map(|i| i.as_str()).map(str::to_string)
        }
        _ => None,
    }
}

pub(crate) fn tsconfig_of(text: &str) -> Tsconfig {
    let mut tsconfig = Tsconfig::default();
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&lenient_json(text)) else {
        return tsconfig;
    };
    let Some(options) = value.get("compilerOptions") else {
        return tsconfig;
    };
    if let Some(base) = options.get("baseUrl").and_then(|b| b.as_str()) {
        tsconfig.base_url = Some(base.to_string());
    }
    if let Some(paths) = options.get("paths").and_then(|p| p.as_object()) {
        for (pattern, targets) in paths {
            let targets = match targets {
                serde_json::Value::String(s) => vec![s.clone()],
                serde_json::Value::Array(items) => items
                    .iter()
                    .filter_map(|i| i.as_str())
                    .map(str::to_string)
                    .collect(),
                _ => Vec::new(),
            };
            if !targets.is_empty() {
                tsconfig.paths.push((pattern.clone(), targets));
            }
        }
    }
    tsconfig
}

pub(crate) fn alias_capture(pattern: &str, spec: &str) -> Option<String> {
    let Some(star) = pattern.find('*') else {
        return (pattern == spec).then(String::new);
    };
    let (prefix, suffix) = pattern.split_at(star);
    let suffix = &suffix[1..];
    let rest = spec.strip_prefix(prefix)?;
    if rest.len() < suffix.len() || !rest.ends_with(suffix) {
        return None;
    }
    Some(rest[..rest.len() - suffix.len()].to_string())
}

pub(crate) fn alias_expand(target: &str, star: &str) -> String {
    target.replace('*', star)
}

pub(crate) fn alias_base_dir(entry: &PackageEntry) -> PathBuf {
    match &entry.tsconfig.base_url {
        Some(base) => entry.dir.join(base.trim_end_matches('/')),
        None => entry.dir.clone(),
    }
}

pub(crate) fn alias_resolve(tsconfig: &Tsconfig, base_dir: &Path, spec: &str) -> Option<PathBuf> {
    for (pattern, targets) in &tsconfig.paths {
        if let Some(star) = alias_capture(pattern, spec) {
            if let Some(target) = targets.first() {
                let expanded = alias_expand(target, &star);
                let rel = expanded.trim_start_matches("./");
                return Some(base_dir.join(with_ts_extension(rel)));
            }
        }
    }
    None
}

pub(crate) fn subpath_resolve(imports: &BTreeMap<String, String>, sub: &str) -> Option<String> {
    if let Some(target) = imports.get(sub) {
        return Some(target.clone());
    }
    for (pattern, target) in imports {
        if let Some(star) = alias_capture(pattern, sub) {
            return Some(alias_expand(target, &star));
        }
    }
    None
}
