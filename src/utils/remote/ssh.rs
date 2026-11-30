//! `ssh://[user@]host[:port]/path` targets: a dataset on a host reached with
//! the system `ssh` (its `~/.ssh/config`, agent and `ProxyJump`), served there
//! by `octant-serve` (`tools/octant-serve`) through a tunnel.
//!
//! Both parts end up in commands: the destination as an `ssh` argument, the
//! path in the remote shell's command line. An address may come from
//! untrusted text, so a user or host `ssh` would read as an option is refused,
//! and the path is quoted for the shell ([`SshTarget::shell_path`]).

use super::url::strip_scheme;
use percent_encoding::percent_decode_str;

/// A dataset on a host reached over SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    /// `[user@]host` as `ssh` takes it (an IPv6 address without brackets).
    pub destination: String,
    /// The SSH port, when the address names one (else `ssh`'s own choice).
    pub port: Option<u16>,
    /// The path on the host, decoded: absolute, or `~` / `~/...` (the home
    /// folder there).
    pub path: String,
}

impl SshTarget {
    /// Parses `ssh://[user@]host[:port]/path`; `/~/path` is relative to the
    /// home folder. The error says what is wrong.
    pub fn parse(url: &str) -> Result<Self, String> {
        let rest = strip_scheme(url.trim(), "ssh://").ok_or("not an ssh:// address")?;
        let (authority, path) = rest.split_once('/').ok_or("no path on the host")?;
        let (user, host_port) = match authority.rsplit_once('@') {
            Some((user, host_port)) => (Some(user), host_port),
            None => (None, authority),
        };
        let (host, port) = split_port(host_port)?;
        for part in user.into_iter().chain([host]) {
            // `-oProxyCommand=...` as a host would run a command locally.
            let unsafe_char = |c: char| c.is_whitespace() || c.is_control();
            if part.is_empty() || part.starts_with('-') || part.chars().any(unsafe_char) {
                return Err(format!("not a valid user or host: {part:?}"));
            }
        }
        let path = percent_decode_str(path)
            .decode_utf8()
            .map_err(|_| "the path is not UTF-8".to_owned())?;
        if path.is_empty() {
            return Err("no path on the host".into());
        }
        if path.chars().any(char::is_control) {
            return Err("control characters in the path".into());
        }
        let path = if path == "~" || path.starts_with("~/") {
            path.into_owned()
        } else {
            format!("/{path}")
        };
        let destination = match user {
            Some(user) => format!("{user}@{host}"),
            None => host.to_owned(),
        };
        Ok(SshTarget {
            destination,
            port,
            path,
        })
    }

    /// The path as one word for the remote shell (sh or csh): single-quoted,
    /// with a leading `~/` left outside the quotes so the shell expands it.
    pub fn shell_path(&self) -> String {
        match self.path.strip_prefix("~/") {
            Some(rest) => format!("~/{}", quote(rest)),
            None if self.path == "~" => "~".to_owned(),
            None => quote(&self.path),
        }
    }
}

/// `host[:port]` or `[ipv6][:port]`.
fn split_port(host_port: &str) -> Result<(&str, Option<u16>), String> {
    let (host, port) = match host_port.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest.split_once(']').ok_or("unclosed [ in the host")?;
            match after {
                "" => (host, None),
                _ => (host, Some(after.strip_prefix(':').ok_or("text after ]")?)),
            }
        }
        None => match host_port.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (host_port, None),
        },
    };
    let port = match port {
        None => None,
        Some(text) => match text.parse::<u16>() {
            Ok(n) if n > 0 => Some(n),
            _ => return Err(format!("not a port: {text:?}")),
        },
    };
    Ok((host, port))
}

/// `text` in single quotes, its own single quotes written `'\''`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::SshTarget;

    fn parse(url: &str) -> SshTarget {
        SshTarget::parse(url).unwrap_or_else(|e| panic!("{url}: {e}"))
    }

    #[test]
    fn users_hosts_ports_and_paths() {
        let t = parse("ssh://me@hpc.example.org:2222/scratch/sim/run.nc");
        assert_eq!(
            (t.destination.as_str(), t.port, t.path.as_str()),
            ("me@hpc.example.org", Some(2222), "/scratch/sim/run.nc")
        );
        let t = parse("SSH://hpc/~/data/run.zarr");
        assert_eq!((t.destination.as_str(), t.port), ("hpc", None));
        assert_eq!(t.path, "~/data/run.zarr");
        assert_eq!(parse("ssh://hpc/~").path, "~");
        let t = parse("ssh://u@[::1]:22/x.nc");
        assert_eq!((t.destination.as_str(), t.port), ("u@::1", Some(22)));
        assert_eq!(parse("ssh://[fe80::1]/x.nc").destination, "fe80::1");
        assert_eq!(parse("ssh://hpc/my%20runs/x.nc").path, "/my runs/x.nc");
    }

    #[test]
    fn mistakes_and_option_injection_are_refused() {
        for bad in [
            "http://hpc/x.nc",
            "ssh://hpc",
            "ssh://hpc/",
            "ssh:///x.nc",
            "ssh://me@/x.nc",
            "ssh://hpc:0/x.nc",
            "ssh://hpc:ssh/x.nc",
            "ssh://[::1/x.nc",
            "ssh://-oProxyCommand=touch%20x/x.nc",
            "ssh://-oProxyCommand=id/x.nc",
            "ssh://-l@hpc/x.nc",
            "ssh://hpc/x%0Arm.nc",
        ] {
            assert!(SshTarget::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn paths_are_quoted_for_the_remote_shell() {
        let word = |url: &str| parse(url).shell_path();
        assert_eq!(word("ssh://h/scratch/run.nc"), "'/scratch/run.nc'");
        assert_eq!(word("ssh://h/a%20b;rm%20-rf%20~/x"), "'/a b;rm -rf ~/x'");
        assert_eq!(word("ssh://h/it's/\\$(id)"), r"'/it'\''s/\$(id)'");
        assert_eq!(word("ssh://h/~/data/x.nc"), "~/'data/x.nc'");
        assert_eq!(word("ssh://h/~"), "~");
    }

    #[test]
    fn every_format_gets_its_reader_over_ssh() {
        use crate::app::StoreKind;
        let kind =
            |path: &str| crate::utils::infer_store_kind_from_target(&format!("ssh://hpc/{path}"));
        for (path, expected) in [
            ("run.nc", StoreKind::LocalNetCdf),
            ("~/run.nc4", StoreKind::LocalNetCdf),
            ("out.h5", StoreKind::LocalNetCdf),
            ("out.hdf5", StoreKind::LocalNetCdf),
            ("vars.mat", StoreKind::LocalNetCdf),
            ("gfs.t00z.pgrb2.0p25.f000", StoreKind::Grib),
            ("era.grib2", StoreKind::Grib),
            ("dem.tif", StoreKind::RemoteGeoTiff),
            ("ortho.cog", StoreKind::RemoteGeoTiff),
            ("run.zarr", StoreKind::RemoteZarr),
            ("cells.ome.zarr", StoreKind::RemoteZarr),
            ("sim.icechunk", StoreKind::RemoteIcechunk),
        ] {
            assert_eq!(kind(path), Ok(expected), "{path}");
        }
    }
}
