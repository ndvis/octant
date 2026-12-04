# Export (`src/export/`)

Reference for this skill, moved from `AGENTS.md` (which keeps the rules most tasks need); update it with the code it describes.

- **Export Engine (`src/export/`)**:
  - Submodules: `color_profile.rs` (optional Display P3 + configurable gamma metadata, off by default so exports match on-screen sRGB: ICC v2 profile for PNG/SVG/JPEG/WebP, `/CalRGB` for PDF), `raster.rs` (PNG, JPEG, WebP via `ImageEncoder::set_icc_profile`), `vector.rs` (SVG, PDF), `clipboard.rs` (native file manager reveal & clipboard), `download.rs` (web only: `save_exported_file` hands the file to the browser as a download, since the web has no filesystem).
