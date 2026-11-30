# octant-serve

Look at datasets on a remote host (an HPC login node, a Slurm job) in Octant
on your own machine, without X11, VNC or a remote GPU. `octant-serve` serves a
file or folder read-only over HTTP by byte range; Octant fetches only the
chunks it shows and renders them locally.

## Use

One command from your machine forwards the port and starts the server:

```sh
ssh -t -L 8765:127.0.0.1:8765 hpc octant-serve --port 8765 --idle-timeout 2h /scratch/me/run.zarr
```

`-t` matters: without a terminal, closing `ssh` (Ctrl-C) leaves the server
running on the host, holding the port. `--idle-timeout` stops it anyway if
the connection drops.

It prints a link to open in your browser (Octant's web app, reading the data
through the forwarded port) and the address to paste into desktop Octant's
Dataset panel:

```
Then open in your browser:

  https://ndvis.github.io/octant/?src=http://127.0.0.1:8765/t/<token>/fs/run.zarr

or paste into desktop Octant's Dataset panel:

  http://127.0.0.1:8765/t/<token>/fs/run.zarr
```

That link loads the web app from `https://ndvis.github.io`: Firefox and
Chrome open it (each asks once to allow access to local network devices);
Safari blocks an `https` page from reading a local `http` address.

### Every browser, no prompt: `--web-dir`

With a copy of Octant's web build on the host, `octant-serve` serves the app
too, and the link becomes `http://127.0.0.1:8765/t/<token>/app/?src=...`: the
page and the data come from one address, so every browser opens it, Safari
included, with no prompt.

```sh
# on your machine, in an Octant checkout (Trunk and the wasm32 target)
trunk build --release --public-url ./ --dist octant-web
scp -r octant-web hpc:~/

ssh -t -C -L 8765:127.0.0.1:8765 hpc \
  octant-serve --port 8765 --idle-timeout 2h --web-dir ~/octant-web /scratch/me/run.zarr
```

The build must use `--public-url ./` (the Pages build's fixed `/octant/`
paths break under `/t/<token>/app/`) and be the plain one, not the VS Code
extension's Brotli-only `dist-web`; `octant-serve` says so otherwise. About
30 MB, downloaded once per run (`-C` compresses it through the tunnel).

Started on the host itself instead (`octant-serve /scratch/me/run.zarr`), it
picks a free port and prints the `ssh -L` command to run on your machine
first. Keep the same port number on both ends: the link names it. VS Code
users can skip all of this: the Octant extension forwards the port itself
over Remote-SSH.

- Listens on `127.0.0.1` only (`--bind` to change), on any free port
  (`--port`), and serves everything under a random token, so other users of
  a shared host cannot read your files.
- A file serves its folder (sidecars such as GRIB `.idx` files stay
  reachable); a folder serves itself. Paths leading out of it, `..` or
  symlinks, are refused (`--follow-symlinks` allows symlinks).
- A folder's URL with `?octant=list` answers its entries, which Octant's web
  build walks to open unconsolidated Zarr (desktop Octant: not yet; it needs
  consolidated metadata).
- `--idle-timeout 30m` exits after 30 minutes without requests; `--json` prints
  one line `{port, token, base_url, target_url, web_url}` for scripts and
  launchers.
- `--token-stdin` takes the token from the first input line instead of making
  one (Octant's `ssh://` does, to keep its address across reconnects). If the
  port is still held by its own earlier server (the host has not noticed the
  old connection drop), it stands in for that one until it stops.
- `--web-dir DIR` serves Octant's web build from `DIR` at `/t/<token>/app/`
  (above).

## Install on an HPC system

No root needed; it is one self-contained program.

- With Rust on the host (or in your home directory, `curl
  https://sh.rustup.rs | sh`):

  ```sh
  cargo install --git https://github.com/ndvis/octant octant-serve
  ```

  This puts `octant-serve` in `~/.cargo/bin`.
- Without Rust on the host: build a static Linux binary on your machine
  (macOS or Linux; Rust's own linker, nothing else to install) and copy it
  over (`uname -m` on the host says `x86_64` or `aarch64`):

  ```sh
  rustup target add x86_64-unknown-linux-musl
  CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
    cargo build --release --target x86_64-unknown-linux-musl
  scp target/x86_64-unknown-linux-musl/release/octant-serve hpc:~/bin/
  ```

Ready-made static Linux binaries (`x86_64`, `aarch64`) attached to Octant's
releases are planned.

Tests: `cargo test` in this folder (its own crate, none of Octant's
dependencies).
