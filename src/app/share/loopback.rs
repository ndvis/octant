//! Addresses on this machine: the VS Code extension's server (local, or a
//! remote one forwarded to the laptop), a local dev server, later
//! `octant-serve`. A link to one opens nowhere else, so their stores get no
//! share link, and a page served from one links to the deployed web app.

use crate::utils::remote::strip_scheme;
use std::net::{Ipv4Addr, Ipv6Addr};

/// Whether `url` (an `http(s)://` address, `icechunk+` before it or not) is
/// on this machine: `localhost`, `127.x.x.x` or `[::1]`.
pub(super) fn on_this_machine(url: &str) -> bool {
    let url = strip_scheme(url, "icechunk+").unwrap_or(url);
    let Some(rest) = strip_scheme(url, "http://").or_else(|| strip_scheme(url, "https://")) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    if let Some(v6) = host.strip_prefix('[') {
        let v6 = v6.split(']').next().unwrap_or_default();
        return v6.parse::<Ipv6Addr>().is_ok_and(|ip| ip.is_loopback());
    }
    let host = host.split(':').next().unwrap_or_default();
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
}
