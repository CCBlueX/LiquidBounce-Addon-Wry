use std::io;
use std::path::PathBuf;
use std::result;
use thiserror::Error;

pub type Result<T> = result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("Wry is not started")]
    NotStarted,
    #[error("Wry is already started")]
    AlreadyStarted,
    #[error("{0} did not start")]
    StartTimeout(&'static str),
    #[error("{}: {source}", path.display())]
    Path { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Thread(#[from] io::Error),
    #[error(transparent)]
    Java(#[from] jni::errors::Error),
    #[error("{0}")]
    Panic(String),
    #[error(transparent)]
    WebView(#[from] wry::Error),
    #[cfg(target_os = "linux")]
    #[error("GTK could not open the display {}", .0.display())]
    Display(PathBuf),
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Compositor(Box<dyn std::error::Error + Send + Sync>),
    #[cfg(target_os = "windows")]
    #[error("The WebView2 runtime is not installed, it can be downloaded from \
        https://go.microsoft.com/fwlink/p/?LinkId=2124703")]
    NoRuntime,
    #[cfg(target_os = "windows")]
    #[error("{} ({:#x})", .0.message(), .0.code().0)]
    Windows(#[from] windows::core::Error),
    #[cfg(target_os = "macos")]
    #[error("Wry has to run on the main thread, which the launcher gives the game with -XstartOnFirstThread")]
    NotMainThread,
    #[cfg(target_os = "macos")]
    #[error("The page's window has no view")]
    NoContentView,
    #[cfg(target_os = "macos")]
    #[error("Wry set no navigation delegate")]
    NoNavigationDelegate,
}
