# DoraHacks BUIDL — Stellar Hacks: Full Orbit

Status: prepared, NOT submitted. Submit only after Krzysztof confirms.
Deadline: 29.12.2026, 20:00 UTC = 21:00 CET.
Hackathon: https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail

## BUIDL fields

- **Title:** Orbit Allowance
- **Tagline:** Spending limits for AI agents and team members, enforced on Stellar.
- **Track:** one open track (the hackathon has no separate tracks)
- **GitHub:** https://github.com/IronCodeTrade/orbit-allowance
- **Live demo:** https://orbit-allowance-ten.vercel.app
- **Contract ID (Stellar testnet):** CBMFZYUZUOEEUZYMVFG6C7FQUVXQXAZPVB3653I73WQICYZB6GYQ3MQB
- **Explorer:** https://stellar.expert/explorer/testnet/contract/CBMFZYUZUOEEUZYMVFG6C7FQUVXQXAZPVB3653I73WQICYZB6GYQ3MQB
- **Demo video:** optional, not recorded
- **Team:** solo, Krzysztof Michalak

## Description

Orbit Allowance lets an owner fund a Soroban vault and give an AI agent or a team member an allowance instead of the treasury key.

Each allowance sets a per-payment cap, a daily cap, an optional merchant allowlist, an optional validity window, and an optional threshold above which a payment waits for the owner's approval. Queued payments reserve part of the daily budget, so an agent cannot queue more than it is allowed to spend. The owner can pause the vault, revoke an agent immediately, and withdraw unused funds. A revoked agent's queued payments cannot be approved.

Wallets, dashboards and agents can dry-run a payment with preview_pay, which returns whether it would be paid instantly, queued for approval, or blocked, and why.

The dashboard has a local demo mode, which simulates the contract rules in the browser and is labelled as a simulation, and a Stellar testnet mode that reads the deployed contract. The public demo holds no signing keys: testnet writes are signed only in a local run with free testnet keys.

Who it is for: teams that let AI agents pay for APIs, compute or services and need a hard budget, and small businesses that give staff or bots a spending allowance.

Deployed on Stellar testnet:
- Contract: CBMFZYUZUOEEUZYMVFG6C7FQUVXQXAZPVB3653I73WQICYZB6GYQ3MQB
- Deploy: https://stellar.expert/explorer/testnet/tx/b1a238e9f7524c08c9915a5350fbea1afe9983b753b8b6f06d7349f2731c6d26
- Agent pays 5 XLM instantly: https://stellar.expert/explorer/testnet/tx/932b55a48abb6c45e598f2982ef05371876780e80a6b4bcf46ab426664a36dde
- Agent pays 15 XLM, queued: https://stellar.expert/explorer/testnet/tx/6572837c25407e91b023ad11991ddcdf5cc74200c1a86db97d4a31d357dc9201
- Owner approves: https://stellar.expert/explorer/testnet/tx/c77e2b7c7a6cadf77319b739c7baa6830e0e531fae118b58cbbe438bc1ea2d67
- Dashboard payment of 2 XLM: https://stellar.expert/explorer/testnet/tx/dc621c756ae3d1d825d4bc86a4e235851335a90c31693f949c1eb250b41beecd
- A payment to a merchant outside the allowlist was rejected with contract error #11.

Built during the hackathon with Rust (Soroban SDK 30), the Stellar CLI, and a TypeScript dashboard using the Stellar JS SDK. AI coding assistance was used.

Honest limits: this is a prototype and has not been audited. One vault holds one token. There is no wallet-extension login. The local demo mode is a simulation and is not on-chain.

## How judges can verify

1. cd contracts/orbit-allowance && cargo test && stellar contract build
2. cd web && npm install && npm test && npm run dev
3. On-chain references are in deployments/testnet.json and the README.
