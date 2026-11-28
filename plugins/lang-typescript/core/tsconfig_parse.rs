use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use super::resolver::PackageEntry;
use super::ts_paths;

#[derive(Debug, Clone, Default)]
pub(crate) struct Tsconfig {
    pub base_url: Option<String>,
    pub paths: Vec<(String, Vec<String>)>,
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

/// Local relative `extends` targets of a raw tsconfig text (string or array
/// form): bare package specifiers such as `@tsconfig/node18` are not local
/// files and are skipped — only walked configs can be resolved here.
pub(crate) fn extends_targets_of(text: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&lenient_json(text)) else {
        return Vec::new();
    };
    let targets: Vec<String> = match value.get("extends") {
        Some(serde_json::Value::String(single)) => vec![single.clone()],
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    };
    targets
        .into_iter()
        .filter(|target| target.starts_with("./") || target.starts_with("../"))
        .collect()
}

/// Flatten one `package.json` `exports` value to a concrete target: a plain
/// string wins, an array yields its first string, and conditional objects
/// prefer the `default` key before any other entry (depth-bounded).
pub(crate) fn export_target_of(spec: &serde_json::Value) -> Option<String> {
    export_target_at(spec, 0)
}

fn export_target_at(spec: &serde_json::Value, depth: usize) -> Option<String> {
    if depth > 2 {
        return None;
    }
    match spec {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Array(items) => items
            .iter()
            .find_map(|item| item.as_str())
            .map(str::to_string),
        serde_json::Value::Object(map) => map
            .get("default")
            .and_then(|inner| export_target_at(inner, depth + 1))
            .or_else(|| {
                map.values()
                    .find_map(|inner| export_target_at(inner, depth + 1))
            }),
        _ => None,
    }
}

/// Merge an extended base config under the extending child: the child keeps
/// its own `baseUrl` and path patterns; base values only fill the gaps.
pub(crate) fn merge_tsconfig(mut child: Tsconfig, base: Tsconfig) -> Tsconfig {
    if child.base_url.is_none() {
        child.base_url = base.base_url;
    }
    for (pattern, targets) in base.paths {
        if !child.paths.iter().any(|(own, _)| own == &pattern) {
            child.paths.push((pattern, targets));
        }
    }
    child
}

/// Resolve one local `extends` target through the walked manifest set; the
/// base config's own extends chain resolves recursively (bounded, cycle-safe).
fn extends_config_at(
    dir: &Path,
    target: &str,
    manifests: &[(PathBuf, String)],
    depth: usize,
    seen: &[PathBuf],
) -> Option<Tsconfig> {
    if depth > 8 {
        return None;
    }
    let path = ts_paths::normalize(&dir.join(target));
    if seen.contains(&path) {
        return None;
    }
    let (base_path, base_text) = manifests
        .iter()
        .find(|(manifest_path, _)| *manifest_path == path)?;
    let mut trail = seen.to_vec();
    trail.push(path);
    let base_dir = base_path.parent().unwrap_or(Path::new(""));
    let mut config = tsconfig_of(base_text);
    for sub_target in extends_targets_of(base_text) {
        if let Some(base) = extends_config_at(base_dir, &sub_target, manifests, depth + 1, &trail) {
            config = merge_tsconfig(config, base);
        }
    }
    Some(config)
}

/// Attach an `extends` chain to a child tsconfig: later array entries take
/// precedence over earlier ones (matching TypeScript), and the extending
/// config itself always wins.
pub(crate) fn resolve_extends(
    mut tsconfig: Tsconfig,
    dir: &Path,
    contents: &str,
    manifests: &[(PathBuf, String)],
) -> Tsconfig {
    let targets = extends_targets_of(contents);
    for target in targets.iter().rev() {
        if let Some(base) = extends_config_at(dir, target, manifests, 0, &Vec::new()) {
            tsconfig = merge_tsconfig(tsconfig, base);
        }
    }
    tsconfig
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

/// Expanded `paths` target for a matched alias, still relative to the base
/// dir; the caller resolves it against the staged module set.
pub(crate) fn alias_resolve(tsconfig: &Tsconfig, spec: &str) -> Option<String> {
    for (pattern, targets) in &tsconfig.paths {
        if let Some(star) = alias_capture(pattern, spec) {
            if let Some(target) = targets.first() {
                let expanded = alias_expand(target, &star);
                return Some(expanded.trim_start_matches("./").to_string());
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
