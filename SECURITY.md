# Security policy

dTalk Draft 1 is experimental. The protocol has not received an independent security audit. Review the [security boundaries](docs/protocol/conformance.md#security-boundaries) before deploying it.

## Report a vulnerability

[Open a private vulnerability report](https://github.com/adrianosilveira13/dTalk/security/advisories/new) for issues in the protocol, libraries, relay, Windows client or release process. Keep details out of public issues and pull requests while the report is being investigated.

Include the affected commit or version, platform, transport profile, expected behavior, observed impact and the smallest reproduction you can make using synthetic data. State whether the behavior also occurs on the current default branch.

Never attach active invitations, relay credentials, device snapshots, signing keys, personal network addresses, real chat history or private media. If a report requires a file, generate it from a disposable test profile.

## Scope

The public test vectors contain deliberately fixed keys, messages and nonces. They are suitable only for interoperability tests. Software derived from dTalk must generate fresh secrets and protect them using the facilities available on the target platform.

The Windows client has a separate [update verification key](docs/updates.md#how-an-update-is-verified). A room identity can never authorize an application update. If an installer differs from its signed metadata or a release key may have been exposed, stop installation and report the affected version and download location privately. Keep any private key material out of the report.

If an issue is specific to a fork or a third-party relay deployment, contact its operator through their own private reporting channel.
