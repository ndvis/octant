//! GPU uniform/storage buffer creation and bounds-checked write helpers.

use wgpu::util::DeviceExt;

use crate::i18n::{NoticesKey, filled, tr};

/// Helper to create a GPU uniform buffer populated with data.
pub fn create_uniform_buffer<T: bytemuck::Pod>(
    device: &wgpu::Device,
    label: &str,
    data: &T,
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::bytes_of(data),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

/// Helper to create a GPU storage buffer populated with slice data.
pub fn create_storage_buffer<T: bytemuck::Pod>(
    device: &wgpu::Device,
    label: &str,
    data: &[T],
) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::cast_slice(data),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

/// Safely writes slice data to a GPU buffer, checking that the byte size fits within the destination buffer capacity.
/// Returns `true` if the write succeeded, or `false` (with a warning log) if it would overrun.
pub fn safe_write_buffer<T: bytemuck::Pod>(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    data: &[T],
    label: &str,
) -> bool {
    let copy_bytes = std::mem::size_of_val(data) as u64;
    if copy_bytes <= buffer.size() {
        queue.write_buffer(buffer, 0, bytemuck::cast_slice(data));
        true
    } else {
        crate::data::notice::report(
            crate::data::notice::Severity::Warning,
            tr(NoticesKey::DataTooLargeForGpuBuffer),
            filled(
                tr(NoticesKey::BufferTooLargeDetail),
                &[&label, &copy_bytes, &buffer.size()],
            ),
        );
        false
    }
}

/// Writes `data` into `buffer` starting at element `offset`, rejecting writes that
/// would overrun the buffer. Returns `true` if the write was queued.
pub fn safe_write_buffer_range<T: bytemuck::Pod>(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    offset: usize,
    data: &[T],
    label: &str,
) -> bool {
    let Some((start, end)) = buffer_range_bytes::<T>(offset, data.len(), buffer.size()) else {
        crate::data::notice::report(
            crate::data::notice::Severity::Warning,
            tr(NoticesKey::DataTooLargeForGpuBuffer),
            filled(
                tr(NoticesKey::BufferRangeTooLargeDetail),
                &[&label, &offset, &data.len(), &buffer.size()],
            ),
        );
        return false;
    };
    if start < end {
        queue.write_buffer(buffer, start, bytemuck::cast_slice(data));
    }
    true
}

/// Byte range `[start, end)` of `len` elements of `T` at element `offset`, or
/// `None` if it overflows or ends past `capacity` bytes.
pub fn buffer_range_bytes<T>(offset: usize, len: usize, capacity: u64) -> Option<(u64, u64)> {
    let size = std::mem::size_of::<T>();
    let start = u64::try_from(offset.checked_mul(size)?).ok()?;
    let bytes = u64::try_from(len.checked_mul(size)?).ok()?;
    let end = start.checked_add(bytes)?;
    (end <= capacity).then_some((start, end))
}
