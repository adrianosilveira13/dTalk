//! Optional trusted configuration for custom deployments. Network messages
//! never supply URLs, certificate roots or an instruction to change profiles.
use crate::{
    identity::{digest, encode},
    policy::relay_id,
};
use anyhow::{Result, ensure};
use iroh::{RelayUrl, tls::CaTlsConfig};
use std::{
    collections::BTreeSet,
    sync::{Arc, OnceLock},
};
mod credential;
pub use credential::{MAX_RELAY_CODE, RelayCredential};

pub(crate) struct Profile {
    pub urls: Vec<RelayUrl>,
    pub trust: Option<CaTlsConfig>,
    pub id: String,
    pub token: Option<zeroize::Zeroizing<String>>,
}

impl Profile {
    fn new(urls: &[&str], roots: Vec<Vec<u8>>) -> Result<Self> {
        ensure!((1..=16).contains(&urls.len()), "Expected 1 to 16 relays");
        ensure!(
            roots.len() <= 16 && roots.iter().all(|r| (1..=65536).contains(&r.len())),
            "Invalid relay trust anchors"
        );
        let mut unique = BTreeSet::new();
        let mut parsed = Vec::new();
        for url in urls {
            ensure!(url.len() <= 512, "Relay URL too long");
            let r: RelayUrl = url
                .parse()
                .map_err(|_| anyhow::anyhow!("Invalid relay URL"))?;
            // Iroh Relay 1.7 passes Url::host_str() to the TLS server-name
            // parser. An IPv6 literal retains brackets there and is rejected.
            // Use a name with an AAAA record, keeping TLS checks intact.
            ensure!(
                !r.host_str().is_some_and(|host| host.starts_with('[')),
                "Para um relay IPv6, use um nome DNS com registro AAAA."
            );
            ensure!(
                r.scheme() == "https"
                    && r.signature_canonical().is_some()
                    && r.username().is_empty()
                    && r.password().is_none()
                    && r.query().is_none()
                    && r.fragment().is_none()
                    && r.as_str() == *url
                    && r.port() != Some(0),
                "Use a canonical HTTPS relay URL without credentials, query or fragment"
            );
            ensure!(unique.insert(relay_id(&r)), "Ambiguous relay hint");
            parsed.push(r);
        }
        let mut names: Vec<_> = parsed.iter().map(|url| url.as_str()).collect();
        names.sort_unstable();
        let mut hashes: Vec<_> = roots.iter().map(|r| encode(digest(r))).collect();
        hashes.sort_unstable();
        let id = encode(digest(serde_json::to_vec(&(
            "peer-rooms/relay/1",
            names,
            hashes,
        ))?));
        let trust = (!roots.is_empty())
            .then(|| CaTlsConfig::custom_roots(roots.into_iter().map(Into::into)));
        if let Some(config) = &trust {
            // Check the trust store without opening a socket.
            config
                .client_config(iroh::tls::default_provider())
                .map_err(|_| anyhow::anyhow!("Invalid relay trust anchors"))?;
        }
        Ok(Self {
            urls: parsed,
            trust,
            id,
            token: None,
        })
    }
}

static PROFILE: OnceLock<Option<Arc<Profile>>> = OnceLock::new();

/// Set the entire process's trusted Internet relay list once, before parsing
/// invitations, restoring an Internet device or starting any Internet network.
/// Supply exact HTTPS URLs and optional DER trust roots. Nonempty roots replace
/// the default roots. Abort startup on any installation error.
pub fn install_relay_profile(urls: &[&str], trust_roots: Vec<Vec<u8>>) -> Result<()> {
    let profile = Profile::new(urls, trust_roots)?;
    install(profile)
}

fn install(profile: Profile) -> Result<()> {
    ensure!(
        PROFILE.set(Some(Arc::new(profile))).is_ok(),
        "Relay profile already in use"
    );
    Ok(())
}

pub(crate) fn current() -> Option<Arc<Profile>> {
    PROFILE.get_or_init(|| None).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracketed_ipv6_origin_is_rejected_before_attempting_a_tls_connection() {
        let error = Profile::new(&["https://[::1]:8443/"], vec![])
            .err()
            .unwrap();
        assert!(error.to_string().contains("AAAA"));
    }

    #[test]
    fn two_private_networks_and_public_devices_share_one_process() -> Result<()> {
        use crate::{
            Channel, Invitation, Policy, RelaySet, access::Directory, invite::Tickets,
            policy::Route,
        };
        use room_model::{Kind, Profile as User};

        let public = RelaySet::default();
        let private = |url| -> Result<RelaySet> {
            Ok(RelaySet {
                custom: Some(Profile::new(&[url], vec![])?.into()),
            })
        };
        let first = private("https://192.0.2.1:8443/")?;
        let second = private("https://192.0.2.2:8443/")?;
        let user = || User {
            name: "Test".into(),
            avatar: 0,
        };
        let channels = || vec![Channel::new("Lobby", Kind::Voice, 0)];
        let sets = [&first, &second, &public];
        for selected in sets {
            let owner = selected.create("Team".into(), 1, Policy::Hybrid, channels(), user())?;
            let data = owner.snapshot()?;
            let relay = &selected.mode().relay_map().urls::<Vec<_>>()[0];
            let route = Route::internet(relay, selected)?;
            let directory =
                Directory::create(&owner.key, "Team".into(), 1, Policy::Hybrid, channels())?;
            let code = Tickets::default().issue(
                &owner.key,
                &directory,
                (route, selected),
                0,
                false,
                60,
            )?;
            let invite = Invitation::parse_on(&code, selected)?;
            for candidate in sets {
                let allowed = std::ptr::eq(selected, candidate);
                assert_eq!(candidate.restore(&data).is_ok(), allowed);
                assert_eq!(Route::internet(relay, candidate).is_ok(), allowed);
                assert_eq!(Invitation::parse_on(&code, candidate).is_ok(), allowed);
                assert_eq!(candidate.join(invite.clone(), user()).is_ok(), allowed);
            }
        }
        Ok(())
    }

    #[test]
    fn relay_list_rejects_ambiguous_and_untrusted_forms() {
        let url = "https://192.0.2.1:8443/";
        assert!(Profile::new(&[url], vec![]).is_ok());
        assert!(Profile::new(&[], vec![]).is_err());
        assert!(Profile::new(&[url, url], vec![]).is_err());
        for invalid in [
            "http://192.0.2.1/",
            "https://user:pass@example.test/",
            "https://example.test/?foo=bar",
            "https://example.test/#fragment",
            "https://example.test",
            "https://example.test:0/",
        ] {
            assert!(Profile::new(&[invalid], vec![]).is_err());
        }
        assert!(Profile::new(&[url], vec![vec![]]).is_err());
        assert!(Profile::new(&[url], vec![vec![1, 2, 3]]).is_err());
    }
    #[test]
    fn network_identity_is_order_independent_and_binds_each_url() {
        let a = "https://192.0.2.1:8443/";
        let b = "https://192.0.2.2:8443/";
        let identity = |urls: &[&str]| Profile::new(urls, vec![]).unwrap().id;
        assert_eq!(identity(&[a, b]), identity(&[b, a]));
        assert_ne!(identity(&[a, b]), identity(&[a]));
        assert_ne!(identity(&[a]), identity(&[b]));
    }
}
