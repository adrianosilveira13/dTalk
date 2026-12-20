//! Local capture choices. Windows enumerates concrete handles. On Linux and macOS the
//! compositor can expose names, but only a portal grant authorizes capture.
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::list;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Window { handle: u64, pid: u32 },
    Monitor { handle: u64 },
    Demo,
}

#[derive(Clone, Debug)]
pub struct Source {
    pub target: Target,
    pub label: String,
    pub width: i32,
    pub height: i32,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Target {
    pub fn selectable(self) -> bool {
        self.available()
    }
    pub fn available(self) -> bool {
        // A zero handle is a request for portal selection, never a native ID.
        matches!(
            self,
            Self::Demo | Self::Monitor { handle: 0 } | Self::Window { handle: 0, pid: 0 }
        )
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn list() -> Vec<Source> {
    vec![
        Source {
            target: Target::Window { handle: 0, pid: 0 },
            label: "Janela do aplicativo".into(),
            width: 0,
            height: 0,
        },
        Source {
            target: Target::Monitor { handle: 0 },
            label: "Tela inteira".into(),
            width: 0,
            height: 0,
        },
    ]
}

#[cfg(target_os = "linux")]
mod portal;
#[cfg(target_os = "linux")]
pub use portal::{Grant, Selection};
#[cfg(target_os = "linux")]
mod titles;
#[cfg(target_os = "linux")]
pub use titles::window_titles;

#[cfg(target_os = "macos")]
pub(crate) mod screen;
#[cfg(target_os = "macos")]
pub use screen::{Grant, Selection};
