# Orbit Allowance

Spending limits for AI agents and team members, enforced by a Soroban smart contract on Stellar.

Built for **Stellar Hacks: Full Orbit** (DoraHacks). Solo entry by Krzysztof Michalak.

## What it does

An owner puts funds (native XLM, or any Stellar token) into a vault contract and gives an AI agent or a team member an **allowance** instead of the treasury key. The contract, not the agent, decides whether a payment is allowed.

Each allowance has:

- a **per-payment cap**
- a **daily cap** (UTC day), which also counts payments waiting for approval
- an optional **merchant allowlist**
- an optional **validity window** (start and end time)
- an optional **"owner approval above"** threshold: larger payments are queued until the owner approves or rejects them

The owner can pause the whole vault, revoke any agent instantly, and withdraw unused funds. A revoked agent's queued payments can no longer be approved. Anyone can dry-run a payment with `preview_pay` before sending it, and the dashboard shows the reason when a payment would be blocked.

## Who it is for

- Teams that let AI agents pay for APIs, compute, data or contractors and want a hard budget.
- Small businesses that give staff or bots a spending allowance without handing over the main wallet.
- Wallets and agent frameworks that want an on-chain policy check (`preview_pay`) before a payment.

## Repository layout

```
contracts/orbit-allowance/   Soroban contract (Rust) and unit tests
web/                         Dashboard (Vite + TypeScript + Stellar JS SDK)
scripts/deploy_testnet.sh    Testnet deployment and sample scenario
deployments/                 Testnet contract ID and transaction references (after deployment)
```

## How to run

Requirements: Rust (1.93 or newer) with the `wasm32v1-none` target, Stellar CLI 30.x, Node.js 22.12 or newer. No paid service is needed.

### 1. Contract tests

```bash
cd contracts/orbit-allowance
cargo test
stellar contract build
```

The build writes `target/wasm32v1-none/release/orbit_allowance.wasm`.

### 2. Dashboard

```bash
cd web
npm install
npm test          # tests of the local simulation
npm run dev       # open the printed local URL
```

The public demo at https://orbit-allowance-ten.vercel.app has no signing keys. There, **Local demo** works fully, and **Stellar testnet** can read the deployed contract and run previews, but it cannot sign owner or agent transactions. Signing on testnet works only in a local run after `./scripts/deploy_testnet.sh`.

The dashboard starts in **Local demo** mode. That mode is an in-browser simulation of the contract rules, so it works without a wallet or network. It is **not on-chain** and is labelled as such in the app.

Try it:

1. Pay 5 as the agent: paid instantly.
2. Pay 15: queued for owner approval. Approve it in "Pending approvals".
3. Pay 25: blocked, over the per-payment limit.
4. Change the merchant to another address: blocked, merchant not on the allowlist.
5. Use "Preview (dry run)" to see the decision without paying.

### 3. Stellar testnet (optional)

```bash
export PATH="$PWD/.toolchain:$PATH"   # only if you use the bundled CLI location
./scripts/deploy_testnet.sh
cd web && npm run dev
```

The script creates four free testnet identities (owner, agent, merchant, outsider) funded by Friendbot, deploys the contract, deposits 500 test XLM, sets the sample allowance, makes one instant payment, queues and approves one larger payment, and shows that a payment to an unlisted merchant is rejected. It writes the contract ID to `deployments/testnet.json` and `web/public/config.json`.

It also writes `web/public/demo-keys.local.json` so the local dashboard can sign as the same testnet owner and agent. That file holds **testnet-only** secret keys, is gitignored, and must never be committed or deployed to a public site. Without it, the dashboard creates its own browser keys, which can read the contract but are not its owner.

Then switch the dashboard to **Stellar testnet**.

## Contract interface

| Function | Who | Purpose |
| --- | --- | --- |
| `initialize(owner, token)` | owner | Set owner and token, once |
| `deposit(from, amount)` | anyone | Top up the vault |
| `withdraw(to, amount)` | owner | Take unused funds out |
| `set_allowance(...)` | owner | Create or replace an agent's allowance |
| `revoke_agent(agent)` | owner | Deactivate an agent |
| `set_paused(paused)` | owner | Emergency stop |
| `transfer_ownership(new_owner)` | owner + new owner | Change owner |
| `pay(agent, merchant, amount, memo)` | agent | Pay, or queue for approval |
| `approve(request_id)` / `reject(request_id)` | owner | Resolve a queued payment |
| `cancel(agent, request_id)` | agent | Cancel its own queued payment |
| `preview_pay(agent, merchant, amount)` | anyone | Dry run, returns the blocking error code |
| `get_config`, `vault_balance`, `total_paid`, `list_agents`, `get_allowance`, `get_usage`, `remaining_today`, `get_request`, `list_pending`, `get_payment`, `recent_payments` | anyone | Views |

Amounts use 7 decimals (1 XLM = 10,000,000 stroops).

Error codes: 1 already initialized, 2 not initialized, 3 paused, 4 invalid amount, 5 agent not found, 6 agent revoked, 7 not yet valid, 8 expired, 9 over per-payment limit, 10 over daily limit, 11 merchant not allowed, 12 vault balance too low, 13 too many merchants, 14 text too long, 15 invalid window, 16 invalid limits, 17 request not found, 18 request not pending, 19 too many agents.

## Live deployment

- **Live demo:** https://orbit-allowance-ten.vercel.app
- **Source:** https://github.com/IronCodeTrade/orbit-allowance
- **Stellar testnet contract:** [`CBMFZYUZUOEEUZYMVFG6C7FQUVXQXAZPVB3653I73WQICYZB6GYQ3MQB`](https://stellar.expert/explorer/testnet/contract/CBMFZYUZUOEEUZYMVFG6C7FQUVXQXAZPVB3653I73WQICYZB6GYQ3MQB)
- Token held by the vault: native XLM, Stellar Asset Contract `CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`
- Owner: `GCIAMMYSGF2XXQ6TBGFESHI3A634BT65NZXCLEOMU7JQAGWGPDVSZGEX`
- Agent (`invoice-bot`): `GDDWCH3AZMYZ6P7MVXF76MGV7HNKVIXIA4P25XUOZHSSDD5JRO32M7F2`
- Allowed merchant: `GC5LYEGZENZNIVRC5VYZEE2BUXSIEF4HGPEYSLYEUNYQZKPTXBSTBEW4`

On-chain scenario, 27.12.2026 (UTC):

| Step | Transaction |
| --- | --- |
| Upload wasm | [`88409fb7…a40866`](https://stellar.expert/explorer/testnet/tx/88409fb739d1dd296341ed55d10257206c4330368803e598e86e07898678773c) |
| Deploy contract | [`b1a238e9…31c6d26`](https://stellar.expert/explorer/testnet/tx/b1a238e9f7524c08c9915a5350fbea1afe9983b753b8b6f06d7349f2731c6d26) |
| Initialize | [`a69c81e7…af22e2`](https://stellar.expert/explorer/testnet/tx/a69c81e76d134b33c4417c1072cf67e4f449331dc395033e7dc866d254af22e2) |
| Deposit 500 XLM | [`bad777d6…01c6`](https://stellar.expert/explorer/testnet/tx/bad777d6bafc8bea82fb85c3ceb295b2e64f247245d1efde9e0db3e07e1601c6) |
| Set allowance (20 per payment, 50 per day, approval above 10) | [`7083d3e9…2373`](https://stellar.expert/explorer/testnet/tx/7083d3e9ab013442095ad0534e7596ce87c3239151555b98a9f27d536f823373) |
| Agent pays 5 XLM, instant | [`932b55a4…6dde`](https://stellar.expert/explorer/testnet/tx/932b55a48abb6c45e598f2982ef05371876780e80a6b4bcf46ab426664a36dde) |
| Agent pays 15 XLM, queued for approval | [`6572837c…c9201`](https://stellar.expert/explorer/testnet/tx/6572837c25407e91b023ad11991ddcdf5cc74200c1a86db97d4a31d357dc9201) |
| Owner approves, 15 XLM paid | [`c77e2b7c…2d67`](https://stellar.expert/explorer/testnet/tx/c77e2b7c7a6cadf77319b739c7baa6830e0e531fae118b58cbbe438bc1ea2d67) |
| Agent pays 2 XLM from the dashboard | [`dc621c75…eecd`](https://stellar.expert/explorer/testnet/tx/dc621c756ae3d1d825d4bc86a4e235851335a90c31693f949c1eb250b41beecd) |

A payment from the agent to a merchant that is not on the allowlist was rejected during simulation with `Error(Contract, #11)` (merchant not allowed), so no transaction was submitted. Full hashes are in [`deployments/testnet.json`](deployments/testnet.json).

## What is finished and what is not

- Finished: the contract, its unit tests, the wasm build, the dashboard, and the local simulation with its tests.
- The **Local demo** mode is a simulation. It mirrors the contract rules but does not touch Stellar.
- The contract is deployed on Stellar testnet. See **Live deployment** and `deployments/testnet.json`.
- Not included: wallet-extension login (the testnet demo signs with local testnet keys), multiple tokens in one vault, and mainnet use. This is a hackathon prototype and has not been audited.

## License

MIT
