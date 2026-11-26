use std::path::Path;

#[derive(Debug, Clone)]
pub(crate) struct GoRequire {
    pub path: String,
    pub version: String,
    pub indirect: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GoModInfo {
    pub module: Option<String>,
    pub requires: Vec<GoRequire>,
    pub replaces: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GoWorkInfo {
    pub uses: Vec<String>,
    pub replaces: Vec<(String, String)>,
}

pub(crate) fn strip_gomod_comment(line: &str) -> &str {
    match line.find("//") {
        Some(idx) => &line[..idx],
        None => line,
    }
}

pub fn module_name_of(text: &str) -> Option<String> {
    for raw in text.lines() {
        let line = strip_gomod_comment(raw).trim();
        if let Some(rest) = line.strip_prefix("module ") {
            let name = rest.trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

pub(crate) fn parse_require_entry(raw: &str) -> Option<GoRequire> {
    let indirect = strip_gomod_comment(raw).contains("indirect");
    let line = strip_gomod_comment(raw).trim();
    let mut tokens = line.split_whitespace();
    let path = tokens.next()?.to_string();
    let version = tokens.next().unwrap_or("").to_string();
    Some(GoRequire { path, version, indirect })
}

pub(crate) fn parse_replace(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("replace ")?.trim();
    let (left, right) = rest.split_once("=>")?;
    let from = left.split_whitespace().next()?.to_string();
    let to = right.split_whitespace().next()?.to_string();
    (!from.is_empty() && !to.is_empty()).then_some((from, to))
}

pub fn require_entries(text: &str) -> Vec<GoRequire> {
    parse_gomod(text).requires
}

pub(crate) fn parse_gomod(text: &str) -> GoModInfo {
    let mut info = GoModInfo::default();
    let mut in_require_block = false;
    for raw in text.lines() {
        let line = strip_gomod_comment(raw).trim();
        if in_require_block {
            if line.starts_with(')') {
                in_require_block = false;
            } else if !line.is_empty() {
                if let Some(req) = parse_require_entry(raw) {
                    info.requires.push(req);
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("module ") {
            let name = rest.trim();
            if !name.is_empty() && info.module.is_none() {
                info.module = Some(name.to_string());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("require") {
            let rest = rest.trim_start();
            if rest.starts_with('(') {
                in_require_block = true;
                continue;
            }
            let rest = rest.trim();
            if !rest.is_empty() {
                if let Some(req) = parse_require_entry(rest) {
                    info.requires.push(req);
                }
            }
            continue;
        }
        if let Some((from, to)) = parse_replace(line) {
            info.replaces.push((from, to));
        }
    }
    info
}

pub(crate) fn parse_gowork(text: &str) -> GoWorkInfo {
    let mut info = GoWorkInfo::default();
    let mut block: Option<&str> = None;
    for raw in text.lines() {
        let line = strip_gomod_comment(raw).trim();
        if let Some(kind) = block {
            if line.starts_with(')') {
                block = None;
            } else if !line.is_empty() {
                match kind {
                    "use" => {
                        if let Some(dir) = line.split_whitespace().next() {
                            if !dir.is_empty() {
                                info.uses.push(dir.to_string());
                            }
                        }
                    }
                    "replace" => {
                        if let Some((from, to)) = parse_replace(line) {
                            info.replaces.push((from, to));
                        }
                    }
                    _ => {}
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("use") {
            let rest = rest.trim_start();
            if rest.starts_with('(') {
                block = Some("use");
            } else if !rest.is_empty() {
                info.uses.push(rest.trim().to_string());
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("replace") {
            let rest = rest.trim_start();
            if rest.starts_with('(') {
                block = Some("replace");
            } else if let Some((from, to)) = parse_replace(line) {
                info.replaces.push((from, to));
            }
        }
    }
    info
}

pub fn import_paths_of(specifier: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = specifier;
    while let Some(start) = rest.find('"') {
        let Some(end) = rest[start + 1..]
            .find('"')
            .map(|offset| start + 1 + offset)
        else {
            break;
        };
        let inner = &rest[start + 1..end];
        if !inner.is_empty() {
            out.push(inner.to_string());
        }
        rest = &rest[end + 1..];
    }
    out
}
