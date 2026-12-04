//! Pure-Rust WebAssembly symbols shim for zstd C API to satisfy `icechunk-format` linking
//! when compiling on toolchains without a C compiler for `wasm32-unknown-unknown`.

#[cfg(any(target_arch = "wasm32", test))]
#[path = "zstd_stream.rs"]
mod stream_core;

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
