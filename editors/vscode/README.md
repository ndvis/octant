# Octant for VS Code

Open scientific datasets in [Octant](https://ndvis.github.io/octant-docs)
without leaving the editor, on your own machine or on a remote host over
Remote-SSH. Octant renders on your local GPU; the extension serves the file's
bytes from wherever the workspace lives.

- **Files**: click a `.nc`, `.nc4`, `.cdf`, `.grib2`, `.grb2` or `.cog` file
  to open it in Octant. For `.h5`, `.hdf5`, `.mat` and `.tif` files, choose
  **Open With... > Octant**.
- **Zarr and OME-Zarr folders**: right-click the folder and choose
  **Open in Octant** (also on any supported file).
- **Open in External Browser** (editor title bar) opens the same view in your
  browser, forwarding the port when you are on a remote host.

Nothing is installed on the remote host besides the extension itself, which
runs a small read-only HTTP server on `127.0.0.1` behind a random token.

## Development

```sh
npm install
npm run build:web   # Octant's web build into dist-web/ (needs trunk and the wasm toolchain)
npm test            # type check + server tests
```

Press F5 in this folder to run the extension in a development window;
"Developer: Open Webview Developer Tools" shows Octant's console.
`npm run package` makes the `.vsix`.
