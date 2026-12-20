//! Push-to-talk is driven by the media loop, including while the renderer is
//! asleep. Poll only the selected button and never hook or suppress input.
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_F2, VK_F3, VK_F5, VK_F6, VK_F7, VK_F12, VK_XBUTTON1, VK_XBUTTON2,
};

// Avoid typing keys, modifiers and the existing global shortcuts.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TalkKey {
    F2,
    F3,
    F5,
    #[default]
    F6,
    F7,
    F12,
    Mouse4,
    Mouse5,
}

impl TalkKey {
    pub const ALL: [Self; 8] = [
        Self::F2,
        Self::F3,
        Self::F5,
        Self::F6,
        Self::F7,
        Self::F12,
        Self::Mouse4,
        Self::Mouse5,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F12 => "F12",
            Self::Mouse4 => "Mouse 4",
            Self::Mouse5 => "Mouse 5",
        }
    }

    #[cfg(windows)]
    pub(super) fn pressed(self) -> bool {
        let vk = match self {
            Self::F2 => VK_F2,
            Self::F3 => VK_F3,
            Self::F5 => VK_F5,
            Self::F6 => VK_F6,
            Self::F7 => VK_F7,
            Self::F12 => VK_F12,
            Self::Mouse4 => VK_XBUTTON1,
            Self::Mouse5 => VK_XBUTTON2,
        };
        // SAFETY: these are valid VK codes. Only the high bit denotes a
        // current press. Zero (including an inaccessible desktop) closes it.
        unsafe { GetAsyncKeyState(i32::from(vk)) < 0 }
    }
}

// Wayland and macOS use focused window events for push-to-talk. A lost focus event, a
// stopped renderer or a minimized window must close the microphone.
#[cfg(any(target_os = "linux", target_os = "macos"))]
static FOCUSED: parking_lot::Mutex<Option<(TalkKey, std::time::Instant)>> =
    parking_lot::Mutex::new(None);

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl TalkKey {
    pub fn focus(key: Option<Self>) {
        *FOCUSED.lock() = key.map(|key| (key, std::time::Instant::now()));
    }

    pub(super) fn pressed(self) -> bool {
        FOCUSED.lock().is_some_and(|(key, at)| {
            key == self && at.elapsed() < std::time::Duration::from_millis(250)
        })
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
enum State {
    #[default]
    WaitForRelease,
    Ready,
    Speaking,
}

#[derive(Default)]
pub(super) struct Talk {
    pub key: Option<TalkKey>,
    pub paused: bool,
    state: State,
}

impl Talk {
    pub fn configure(&mut self, key: Option<TalkKey>) {
        self.key = key;
        self.paused &= key.is_some();
        self.reset();
    }

    // Joining a channel, switching keys, muting and testing the microphone
    // all require a fresh press. A key held across a transition never opens it.
    pub fn reset(&mut self) {
        self.state = State::WaitForRelease;
    }

    pub fn toggle_pause(&mut self) {
        self.paused = !self.paused;
        self.reset();
    }

    pub fn listening(&self, in_call: bool, deaf: bool) -> bool {
        in_call && !deaf && !self.paused && self.key.is_some()
    }

    // Only edges can start or stop a recorder. Do not retry a failed device
    // every tick while the button is down.
    pub fn poll(&mut self, blocked: bool, down: impl FnOnce(TalkKey) -> bool) -> Option<bool> {
        let key = self.key?;
        let was_speaking = self.state == State::Speaking;
        self.state = if blocked || self.paused {
            State::WaitForRelease
        } else if !down(key) {
            State::Ready
        } else if self.state == State::WaitForRelease {
            State::WaitForRelease
        } else {
            State::Speaking
        };
        let speaking = self.state == State::Speaking;
        (speaking != was_speaking).then_some(speaking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_or_paused_never_reads_a_key() {
        let mut talk = Talk::default();
        assert!(!talk.listening(true, false));
        assert_eq!(talk.poll(false, |_| panic!()), None);
        talk.configure(Some(TalkKey::F6));
        assert!(!talk.listening(false, false));
        assert!(!talk.listening(true, true));
        assert!(talk.listening(true, false));
        talk.toggle_pause();
        assert!(!talk.listening(true, false));
        assert_eq!(talk.poll(false, |_| panic!()), None);
        talk.configure(Some(TalkKey::Mouse4));
        assert!(talk.paused);
        talk.toggle_pause();
        assert_eq!(talk.poll(false, |_| true), None);
        assert_eq!(talk.poll(true, |_| panic!()), None);
        talk.configure(None);
        assert!(!talk.listening(true, false));
    }

    #[test]
    fn release_and_transitions_cannot_reopen_a_held_mic() {
        let mut talk = Talk::default();
        for key in TalkKey::ALL {
            talk.configure(Some(key));
            for _ in 0..2 {
                assert_eq!(talk.poll(false, |_| true), None);
                assert_eq!(talk.poll(false, |_| false), None);
                assert_eq!(talk.poll(false, |k| k == key), Some(true));
                for _ in 0..80 {
                    assert_eq!(talk.poll(false, |_| true), None);
                }
                assert_eq!(talk.poll(false, |_| false), Some(false));
                assert_eq!(talk.poll(false, |_| false), None);
                assert_eq!(talk.poll(false, |_| true), Some(true));
                assert_eq!(talk.poll(true, |_| panic!()), Some(false));
                assert_eq!(talk.poll(false, |_| true), None);
                talk.reset();
            }
        }
    }
}
