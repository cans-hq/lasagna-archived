use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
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

/// Line-delimited JSON-RPC 2.0 stdio sandbox (ARCH §7.5): spawn with a
/// scrubbed environment, handshake (`init` → `PluginManifest`), issue one
/// request, read one response, and hard-kill the process tree on timeout.
#[derive(Debug, Default)]
pub struct OsStdioSandbox;

/// One live sandboxed plugin process.
struct Session {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Session {
    fn spawn(bin_path: &Path, env_scrub: &[String]) -> Result<Self, SandboxFault> {
        let mut command = Command::new(bin_path);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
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
        Ok(Self {
            child,
            stdin,
            stdout: BufReader::new(stdout),
        })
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

    fn recv(&mut self) -> Result<JsonRpcResponse, SandboxFault> {
        let mut line = String::new();
        let read = self
            .stdout
            .read_line(&mut line)
            .map_err(|err| SandboxFault::ProtocolFault(format!("response read: {err}")))?;
        if read == 0 {
            return Err(SandboxFault::ProtocolFault("plugin closed stdout".into()));
        }
        serde_json::from_str(line.trim())
            .map_err(|err| SandboxFault::ProtocolFault(format!("response decode: {err}")))
    }

    fn handshake(&mut self, init: &InitRequest) -> Result<PluginManifest, SandboxFault> {
        let params = serde_json::to_value(init)
            .map_err(|err| SandboxFault::ProtocolFault(format!("init encode: {err}")))?;
        let request = codec::encode_hook_rpc(0, "init", &params)?;
        self.send(&serde_json::to_value(&request).map_err(|err| {
            SandboxFault::ProtocolFault(format!("init frame: {err}"))
        })?)?;
        let resp = self.recv()?;
        let manifest_value = codec::decode_hook_result(&resp)?;
        serde_json::from_value(manifest_value)
            .map_err(|err| SandboxFault::ProtocolFault(format!("PluginManifest decode: {err}")))
    }

    /// Bounded wait with a hard kill: poll `try_wait` at 5 ms intervals and
    /// `kill()` (process-tree termination via the shell-less child handle)
    /// once the deadline passes.
    fn finish(&mut self, timeout_ms: u64) -> Result<(), SandboxFault> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1));
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                let _ = status;
                return Ok(());
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return Err(SandboxFault::TimeoutKilled { timeout_ms });
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn close(&mut self) {
        let _ = self.stdin.flush();
        // Dropping stdin closes the pipe; give the plugin a beat to exit.
        let _ = self.child.wait();
    }
}

/// Run one request end-to-end: spawn, handshake, request, response,
/// bounded teardown.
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
    let manifest = session.handshake(init)?;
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
    let resp = session.recv()?;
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
