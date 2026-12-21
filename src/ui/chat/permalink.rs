//! A channel permalink identifies a post in the current server's visible
//! directory. It carries no invitation, address, private peer or message body.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) struct MessageLink {
    source: Option<(u128, Uid)>,
    pub(super) id: u64,
}

fn server_tag(app: &App) -> Option<u128> {
    let server = app.mesh.as_ref()?.view().info.server;
    let tag = Sha256::digest(server.as_bytes());
    Some(u128::from_be_bytes(tag[..16].try_into().ok()?))
}

impl App {
    pub(in crate::ui) fn message_link(&self, room: Thread, id: u64) -> String {
        if let Thread::Room(room) = room
            && let Some(tag) = server_tag(self)
        {
            format!("manga://channel/{tag:032x}/{room:08x}/{id:016x}")
        } else {
            format!("manga://message/{id:016x}")
        }
    }
}

impl MessageLink {
    pub(super) fn parse(s: &str) -> Option<(Self, &str)> {
        let (source, raw) = if let Some(link) = s.strip_prefix("manga://channel/") {
            let (tag, rest) = link.split_once('/')?;
            let (room, raw) = rest.split_once('/')?;
            if tag.len() != 32
                || room.len() != 8
                || !tag
                    .bytes()
                    .chain(room.bytes())
                    .all(|c| c.is_ascii_hexdigit())
            {
                return None;
            }
            let tag = u128::from_str_radix(tag, 16).ok()?;
            let room = Uid::from_str_radix(room, 16).ok().filter(|id| *id != 0)?;
            (Some((tag, room)), raw)
        } else {
            (None, s.strip_prefix("manga://message/")?)
        };
        let id = model::parse_id(raw.get(..16)?)?;
        let tail = &raw[16..];
        if tail.starts_with(|c: char| c.is_alphanumeric() || "/=?%#".contains(c)) {
            return None;
        }
        Some((Self { source, id }, tail))
    }

    pub(super) fn destination(&self, app: &App) -> Option<Thread> {
        if let Some((server, room)) = self.source {
            if server_tag(app)? != server {
                return None;
            }
            app.channel(room)?;
            Some(Thread::Room(room))
        } else {
            app.thread_messages()
                .iter()
                .any(|m| m.id == self.id)
                .then(|| app.thread())
        }
    }

    pub(super) fn follow(&self, app: &mut App) {
        if let Some(t) = self.destination(app) {
            if t == app.thread() {
                app.jump_to(self.id);
            } else {
                app.browse_chat(t, Some(self.id));
            }
        } else {
            app.notify(tr("Mensagem indisponível nesta conversa ou servidor."));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_have_unambiguous_local_or_channel_scope() {
        let public = "manga://channel/00112233445566778899aabbccddeeff/0000002a/00000000000000cd";
        let private = "manga://message/00000000000000cd";
        assert_eq!(
            MessageLink::parse(&format!("{public}. Outra")).unwrap(),
            (
                MessageLink {
                    source: Some((0x00112233445566778899aabbccddeeff, 42)),
                    id: 205
                },
                ". Outra"
            )
        );
        assert_eq!(
            MessageLink::parse(private).unwrap(),
            (
                MessageLink {
                    source: None,
                    id: 205
                },
                ""
            )
        );
        for invalid in [
            public.replace("0000002a", "00000000"),
            public.replace("0000002a", "2a"),
            public.replace("001122", "00💡"),
            format!("{public}0"),
            format!("{private}/path"),
            format!("{private}?redirect"),
            private.replace("cd", "00"),
        ] {
            assert!(MessageLink::parse(&invalid).is_none());
        }
    }
}
