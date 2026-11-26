use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use kernel_ir::idl::lifecycle::CapabilitySpec;
use kernel_ir::idl::workspace::PluginHookKind;
use plugin_abi::idl::wire::{
    BatchRuleEvalRequest, BatchRuleEvalResponse, CommandExecRequest, CommandExecResponse,
    InitRequest, JsonRpcResponse, PluginManifest,
};
use serde_json::Value;

use crate::core::capability_guard::{filter_scrubbed_env_keys, SandboxFault};
use crate::core::wire_codec as codec;
use crate::ports::process_sandbox::StdioProcessPort;

#[derive(Debug, Default)]
pub struct OsStdioSandbox;

struct Session {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<Result<String, SandboxFault>>,
}

impl Session {
    /// Kill the whole process group (child + grandchildren), then reap.
    fn kill_tree(&mut self) {
        #[cfg(unix)]
        {
            let pid = self.child.id() as i32;
            unsafe {
                // SIGKILL the group; ESRCH means the child already exited.
                let _ = libc::kill(-pid, libc::SIGKILL);
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Session {
    fn spawn(bin_path: &Path, env_scrub: &[String]) -> Result<Self, SandboxFault> {
        let mut command = Command::new(bin_path);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        // Process-tree containment (ARCH §0.3 hostile/buggy plugin): the child
        // starts in its own process group so a timeout SIGKILL reaches
        // grandchildren too, not just the direct child.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            unsafe {
                command.pre_exec(|| {
                    if libc::setpgid(0, 0) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
        }
        let ambient: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
        for key in filter_scrubbed_env_keys(&ambient, env_scrub) {
            if let Ok(value) = std::env::var(&key) {
                command.env(key, value);
            }
        }
        let mut child = command
            .spawn()
            .map_err(|err| SandboxFault::SpawnFault(format!("spawn {}: {err}", bin_path.display())))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| SandboxFault::SpawnFault("plugin stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| SandboxFault::SpawnFault("plugin stdout unavailable".into()))?;
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || read_lines(stdout, tx));
        Ok(Self { child, stdin, lines })
    }

    fn send(&mut self, payload: &Value) -> Result<(), SandboxFault> {
        let line = serde_json::to_string(payload)
            .map_err(|err| SandboxFault::ProtocolFault(format!("request encode: {err}")))?;
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|_| self.stdin.write_all(b"\n"))
            .map_err(|err| SandboxFault::ProtocolFault(format!("request write: {err}")))?;
        self.stdin
            .flush()
            .map_err(|err| SandboxFault::ProtocolFault(format!("request flush: {err}")))
    }

    fn recv(&mut self, timeout_ms: u64) -> Result<JsonRpcResponse, SandboxFault> {
        let line = match self.lines.recv_timeout(Duration::from_millis(timeout_ms.max(1))) {
            Ok(Ok(line)) => line,
            Ok(Err(fault)) => return Err(fault),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                self.kill_tree();
                return Err(SandboxFault::TimeoutKilled { timeout_ms });
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                return Err(SandboxFault::ProtocolFault("plugin closed stdout".into()));
            }
        };
        serde_json::from_str(line.trim())
            .map_err(|err| SandboxFault::ProtocolFault(format!("response decode: {err}")))
    }

    fn handshake(&mut self, init: &InitRequest, timeout_ms: u64) -> Result<PluginManifest, SandboxFault> {
        let params = serde_json::to_value(init)
            .map_err(|err| SandboxFault::ProtocolFault(format!("init encode: {err}")))?;
        let request = codec::encode_hook_rpc(0, "init", &params)?;
        self.send(&serde_json::to_value(&request).map_err(|err| {
            SandboxFault::ProtocolFault(format!("init frame: {err}"))
        })?)?;
        let resp = self.recv(timeout_ms)?;
        let manifest_value = codec::decode_hook_result(&resp)?;
        serde_json::from_value(manifest_value)
            .map_err(|err| SandboxFault::ProtocolFault(format!("PluginManifest decode: {err}")))
    }

    fn finish(&mut self, timeout_ms: u64) -> Result<(), SandboxFault> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                let _ = status;
                return Ok(());
            }
            if Instant::now() >= deadline {
                self.kill_tree();
                return Err(SandboxFault::TimeoutKilled { timeout_ms });
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn close(&mut self) {
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}

fn read_lines(stdout: ChildStdout, tx: std::sync::mpsc::Sender<Result<String, SandboxFault>>) {
    let mut reader = BufReader::new(stdout);
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) => {
                let _ = tx.send(Err(SandboxFault::ProtocolFault("plugin closed stdout".into())));
                break;
            }
            Ok(_) => {
                if tx.send(Ok(line)).is_err() {
                    break;
                }
            }
            Err(err) => {
                let _ = tx.send(Err(SandboxFault::ProtocolFault(format!("response read: {err}"))));
                break;
            }
        }
    }
}

fn run_session<T>(
    bin_path: &Path,
    granted_caps: &CapabilitySpec,
    expected_hooks: &[PluginHookKind],
    env_scrub: &[String],
    timeout_ms: u64,
    init: &InitRequest,
    build_request: impl FnOnce(u64) -> Result<Value, SandboxFault>,
    read_response: impl FnOnce(&JsonRpcResponse) -> Result<T, SandboxFault>,
) -> Result<(PluginManifest, T), SandboxFault> {
    let mut session = Session::spawn(bin_path, env_scrub)?;
    let manifest = session.handshake(init, timeout_ms)?;
    crate::core::capability_guard::validate_hook_capabilities(expected_hooks, granted_caps)?;
    if !manifest
        .hooks
        .iter()
        .any(|h| expected_hooks.contains(h))
    {
        session.close();
        return Err(SandboxFault::CapabilityDenied {
            hook: expected_hooks.first().cloned().unwrap_or(PluginHookKind::CommandPlugin),
            detail: format!("plugin manifest does not declare {:?}", expected_hooks),
        });
    }
    crate::core::capability_guard::validate_caps_subset(&manifest.requested_caps, granted_caps)?;
    let id = 1_u64;
    let request = build_request(id)?;
    session.send(&request)?;
    let resp = session.recv(timeout_ms)?;
    let out = read_response(&resp)?;
    session.finish(timeout_ms)?;
    session.close();
    Ok((manifest, out))
}

impl StdioProcessPort for OsStdioSandbox {
    fn dispatch_rule_batch(
        &self,
        bin_path: &Path,
        granted_caps: &CapabilitySpec,
        expected_hooks: &[PluginHookKind],
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &BatchRuleEvalRequest,
    ) -> Result<(PluginManifest, BatchRuleEvalResponse), SandboxFault> {
        run_session(
            bin_path,
            granted_caps,
            expected_hooks,
            env_scrub,
            timeout_ms,
            init,
            |id| {
                let rpc = codec::encode_rule_batch_rpc(id, req)?;
                serde_json::to_value(&rpc)
                    .map_err(|err| SandboxFault::ProtocolFault(format!("rule_batch frame: {err}")))
            },
            |resp| {
                let result = codec::decode_hook_result(resp)?;
                serde_json::from_value(result)
                    .map_err(|err| SandboxFault::ProtocolFault(format!("BatchRuleEvalResponse decode: {err}")))
            },
        )
    }

    fn dispatch_command(
        &self,
        bin_path: &Path,
        granted_caps: &CapabilitySpec,
        expected_hooks: &[PluginHookKind],
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        req: &CommandExecRequest,
    ) -> Result<(PluginManifest, CommandExecResponse), SandboxFault> {
        run_session(
            bin_path,
            granted_caps,
            expected_hooks,
            env_scrub,
            timeout_ms,
            init,
            |id| {
                let params = serde_json::to_value(req)
                    .map_err(|err| SandboxFault::ProtocolFault(format!("exec encode: {err}")))?;
                let rpc = codec::encode_hook_rpc(id, "exec", &params)?;
                serde_json::to_value(&rpc)
                    .map_err(|err| SandboxFault::ProtocolFault(format!("exec frame: {err}")))
            },
            |resp| codec::decode_command_response(resp),
        )
    }

    fn dispatch_hook(
        &self,
        bin_path: &Path,
        granted_caps: &CapabilitySpec,
        env_scrub: &[String],
        timeout_ms: u64,
        init: &InitRequest,
        method: &str,
        params: &Value,
    ) -> Result<(PluginManifest, Value), SandboxFault> {
        run_session(
            bin_path,
            granted_caps,
            std::slice::from_ref(&PluginHookKind::CommandPlugin),
            env_scrub,
            timeout_ms,
            init,
            |id| {
                let rpc = codec::encode_hook_rpc(id, method, params)?;
                serde_json::to_value(&rpc)
                    .map_err(|err| SandboxFault::ProtocolFault(format!("hook frame: {err}")))
            },
            |resp| codec::decode_hook_result(resp),
        )
    }
}
