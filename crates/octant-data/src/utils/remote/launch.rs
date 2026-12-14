//! Starting one tunnel: the system `ssh` forwards a local port to the same
//! port on the host, where it starts `octant-serve` (`tools/octant-serve`)
//! and reads back the address it prints (`--json`).

use super::ssh::SshTarget;
use std::fmt;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A login with a second factor takes a while; past this the host is out of
/// reach or `ssh` waits on a prompt nobody sees.
const HANDSHAKE: Duration = Duration::from_secs(90);

/// Run by the host's `sh` (`$1` the port, `$2` the path): finds
/// `octant-serve`, which non-interactive shells often miss in `PATH`, and
/// starts it with the token Octant sends on its input. It stops on its own after 30 idle minutes, should the
/// connection drop without the host noticing. No single quotes: it is
/// single-quoted whole.
const SCRIPT: &str = r#"for b in octant-serve "$HOME/bin/octant-serve" "$HOME/.cargo/bin/octant-serve"; do if command -v "$b" >/dev/null 2>&1; then exec "$b" --json --token-stdin --idle-timeout 30m --port "$1" "$2"; fi; done; echo "octant-serve: not found" >&2; exit 127"#;

/// Why a tunnel did not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TunnelError {
    /// No `ssh` program on this machine.
    NoSsh,
    /// `octant-serve` is not installed on the host (named).
    NotInstalled(String),
    /// The host's `octant-serve` predates `--token-stdin` (host named).
    Outdated(String),
    /// Anything else, with what `ssh` or the host said.
    Failed(String),
}

impl fmt::Display for TunnelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TunnelError::NoSsh => write!(f, "no ssh program found"),
            TunnelError::NotInstalled(host) => write!(f, "octant-serve is not installed on {host}"),
            TunnelError::Outdated(host) => {
                write!(f, "octant-serve on {host} is too old; update it")
            }
            TunnelError::Failed(why) => write!(f, "{why}"),
        }
    }
}

/// A running tunnel; dropping it stops `ssh`, and with it (`-tt`: the host
/// sees its terminal close) `octant-serve`.
pub struct Tunnel {
    child: Child,
    /// Held open: `ssh` keeps its session while its input stays open.
    _input: Option<ChildStdin>,
    /// Where the data is reached on this machine.
    pub url: String,
    /// The port, the same here and on the host.
    pub port: u16,
}

impl Tunnel {
    /// Whether `ssh` still runs (a laptop's sleep or a network change ends it).
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Tunnel {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Opens a tunnel to `target` with the program `ssh`, serving under `token`.
/// When `port` is `Some` (a reconnect), binds strictly to that port so open
/// datasets keep working; when `None`, picks a free port (retrying up to 3
/// times on collision). `interactive` when a terminal can show password or
/// second-factor prompts. Blocks while connecting.
pub fn open(
    ssh: &Path,
    target: &SshTarget,
    interactive: bool,
    port: Option<u16>,
    token: &str,
) -> Result<Tunnel, TunnelError> {
    if let Some(fixed) = port {
        return start(ssh, target, interactive, fixed, token);
    }
    let mut last = TunnelError::Failed("no free port".into());
    // The port is free here but may be taken on the host: try a few.
    for _ in 0..3 {
        let port = free_port()?;
        match start(ssh, target, interactive, port, token) {
            Err(TunnelError::Failed(why)) if port_taken(&why) => last = TunnelError::Failed(why),
            done => return done,
        }
    }
    Err(last)
}

fn start(
    ssh: &Path,
    target: &SshTarget,
    interactive: bool,
    port: u16,
    token: &str,
) -> Result<Tunnel, TunnelError> {
    let mut child = command(ssh, target, port, interactive)
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => TunnelError::NoSsh,
            _ => TunnelError::Failed(e.to_string()),
        })?;
    let lines = lines_of(child.stdout.take(), child.stderr.take());
    let mut input = child.stdin.take();
    if let Some(input) = input.as_mut() {
        // Never on the command line: other users of the host see it (`ps`).
        let _ = writeln!(input, "{token}").and_then(|()| input.flush());
    }
    // Dropped on any failure below, which stops `ssh`.
    let mut tunnel = Tunnel {
        child,
        _input: input,
        url: String::new(),
        port,
    };
    let said = match listen(&lines, port, token) {
        Heard::Address(url) => {
            tunnel.url = url;
            return Ok(tunnel);
        }
        Heard::Timeout(said) => return Err(TunnelError::Failed(said.join("\n"))),
        Heard::Ended(said) => said,
    };
    match tunnel.child.wait().ok().and_then(|s| s.code()) {
        Some(127) => Err(TunnelError::NotInstalled(target.destination.clone())),
        _ if said
            .iter()
            .any(|l| l.contains("unknown option --token-stdin")) =>
        {
            Err(TunnelError::Outdated(target.destination.clone()))
        }
        _ => Err(TunnelError::Failed(said.join("\n"))),
    }
}

/// What the handshake heard: the address, or what was said before it gave
/// up or `ssh` ended.
enum Heard {
    Address(String),
    Timeout(Vec<String>),
    Ended(Vec<String>),
}

fn listen(lines: &mpsc::Receiver<String>, port: u16, token: &str) -> Heard {
    let deadline = Instant::now() + HANDSHAKE;
    let mut said = Vec::new();
    loop {
        match lines.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(line) => match address(line.trim(), port, token) {
                Some(url) => return Heard::Address(url),
                // The host's terminal echoes the token: never shown in errors.
                None if !line.trim().is_empty() && !line.contains(token) => {
                    said.push(line.trim().to_owned())
                }
                None => {}
            },
            Err(mpsc::RecvTimeoutError::Timeout) => {
                said.push(format!("no answer in {} s", HANDSHAKE.as_secs()));
                return Heard::Timeout(said);
            }
            // Both streams closed: `ssh` ended.
            Err(mpsc::RecvTimeoutError::Disconnected) => return Heard::Ended(said),
        }
    }
}

/// `ssh` forwarding `port` and starting `octant-serve` on it for `target`.
fn command(ssh: &Path, target: &SshTarget, port: u16, interactive: bool) -> Command {
    let mut command = Command::new(ssh);
    command.args(["-tt", "-o", "ExitOnForwardFailure=yes"]);
    // A dead connection (a laptop's sleep, a network change) ends `ssh`
    // within 45 s, so the watcher reconnects (`tunnel.rs`).
    command.args([
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
    ]);
    if !interactive {
        command.args(["-o", "BatchMode=yes"]);
    }
    if let Some(p) = target.port {
        command.arg("-p").arg(p.to_string());
    }
    command
        .arg("-L")
        .arg(format!("{port}:127.0.0.1:{port}"))
        .arg("--")
        .arg(&target.destination)
        .arg(format!(
            "sh -c '{SCRIPT}' octant-serve {port} {}",
            target.shell_path()
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// `octant-serve`'s `--json` line for `port`: its data address, valid here
/// too since both ends use the same port. Only an address under the tunnel
/// and its token: the host says it, and a local path or another site would
/// have Octant read what is not on the host.
fn address(line: &str, port: u16, token: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(line).ok()?;
    let url = json["target_url"].as_str()?;
    let served = format!("http://127.0.0.1:{port}/t/{token}/fs/");
    let bare = url.strip_prefix("icechunk+").unwrap_or(url);
    (bare.starts_with(&served) && !bare.contains("/../")).then(|| url.to_owned())
}

/// What `octant-serve` (remote) or `ssh` (local) say when the port is taken.
fn port_taken(said: &str) -> bool {
    said.contains("cannot listen") || said.contains("Address already in use")
}

fn free_port() -> Result<u16, TunnelError> {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| TunnelError::Failed(format!("no free local port: {e}")))
}

/// The lines of both streams, as they come. The readers keep draining after
/// nobody listens, so `ssh` never blocks on a full pipe.
fn lines_of(
    out: Option<impl Read + Send + 'static>,
    err: Option<impl Read + Send + 'static>,
) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    fn drain(stream: impl Read + Send + 'static, tx: mpsc::Sender<String>) {
        std::thread::spawn(move || {
            for line in BufReader::new(stream).lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
    }
    if let Some(out) = out {
        drain(out, tx.clone());
    }
    if let Some(err) = err {
        drain(err, tx);
    }
    rx
}
