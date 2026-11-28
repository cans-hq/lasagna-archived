//! MCP transport smokes (p3stab A4-T3/A4-T4): the SSE reader bounds
//! `Content-Length` (HTTP 413 before any allocation) and the stdio
//! `tools/call` runs L0 before `lasagna.yaml` is parsed (a tampered control
//! plane surfaces the tamper, not a schema fault).
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_lasagna-mcp"))
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

/// A minimal git fixture carrying the repo's control plane, so the MCP
/// server can prepare a snapshot.
struct Fixture(tempfile::TempDir, PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
        let root = dir.path().to_path_buf();
        let repo = repo_root();
        std::fs::copy(repo.join("lasagna.yaml"), root.join("lasagna.yaml")).expect("yaml");
        std::fs::copy(repo.join("lasagna.lock"), root.join("lasagna.lock")).expect("lock");
        std::fs::create_dir_all(root.join(".lasagna/cache")).expect("cache dir");
        std::fs::write(root.join(".gitignore"), ".lasagna/\n").expect("gitignore");
        std::fs::write(
            root.join("AGENTS.md"),
            "<!-- lasagna:begin -->\n# AGENTS\n<!-- lasagna:end -->\n\n## Negative Invariants\n- keep the fence intact\n",
        )
        .expect("agents");
        let out = Command::new("git")
            .current_dir(&root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .args(["init", "-q"])
            .output()
            .expect("git init");
        assert!(out.status.success(), "git init failed");
        let out = Command::new("git")
            .current_dir(&root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .args(["add", "-A"])
            .output()
            .expect("git add");
        assert!(out.status.success(), "git add failed");
        let out = Command::new("git")
            .current_dir(&root)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .args(["commit", "-qm", "init"])
            .output()
            .expect("git commit");
        assert!(out.status.success(), "git commit failed");
        Fixture(dir, root)
    }

    fn root(&self) -> &std::path::Path {
        &self.1
    }
}

#[test]
fn sse_reader_rejects_oversized_content_length_with_413() {
    let fixture = Fixture::new();
    // Ephemeral port: bind a listener ourselves, drop it, and race the
    // server onto the same port (good enough for a smoke).
    let port = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").expect("probe bind");
        probe.local_addr().expect("local addr").port()
    };
    let mut child = binary()
        .arg("--sse")
        .arg(format!("127.0.0.1:{port}"))
        .current_dir(fixture.root())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("spawn lasagna-mcp");
    // Wait for the listener to accept (bounded retries).
    let mut stream = None;
    for _ in 0..100 {
        if let Ok(client) = std::net::TcpStream::connect(("127.0.0.1", port)) {
            stream = Some(client);
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut stream = stream.expect("connect to the SSE server");
    // Oversized declared Content-Length with NO body sent: the guard must
    // answer 413 before allocating anything.
    let request = format!(
        "POST /message?session_id=x HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n",
        10 * 1024 * 1024 + 1
    );
    stream.write_all(request.as_bytes()).expect("write request");
    stream.flush().expect("flush request");
    let mut response = String::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    // p3 Agent 4 test fix: read through the HEADERS until the JSON body
    // lands (the old loop stopped at the `\r\n\r\n` terminator, so the
    // 413 body was never asserted).
    while !response.contains("payload too large") && std::time::Instant::now() < deadline {
        let mut byte = [0u8; 1];
        match stream.read(&mut byte) {
            Ok(0) | Err(_) => break,
            Ok(_) => response.push(byte[0] as char),
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    assert!(
        response.starts_with("HTTP/1.1 413"),
        "oversized Content-Length answered with 413, got: {response}"
    );
    assert!(
        response.contains("payload too large"),
        "413 body names the fault: {response}"
    );
}

#[test]
fn tools_call_runs_l0_before_reading_lasagna_yaml() {
    let fixture = Fixture::new();
    // Tamper the control plane AFTER the commit: a dirty `lasagna.yaml`
    // must surface the L0 hard-lock tamper (exit 6 semantics in the
    // message), not a downstream schema-validation fault.
    let yaml = fixture.root().join("lasagna.yaml");
    let mut text = std::fs::read_to_string(&yaml).expect("yaml");
    text.push_str("# tampered\n");
    std::fs::write(&yaml, text).expect("tamper yaml");

    let mut child = binary()
        .arg("--stdio")
        .current_dir(fixture.root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn lasagna-mcp stdio");
    let mut stdin = child.stdin.take().expect("stdin");
    let call = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"lasagna_check\",\"arguments\":{}}}\n";
    stdin.write_all(call.as_bytes()).expect("write call");
    drop(stdin);
    let stdout = child.stdout.take().expect("stdout");
    let mut line = String::new();
    let mut reader = BufReader::new(stdout);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while line.trim().is_empty() {
        if std::time::Instant::now() > deadline {
            break;
        }
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    // p3 Agent 4 test fix: the surfaced diagnostic is the L0 integrity
    // fault (exit 6) — assert on the fault identity, not the literal word
    // "tamper" (the kernel wording is "mutated outside a stamped
    // transaction").
    let lowered = line.to_lowercase();
    assert!(
        lowered.contains("l0 integrity fault") || lowered.contains("hard_lock_tamper") || lowered.contains("exit 6"),
        "dirty lasagna.yaml surfaces the L0 hard-lock fault, got: {line}"
    );
}
