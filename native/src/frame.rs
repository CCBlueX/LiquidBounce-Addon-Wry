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

pub struct Pixels {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub bgra: bool,
}

/// Only the newest frame waits for the game.
#[derive(Default)]
pub struct PixelSlot {
    /// The newest frame the game didn't take yet.
    newest: Option<Pixels>,
    /// The frame the game took last, which it may still read.
    front: Option<Pixels>,
    spare: Option<Vec<u8>>,
}

impl PixelSlot {
    pub fn buffer(&mut self) -> Vec<u8> {
        self.spare.take().unwrap_or_default()
    }

    pub fn put(&mut self, pixels: Pixels) {
        if let Some(previous) = self.newest.replace(pixels) {
            self.spare = Some(previous.data);
        }
    }

    pub fn clear(&mut self) {
        if let Some(previous) = self.newest.take() {
            self.spare = Some(previous.data);
        }
    }

    pub fn take(&mut self) -> Option<Frame> {
        let pixels = self.newest.take()?;
        if let Some(previous) = self.front.replace(pixels) {
            self.spare.get_or_insert(previous.data);
        }
        let front = self.front.as_ref()?;
        Some(Frame::Pixels {
            data: front.data.as_ptr(),
            len: front.data.len(),
            width: front.width,
            height: front.height,
            stride: front.stride,
            bgra: front.bgra,
            flipped: false,
        })
    }
}
