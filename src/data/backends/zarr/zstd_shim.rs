//! Pure-Rust WebAssembly symbols shim for zstd C API to satisfy `icechunk-format` linking
//! when compiling on toolchains without a C compiler for `wasm32-unknown-unknown`.

/// A decoder holding the zstd dictionary `dict` (`ZSTD_DCtx_loadDictionary`): Icechunk 2
/// manifests compress their virtual chunks' locations against one. `Ok(None)` for an empty
/// `dict`, which as in zstd means none (`zstd::Decoder` loads one with every stream: async-tiff's
/// zstd decoder); an error when `dict` is not a zstd dictionary.
// shortcut: trained (magic-numbered) dictionaries only, as Icechunk writes, and frames
// naming their dictionary's id (zstd's default); raw-content dictionaries or id-less
// frames would need ruzstd support (`force_dict`). Only `ZSTD_decompressDCtx` decodes
// with it, not the streaming `ZSTD_decompressStream`, which no dictionary user calls.
#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn dictionary_decoder(
    dict: &[u8],
) -> Result<Option<ruzstd::decoding::FrameDecoder>, String> {
    if dict.is_empty() {
        return Ok(None);
    }
    let dict = ruzstd::decoding::Dictionary::decode_dict(dict).map_err(|e| e.to_string())?;
    let mut frames = ruzstd::decoding::FrameDecoder::new();
    frames.add_dict(dict).map_err(|e| e.to_string())?;
    Ok(Some(frames))
}

#[cfg(any(target_arch = "wasm32", test))]
mod stream_core {
    use std::io::{self, Read};

    use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};

    pub(super) const ZSTD_ERR: usize = (-(1isize)) as usize;

    /// Incremental Zstd stream decoder backed by `ruzstd::FrameDecoder`.
    /// Buffers incoming bytes and only feeds `FrameDecoder` once a complete
    /// frame header or block is available, so arbitrary chunk boundaries work.
    pub(super) struct StreamState {
        decoder: FrameDecoder,
        frame_started: bool,
        has_checksum: bool,
        input: Vec<u8>,
    }

    impl Default for StreamState {
        fn default() -> Self {
            Self {
                decoder: FrameDecoder::new(),
                frame_started: false,
                has_checksum: false,
                input: Vec::new(),
            }
        }
    }

    impl StreamState {
        #[cfg(target_arch = "wasm32")]
        pub(super) fn reset(&mut self) {
            self.decoder = FrameDecoder::new();
            self.frame_started = false;
            self.has_checksum = false;
            self.input.clear();
        }

        /// Feeds `src` and writes decoded bytes into `dst`.
        /// Returns `Ok((written, frame_done))` or `Err(())` on corrupt input.
        pub(super) fn step(&mut self, src: &[u8], dst: &mut [u8]) -> Result<(usize, bool), ()> {
            if !src.is_empty() {
                self.input.extend_from_slice(src);
            }

            if !self.frame_started {
                if !frame_header_ready(&self.input) {
                    return Ok((0, false));
                }
                let mut slice: &[u8] = &self.input;
                self.decoder.reset(&mut slice).map_err(|_| ())?;
                let consumed = self.input.len() - slice.len();
                self.has_checksum = self.input.get(4).is_some_and(|&fhd| (fhd & 0x04) != 0);
                self.input.drain(..consumed);
                self.frame_started = true;
            }

            if self.decoder.can_collect() == 0 && !self.decoder.is_finished() {
                while !self.decoder.is_finished()
                    && next_block_ready(&self.input, self.has_checksum)
                {
                    let mut slice: &[u8] = &self.input;
                    self.decoder
                        .decode_blocks(&mut slice, BlockDecodingStrategy::UptoBlocks(1))
                        .map_err(|_| ())?;
                    let consumed = self.input.len() - slice.len();
                    self.input.drain(..consumed);
                    if self.decoder.can_collect() > 0 {
                        break;
                    }
                }
            }

            let written = if dst.is_empty() || self.decoder.can_collect() == 0 {
                0
            } else {
                self.decoder.read(dst).map_err(|_| ())?
            };

            let done = self.decoder.is_finished() && self.decoder.can_collect() == 0;
            if done {
                self.frame_started = false;
                self.has_checksum = false;
            }
            Ok((written, done))
        }
    }

    /// Returns true when `buf` holds a complete Zstd frame header (RFC 8878 §3.1.1.1).
    fn frame_header_ready(buf: &[u8]) -> bool {
        if buf.len() < 5 {
            return false;
        }
        // Not a standard Zstd frame magic: let FrameDecoder report the error immediately.
        if buf[..4] != [0x28, 0xB5, 0x2F, 0xFD] {
            return true;
        }
        let fhd = buf[4];
        let single_segment = (fhd & 0x20) != 0;
        let dict_id_flag = fhd & 0x03;
        let fcs_flag = (fhd >> 6) & 0x03;
        let window_bytes: usize = if single_segment { 0 } else { 1 };
        let dict_bytes: usize = match dict_id_flag {
            0 => 0,
            1 => 1,
            2 => 2,
            _ => 4,
        };
        let fcs_bytes: usize = match (fcs_flag, single_segment) {
            (0, false) => 0,
            (0, true) => 1,
            (1, _) => 2,
            (2, _) => 4,
            _ => 8,
        };
        buf.len() >= 5 + window_bytes + dict_bytes + fcs_bytes
    }

    /// Returns true when `buf` holds the complete next Zstd block (RFC 8878 §3.1.1.2).
    fn next_block_ready(buf: &[u8], has_checksum: bool) -> bool {
        let Some(hdr_bytes) = buf.get(..3) else {
            return false;
        };
        let hdr = u32::from(hdr_bytes[0])
            | (u32::from(hdr_bytes[1]) << 8)
            | (u32::from(hdr_bytes[2]) << 16);
        let last_block = (hdr & 1) != 0;
        let block_type = (hdr >> 1) & 3;
        let block_size = (hdr >> 3) as usize;
        let payload_len = match block_type {
            0 | 2 => block_size,
            1 => 1,
            _ => return true, // Reserved block type: let FrameDecoder return an error.
        };
        let checksum_len = if last_block && has_checksum { 4 } else { 0 };
        buf.len()
            >= 3usize
                .saturating_add(payload_len)
                .saturating_add(checksum_len)
    }

    /// Decompresses `src` into `dst`, returning `ZSTD_ERR` if the decoded output
    /// exceeds `dst.len()` rather than silently truncating.
    pub(super) fn decompress_exact(src: &[u8], dst: &mut [u8]) -> usize {
        let mut cursor = io::Cursor::new(src);
        let mut decoder = match ruzstd::decoding::StreamingDecoder::new(&mut cursor) {
            Ok(d) => d,
            Err(_) => return ZSTD_ERR,
        };
        let mut total = 0;
        while total < dst.len() {
            match decoder.read(&mut dst[total..]) {
                Ok(0) => return total,
                Ok(n) => total += n,
                Err(_) => return ZSTD_ERR,
            }
        }
        let mut extra = [0u8; 1];
        match decoder.read(&mut extra) {
            Ok(0) => total,
            Ok(_) | Err(_) => ZSTD_ERR,
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod shim {
    use super::stream_core::{StreamState, ZSTD_ERR, decompress_exact};

    pub struct ZstdDCtx {
        stream: StreamState,
        /// The dictionary `ZSTD_DCtx_loadDictionary` loaded, for `ZSTD_decompressDCtx`.
        dict: Option<ruzstd::decoding::FrameDecoder>,
    }

    #[repr(C)]
    pub struct ZstdInBuffer {
        pub src: *const core::ffi::c_void,
        pub size: usize,
        pub pos: usize,
    }

    #[repr(C)]
    pub struct ZstdOutBuffer {
        pub dst: *mut core::ffi::c_void,
        pub size: usize,
        pub pos: usize,
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ZSTD_isError(result: usize) -> core::ffi::c_uint {
        if result > (-(128isize)) as usize {
            1
        } else {
            0
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ZSTD_getErrorName(_result: usize) -> *const core::ffi::c_char {
        c"Zstd error".as_ptr()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ZSTD_createDCtx() -> *mut ZstdDCtx {
        Box::into_raw(Box::new(ZstdDCtx {
            stream: StreamState::default(),
            dict: None,
        }))
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_freeDCtx(dctx: *mut ZstdDCtx) -> usize {
        if !dctx.is_null() {
            // SAFETY: Caller passes a pointer returned by `ZSTD_createDCtx` that has not been freed.
            unsafe {
                drop(Box::from_raw(dctx));
            }
        }
        0
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ZSTD_createDStream() -> *mut ZstdDCtx {
        ZSTD_createDCtx()
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_freeDStream(zds: *mut ZstdDCtx) -> usize {
        // SAFETY: Same contract as `ZSTD_freeDCtx`.
        unsafe { ZSTD_freeDCtx(zds) }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_initDStream(zds: *mut ZstdDCtx) -> usize {
        if !zds.is_null() {
            // SAFETY: `zds` is a valid, uniquely-accessed `ZstdDCtx` allocated by `ZSTD_createDCtx`.
            let ctx = unsafe { &mut *zds };
            ctx.stream.reset();
        }
        0
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_DCtx_reset(zds: *mut ZstdDCtx, _reset: u32) -> usize {
        // SAFETY: Same contract as `ZSTD_initDStream`.
        unsafe { ZSTD_initDStream(zds) }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ZSTD_DStreamInSize() -> usize {
        131072
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn ZSTD_DStreamOutSize() -> usize {
        131072
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_DCtx_loadDictionary(
        dctx: *mut ZstdDCtx,
        dict: *const core::ffi::c_void,
        dict_size: usize,
    ) -> usize {
        if dctx.is_null() || (dict.is_null() && dict_size > 0) {
            return ZSTD_ERR;
        }
        // SAFETY: `dctx` is non-null and points to a live `ZstdDCtx`.
        let ctx = unsafe { &mut *dctx };
        let raw: &[u8] = match dict_size {
            0 => &[],
            // SAFETY: Caller guarantees `dict` is valid for `dict_size` readable bytes.
            n => unsafe { core::slice::from_raw_parts(dict as *const u8, n) },
        };
        match super::dictionary_decoder(raw) {
            Ok(frames) => {
                ctx.dict = frames;
                0
            }
            Err(_) => {
                ctx.dict = None;
                ZSTD_ERR
            }
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_decompressStream(
        zds: *mut ZstdDCtx,
        output: *mut ZstdOutBuffer,
        input: *mut ZstdInBuffer,
    ) -> usize {
        if zds.is_null() || output.is_null() || input.is_null() {
            return ZSTD_ERR;
        }

        // SAFETY: Caller passes a valid, uniquely-accessed `ZstdDCtx` pointer.
        let ctx = unsafe { &mut *zds };
        // SAFETY: Caller passes a valid, non-aliasing `ZstdOutBuffer` pointer.
        let out_buf = unsafe { &mut *output };
        // SAFETY: Caller passes a valid, non-aliasing `ZstdInBuffer` pointer.
        let in_buf = unsafe { &mut *input };

        let src_bytes: &[u8] = if in_buf.pos < in_buf.size && !in_buf.src.is_null() {
            let start = in_buf.pos;
            let chunk_len = in_buf.size - start;
            in_buf.pos = in_buf.size;
            // SAFETY: Caller guarantees `in_buf.src` is valid for `in_buf.size` readable bytes.
            unsafe { core::slice::from_raw_parts((in_buf.src as *const u8).add(start), chunk_len) }
        } else {
            &[]
        };

        let dst_slice: &mut [u8] = if out_buf.pos < out_buf.size && !out_buf.dst.is_null() {
            let avail_out = out_buf.size - out_buf.pos;
            // SAFETY: Caller guarantees `out_buf.dst` is valid for `out_buf.size` writable bytes.
            unsafe {
                core::slice::from_raw_parts_mut(
                    (out_buf.dst as *mut u8).add(out_buf.pos),
                    avail_out,
                )
            }
        } else {
            &mut []
        };

        match ctx.stream.step(src_bytes, dst_slice) {
            Ok((written, done)) => {
                out_buf.pos += written;
                if done { 0 } else { 1 }
            }
            Err(()) => ZSTD_ERR,
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn ZSTD_decompressDCtx(
        dctx: *mut ZstdDCtx,
        dst: *mut core::ffi::c_void,
        dst_capacity: usize,
        src: *const core::ffi::c_void,
        src_size: usize,
    ) -> usize {
        if src.is_null() || dst.is_null() {
            return ZSTD_ERR;
        }
        // SAFETY: Caller guarantees `src` is valid for `src_size` readable bytes.
        let src_slice = unsafe { core::slice::from_raw_parts(src as *const u8, src_size) };
        // SAFETY: Caller guarantees `dst` is valid for `dst_capacity` writable non-overlapping bytes.
        let dst_slice = unsafe { core::slice::from_raw_parts_mut(dst as *mut u8, dst_capacity) };
        if !dctx.is_null()
            // SAFETY: `dctx` is non-null and points to a live `ZstdDCtx`.
            && let Some(frames) = unsafe { &mut *dctx }.dict.as_mut()
        {
            return frames.decode_all(src_slice, dst_slice).unwrap_or(ZSTD_ERR);
        }
        decompress_exact(src_slice, dst_slice)
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::stream_core::{StreamState, ZSTD_ERR, decompress_exact};

    #[test]
    fn decompress_exact_rejects_truncation() {
        let payload = b"hello octant zstd payload repeated!".repeat(10);
        let compressed = zstd::bulk::compress(&payload, 3).expect("compress");

        let mut exact = vec![0u8; payload.len()];
        assert_eq!(decompress_exact(&compressed, &mut exact), payload.len());
        assert_eq!(exact, payload);

        let mut too_small = vec![0u8; payload.len() - 1];
        assert_eq!(decompress_exact(&compressed, &mut too_small), ZSTD_ERR);
    }

    #[test]
    fn stream_state_decodes_across_arbitrary_input_and_output_chunks() {
        let payload = (0u32..4000)
            .flat_map(|i| i.to_le_bytes())
            .collect::<Vec<u8>>();
        let compressed = zstd::bulk::compress(&payload, 3).expect("compress");
        assert!(compressed.len() > 64);

        let mut state = StreamState::default();
        let mut chunks = compressed.chunks(32);
        let mut out = Vec::new();
        let mut buf = [0u8; 256];
        loop {
            let src = chunks.next().unwrap_or(&[]);
            let (n, done) = state.step(src, &mut buf).expect("stream step");
            out.extend_from_slice(&buf[..n]);
            if done {
                break;
            }
        }
        assert_eq!(out, payload);
    }
}
