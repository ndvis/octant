//! Command-line arguments.

use std::path::PathBuf;
use std::time::Duration;

pub const USAGE: &str = "\
usage: octant-serve <path> [--port N] [--bind ADDR] [--idle-timeout T] [--json] [--follow-symlinks] [--web-dir DIR] [--token-stdin]

Serves <path> (a file, Zarr or Icechunk folder, or a folder of datasets)
read-only by byte range for Octant, under a random token, and prints its URL.

  --port N            port to listen on (default 0: any free port)
  --bind ADDR         address to listen on (default 127.0.0.1)
  --idle-timeout T    exit after T without requests: 90s, 30m, 2h (default: never)
  --json              print one JSON line {port, token, base_url, target_url, web_url}
  --follow-symlinks   serve symlinks that point outside the served folder
  --web-dir DIR       also serve Octant's web app from DIR (a `trunk build
                      --public-url ./` output), so the printed link needs no
                      https page and works in every browser, Safari too
  --token-stdin       read the token from the first input line (as Octant
                      does over SSH, to keep its address across reconnects)
                      instead of making one; never on the command line, which
                      other users of the host can see";

/// What to serve, and how.
#[derive(Debug, PartialEq)]
pub struct Args {
    pub path: PathBuf,
    pub port: u16,
    pub bind: String,
    pub idle_timeout: Option<Duration>,
    pub json: bool,
    pub follow_symlinks: bool,
    pub web_dir: Option<PathBuf>,
    pub token_stdin: bool,
}

/// The arguments after the program's name; an error names what is wrong.
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut path = None;
    let mut parsed = Args {
        path: PathBuf::new(),
        port: 0,
        bind: "127.0.0.1".into(),
        idle_timeout: None,
        json: false,
        follow_symlinks: false,
        web_dir: None,
        token_stdin: false,
    };
    while let Some(arg) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--port" => {
                parsed.port = value("--port")?
                    .parse()
                    .map_err(|e| format!("--port: {e}"))?
            }
            "--bind" => parsed.bind = value("--bind")?,
            "--idle-timeout" => parsed.idle_timeout = Some(duration(&value("--idle-timeout")?)?),
            "--json" => parsed.json = true,
            "--follow-symlinks" => parsed.follow_symlinks = true,
            "--token-stdin" => parsed.token_stdin = true,
            "--web-dir" => parsed.web_dir = Some(value("--web-dir")?.into()),
            flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
            _ if path.is_some() => return Err(format!("one path only, got another: {arg}")),
            _ => path = Some(PathBuf::from(arg)),
        }
    }
    parsed.path = path.ok_or("no path to serve")?;
    Ok(parsed)
}

/// `90s`, `30m`, `2h`, or plain seconds.
fn duration(text: &str) -> Result<Duration, String> {
    let (number, scale) = match text.char_indices().last() {
        Some((i, 's')) => (&text[..i], 1),
        Some((i, 'm')) => (&text[..i], 60),
        Some((i, 'h')) => (&text[..i], 3600),
        _ => (text, 1),
    };
    let n: u64 = number
        .parse()
        .map_err(|_| format!("--idle-timeout: not a duration: {text}"))?;
    n.checked_mul(scale)
        .map(Duration::from_secs)
        .ok_or(format!("--idle-timeout: too long: {text}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Args, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn defaults_and_flags() {
        let a = args(&["/data/run.nc"]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            (a.port, a.bind.as_str(), a.idle_timeout, a.json),
            (0, "127.0.0.1", None, false)
        );
        let a = args(&[
            "--json",
            "--port",
            "8080",
            "--idle-timeout",
            "30m",
            "x.zarr",
            "--follow-symlinks",
            "--web-dir",
            "dist",
            "--token-stdin",
        ])
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(a.path, PathBuf::from("x.zarr"));
        assert_eq!((a.port, a.json, a.follow_symlinks), (8080, true, true));
        assert_eq!(a.idle_timeout, Some(Duration::from_secs(1800)));
        assert_eq!(a.web_dir, Some(PathBuf::from("dist")));
        assert!(a.token_stdin);
    }

    #[test]
    fn durations() {
        for (text, secs) in [("90s", 90), ("30m", 1800), ("2h", 7200), ("45", 45)] {
            assert_eq!(duration(text), Ok(Duration::from_secs(secs)), "{text}");
        }
        assert!(duration("soon").is_err());
        assert!(duration("m").is_err());
        assert!(duration("99999999999999999h").is_err(), "overflow");
    }

    #[test]
    fn mistakes_are_named() {
        assert!(args(&[]).is_err());
        assert!(args(&["a", "b"]).is_err());
        assert!(args(&["a", "--port"]).is_err());
        assert!(args(&["a", "--port", "http"]).is_err());
        assert!(args(&["a", "--verbose"]).is_err());
    }
}
