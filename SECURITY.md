# Security policy

## Reporting a vulnerability

Report suspected vulnerabilities privately through GitHub Security Advisories on this repository
("Security" tab → "Report a vulnerability"). Do not open public issues for security problems. We aim
to acknowledge reports within 5 business days.

## Scope notes

- These contracts are **unaudited** and intended for testnet / local use in the 0.1 MVP.
- Cross-chain trust assumptions (issuer agent, LayerZero endpoint, DVN set, remote adapter) are
  documented in [docs/threat-model.md](docs/threat-model.md).
- Never commit private keys, seed phrases, or `.env` files. Use `.env.example` for names only.
- Do not deploy to mainnet or move real funds with this release.
