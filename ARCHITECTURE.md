# Octant architecture

Octant is a viewer for N-dimensional datasets (Zarr, Icechunk, OME-Zarr, GeoTIFF, NetCDF, HDF5,
MATLAB v7.3, GRIB2), local or in cloud object storage. It is written in Rust (2024 edition) with
[`egui`](https://github.com/emilk/egui) for the interface and [`wgpu`](https://wgpu.rs/) for
rendering, and runs as a desktop app and in the browser (WebAssembly).

This file is the map. Each subsystem's types, files and rules are described in its skill reference
under [`.agents/skills/`](.agents/skills/), and the coding rules in [AGENTS.md](AGENTS.md).

## Two rules behind the design

- **Read only what is on screen.** A plotted layer asks for one window; the reader fetches only the
  chunks, shard pieces, TIFF tiles or GRIB messages that window touches, from the pyramid level that
  fits the canvas.
- **Draw on the GPU.** Values are uploaded once per change; shaders apply colormaps, lighting,
  channel blending and transparency.

## Data flow

```text
 Inputs: panels · canvas gestures · keyboard · typed or spoken commands · share links
   │  AppAction (app/actions): the UI, voice and links call the same app methods
   ▼
 Staged selection ──── Plot ────▶ LayerStack: base + up to 4 overlays
 (app/state)                      (app/layers)
                                    │  one window per layer, playback steps ahead
                                    │  (app/block_loading)
                                    ▼
 BlockCache + prefetcher (data/blocks) ── miss ──▶ fetch runtime ──▶ BlockStore ──▶ source
   ▲                                               desktop: Tokio     data/backends   local, S3, GCS,
   │                                               browser: workers                   Azure, HTTP
   └────────────── decoded OctantBlock (values in Arc<[f32]>) ◀─────────────────────────┘
                                    │
                                    ▼
 Arrival: orient (block_orientation), calibrate, slice, composite ──▶ LayerData
 (app/block_loading, data/slicing)                                    MatrixData · VolumeData · lines
                                    │
                                    ▼
 Pipeline (app/pipeline): rebuild what changed: uniforms, GPU channel bake, thinned mesh grid
                                    │
                                    ▼
 Renderers (plots/): heatmap · line · surface · sphere · volume · point cloud, plus labels,
 coastlines, colormap atlas, order-independent transparency, frame cache
                                    │
                                    ▼
 Canvas (app/canvas, ui/): camera, axes, colorbars, hover readout, slicer gizmo ──▶ export
   │
   └─ view at rest ──▶ multiscale (data/multiscale, app/detail): a finer tile over the view
```

Metadata arrives first (`BlockStore::inspect`) and fills the panels; coordinates load in the
background (`data/blocks/coord_loader.rs`), and code falls back to indices until they arrive.
Browsing or staging another variable never changes the plot: only Plot copies the staged selection
into the `LayerStack`, and only plotted layers request data.

## Subsystems

| Area | Where | What | Reference |
|---|---|---|---|
| Sources and readers | `crates/octant-data/src/dataset/`, `crates/octant-data/src/backends/` | `Format`, `SourceFactory`, one `BlockStore` per format; single-file formats share `backends/range/` for byte I/O, and NetCDF, HDF5, MATLAB and GRIB share `ArrayFileReader` (`backends/array_file/reader.rs`) | [data.md](.agents/skills/octant-data-engine/data.md) |
| Blocks and caching | `crates/octant-data/src/blocks/`, `crates/octant-data/src/worker/` | `BlockCache` (LRU), prefetcher, coordinate loader, memory budget; browser data workers and their job protocol | [data.md](.agents/skills/octant-data-engine/data.md) |
| Metadata and coordinates | `crates/octant-data/src/metadata/`, `crates/octant-data/src/coordinates/`, `crates/octant-data/src/crs/`, `crates/octant-data/src/calibration/` | variables and dimensions, grids and topologies (DGGS, HEALPix), CRS discovery, scale/offset and fill values | [data.md](.agents/skills/octant-data-engine/data.md) |
| OME-Zarr and pyramids | `crates/octant-data/src/ome/`, `crates/octant-data/src/multiscale/`, `src/app/detail/`, `src/app/volume_lod/` | OME images, labels, plates; OME, GeoZarr and GeoTIFF level stacks; detail tiles and bricked multiresolution volumes | [data.md](.agents/skills/octant-data-engine/data.md), [volume_lod.md](.agents/skills/octant-rendering-wgpu/volume_lod.md) |
| Slicing | `crates/octant-data/src/slicing/`, `crates/octant-data/src/block_orientation.rs` | 1D/2D/3D extraction, RGB, CMYK and multichannel composites, stored-order indexing | [data.md](.agents/skills/octant-data-engine/data.md) |
| Gallery | `src/gallery/` | built-in public datasets | [gallery.md](.agents/skills/octant-data-engine/gallery.md) |
| App state and actions | `src/app/state/`, `src/app/actions/`, `src/app/share/` | staged selection, navigation, playback, plot configs, slicer; `AppAction` dispatch; share links | [app.md](.agents/skills/octant-ui-egui/app.md) |
| Layers and loading | `src/app/layers/`, `src/app/block_loading/` | `LayerStack`, alignment, styles; requests, arrival, projection, playback buffer, volume ring | [app.md](.agents/skills/octant-ui-egui/app.md) |
| Canvas, controllers and reprojection | `src/app/canvas/`, `src/app/controllers/`, `src/app/pipeline/`, `src/app/reprojection/` | viewport, gestures, `PlotController` per plot type, paint dispatch, map projections and coastlines | [app.md](.agents/skills/octant-ui-egui/app.md) |
| Renderers | `src/plots/` | one renderer per plot type, WGSL shaders, camera, channel bake, OIT, frame cache, buffer limits | [plots.md](.agents/skills/octant-rendering-wgpu/plots.md) |
| Colormaps | `src/utils/colormap/` | catalog, registry, shared GPU atlas, opacity curves | [colormaps.md](.agents/skills/octant-rendering-wgpu/colormaps.md) |
| Export | `src/export/` | PNG, JPEG, WebP, SVG, PDF, clipboard, browser download | [export.md](.agents/skills/octant-rendering-wgpu/export.md) |
| Interface | `src/ui/` | panels, toolbars, hover, colorbars, keyboard, toasts, icons, hero | [ui.md](.agents/skills/octant-ui-egui/ui.md) |
| Languages | `crates/octant-i18n/src/` | 15 languages, templates, bundled CJK font subsets | [i18n.md](.agents/skills/octant-ui-egui/i18n.md) |
| Voice | `src/voice/` | capture, Whisper speech to text (desktop and web worker), feeding `AppAction` | [app.md](.agents/skills/octant-ui-egui/app.md) |
| Build and release | `Cargo.toml`, `.github/` | release profile, wasm size budgets, installers, licenses | [build.md](.agents/skills/rust-workflows/build.md) |

## Desktop and browser

| Stage | Desktop | Browser |
|---|---|---|
| Fetch and decode | shared Tokio runtime (`crates/octant-data/src/utils/executor.rs`) and prefetch threads | data workers run the whole loader (`crates/octant-data/src/worker/`); the page gets decoded blocks |
| NetCDF and HDF5 | netCDF-C for local files, `hdf5-pure` for remote NetCDF-4 | `hdf5-pure` in the worker |
| GRIB2 | pure Rust reader, JPEG2000 fields included | same reader, JPEG2000 fields off |
| Local files | paths on disk | picked or dropped files and folders, served as `local://` (`backends/local/`) |
| GPU | Vulkan, Metal or Direct3D 12 | WebGPU, with a WebGL2 fallback |

## Adding a format

1. Write the reader in `crates/octant-data/src/backends/<format>/` and implement `BlockStore`
   ([store.rs](crates/octant-data/src/blocks/store.rs)): `backend_name`, `variables`, `inspect`,
   `variable_coordinates` (when coordinates load after the dataset opens) and `fetch_block`. A
   file format with NetCDF-like variables can instead implement `ArrayFileReader` and reuse
   `backends/array_file/`, as GRIB does.
2. Store values in `Arc<[f32]>` and index blocks in stored order through
   `crates/octant-data/src/block_orientation.rs`.
3. Add one `Format` variant ([format.rs](crates/octant-data/src/format.rs)), no catch-all (local or remote comes
   from the address, `is_remote_uri`), and match it in `crates/octant-data/src/dataset/factory.rs`,
   `crates/octant-data/src/utils/path.rs` (`infer_format`), `src/ui/dataset/manager.rs` (`source_icon`),
   `src/ui/dataset/format_pick.rs` (`FORMAT_OPTIONS`) and `crates/octant-data/src/backends/web.rs`.
4. Check it in the browser: the store must build for `wasm32` and open inside a data worker.

## Adding a plot type

1. Add a `PlotType` variant ([plots/mod.rs](src/plots/mod.rs)) and its `PlotKey` name in every
   language file.
2. Write the renderer in `src/plots/` and its shader in `src/plots/shaders/`. Read the camera from
   `plots/camera.rs`; uniform structs are `#[repr(C)]` `Pod` and get a check in
   `uniform_layout_tests.rs`.
3. Implement `PlotController` ([traits.rs](src/app/controllers/traits.rs)), or reuse the planar or
   orbit controller, and add its arm to `controller_for` (`app/controllers/mod.rs`).
4. Give it a slot in `LayerRenderers` (`app/layers/renderers.rs`), a paint arm in
   `app/pipeline/paint_layer.rs` and a data projection in `app/block_loading/projection.rs`.
5. Follow the compiler: `PlotType` matches are exhaustive, so the hover, settings, plot type
   picker, slicer, share links and actions show what is left.

## Not built yet

Ideas the structure leaves room for, with no code yet: curvilinear grids drawn at their true
position (`CoordinateGrid::Curvilinear2D` exists but nothing builds it), derived variables (such as
wind speed from `u` and `v`), and particle trajectories drawn by GPU vertex pulling.
