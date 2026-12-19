//! Disposable loopback owner for the join and cancel interactions. The code is
//! generated in memory and never touches the clipboard, disk or a real account.
use super::*;
use peer_rooms::{Channel, Command, Device, Ephemeral, LocalAddress, Node, Notice, Policy};
use std::net::{Ipv4Addr, TcpListener};

pub(super) struct Owner {
    pub code: String,
    online: bool,
    node: Node,
    _listener: Option<TcpListener>,
}

impl Owner {
    pub(super) fn control(&self) -> &peer_rooms::Controller {
        &self.node.control
    }

    pub(super) fn new(online: bool) -> Result<Self> {
        let ip = Ipv4Addr::LOCALHOST;
        let person = Profile {
            name: "Bia".into(),
            avatar: 4,
        };
        let node = Device::create(
            "Noite dos amigos".into(),
            1,
            Policy::Isolated,
            vec![
                Channel::new("geral", Kind::Text, 0),
                Channel::new("Gameplay", Kind::Voice, 2),
            ],
            person.clone(),
        )?
        .configure(person, LocalAddress { ip, port: 0 }, Default::default())?
        .start(Ephemeral)?;
        let deadline = Instant::now() + Duration::from_secs(3);
        while !node.control.view().ready {
            anyhow::ensure!(Instant::now() < deadline, "Local owner did not start");
            std::thread::sleep(Duration::from_millis(8));
        }
        node.control.request(Command::Invite {
            scope: 0,
            single: true,
            lifetime_secs: 300,
        })?;
        let Notice::Invitation(code) = node.control.notices.recv_timeout(Duration::from_secs(2))?
        else {
            anyhow::bail!("No invitation");
        };
        let listener = if online {
            None
        } else {
            // Hold the TCP handshake pending while the guest browses Home.
            let port = node.control.view().info.local.port;
            anyhow::ensure!(port != 0);
            node.control.shutdown();
            // The transport runtime can release the listener shortly after
            // shutdown returns on Windows. Keep the same signed address.
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match TcpListener::bind((ip, port)) {
                    Ok(socket) => break Some(socket),
                    Err(err)
                        if err.kind() == std::io::ErrorKind::AddrInUse
                            && Instant::now() < deadline =>
                    {
                        std::thread::sleep(Duration::from_millis(12));
                    }
                    Err(err) => return Err(err.into()),
                }
            }
        };
        Ok(Self {
            code,
            node,
            online,
            _listener: listener,
        })
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        if self.online {
            self.node.control.shutdown();
        }
    }
}
