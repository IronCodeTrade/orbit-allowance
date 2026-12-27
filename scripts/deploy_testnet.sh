#!/usr/bin/env bash
# Deploys Orbit Allowance to Stellar TESTNET (free: Friendbot funds test accounts).
# Creates local test identities in the Stellar CLI keystore, never in the repo.
# Writes public deployment info to deployments/testnet.json and web/public/config.json.
# Does NOT write any secret key into the repository.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STELLAR="${STELLAR:-stellar}"
NET=testnet
WASM="$ROOT/contracts/orbit-allowance/target/wasm32v1-none/release/orbit_allowance.wasm"

for k in orbit-owner orbit-agent orbit-merchant orbit-outsider; do
  "$STELLAR" keys generate "$k" --network "$NET" --fund >/dev/null 2>&1 || "$STELLAR" keys fund "$k" --network "$NET" >/dev/null
done
OWNER=$("$STELLAR" keys address orbit-owner)
AGENT=$("$STELLAR" keys address orbit-agent)
MERCHANT=$("$STELLAR" keys address orbit-merchant)
OUTSIDER=$("$STELLAR" keys address orbit-outsider)
TOKEN=$("$STELLAR" contract id asset --asset native --network "$NET")

echo "Building contract..."
(cd "$ROOT/contracts/orbit-allowance" && "$STELLAR" contract build >/dev/null)

echo "Deploying..."
CID=$("$STELLAR" contract deploy --wasm "$WASM" --source orbit-owner --network "$NET" 2>/dev/null | tail -1)
echo "Contract: $CID"

inv() { "$STELLAR" contract invoke --id "$CID" --source "$1" --network "$NET" --send=yes -- "${@:2}"; }

inv orbit-owner initialize --owner "$OWNER" --token "$TOKEN"
inv orbit-owner deposit --from "$OWNER" --amount 5000000000
inv orbit-owner set_allowance --agent "$AGENT" --label invoice-bot \
  --per_payment_limit 200000000 --daily_limit 500000000 --approval_above 100000000 \
  --allow_any_merchant false --merchants "[\"$MERCHANT\"]" --valid_from 0 --valid_until 0

inv orbit-agent pay --agent "$AGENT" --merchant "$MERCHANT" --amount 50000000 --memo "API credits" >/dev/null
inv orbit-agent pay --agent "$AGENT" --merchant "$MERCHANT" --amount 150000000 --memo "GPU rental" >/dev/null
PENDING=$(inv orbit-owner list_pending)
REQ_ID=$(echo "$PENDING" | grep -oE '"id":"?[0-9]+' | head -1 | grep -oE '[0-9]+$' || echo 1)
inv orbit-owner approve --request_id "$REQ_ID" >/dev/null
BLOCKED=$(inv orbit-agent pay --agent "$AGENT" --merchant "$OUTSIDER" --amount 10000000 --memo "blocked" 2>&1 || true)

WASM_HASH=$(sha256sum "$WASM" | cut -d' ' -f1)
mkdir -p "$ROOT/deployments"
cat > "$ROOT/deployments/testnet.json" <<JSON
{
  "network": "testnet",
  "rpc": "https://soroban-testnet.stellar.org",
  "contractId": "$CID",
  "wasmSha256": "$WASM_HASH",
  "token": { "asset": "native XLM (SAC)", "contractId": "$TOKEN" },
  "owner": "$OWNER",
  "agent": "$AGENT",
  "merchant": "$MERCHANT",
  "outsiderMerchant": "$OUTSIDER",
  "explorer": "https://stellar.expert/explorer/testnet/contract/$CID",
  "deployedAt": "$(date -u +%Y-%m-%dT%H:%M:%SZ)",
  "scenario": "deposit 500 XLM; allowance 20/payment, 50/day, approval above 10; agent paid 5; agent requested 15 (queued); owner approved; payment to outsider merchant rejected"
}
JSON
printf '{\n  "network": "testnet",\n  "contractId": "%s"\n}\n' "$CID" > "$ROOT/web/public/config.json"
# Local-only file so the dashboard signs as the same testnet owner/agent. Gitignored; never commit it.
umask 077
cat > "$ROOT/web/public/demo-keys.local.json" <<KEYS
{
  "owner": "$("$STELLAR" keys secret orbit-owner)",
  "agent": "$("$STELLAR" keys secret orbit-agent)",
  "merchant": "$("$STELLAR" keys secret orbit-merchant)",
  "other": "$("$STELLAR" keys secret orbit-outsider)"
}
KEYS
umask 022
echo "Saved deployments/testnet.json"
echo "Outsider payment result (expected error #11 MerchantNotAllowed): $BLOCKED"
