//! Let the desktop authorize global shortcuts. No global keyboard hooks.
use anyhow::{Result, ensure};
use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
use futures_util::StreamExt;
use moxim::media::session::{Action, Session};

pub struct GameKeys {
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl GameKeys {
    pub fn register(session: &Session) -> Result<Self> {
        let dispatch = session.control();
        let (stop, mut stopped) = tokio::sync::oneshot::channel();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        std::thread::Builder::new()
            .name("manga-shortcuts".into())
            .spawn(move || {
                runtime.block_on(async {
                    tokio::select! {
                        _ = &mut stopped => (),
                        result = listen(&dispatch) => {
                            if result.is_err() {
                                dispatch(Action::ShortcutsUnavailable);
                            }
                        }
                    }
                });
            })?;
        Ok(Self { _stop: stop })
    }
}

async fn listen(dispatch: &impl Fn(Action)) -> Result<()> {
    // Each portal worker owns its D-Bus connection. A cached connection
    // would outlive the Tokio runtime driving it after the first request.
    let connection = ashpd::zbus::Connection::session().await?;
    let portal = GlobalShortcuts::with_connection(connection).await?;
    let session = portal.create_session(Default::default()).await?;
    let mut events = portal.receive_activated().await?;
    let keys = [
        NewShortcut::new("mic", moxim::i18n::tr("Alternar microfone"))
            .preferred_trigger("CTRL+SHIFT+F8"),
        NewShortcut::new("audio", moxim::i18n::tr("Alternar som"))
            .preferred_trigger("CTRL+SHIFT+F9"),
        NewShortcut::new("stop", moxim::i18n::tr("Encerrar transmissão"))
            .preferred_trigger("CTRL+SHIFT+F10"),
    ];
    let binding = portal
        .bind_shortcuts(&session, &keys, None, Default::default())
        .await?
        .response()?;
    ensure!(!binding.shortcuts().is_empty(), "Atalhos não autorizados.");
    while let Some(event) = events.next().await {
        match event.shortcut_id() {
            "mic" => dispatch(Action::ToggleMic),
            "audio" => dispatch(Action::ToggleSound),
            "stop" => dispatch(Action::StopOwnStream),
            _ => (),
        }
    }
    let _ = session.close().await;
    Ok(())
}
