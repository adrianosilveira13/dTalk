//! Explicit, out-of-band provisioning for a single self-hosted relay.
//! An invitation cannot change TLS settings or provide an auth token.
use super::{Profile, install};
use crate::identity::{bytes, decode, encode};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

const PREFIX: &str = "P2PN1-";
pub const MAX_RELAY_CODE: usize = 8192;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Code {
    url: String,
    certificate: String,
    token: String,
}
impl Drop for Code {
    fn drop(&mut self) {
        self.token.zeroize();
    }
}

/// A private bearer credential and a dedicated HTTPS trust anchor. An
/// application must obtain the user's approval before storing or using it.
/// Never include it in invitations, peer exchange or diagnostic records.
pub struct RelayCredential {
    code: Code,
    profile: Profile,
}

impl RelayCredential {
    /// Construct a credential from operator-provided TLS and access material.
    pub fn new(url: &str, certificate_der: &[u8], token: &[u8; 32]) -> Result<Self> {
        ensure!(
            (1..=4096).contains(&certificate_der.len()),
            "Invalid relay certificate length"
        );
        let code = Code {
            url: url.into(),
            token: encode(token),
            certificate: encode(certificate_der),
        };
        let mut profile = Profile::new(&[url], vec![certificate_der.to_vec()])?;
        ensure!(
            profile.urls[0].path() == "/" && url.is_ascii(),
            "Use an HTTPS origin"
        );
        profile.token = Some(Zeroizing::new(code.token.clone()));
        Ok(Self { code, profile })
    }

    /// Validate an operator code locally. No global state or sockets change.
    pub fn parse(input: &str) -> Result<Self> {
        ensure!(input.len() <= MAX_RELAY_CODE, "Invalid relay code length");
        let payload = input
            .trim()
            .strip_prefix(PREFIX)
            .context("Expected P2PN1-")?;
        let data = Zeroizing::new(decode(payload)?);
        let code: Code = serde_json::from_slice(&data)
            .ok()
            .context("Invalid relay code")?;
        let token = Zeroizing::new(bytes::<32>(&code.token)?);
        Self::new(&code.url, &decode(&code.certificate)?, &token)
    }

    /// Return a secret suitable for confidential out-of-band delivery only.
    pub fn export(&self) -> Result<Zeroizing<String>> {
        let raw = Zeroizing::new(serde_json::to_vec(&self.code)?);
        let mut result = Zeroizing::new(String::from(PREFIX));
        result.push_str(&Zeroizing::new(encode(&raw)));
        ensure!(result.len() <= MAX_RELAY_CODE, "Relay code too long");
        Ok(result)
    }
    pub fn url(&self) -> &str {
        &self.code.url
    }
    /// Stable when the bearer token changes. Verify this entire identifier
    /// through a trusted channel before the first use of the network.
    pub fn id(&self) -> &str {
        &self.profile.id
    }
    /// Check only the fixed-width HTTP bearer value. Do not accept a
    /// query parameter or log the request headers on a private relay.
    pub fn authorizes(&self, bearer: &[u8]) -> bool {
        use subtle::ConstantTimeEq;
        self.code.token.as_bytes().ct_eq(bearer).into()
    }
    pub fn matches_hint(&self, hint: &str) -> bool {
        crate::policy::relay_id(&self.profile.urls[0]) == hint
    }
    /// Install once in the dedicated endpoint process. Abort on error.
    pub fn install(self) -> Result<()> {
        install(self.profile)
    }

    /// Bind this credential to selected devices only. Other devices, including
    /// those already running in this process, keep their own relay sets.
    pub fn into_relays(self) -> crate::RelaySet {
        crate::RelaySet {
            custom: Some(self.profile.into()),
        }
    }
}
