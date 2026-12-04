use octant_serve::args::{self, Args, USAGE};
use octant_serve::{Mount, WEB_APP, adopt, handle, read_token, web_link, web_root};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;
use tiny_http::Server;

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.iter().any(|a| a == "-h" || a == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match args::parse(raw.into_iter()) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("octant-serve: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("octant-serve: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), String> {
    let token = match args.token_stdin {
        true => read_token(std::io::stdin().lock())?,
        false => token()?,
    };
    let (mut mount, inside) = Mount::of(&args.path, token, args.follow_symlinks)
        .map_err(|e| format!("cannot serve {}: {e}", args.path.display()))?;
    mount.web = args.web_dir.as_deref().map(web_root).transpose()?;
    let server = match Server::http((args.bind.as_str(), args.port)) {
        Ok(server) => server,
        // This token's own earlier server (a reconnect): stand in for it.
        Err(_) if args.token_stdin && args.port != 0 && earlier_server(args, &mount) => {
            announce(args, &mount, &base(args, args.port), &inside, args.port);
            let _ = std::io::Write::flush(&mut std::io::stdout());
            return adopt::stand_in(&args.bind, args.port, &listing(&mount));
        }
        Err(e) => return Err(format!("cannot listen on {}:{}: {e}", args.bind, args.port)),
    };
    let port = server.server_addr().to_ip().map_or(args.port, |a| a.port());
    announce(args, &mount, &base(args, port), &inside, port);
    // Programs read the address from a pipe (`--json`): send it now.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    serve(&server, Arc::new(mount), args)
}

/// `http://<bind>:<port>`, an IPv6 address in brackets.
fn base(args: &Args, port: u16) -> String {
    match args.bind.contains(':') {
        true => format!("http://[{}]:{port}", args.bind),
        false => format!("http://{}:{port}", args.bind),
    }
}

/// The served folder's listing: only a server with this token and folder
/// answers it.
fn listing(mount: &Mount) -> String {
    format!("{}?octant=list", mount.prefix())
}

fn earlier_server(args: &Args, mount: &Mount) -> bool {
    adopt::answers(&args.bind, args.port, &listing(mount))
}

/// Where to open the data, for people or (`--json`) for programs.
fn announce(args: &Args, mount: &Mount, base: &str, inside: &str, port: u16) {
    let target = mount.url(base, inside);
    let web = match mount.web {
        Some(_) => web_link(&format!("{base}/t/{}/app/", mount.token), &target),
        None => web_link(WEB_APP, &target),
    };
    if args.json {
        let line = serde_json::json!({
            "port": port,
            "token": mount.token,
            "base_url": format!("{base}{}", mount.prefix()),
            "target_url": target,
            "web_url": web,
        });
        println!("{line}");
        return;
    }
    println!("Serving {} read-only.\n", args.path.display());
    println!("On your machine, forward the port (skip this if you started octant-serve");
    println!("through `ssh -t -L {port}:127.0.0.1:{port} ...`):\n");
    println!("  ssh -L {port}:127.0.0.1:{port} <this host>\n");
    let which = match mount.web {
        Some(_) => "",
        None => " (Firefox or Chrome; Safari blocks it, see --web-dir)",
    };
    println!("Then open in your browser{which}:\n\n  {web}\n");
    println!("or paste into desktop Octant's Dataset panel:\n\n  {target}");
}

/// Maximum concurrent request worker threads and queued pending requests.
const WORKERS: usize = 32;
const QUEUE_CAPACITY: usize = 128;

/// Answers requests on a bounded worker pool until `--idle-timeout` passes
/// without one.
fn serve(server: &Server, mount: Arc<Mount>, args: &Args) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<tiny_http::Request>(QUEUE_CAPACITY);
    let rx = Arc::new(std::sync::Mutex::new(rx));
    for _ in 0..WORKERS {
        let rx = Arc::clone(&rx);
        let mount = Arc::clone(&mount);
        std::thread::Builder::new()
            .name("octant-serve-worker".into())
            .spawn(move || {
                loop {
                    let req = {
                        let guard = rx.lock().unwrap_or_else(|p| p.into_inner());
                        guard.recv()
                    };
                    match req {
                        Ok(request) => handle(request, &mount),
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| format!("cannot start worker thread: {e}"))?;
    }

    let mut last = Instant::now();
    loop {
        let request = match args.idle_timeout {
            None => server.recv().map(Some),
            Some(limit) => match limit.checked_sub(last.elapsed()) {
                Some(left) if !left.is_zero() => server.recv_timeout(left),
                _ => {
                    eprintln!(
                        "octant-serve: no requests for {}s, exiting",
                        limit.as_secs()
                    );
                    return Ok(());
                }
            },
        }
        .map_err(|e| format!("cannot accept requests: {e}"))?;
        let Some(request) = request else { continue };
        last = Instant::now();
        if let Err(
            std::sync::mpsc::TrySendError::Full(request)
            | std::sync::mpsc::TrySendError::Disconnected(request),
        ) = tx.try_send(request)
        {
            request
                .respond(tiny_http::Response::empty(tiny_http::StatusCode(503)))
                .ok();
        }
    }
}

/// A random 128-bit token, in hex.
fn token() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random token: {e}"))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
