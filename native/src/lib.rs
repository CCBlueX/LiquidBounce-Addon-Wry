//! Wry's webview as a browser for LiquidBounce, called from `net.ccbluex.liquidbounce.wry.natives.WryNative`.

pub mod engine;
pub mod event;
pub mod frame;
pub mod input;
mod java;
pub mod page;
mod platform;
#[cfg(test)]
mod tests;

pub use platform::Engine;
