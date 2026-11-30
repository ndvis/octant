//! The folder served, its name in URLs, and the paths a request may reach.

use percent_encoding::{AsciiSet, CONTROLS, utf8_percent_encode};
use std::io;
use std::path::{Path, PathBuf};

/// Characters escaped in a URL path segment.
const SEGMENT: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'#')
    .add(b'%')
    .add(b'/')
    .add(b'<')
    .add(b'>')
    .add(b'?')
    .add(b'`')
    .add(b'{')
    .add(b'}');

/// A served folder: requests reach `/t/<token>/fs/<name>/<path inside it>`.
#[derive(Debug)]
pub struct Mount {
    /// The folder, canonical.
    pub root: PathBuf,
    /// Its name in URLs (its own name: Octant tells formats apart by it).
    pub name: String,
    pub token: String,
    /// Whether symlinks leading out of `root` are served.
    pub follow_symlinks: bool,
    /// Octant's web build served at `/t/<token>/app/` (`--web-dir`), canonical.
    pub web: Option<PathBuf>,
}

impl Mount {
    /// What `path` is served as: a folder serves itself, a file its folder
    /// (so sidecars such as GRIB `.idx` files are reachable). Also returns
    /// `path` inside the mount (`""` for the folder itself).
    pub fn of(path: &Path, token: String, follow_symlinks: bool) -> io::Result<(Mount, String)> {
        // A file keeps the name typed (a symlink's, not its target's: Octant
        // tells formats apart by it), in its own folder.
        let (root, inside) = if path.metadata()?.is_dir() {
            (path.canonicalize()?, String::new())
        } else {
            let parent = match path.parent() {
                Some(p) if !p.as_os_str().is_empty() => p,
                _ => Path::new("."),
            };
            (parent.canonicalize()?, file_name(path))
        };
        // Refused later on every request: say so now, not as a 403 in the browser.
        if !follow_symlinks && within(&root, &inside, false) == Err(403) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "it points outside its folder; add --follow-symlinks, or serve the file it points to",
            ));
        }
        let name = match file_name(&root) {
            name if name.is_empty() => "root".to_owned(),
            name => name,
        };
        Ok((
            Mount {
                root,
                name,
                token,
                follow_symlinks,
                web: None,
            },
            inside,
        ))
    }

    /// `/t/<token>/fs/<name>/`.
    pub fn prefix(&self) -> String {
        format!(
            "/t/{}/fs/{}/",
            self.token,
            utf8_percent_encode(&self.name, SEGMENT)
        )
    }

    /// The file or folder at `rel` inside the mount (see [`within`]).
    pub fn resolve(&self, rel: &str) -> Result<PathBuf, u16> {
        within(&self.root, rel, self.follow_symlinks)
    }

    /// The URL of `inside` on `base` (`http://host:port`), with `icechunk+`
    /// before an Icechunk repository's, whose name may not say so.
    pub fn url(&self, base: &str, inside: &str) -> String {
        let segments: Vec<String> = inside
            .split('/')
            .filter(|s| !s.is_empty())
            .map(|s| utf8_percent_encode(s, SEGMENT).to_string())
            .collect();
        let url = format!("{base}{}{}", self.prefix(), segments.join("/"));
        let path = self.root.join(inside);
        if is_icechunk(&path) {
            format!("icechunk+{url}")
        } else {
            url
        }
    }
}

/// The file or folder at `rel` (decoded, `/`-separated) inside `root`
/// (canonical): `Err(403)` for paths leading out of it, `Err(404)` for
/// missing ones (when symlinks are checked).
pub(crate) fn within(root: &Path, rel: &str, follow_symlinks: bool) -> Result<PathBuf, u16> {
    let mut path = root.to_path_buf();
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(403),
            p if p.contains('\\') || Path::new(p).is_absolute() => return Err(403),
            p => path.push(p),
        }
    }
    if follow_symlinks {
        return Ok(path);
    }
    let real = path.canonicalize().map_err(|_| 404u16)?;
    if real.starts_with(root) {
        Ok(real)
    } else {
        Err(403)
    }
}

/// Whether the folder at `path` is an Icechunk repository (the marks Octant
/// checks for local folders, `local/read.rs`).
pub fn is_icechunk(path: &Path) -> bool {
    ["repo", "refs/branch.main/ref.json"]
        .iter()
        .any(|mark| path.join(mark).is_file())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}
