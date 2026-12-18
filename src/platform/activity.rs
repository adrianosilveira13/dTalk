//! Session-wide inactivity. The foreground application and input contents
//! are neither inspected nor recorded.
use windows_sys::Win32::{
    System::SystemInformation::GetTickCount,
    UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
};

const IDLE_MS: u32 = 5 * 60 * 1000;

fn idle(now: u32, last: u32) -> bool {
    // Both timestamps wrap after roughly 49.7 days. Windows can also
    // report a slightly newer timestamp for injected or queued input.
    let elapsed = now.wrapping_sub(last);
    (IDLE_MS..=i32::MAX as u32).contains(&elapsed)
}

pub fn away() -> Option<bool> {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: Windows fills a correctly sized, writable LASTINPUTINFO.
    unsafe { (GetLastInputInfo(&mut info) != 0).then(|| idle(GetTickCount(), info.dwTime)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_activity_survives_wrap_and_resumes_immediately() {
        assert!(!idle(IDLE_MS - 1, 0));
        assert!(idle(IDLE_MS, 0));
        assert!(idle(20, 20u32.wrapping_sub(IDLE_MS)));
        assert!(!idle(20, u32::MAX));
        assert!(!idle(20, 21));
        assert!(!idle(IDLE_MS + 1, IDLE_MS + 1));
        assert!(away().is_some());
    }
}

#[cfg(test)]
mod integration {
    use super::*;
    use anyhow::{Result, ensure};
    use peer_rooms::{
        Availability, Channel, Command, Device, Ephemeral, Invitation, Notice, Policy,
        model::{Kind, Profile},
        upload::Control,
    };
    use std::{
        sync::atomic::{AtomicU32, Ordering},
        time::{Duration, Instant},
    };

    static ELAPSED: AtomicU32 = AtomicU32::new(0);
    fn probe() -> Option<bool> {
        Some(idle(ELAPSED.load(Ordering::SeqCst), 0))
    }
    fn wait(mut test: impl FnMut() -> bool) -> Result<()> {
        let start = Instant::now();
        while !test() {
            ensure!(
                start.elapsed() < Duration::from_secs(10),
                "No presence update"
            );
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(())
    }

    #[test]
    fn idle_timer_reaches_another_windows_client_without_any_render_loop() -> Result<()> {
        use Availability::*;
        let profile = |name: &str| Profile {
            name: name.into(),
            avatar: 0,
        };
        let observer = Device::create(
            "Idle".into(),
            0,
            Policy::Isolated,
            vec![Channel::new("Voice", Kind::Voice, 0)],
            profile("Observer"),
        )?
        .start(Ephemeral)?;
        wait(|| observer.control.view().ready)?;
        observer.control.request(Command::Invite {
            scope: 0,
            single: true,
            lifetime_secs: 60,
        })?;
        let Notice::Invitation(code) = observer
            .control
            .notices
            .recv_timeout(Duration::from_secs(4))?
        else {
            anyhow::bail!("No loopback invitation")
        };
        ELAPSED.store(IDLE_MS - 1, Ordering::SeqCst);
        let background = Device::join(Invitation::parse(&code)?, profile("Background"))?
            .start_desktop(Ephemeral, &Control::default(), probe)?;
        let sees = |status| {
            observer
                .control
                .view()
                .roster
                .iter()
                .any(|p| p.profile.name == "Background" && p.status == status)
        };
        wait(|| sees(Online))?;
        ELAPSED.store(IDLE_MS, Ordering::SeqCst);
        wait(|| sees(Away))?;
        ELAPSED.store(0, Ordering::SeqCst);
        wait(|| sees(Online))?;
        background.control.shutdown();
        wait(|| sees(Offline))?;
        observer.control.shutdown();
        Ok(())
    }
}
