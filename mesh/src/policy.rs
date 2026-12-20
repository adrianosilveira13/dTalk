//! A server chooses a ceiling. Each device must consent independently.
use crate::identity::{digest, encode};
use anyhow::{Context, Result, ensure};
use iroh::{RelayMode, RelayUrl};
use serde::{Deserialize, Serialize};
use std::net::{Ipv4Addr, SocketAddrV4};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Policy {
    /// Private IPv4 only, no third-party endpoint. Direct fan-out.
    Isolated,
    /// Internet traversal, optional assistance from viewers in this channel.
    #[default]
    Hybrid,
    /// Internet traversal, also allow consenting non-viewers as blind helpers.
    Community,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Help {
    #[default]
    Never,
    Viewing,
    Blind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Do not initialize a public endpoint when disabled.
    pub internet: bool,
    /// Use the relay transport exclusively on this device. Choose before start.
    pub relay_only: bool,
    pub help: Help,
    /// Video contribution in decimal Mbps or [Self::FOLLOW_PC] for no
    /// additional membership speed cap. Zero always disables forwarding.
    pub mbps: u32,
    /// Independent MiB cap per session, or [Self::UNLIMITED_MIB].
    /// A stored zero always opts out, even when the user changes the rate.
    pub limit_mib: u32,
    pub metrics: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            internet: true,
            relay_only: false,
            help: Help::Never,
            mbps: 20,
            limit_mib: 1024,
            metrics: false,
        }
    }
}

impl Choices {
    /// Local storage only. The wire profile advertises at most 200 Mbps.
    /// Keeping a distinct value preserves an existing manual 200 Mbps cap.
    pub const FOLLOW_PC: u32 = u32::MAX;

    /// Local only, never advertised to peers. Distinct from zero and from
    /// the largest finite cap so upgrading cannot silently lift either.
    pub const UNLIMITED_MIB: u32 = u32::MAX;

    pub fn session_limit_bytes(self) -> Option<u64> {
        (self.limit_mib != Self::UNLIMITED_MIB).then(|| u64::from(self.limit_mib) * 1_048_576)
    }

    pub(crate) fn advertised_mbps(self) -> u32 {
        self.mbps.min(200)
    }

    pub fn effective(mut self, policy: Policy) -> Self {
        self.help = self.help.min(match policy {
            Policy::Isolated => Help::Never,
            Policy::Hybrid => Help::Viewing,
            Policy::Community => Help::Blind,
        });
        if policy == Policy::Isolated {
            self.internet = false;
            self.relay_only = false;
        }
        if self.mbps != Self::FOLLOW_PC {
            self.mbps = self.advertised_mbps();
        }
        if self.limit_mib != Self::UNLIMITED_MIB {
            self.limit_mib = self.limit_mib.min(1024 * 100);
        }
        if self.limit_mib == 0 || self.mbps == 0 {
            self.help = Help::Never;
        }
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalAddress {
    pub ip: Ipv4Addr,
    /// Preferred port. Zero or a busy port selects an available one on this adapter.
    pub port: u16,
}

impl Default for LocalAddress {
    fn default() -> Self {
        Self {
            ip: Ipv4Addr::LOCALHOST,
            port: 0,
        }
    }
}

impl LocalAddress {
    pub(crate) fn check(self) -> Result<()> {
        ensure!(
            (self.ip.is_private() || self.ip == Ipv4Addr::LOCALHOST)
                && (self.port == 0 || self.port >= 1024),
            "Escolha um endereço IPv4 privado e uma porta alta."
        );
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Route {
    Lan(SocketAddrV4),
    Quic(String),
}

/// The trusted Internet network for a group of devices. Default uses only
/// the built-in public relay map. A private set can be made with
/// `RelayCredential::into_relays` when the custom-relays feature is enabled.
/// Clones share immutable trust roots and credentials.
#[derive(Clone, Default)]
pub struct RelaySet {
    #[cfg(feature = "custom-relays")]
    pub(crate) custom: Option<std::sync::Arc<crate::relays::Profile>>,
}

impl RelaySet {
    // Compatibility for single-network clients using install_relay_profile.
    pub(crate) fn installed(policy: Policy) -> Self {
        if policy == Policy::Isolated {
            return Self::default();
        }
        Self {
            #[cfg(feature = "custom-relays")]
            custom: crate::relays::current(),
        }
    }

    pub(crate) fn mode(&self) -> RelayMode {
        #[cfg(feature = "custom-relays")]
        if let Some(profile) = &self.custom {
            let mut map: iroh::RelayMap = profile.urls.iter().cloned().collect();
            if let Some(token) = &profile.token {
                map = map.with_auth_token(token.as_str());
            }
            return RelayMode::Custom(map);
        }
        RelayMode::Default
    }

    pub(crate) fn network(&self, policy: Policy) -> Option<String> {
        if policy != Policy::Isolated {
            #[cfg(feature = "custom-relays")]
            return self.custom.as_ref().map(|p| p.id.clone());
        }
        None
    }

    pub(crate) fn relay(&self, id: &str) -> Result<RelayUrl> {
        #[cfg(feature = "custom-relays")]
        if let Some(custom) = &self.custom {
            return custom
                .urls
                .iter()
                .find(|url| relay_id(url) == id)
                .cloned()
                .context("Unknown relay code");
        }
        RelayMode::Default
            .relay_map()
            .urls::<Vec<_>>()
            .into_iter()
            .find(|url| relay_id(url) == id)
            .context("Unknown relay code")
    }
}
pub(crate) fn relay_id(url: &RelayUrl) -> String {
    encode(&digest(url.as_str())[..8])
}

impl Route {
    pub fn internet(url: &RelayUrl, relays: &RelaySet) -> Result<Self> {
        let id = relay_id(url);
        ensure!(&relays.relay(&id)? == url, "Unknown relay");
        Ok(Self::Quic(id))
    }

    pub fn validate(
        &self,
        policy: Policy,
        local: Option<LocalAddress>,
        relays: &RelaySet,
    ) -> Result<()> {
        match self {
            Self::Lan(addr) => {
                ensure!(
                    policy == Policy::Isolated && addr.port() >= 1024,
                    "LAN route not allowed"
                );
                LocalAddress {
                    ip: *addr.ip(),
                    port: addr.port(),
                }
                .check()?;
                if let Some(bind) = local {
                    ensure!(
                        bind.ip.is_loopback() == addr.ip().is_loopback(),
                        "Unexpected loopback route"
                    );
                }
            }
            Self::Quic(id) => {
                ensure!(policy != Policy::Isolated, "External routes disabled");
                relays.relay(id)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_consent_and_server_ceiling() {
        let willing = Choices {
            help: Help::Blind,
            ..Default::default()
        };
        assert_eq!(
            Choices::default().effective(Policy::Community).help,
            Help::Never
        );
        assert_eq!(willing.effective(Policy::Community).help, Help::Blind);
        assert_eq!(willing.effective(Policy::Hybrid).help, Help::Viewing);
        assert_eq!(willing.effective(Policy::Isolated).help, Help::Never);
        assert!(!willing.effective(Policy::Isolated).internet);
        assert_eq!(
            Choices { mbps: 0, ..willing }
                .effective(Policy::Hybrid)
                .help,
            Help::Never
        );
    }

    #[test]
    fn relay_preference_is_local_and_old_choices_keep_their_defaults() {
        let mut prefs: Choices = serde_json::from_str(r#"{"internet":true}"#).unwrap();
        assert!(!prefs.relay_only);
        prefs.relay_only = true;
        assert!(prefs.effective(Policy::Hybrid).relay_only);
        assert!(prefs.effective(Policy::Community).relay_only);
        assert!(!prefs.effective(Policy::Isolated).relay_only);
        let saved = serde_json::to_vec(&prefs).unwrap();
        assert_eq!(serde_json::from_slice::<Choices>(&saved).unwrap(), prefs);
    }

    #[test]
    fn relay_codes_match_the_interoperability_table() {
        let urls = RelayMode::Default.relay_map().urls::<Vec<_>>();
        assert_eq!(urls.len(), 4);
        for (code, host) in [
            ("Q1lS11PfbYw", "use1-1"),
            ("EX_ApcIXrG8", "usw1-1"),
            ("A41P5bBDyS4", "euc1-1"),
            ("LjZYeZT0Ofg", "aps1-1"),
        ] {
            let expected = format!("https://{host}.relay.n0.iroh.link./");
            assert_eq!(RelaySet::default().relay(code).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn routes_cannot_inject_public_ips_or_arbitrary_relays() {
        for addr in [
            "192.168.1.2:3",
            "192.0.2.4:9999",
            "224.1.1.1:5800",
            "0.0.0.0:1024",
        ] {
            assert!(
                Route::Lan(addr.parse().unwrap())
                    .validate(Policy::Isolated, None, &RelaySet::default())
                    .is_err()
            );
        }
        assert!(
            Route::Quic("https://untrusted.invalid".into())
                .validate(Policy::Hybrid, None, &RelaySet::default())
                .is_err()
        );
        let local = Route::Lan("10.0.0.1:6789".parse().unwrap());
        assert!(
            local
                .validate(
                    Policy::Isolated,
                    Some(LocalAddress::default()),
                    &RelaySet::default()
                )
                .is_err()
        );
        assert!(
            local
                .validate(Policy::Hybrid, None, &RelaySet::default())
                .is_err()
        );
        let url = &RelayMode::Default.relay_map().urls::<Vec<_>>()[0];
        let internet = Route::internet(url, &RelaySet::default()).unwrap();
        assert!(
            internet
                .validate(Policy::Hybrid, None, &RelaySet::default())
                .is_ok()
        );
        assert!(
            internet
                .validate(Policy::Isolated, None, &RelaySet::default())
                .is_err()
        );
    }
}
