//! Shared fixture for the real-binary E2E smoke suites (WO-3.3.5): an
//! isolated git workspace seeded with the repo's own control plane.

use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_lasagna"))
}

pub(crate) fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

pub(crate) fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .args(args)
        .output()
        .expect("git");
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}

/// Isolated git workspace seeded with the repo's own control plane
/// (lasagna.yaml, lasagna.lock, plugins.idx, empty baseline, AGENTS.md fence).
pub(crate) struct Fixture(pub(crate) tempfile::TempDir, PathBuf);

impl Fixture {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        let repo = repo_root();
        std::fs::copy(repo.join("lasagna.yaml"), root.join("lasagna.yaml")).expect("copy yaml");
        std::fs::copy(repo.join("lasagna.lock"), root.join("lasagna.lock")).expect("copy lock");
        std::fs::create_dir_all(root.join(".lasagna/cache")).expect("mkdir cache");
        std::fs::write(root.join(".lasagna/plugins.idx"), "{\"schema_version\": 1, \"commands\": []}").expect("idx");
        std::fs::write(root.join(".lasagna/baseline.json"), "{\n  \"schema_version\": 1,\n  \"entries\": []\n}\n").expect("baseline");
        std::fs::write(root.join(".gitignore"), ".lasagna/\n/target/\n").expect("gitignore");
        std::fs::write(
            root.join("AGENTS.md"),
            "<!-- lasagna:begin -->\n# AGENTS\n<!-- lasagna:end -->\n\n## Negative Invariants\n- keep the fence intact\n",
        )
        .expect("agents");
        git(&root, &["init", "-q"]);
        git(&root, &["add", "-A"]);
        // The house pattern: the whole .lasagna/ tree stays ignored; only the
        // two force-tracked control files are stamped by commits.
        git(&root, &["add", "-f", ".lasagna/plugins.idx", ".lasagna/baseline.json"]);
        git(&root, &["commit", "-qm", "init"]);
        Fixture(dir, root)
    }

    pub(crate) fn root(&self) -> &Path {
        &self.1
    }

    pub(crate) fn commit_all(&self) {
        git(self.root(), &["add", "-A"]);
        git(self.root(), &["commit", "-q", "-m", "stamp", "--allow-empty"]);
    }

    pub(crate) fn write_unit(&self, id: &str, phase: &str, core_body: &str) {
        let root = self.root();
        let unit = root.join("plugins").join(id);
        std::fs::create_dir_all(unit.join("core")).expect("unit dirs");
        std::fs::write(
            unit.join("manifest.yaml"),
            format!(
                "id: {id}\nkind: plugin\nlanguage: rust\ncontract_mode: consumer\nreachability:\n  discovery: static\nallowed_layers: [flow, core, ports, adapters, assets, tests]\nlayout: {{ flow: flat, core: dir, ports: flat, adapters: dir, assets: dir, tests: dir }}\nphase: {phase}\nowns: []\ndepends_on: []\nquarantined_fakes: {{}}\n"
            ),
        )
        .expect("manifest");
        // The package manifest anchors the crate entry so the lang-rust
        // resolver maps module paths to crates for import edges.
        std::fs::write(
            unit.join("Cargo.toml"),
            format!("[package]\nname = \"{id}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n"),
        )
        .expect("unit cargo manifest");
        std::fs::write(unit.join("core").join("guard.rs"), core_body).expect("core file");
    }

    pub(crate) fn run(&self, args: &[&str]) -> (i32, String, String) {
        let out = binary()
            .current_dir(self.root())
            .args(args)
            .output()
            .expect("spawn lasagna");
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

pub(crate) fn walk_contract_files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let base = dir.to_path_buf();
    let mut stack = vec![base.clone()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(rel) = path.strip_prefix(&base) {
                if let Ok(bytes) = std::fs::read(&path) {
                    out.push((rel.to_string_lossy().into_owned(), bytes));
                }
            }
        }
    }
    out
}

pub(crate) fn kernel_ir_pin_from_repo() -> String {
    // p3 finish: `lasagna contract pin` rewrites `depends_on` in block
    // style, so the pin may sit on the line AFTER `contract_id` — walk
    // the entries structurally instead of matching one flat line.
    let manifest = std::fs::read_to_string(repo_root().join("plugins/ctx-bpe/manifest.yaml")).expect("ctx-bpe manifest");
    let mut current_contract: Option<String> = None;
    for line in manifest.lines() {
        if let Some(id) = line.trim().strip_prefix("- contract_id:").or_else(|| line.trim().strip_prefix("contract_id:")) {
            current_contract = Some(id.trim().to_string());
        } else if let Some(rest) = line.trim().strip_prefix("pinned_abi_hash:") {
            if current_contract.as_deref() == Some("contracts.kernel-ir") {
                return rest.trim().trim_matches(|c| c == '"' || c == '\'').to_string();
            }
        }
    }
    panic!("ctx-bpe manifest pins no contracts.kernel-ir");
}

