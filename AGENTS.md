# AGENTS.md — how to run Orbit Allowance

Judges: this is the short run guide.

Requirements: Rust 1.93+ with target `wasm32v1-none`, Stellar CLI 30.x, Node.js 22.12+.

```bash
# Contract: tests and wasm build
cd contracts/orbit-allowance
cargo test
stellar contract build

# Dashboard (local demo simulation, no wallet needed)
cd ../../web
npm install
npm test
npm run dev
```

Optional, free Stellar testnet deployment (Friendbot-funded test accounts):

```bash
./scripts/deploy_testnet.sh
```

Then open the dashboard and switch Mode to "Stellar testnet". The contract ID is in `deployments/testnet.json`.

No environment variables and no secrets are required. `web/public/demo-keys.local.json`, if present, contains testnet-only demo keys and is not committed.
