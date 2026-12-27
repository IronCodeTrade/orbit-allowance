# DoraHacks BUIDL draft — Stellar Hacks: Full Orbit

Status: DRAFT. Not submitted. Do not publish until Krzysztof confirms.
Deadline: 29.12.2026, 20:00 UTC = 21:00 CET.

## BUIDL fields

- **Project name:** Orbit Allowance
- **Tagline:** Spending limits for AI agents and team members, enforced on Stellar.
- **Hackathon:** Stellar Hacks: Full Orbit — https://dorahacks.io/hackathon/stellar-hacks-full-orbit
- **Track:** one open track (no separate tracks)
- **GitHub/GitLab/Bitbucket:** NOT CREATED YET (public repo required)
- **Live demo URL:** NOT DEPLOYED YET (optional; local demo works without it)
- **Demo video:** optional, not recorded
- **Contract ID (testnet):** NOT DEPLOYED YET
- **Team:** solo, Krzysztof Michalak

## Description (English)

Orbit Allowance lets an owner fund a Soroban vault and give an AI agent or a team member an allowance instead of the treasury key.

Each allowance sets a per-payment cap, a daily cap, an optional merchant allowlist, an optional validity window, and an optional threshold above which a payment waits for the owner's approval. Queued payments reserve part of the daily budget, so an agent cannot queue more than it is allowed to spend. The owner can pause the vault, revoke an agent immediately, and withdraw unused funds. A revoked agent's queued payments cannot be approved.

Wallets, dashboards and agents can dry-run a payment with `preview_pay`, which returns whether it would be paid instantly, queued for approval, or blocked, and why.

The dashboard has a local demo mode, which simulates the contract rules in the browser and is labelled as a simulation, and a Stellar testnet mode that talks to the deployed contract.

Who it is for: teams that let AI agents pay for APIs, compute or services and need a hard budget, and small businesses that give staff or bots a spending allowance.

Built during the hackathon with Rust (Soroban SDK 30), the Stellar CLI, and a TypeScript dashboard using the Stellar JS SDK. AI coding assistance was used.

Honest limits: this is a prototype and has not been audited. One vault holds one token. The testnet demo signs with local testnet keys instead of a wallet extension. The local demo mode is a simulation and is not on-chain.

## How judges can verify

1. `cd contracts/orbit-allowance && cargo test && stellar contract build`
2. `cd web && npm install && npm test && npm run dev`
3. On-chain: contract ID and transaction hashes in `deployments/testnet.json` (to be filled after testnet deployment).

## Still needed before submission

- Testnet deployment (public testnet write; needs Krzysztof's OK) and the contract ID / tx hashes.
- Public source repository (needs Krzysztof's OK).
- Optional live demo and optional video.
- DoraHacks registration and BUIDL submission, only after Krzysztof's explicit confirmation.
