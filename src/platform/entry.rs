//! Device selection happens locally, before the network worker starts.
//! The debug-only test harness can spawn simulated friends via a private pipe.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) use super::unix::exclusive;
#[cfg(windows)]
use super::wide;
use super::{Instance, peers::LocalVault};
#[cfg(debug_assertions)]
use anyhow::Context;
use anyhow::{Result, ensure};
use peer_rooms::{
    Channel, Choices, Device, Invitation, LocalAddress, Policy, PublicKey, RelaySet, Vault,
    model::Profile,
};
use serde::{Deserialize, Serialize};
#[cfg(windows)]
use std::os::windows::io::FromRawHandle;
#[cfg(debug_assertions)]
use std::{
    env,
    io::Write,
    process::{Command, Stdio},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::Threading::CreateMutexW,
};

#[derive(Serialize, Deserialize)]
pub enum Open {
    Create {
        name: String,
        icon: u8,
        policy: Policy,
        channels: Vec<Channel>,
    },
    Join {
        code: String,
    },
    Saved {
        server: PublicKey,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Request {
    pub action: Open,
    pub profile: Profile,
    pub choices: Choices,
    pub local: LocalAddress,
    #[serde(default)]
    pub network: Option<String>,
}

#[cfg(windows)]
pub(super) fn exclusive(key: PublicKey) -> Result<Instance> {
    // Both desktop generations must lock the same device before writing it.
    let name = wide(&format!(
        "Local\\Fluxo.Peer.{}",
        blake3::hash(key.as_bytes()).to_hex()
    ));
    // SAFETY: name is NUL terminated, the mutex is created without ownership and
    // Instance always closes the process-owned handle, including on error.
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        ensure!(!h.is_null(), "Falha ao bloquear a identidade local.");
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        let instance = Instance::from_raw_handle(h);
        ensure!(
            !exists,
            "Este servidor já está em uso. Volte a ele pela barra superior."
        );
        Ok(instance)
    }
}

impl Request {
    /// Opening a saved server uses the last preferences for this identity.
    pub fn saved(info: &peer_rooms::Summary) -> Self {
        Self {
            action: Open::Saved {
                server: info.server,
            },
            profile: info.profile.clone(),
            choices: info.choices,
            local: info.local,
            network: info.network.clone(),
        }
    }

    pub(crate) fn prepare(self, vault: LocalVault, qa: bool) -> Result<(Device, Option<Instance>)> {
        self.prepare_inner(vault, qa, None)
    }

    // Called only by an explicit route choice in the local UI. Deserializing
    // a launch request or retrying a connection cannot authorize a downgrade.
    pub(crate) fn prepare_route(
        self,
        vault: LocalVault,
        qa: bool,
        relay_only: bool,
    ) -> Result<(Device, Option<Instance>)> {
        ensure!(
            matches!(&self.action, Open::Saved { .. }) && self.choices.relay_only == relay_only,
            "Escolha uma rota para este servidor."
        );
        self.prepare_inner(vault, qa, Some(relay_only))
    }

    fn prepare_inner(
        self,
        mut vault: LocalVault,
        qa: bool,
        route: Option<bool>,
    ) -> Result<(Device, Option<Instance>)> {
        vault.servers()?;
        let profile = self.profile;
        let relays = match &self.network {
            Some(id) => vault.relay(id)?.into_relays(),
            None => RelaySet::default(),
        };
        let creating = matches!(&self.action, Open::Create { .. });
        let mut lock = None;
        let d = match self.action {
            Open::Create {
                name,
                icon,
                policy,
                channels,
            } => relays.create(name, icon, policy, channels, profile.clone())?,
            Open::Join { code } => {
                let invite = Invitation::parse_on(&code, &relays)?;
                if !qa {
                    lock = Some(exclusive(invite.server())?);
                }
                ensure!(
                    !vault.exists(invite.server()),
                    "Esse servidor já está salvo. Abra-o na barra superior."
                );
                relays.join(invite, profile.clone())?
            }
            Open::Saved { server } => {
                if !qa {
                    lock = Some(exclusive(server)?);
                }
                let mut saved = vault.load(server, &relays)?;
                ensure!(
                    saved.summary().network == self.network,
                    "Rede incompatível com o servidor."
                );
                if let Some(only) = route {
                    saved.set_relay_only(only, &mut vault)?;
                }
                saved
            }
        };
        let device = d.configure(profile, self.local, self.choices)?;
        ensure!(
            device.summary().network == self.network,
            "Rede incompatível com o servidor."
        );
        let server = device.summary().server;
        if creating {
            if !qa {
                lock = Some(exclusive(server)?);
            }
            ensure!(!vault.exists(server), "Identidade já existente.");
            vault.store(device.summary(), &device.snapshot()?)?;
        }
        Ok((device, lock))
    }
    #[cfg(debug_assertions)]
    pub fn launch_test_client(self) -> Result<()> {
        #[cfg(windows)]
        use std::os::windows::process::CommandExt;
        ensure!(
            env::args().any(|s| s == "--qa"),
            "Modo de teste desativado."
        );
        let mut cmd = Command::new(env::current_exe()?);
        #[cfg(windows)]
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        cmd.arg("--p2p")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let test = if self.profile.avatar == 1 {
            "--test=p2p-source"
        } else {
            "--test=p2p-sink"
        };
        cmd.args(["--qa", test]);
        // Child windows in the same isolated desktop trial must use
        // the parent's route fixture, including under Wine.
        if env::args_os().any(|arg| arg == "--qa-no-route") {
            cmd.arg("--qa-no-route");
        }
        let mut child = cmd.spawn()?;
        let mut input = child.stdin.take().context("Canal privado indisponível.")?;
        input.write_all(&serde_json::to_vec(&self)?)?;
        drop(input);
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peer_rooms::model::Kind;
    #[test]
    fn identical_server_names_keep_distinct_identities_and_networks() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("moxim-multi-{}", moxim::core::random_id()));
        let vault = LocalVault(tmp.clone());
        let mut list = Vec::new();
        for i in 0..3 {
            let network = if i < 2 {
                let cert = rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()])?;
                let url = format!("https://127.0.0.1:844{i}/");
                let credential = peer_rooms::RelayCredential::new(&url, cert.cert.der(), &[i; 32])?;
                vault.save_relay(&credential)?;
                Some(credential.id().to_owned())
            } else {
                None
            };
            let (device, _guard) = Request {
                action: Open::Create {
                    name: "Team".into(),
                    icon: 1,
                    policy: Policy::Hybrid,
                    channels: vec![Channel::new("chat", Kind::Text, 0)],
                },
                network,
                profile: Profile {
                    name: format!("Test {i}"),
                    avatar: i,
                },
                local: LocalAddress::default(),
                choices: Choices {
                    metrics: i == 1,
                    ..Default::default()
                },
            }
            .prepare(vault.clone(), false)?;
            list.push(device.summary().clone());
        }
        assert_eq!(vault.saved()?.0.len(), 3);
        let mut wrong = Request::saved(&list[0]);
        wrong.network = list[1].network.clone();
        assert!(wrong.prepare(vault.clone(), false).is_err());
        let mut locks = Vec::new();
        for info in list.iter().rev() {
            let (resumed, guard) = Request::saved(info).prepare(vault.clone(), false)?;
            assert_eq!(resumed.public_key(), info.server);
            assert_eq!(resumed.summary().network, info.network);
            assert_eq!(resumed.summary().choices, info.choices);
            assert_eq!(resumed.summary().profile.name, info.profile.name);
            assert!(vault.forget(info.server).is_err());
            locks.push(guard);
        }
        drop(locks);
        vault.forget(list[1].server)?;
        assert_eq!(vault.saved()?.0.len(), 2);
        assert!(!vault.exists(list[1].server));
        std::fs::remove_dir_all(tmp)?;
        Ok(())
    }

    #[test]
    fn windows_do_not_race_on_a_saved_identity() -> Result<()> {
        let tmp = std::env::temp_dir().join(format!("moxim-entry-{}", moxim::core::random_id()));
        let profile = Profile {
            name: "QA".into(),
            avatar: 1,
        };
        let request = |action| Request {
            action,
            network: None,
            profile: profile.clone(),
            local: LocalAddress::default(),
            choices: Choices::default(),
        };
        let vault = LocalVault(tmp.clone());
        let (d, lock) = request(Open::Create {
            name: "QA".into(),
            icon: 2,
            policy: Policy::Isolated,
            channels: vec![Channel::new("test", Kind::Text, 2)],
        })
        .prepare(vault.clone(), false)?;
        let server = d.summary().server;
        assert!(
            request(Open::Saved { server })
                .prepare(vault.clone(), false)
                .is_err()
        );
        drop(lock);
        let (same, _) = Request::saved(d.summary()).prepare(vault, false)?;
        assert_eq!(d.public_key(), same.public_key());
        std::fs::remove_dir_all(tmp)?;
        Ok(())
    }
}
