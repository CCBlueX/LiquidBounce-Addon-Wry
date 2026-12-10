# Repository Guidelines

## Project Overview

LiquidBounce Wry is a GPL-3.0 add-on for [LiquidBounce](https://github.com/CCBlueX/LiquidBounce) (Fabric, Minecraft 26.3).
It offers the web view of the system as a browser backend, through [Wry](https://github.com/tauri-apps/wry): WebView2 on
Windows, WKWebView on macOS, WebKitGTK on Linux. The add-on is Kotlin (`src/main`), the web views run in a Rust library
(`native/`) that it calls over JNI, through a Java binding in a jar of its own. The client's rules in its
[AGENTS.md](https://github.com/CCBlueX/LiquidBounce/blob/main/AGENTS.md) hold here too; this file only adds what differs.

## Architecture & Data Flow

```mermaid
flowchart LR
    LB["LiquidBounce BrowserBackendManager"] -->|"update() every frame"| BE["WryBrowserBackend"]
    BE --> BR["WryBrowser"]
    BR -->|"WryNative (JNI, render thread)"| JV["java.rs"]
    JV --> EN["engine::Engine of the system"]
    EN -->|"its own thread"| WV["wry::WebView per browser"]
    WV -->|"newest frame"| FR["Frame"]
    FR -->|"takeFrame"| BR
    EN -->|"event queue"| JV
    JV -->|"pollEvents"| BE
```

- Every JNI call comes from the game's render thread. The engine hands each call to the thread its web views live on:
  the GTK thread on Linux, a WebView2 thread on Windows, and on macOS the main thread, which is the render thread.
- Each system implements `engine::Engine` and `engine::Browser` in `platform/<system>/`. What Wry offers
  (`load_url`, `reload`, `zoom`, history) is written once as provided methods of `Browser`; a platform only adds how
  frames leave the web view and how input reaches it, which Wry has no API for.
- Linux: every browser is a GTK window on a Wayland compositor inside the game process (`platform/linux/compositor.rs`).
  GTK cannot start twice in a process and its thread never ends.
- Windows: Wry builds the WebView2 on a composition controller. That needs the fork pinned in `native/Cargo.toml`
  (`with_composition_visual_target`); a Wry update means rebasing that one commit.
- Frames stay on the GPU while the game renders with OpenGL (dmabuf, shared D3D11 texture, IOSurface) and are imported
  by `frame/*Importer.kt`. Otherwise they are pixels in memory, also when the `GpuFrames` setting is off
  (`frame/GpuFrames.kt`: Auto leaves out GPUs it is known to fail on, F12 outside a world switches it) or with
  `LB_BROWSER_DISABLE_ACCELERATION=true`. A failed import switches to pixels (`useMemoryFrames`); the Linux engine
  cannot switch while it runs, there the setting applies from the next start.
- `WryNative.java` and `java.rs` are one contract: the same package and names, `EVENT_*` and `FRAME_*` equal to
  `EventKind` and the frame kinds, and the frame layout, which only `Frame.take` reads.
- `native/` is also the Gradle project of the binding. Its jar holds `WryNative`, `WryEvent` and the libraries, is
  nested in the add-on's jar and marked `ModLoader-Resident`: it stays when ModLoader unloads the add-on, so it is
  Java and references nothing but the JDK. `release()` closes the browsers and leaves the engine running, the next
  `start()` takes it up (`WryNative.isStarted`); only `stop()` ends it, when the game exits.

## Key Directories

| Path | What |
|---|---|
| `src/main/kotlin/.../wry/backend`, `browser` | `WryBrowserBackend`, `WryBrowser`: the client's `BrowserBackend` and `Browser` |
| `src/main/kotlin/.../wry/frame` | Typed frames and the importers that bring GPU buffers into textures of the game |
| `native/java`, `native/resources` | `WryNative`, the JNI binding that loads the library from its jar, as a mod of its own |
| `native/src/engine`, `event`, `frame.rs`, `input`, `page` | What all systems share: traits and errors, the event queue and logger, frame types, keys, the script every page gets |
| `native/src/platform/<system>` | The engine of one system |
| `native/src/java.rs` | The JNI exports |
| `native/src/tests`, `native/src/bin/selftest.rs` | Unit tests mirroring the module path, and the engine driven without the game |
| `src/gametest` | The client game test, which also takes the README screenshots |

## Development Commands

```bash
./gradlew build                  # Kotlin, detekt, ABI check; builds native/ with cargo unless -Pnatives=<dir> is given
./gradlew updateKotlinAbi        # after a deliberate change of the public API, commit api/

cd native
cargo clippy --all-targets -- -D warnings
cargo test --lib
cargo run --bin selftest -- out          # frames through memory; add `gpu` for GPU frames on Windows and macOS

# in game, headless on Linux
SDL_VIDEO_FORCE_EGL=1 xvfb-run -a -s "-screen 0 1920x1080x24" ./gradlew runClientGameTest

# game and page FPS in a world, logged as LiquidBounce/Benchmark; the backend is wry, cef or none
./gradlew runClientGameTest -Pbenchmark=wry
```

- `-PgraphicsBackend=vulkan` starts the game on Vulkan, for the game test and the benchmark alike.

- Linux needs `libwebkit2gtk-4.1-dev` and `libxkbcommon-dev` to build, and `libwebkit2gtk-4.1-0` to run.
- `cargo clippy --target x86_64-pc-windows-msvc` type-checks the Windows engine from Linux. CI builds, lints and
  self-tests on Linux, Windows and macOS and runs the game test on all three.
- The selftest is the contract of the engines: a change there is a change of behaviour.

## Code Conventions

- Stay inside the ask and write the least code that fully solves it. Search before adding a helper.
- No comments in new code, in Rust, Kotlin, the page script and workflows alike. A comment the change moves or edits
  stays.
- Names are the concept, not the feature glued onto a role word; the package or module already names the feature. The
  client's own kinds keep their name (`WryBrowserBackend`, `WryBrowser`). No `resolve` in names.
- Kotlin: explicit API mode, everything but `WryAddon` is `internal`. detekt runs with the client's config and fails
  the build; fix the code instead of suppressing.
- Rust: imports at the top and called by their name (`use log::warn;` then `warn!`), a module path only where names
  clash (`engine::Result`, `impl engine::Browser for Browser`). `foo/mod.rs`, never `foo.rs` next to `foo/`. Errors
  are variants of `engine::Error`, never strings. Platform code sits behind `#[cfg(target_os = ...)]` in `platform/`,
  shared modules compile everywhere.
- A value of the game or of a library comes from there, not from a constant of our own.
- A new dependency needs a reason. Crates only one system uses go under its `[target.'cfg(...)'.dependencies]`.
- Game tests and CI jobs get a timeout; anything that starts a JVM gets a heap limit.

## Commits, Pull Requests and Issues

As in LiquidBounce: `type(scope): subject`, lowercase, 2 to 6 words, no body unless the subject leaves the reader
guessing. Scopes here are `native`, a system (`linux`, `windows`, `macos`), `ci` or none. One concern per pull request,
never a fix or a feature inside a refactor. A pull request in which an agent wrote code ends with
`Agent: <tool> (<model>)`. No `Co-Authored-By` for an AI tool, and code and docs never mention AI.
