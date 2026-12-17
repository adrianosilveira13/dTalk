//! Windows sends only the three registered shortcuts. The application
//! does not inspect keyboard state or inject code into the game.
use super::*;
use fluxo::media::session::{Action, Session};
use std::{ptr::null_mut, thread};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub struct GameKeys {
    id: u32,
    thread: Option<thread::JoinHandle<()>>,
}

const KEYS: [(i32, VIRTUAL_KEY); 3] = [(1, VK_F8), (2, VK_F9), (3, VK_F10)];

impl GameKeys {
    pub fn register(session: &Session) -> Result<Self> {
        let dispatch = session.control();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let task = thread::Builder::new()
            .name("fluxo-atalhos".into())
            .spawn(move || {
                // SAFETY: the message queue and registrations belong to this thread.
                // No handles to other windows are used.
                unsafe {
                    let mut msg = MSG::default();
                    PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
                    let modifiers = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
                    for (id, key) in KEYS {
                        if RegisterHotKey(null_mut(), id, modifiers, key as u32) == 0 {
                            for done in 1..id {
                                UnregisterHotKey(null_mut(), done);
                            }
                            let _ = tx.send(Err(anyhow::anyhow!(
                                "Ctrl+Shift+F{} está em uso. Os atalhos globais foram desativados.",
                                id + 7
                            )));
                            return;
                        }
                    }
                    if tx.send(Ok(GetCurrentThreadId())).is_ok() {
                        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                            if msg.message == WM_HOTKEY {
                                match msg.wParam {
                                    1 => dispatch(Action::ToggleMic),
                                    2 => dispatch(Action::ToggleSound),
                                    3 => dispatch(Action::StopOwnStream),
                                    _ => {}
                                }
                            }
                        }
                    }
                    for (id, _) in KEYS {
                        UnregisterHotKey(null_mut(), id);
                    }
                }
            })?;
        let id = rx.recv()??;
        Ok(Self {
            id,
            thread: Some(task),
        })
    }
}
impl Drop for GameKeys {
    fn drop(&mut self) {
        // SAFETY: the queue exists before we receive its identifier.
        if unsafe { PostThreadMessageW(self.id, WM_QUIT, 0, 0) } != 0
            && let Some(t) = self.thread.take()
        {
            let _ = t.join();
        }
    }
}
