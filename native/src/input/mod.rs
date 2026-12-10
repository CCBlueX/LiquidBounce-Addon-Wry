pub mod keys;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub enum Pointer {
    Move,
    Button(MouseButton, bool),
    /// Scroll steps, positive is up.
    Scroll(f64),
}

/// A key as SDL reports it to Minecraft.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub pressed: bool,
    pub keycode: i32,
    pub scancode: i32,
    pub modifiers: i32,
}

pub const MOD_SHIFT: i32 = 0x0003;
pub const MOD_CTRL: i32 = 0x00c0;
pub const MOD_ALT: i32 = 0x0300;
pub const MOD_GUI: i32 = 0x0c00;

impl Key {
    /// The character the key stands for, when it types one on its own. Such keys only reach the page as text,
    /// since SDL reports the text separately and the page would get it twice.
    pub fn typed_character(&self) -> Option<char> {
        if self.modifiers & (MOD_CTRL | MOD_ALT | MOD_GUI) != 0 || self.keycode & (1 << 30) != 0 {
            return None;
        }
        char::from_u32(self.keycode as u32).filter(|c| !c.is_control())
    }
}
