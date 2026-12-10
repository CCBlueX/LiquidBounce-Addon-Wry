/// A frame of a browser, valid until the next frame of the same browser is taken.
pub enum Frame {
    /// Pixels in memory, 4 bytes each.
    Pixels { data: *const u8, len: usize, width: u32, height: u32, stride: u32, bgra: bool, flipped: bool },
    /// A Linux dmabuf; `id` stays the same for every frame in the same buffer.
    DmaBuf { id: u64, fds: Vec<i32>, offsets: Vec<u32>, strides: Vec<u32>, fourcc: u32, modifier: u64, width: u32, height: u32 },
    /// A shared D3D11 texture (B8G8R8A8), by its NT handle.
    SharedTexture { handle: i64, width: u32, height: u32 },
    /// An IOSurface (BGRA), by its `IOSurfaceRef`.
    IoSurface { surface: i64, width: u32, height: u32, flipped: bool },
}
