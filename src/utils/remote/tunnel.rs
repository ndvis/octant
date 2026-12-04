//! The tunnels open to hosts, one per `ssh://` address: started when a store
//! first opens the address (on a background thread), stopped when its
//! dataset is released or Octant quits. A tunnel that dies (a laptop's
//! sleep, a network change) is reconnected by a watcher under the same port
//! and token, so the address the open datasets read from stays valid.

use super::launch::{self, Tunnel, TunnelError};
use super::ssh::SshTarget;
use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, Once, TryLockError};
use std::time::{Duration, Instant};

/// The app's tunnels, through the system `ssh`.
pub static TUNNELS: LazyLock<Tunnels> = LazyLock::new(|| Tunnels::new("ssh".into()));

/// How often the watcher looks for dead tunnels.
const WATCH: Duration = Duration::from_secs(5);
/// How long after a failed reconnect the watcher tries again.
const RETRY: Duration = Duration::from_secs(30);

/// One `ssh://` address's tunnel, and what keeps its local address.
struct Entry {
    /// Random, kept for the address's life: `octant-serve` gets it again on
    /// every reconnect.
    token: String,
    /// The last tunnel's port, asked for again; `Some` once a tunnel opened,
    /// and only then does the watcher reconnect.
    port: Option<u16>,
    tunnel: Option<Tunnel>,
    /// When the watcher may try again; `None` after a failure that waiting
    /// does not fix (no `ssh`, no or an old `octant-serve`).
    retry_at: Option<Instant>,
}

/// An address's entry, and the address its last tunnel served, readable
/// while the entry is locked to connect.
struct Shared {
    entry: Mutex<Entry>,
    address: Mutex<Option<String>>,
}

type Slot = Arc<Shared>;

/// Tunnels by `ssh://` address.
pub struct Tunnels {
    ssh: PathBuf,
    // One lock per address: connecting to one host (seconds, a login) never
    // holds up another, and two opens of one address share one login.
    open: Mutex<HashMap<String, Slot>>,
    watching: Once,
}

impl Tunnels {
    /// Tunnels made with the program `ssh`.
    pub fn new(ssh: PathBuf) -> Self {
        Tunnels {
            ssh,
            open: Mutex::new(HashMap::new()),
            watching: Once::new(),
        }
    }

    /// The address on this machine serving `url` (`ssh://...`), connecting
    /// when no live tunnel has it. Blocks while connecting: call it off the
    /// UI thread.
    pub fn resolve(&self, url: &str) -> Result<String, TunnelError> {
        let trimmed = url.trim();
        let target = SshTarget::parse(trimmed).map_err(TunnelError::Failed)?;
        let slot = self.slot(trimmed)?;
        let mut entry = lock(&slot.entry);
        if let Some(tunnel) = entry.tunnel.as_mut()
            && tunnel.alive()
        {
            return Ok(tunnel.url.clone());
        }
        let result = self.connect(&target, &slot, &mut entry);
        let never_opened = entry.port.is_none();
        drop(entry);
        if result.is_err() && never_opened {
            let mut open = lock(&self.open);
            // Re-check under `self.open` with non-blocking `try_lock`: another caller may
            // have acquired `slot.entry` and opened a live tunnel after we dropped `entry`.
            let still_unused = slot.entry.try_lock().is_ok_and(|e| e.port.is_none());
            if still_unused && open.get(trimmed).is_some_and(|s| Arc::ptr_eq(s, &slot)) {
                open.remove(trimmed);
            }
        }
        result
    }

    /// Whether a live tunnel serves `url` now, so [`Self::resolve`] returns
    /// at once. Never waits: `false` while one is connecting.
    pub fn live(&self, url: &str) -> bool {
        let Some(slot) = lock(&self.open).get(url.trim()).cloned() else {
            return false;
        };
        let mut entry = match slot.entry.try_lock() {
            Ok(entry) => entry,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return false,
        };
        entry.tunnel.as_mut().is_some_and(Tunnel::alive)
    }

    /// Stops the tunnel for `url`; returns the address it served, if one
    /// had opened. Never waits (the UI thread closes datasets): a tunnel
    /// still connecting stops once that ends, nothing holding it then.
    pub fn release(&self, url: &str) -> Option<String> {
        let slot = lock(&self.open).remove(url.trim())?;
        lock(&slot.address).clone()
    }

    /// Stops every tunnel (Octant quitting).
    pub fn shutdown(&self) {
        let all = std::mem::take(&mut *lock(&self.open));
        drop(all);
    }

    /// Starts the watcher thread, once.
    pub fn watch(&'static self) {
        self.watching.call_once(|| {
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(WATCH);
                    self.reconnect_dead();
                }
            });
        });
    }

    /// Reconnects the tunnels that died while their address is still in use.
    /// Reconnects run concurrently so one unreachable host cannot starve others.
    pub(crate) fn reconnect_dead(&self) {
        let slots: Vec<(String, Slot)> = (lock(&self.open).iter())
            .map(|(url, slot)| (url.clone(), Arc::clone(slot)))
            .collect();
        let dead: Vec<(SshTarget, Slot)> = slots
            .into_iter()
            .filter_map(|(url, slot)| {
                let mut entry = match slot.entry.try_lock() {
                    Ok(entry) => entry,
                    Err(TryLockError::Poisoned(p)) => p.into_inner(),
                    // Connecting right now.
                    Err(TryLockError::WouldBlock) => return None,
                };
                let due = needs_reconnect(&mut entry);
                drop(entry);
                if due {
                    SshTarget::parse(&url).ok().map(|target| (target, slot))
                } else {
                    None
                }
            })
            .collect();
        if dead.is_empty() {
            return;
        }
        std::thread::scope(|scope| {
            for (target, slot) in dead {
                scope.spawn(move || {
                    let mut entry = match slot.entry.try_lock() {
                        Ok(entry) => entry,
                        Err(TryLockError::Poisoned(p)) => p.into_inner(),
                        Err(TryLockError::WouldBlock) => return,
                    };
                    if !needs_reconnect(&mut entry) {
                        return;
                    }
                    match self.connect(&target, &slot, &mut entry) {
                        Ok(_) => log::info!("reconnected to {}", target.destination),
                        Err(e) => log::warn!("reconnecting to {}: {e}", target.destination),
                    }
                });
            }
        });
    }

    /// The entry for `url`, made (with a new token) when there is none.
    fn slot(&self, url: &str) -> Result<Slot, TunnelError> {
        let mut open = lock(&self.open);
        if let Some(slot) = open.get(url) {
            return Ok(Arc::clone(slot));
        }
        let entry = Entry {
            token: new_token()?,
            port: None,
            tunnel: None,
            retry_at: None,
        };
        let slot = Arc::new(Shared {
            entry: Mutex::new(entry),
            address: Mutex::new(None),
        });
        open.insert(url.to_owned(), Arc::clone(&slot));
        Ok(slot)
    }

    fn connect(
        &self,
        target: &SshTarget,
        slot: &Shared,
        entry: &mut Entry,
    ) -> Result<String, TunnelError> {
        // Replaces (and so stops) a dead one.
        entry.tunnel = None;
        let interactive = std::io::stdin().is_terminal();
        match launch::open(&self.ssh, target, interactive, entry.port, &entry.token) {
            Ok(tunnel) => {
                let address = tunnel.url.clone();
                *lock(&slot.address) = Some(address.clone());
                (entry.port, entry.retry_at) = (Some(tunnel.port), None);
                entry.tunnel = Some(tunnel);
                Ok(address)
            }
            Err(e) => {
                let waiting_helps = matches!(e, TunnelError::Failed(_));
                entry.retry_at = waiting_helps.then(|| Instant::now() + RETRY);
                Err(e)
            }
        }
    }
}

/// A random 128-bit token, in hex.
fn new_token() -> Result<String, TunnelError> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| TunnelError::Failed(format!("no random token: {e}")))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

fn needs_reconnect(entry: &mut Entry) -> bool {
    let due = match entry.tunnel.as_mut() {
        Some(tunnel) => !tunnel.alive(),
        None => entry.retry_at.is_some_and(|at| Instant::now() >= at),
    };
    entry.port.is_some() && due
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

#[cfg(all(test, unix))]
#[path = "tunnel_tests.rs"]
mod tests;
