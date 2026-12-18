//! A voice change across servers is ordered after the old worker has stopped
//! capture. Browsing servers and reading text never issue a voice command.
use super::*;

#[derive(Default)]
pub(super) struct Calls {
    transfer: Option<(KeyId, KeyId, Uid)>,
    pub(super) keys: Option<(KeyId, platform::GameKeys)>,
}

impl Desktop {
    pub(super) fn call(&self) -> Option<KeyId> {
        self.open
            .iter()
            .find(|(_, page)| page.voice != 0 || page.joining)
            .map(|(&key, _)| key)
    }

    pub(super) fn join_voice(&mut self, room: Uid) {
        let Some(to) = self.active else {
            return;
        };
        if self.calls.transfer.is_some() || self.open.values().any(|p| p.joining) {
            self.current_mut().notify("Aguarde a mudança de chamada.");
            return;
        }
        if let Some(from) = self.call()
            && from != to
        {
            let name = self.open[&from]
                .guild()
                .map(|g| g.name.as_str())
                .unwrap_or("outro servidor");
            let message = format!(
                "Você vai sair da chamada em {name} e encerrar qualquer transmissão. O microfone começará desligado."
            );
            self.current_mut().dialog = Some(Dialog::Confirm(dialogs::Confirm::Transfer {
                from,
                room,
                message,
            }));
            return;
        }
        let page = self.current_mut();
        if !page.connected || !page.channel(room).is_some_and(|c| c.kind == Kind::Voice) {
            page.notify("Este canal de voz está indisponível.");
            return;
        }
        if page.voice == 0 {
            page.joining = true;
        }
        page.send(Client::Join { room });
        // A zero timestamp produces a zero reply after the ordered command,
        // including when the channel was removed during the click.
        if page.joining {
            page.send(Client::Ping { time: 0 });
        }
    }

    pub(super) fn transfer(&mut self, from: KeyId, room: Uid) {
        let Some(to) = self.active else {
            return;
        };
        if self.call() == Some(from) && from != to {
            self.calls.transfer = Some((from, to, room));
            self.open[&from].send(Client::LeaveVoice);
        } else {
            self.join_voice(room);
        }
    }

    pub(super) fn poll_calls(&mut self, ctx: &Context) {
        if let Some((from, to, room)) = self.calls.transfer {
            if self.active != Some(to) || self.closing.contains_key(&to) {
                self.calls.transfer = None;
            } else if self.call() != Some(from) {
                self.calls.transfer = None;
                self.join_voice(room);
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }
        let want = self
            .call()
            .filter(|id| self.home.prefs.game_keys && !self.home.qa && self.open[id].voice != 0);
        if want == self.calls.keys.as_ref().map(|(id, _)| *id) {
            return;
        }
        self.calls.keys = None;
        if let Some(id) = want
            && let Some(session) = &self.open[&id].session
        {
            match platform::GameKeys::register(session) {
                Ok(keys) => self.calls.keys = Some((id, keys)),
                Err(e) => {
                    self.current_mut().notify(e.to_string());
                    self.preferences(
                        false,
                        self.home.prefs.talk,
                        self.home.prefs.forward_percent,
                        self.home.prefs.download_photos,
                    );
                }
            }
        }
    }

    pub(super) fn show_call(&mut self, ctx: &Context) {
        if let Some(id) = self.call()
            && !self.closing.contains_key(&id)
        {
            self.focus(ctx, Some(id));
            let page = self.current_mut();
            if page.voice != 0 && page.connected {
                page.close_inbox();
                page.send(Client::Join { room: page.voice });
            }
        }
    }

    pub(super) fn call_shortcuts(&mut self, ctx: &Context) {
        if self.current().dialog.is_some() {
            return;
        }
        let hit = |key| ctx.input_mut(|i| i.consume_key(Modifiers::CTRL | Modifiers::SHIFT, key));
        let Some(id) = self.call() else {
            if hit(Key::M) || hit(Key::D) || hit(Key::S) || hit(Key::H) {
                self.current_mut()
                    .notify("Entre em um canal de voz para iniciar uma chamada.");
            }
            return;
        };
        if hit(Key::M) {
            self.open[&id].toggle_mic();
        }
        if hit(Key::D) {
            self.open[&id].toggle_deaf();
        }
        if hit(Key::S) {
            if !self.open[&id].on_air() {
                self.show_call(ctx);
            }
            if let Some(page) = self.open.get_mut(&id) {
                page.stream_action();
            }
        }
        if hit(Key::H) {
            self.hang_up(ctx, id);
        }
    }

    pub(super) fn hang_up(&mut self, ctx: &Context, id: KeyId) {
        if self.open[&id].on_air() {
            self.show_call(ctx);
        }
        if let Some(page) = self.open.get_mut(&id) {
            page.disconnect();
        }
    }
}
