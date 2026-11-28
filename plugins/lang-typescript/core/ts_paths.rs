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
pub(crate) fn ts_path_for(dir: &Path, spec: &str, known: &BTreeSet<PathBuf>) -> PathBuf {
    let direct = normalize(&dir.join(spec));
    if known.contains(&direct) {
        return direct;
    }
    let stem = spec
        .trim_start_matches("./")
        .trim_start_matches("../")
        .trim_end_matches('/');
    let stripped = stem
        .strip_suffix(".js")
        .or_else(|| stem.strip_suffix(".jsx"))
        .or_else(|| stem.strip_suffix(".mjs"))
        .or_else(|| stem.strip_suffix(".cjs"))
        .unwrap_or(stem);
    let prefix = spec.starts_with("../").then(|| "../").unwrap_or("");
    for tail in ["", "/index"] {
        for ext in [".ts", ".tsx"] {
            let candidate = normalize(&dir.join(format!("{prefix}{stripped}{tail}{ext}")));
            if known.contains(&candidate) {
                return candidate;
            }
        }
    }
    normalize(&dir.join(with_ts_extension(spec)))
}
