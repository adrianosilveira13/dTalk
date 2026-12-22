//! An input stays in its original composer until the local writer accepts
//! it. Group sends wait for the delivery log to commit the message.
use super::{model::*, *};
use crossbeam_channel::{Receiver, TryRecvError};
use peer_rooms::ChatTarget;

pub(in crate::ui) struct Receipt(Receiver<Result<()>>);

impl Receipt {
    pub(super) fn accepted(&self, ctx: &Context) -> Option<bool> {
        match self.0.try_recv() {
            Ok(result) => Some(result.is_ok()),
            Err(TryRecvError::Disconnected) => Some(false),
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(25));
                None
            }
        }
    }
}

pub(super) struct Sending {
    pub slot: DraftKey,
    edit: Option<u64>,
    reply: Option<Reference>,
    original: String,
    receipt: Receipt,
}

impl App {
    pub(super) fn destination(&self, t: Thread) -> Option<ChatTarget> {
        if !self.can_send_to(t) {
            return None;
        }
        match t {
            Thread::Room(id) => Some(ChatTarget::Channel(id)),
            Thread::Direct(id) => self.chat_device(id).map(ChatTarget::Direct),
            Thread::Group(id) => self.group(id).cloned().map(ChatTarget::Group),
        }
    }
    pub(super) fn submit_text(
        &mut self,
        t: Thread,
        edit: Option<u64>,
        text: String,
    ) -> Option<Receipt> {
        let accepted = self
            .destination(t)
            .and_then(|to| self.mesh.as_ref()?.submit_text(to, edit, text).ok());
        if accepted.is_none() {
            self.failed_text();
        }
        accepted.map(Receipt)
    }
    pub(super) fn sending_offline(&mut self, t: Thread) {
        self.notify(if matches!(t, Thread::Group(_)) {
            tr("Grupo privado indisponível.")
        } else {
            tr("Aguarde a pessoa se conectar para enviar.")
        });
    }
    pub(super) fn failed_text(&mut self) {
        self.notify(tr(
            "Não foi possível enviar. Confira a conexão e tente de novo.",
        ));
    }
    pub(super) fn send_draft(
        &mut self,
        ctx: &Context,
        slot: DraftKey,
        edit: Option<u64>,
        text: String,
    ) {
        if self.chat_ui.sending.is_some() {
            return;
        }
        let Some(receipt) = self.submit_text(slot.thread, edit, text) else {
            return;
        };
        self.chat_ui.sending = Some(Sending {
            slot,
            edit,
            reply: self.chat_ui.replies.get(&slot).copied(),
            original: self.drafts.get(&slot).cloned().unwrap_or_default(),
            receipt,
        });
        self.poll_sent_text(ctx);
    }
    pub(in crate::ui) fn poll_sent_text(&mut self, ctx: &Context) {
        let Some(done) = self
            .chat_ui
            .sending
            .as_ref()
            .and_then(|s| s.receipt.accepted(ctx))
        else {
            return;
        };
        let Some(Sending {
            slot,
            edit,
            reply,
            original,
            ..
        }) = self.chat_ui.sending.take()
        else {
            return;
        };
        if !done {
            self.failed_text();
            return;
        }
        let current = self.draft_key() == slot;
        if edit.is_some() {
            if current && edit == self.editing && self.drafts.get(&slot) == Some(&original) {
                self.cancel_edit();
            }
            return;
        }
        if !self.retire_draft(slot, &original, reply) {
            return;
        }
        if current {
            if slot.topic.is_none() && self.chat_ui.docked.is_none() {
                self.end_search();
            }
            self.scroll_to_latest();
            self.chat_ui.suggestion = 0;
            self.chat_ui.dismissed = false;
            self.chat_ui.focus = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_full_queue_or_a_closed_writer_is_not_success() {
        let ctx = Context::default();
        let (ack, rx) = crossbeam_channel::bounded(1);
        let pending = Receipt(rx);
        assert!(pending.accepted(&ctx).is_none());
        ack.send(Err(anyhow::anyhow!("full"))).unwrap();
        assert_eq!(pending.accepted(&ctx), Some(false));
        ack.send(Ok(())).unwrap();
        assert_eq!(pending.accepted(&ctx), Some(true));
        drop(ack);
        assert_eq!(pending.accepted(&ctx), Some(false));
    }
}
