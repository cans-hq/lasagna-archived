//! Pure TypeScript module-path forms shared by the resolver: deterministic
//! extension handling and barrel-aware candidate selection.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(crate) fn with_ts_extension(path: &str) -> String {
    if path.ends_with(".ts") || path.ends_with(".tsx") {
        return path.to_string();
    }
    let tsx = path.ends_with(".jsx");
    let stem = path
        .strip_suffix(".jsx")
        .or_else(|| path.strip_suffix(".js"))
        .or_else(|| path.strip_suffix(".mjs"))
        .or_else(|| path.strip_suffix(".cjs"))
        .unwrap_or(path);
    if tsx {
        format!("{stem}.tsx")
    } else {
        format!("{stem}.ts")
    }
}

/// Resolution order for one relative specifier against the staged module
/// set: `./foo` may be `foo.ts`, `foo.tsx`, `foo/index.ts`, or
/// `foo/index.tsx` — the parsed files decide instead of a blind `.ts`
/// rewrite; unknown specifiers keep the deterministic legacy form.
///
/// Relative parent traversal keeps its exact depth (P3 WO A1 task 5):
/// `../../foo` stays two levels up — the old scanner trimmed the whole
/// `../` run and re-prefixed a single `../`, corrupting `../../foo`
/// into `../foo`.
pub(crate) fn ts_path_for(dir: &Path, spec: &str, known: &BTreeSet<PathBuf>) -> PathBuf {
    let direct = normalize(&dir.join(spec));
    if known.contains(&direct) {
        return direct;
    }
    let mut depth = 0usize;
    let mut rest = spec;
    while let Some(tail) = rest.strip_prefix("../") {
        depth += 1;
        rest = tail;
    }
    let rest = rest.trim_start_matches("./");
    let stem = rest
        .strip_suffix(".js")
        .or_else(|| rest.strip_suffix(".jsx"))
        .or_else(|| rest.strip_suffix(".mjs"))
        .or_else(|| rest.strip_suffix(".cjs"))
        .unwrap_or(rest)
        .trim_end_matches('/');
    let mut prefix = String::new();
    for _ in 0..depth {
        prefix.push_str("../");
    }
    for tail in ["", "/index"] {
        for ext in [".ts", ".tsx"] {
            let candidate = normalize(&dir.join(format!("{prefix}{stem}{tail}{ext}")));
            if known.contains(&candidate) {
                return candidate;
            }
        }
    }
    normalize(&dir.join(with_ts_extension(spec)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_parent_traversal_keeps_its_depth() {
        let mut known: BTreeSet<PathBuf> = BTreeSet::new();
        known.insert(PathBuf::from("domains/deep.ts"));
        // `../../deep` from `domains/a/flow` is `domains/deep` (exactly two
        // levels up). The old scanner collapsed the run to one `../` and
        // resolved `domains/a/deep.ts`.
        let resolved = ts_path_for(&PathBuf::from("domains/a/flow"), "../../deep", &known);
        assert_eq!(resolved, PathBuf::from("domains/deep.ts"));
    }

    #[test]
    fn single_parent_still_resolves() {
        let mut known: BTreeSet<PathBuf> = BTreeSet::new();
        known.insert(PathBuf::from("units/here/thing.ts"));
        let resolved = ts_path_for(&PathBuf::from("units/here/flow"), "../thing", &known);
        assert_eq!(resolved, PathBuf::from("units/here/thing.ts"));
    }

    #[test]
    fn unknown_specifiers_keep_the_legacy_form() {
        let known: BTreeSet<PathBuf> = BTreeSet::new();
        let resolved = ts_path_for(&PathBuf::from("a/b"), "./c.js", &known);
        assert_eq!(resolved, PathBuf::from("a/b/c.ts"));
    }
}
