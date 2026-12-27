// Testnet adapter: talks to a deployed Orbit Allowance contract through Stellar RPC.
// Demo keys are generated in the browser and kept in localStorage. They are TESTNET-ONLY keys
// funded by Friendbot; never put a mainnet secret key here.
import { contract, Keypair, Networks, rpc, Address, nativeToScVal } from "@stellar/stellar-sdk";

export const RPC_URL = "https://soroban-testnet.stellar.org";
export const PASSPHRASE = Networks.TESTNET;
export const EXPLORER_TX = "https://stellar.expert/explorer/testnet/tx/";
export const EXPLORER_CONTRACT = "https://stellar.expert/explorer/testnet/contract/";

export type Role = "owner" | "agent" | "merchant" | "other";

export interface DemoKeys { owner: string; agent: string; merchant: string; other: string }

const KEYS_STORE = "orbit-allowance-testnet-keys";

/** Keys written by scripts/deploy_testnet.sh for local runs only (gitignored, testnet only). */
export async function loadDeployedDemoKeys(): Promise<DemoKeys | null> {
  // The key file exists only on a local machine after scripts/deploy_testnet.sh. Never request it on a public host.
  const host = location.hostname;
  if (host !== "localhost" && host !== "127.0.0.1" && host !== "[::1]") return null;
  try {
    const r = await fetch("/demo-keys.local.json", { cache: "no-store" });
    if (!r.ok) return null;
    const k = (await r.json()) as Partial<DemoKeys>;
    if (k.owner && k.agent && k.merchant && k.other) return k as DemoKeys;
  } catch { /* file absent: fall back to browser keys */ }
  return null;
}

export function loadOrCreateKeys(): DemoKeys {
  const raw = localStorage.getItem(KEYS_STORE);
  if (raw) return JSON.parse(raw) as DemoKeys;
  const k: DemoKeys = {
    owner: Keypair.random().secret(),
    agent: Keypair.random().secret(),
    merchant: Keypair.random().secret(),
    other: Keypair.random().secret(),
  };
  localStorage.setItem(KEYS_STORE, JSON.stringify(k));
  return k;
}

export function resetKeys() { localStorage.removeItem(KEYS_STORE); }

export function pub(secret: string) { return Keypair.fromSecret(secret).publicKey(); }

export function server() { return new rpc.Server(RPC_URL); }

export async function fundIfNeeded(address: string): Promise<boolean> {
  const s = server();
  try {
    await s.getAccount(address);
    return false;
  } catch {
    await s.requestAirdrop(address);
    return true;
  }
}

export async function xlmBalance(address: string): Promise<bigint> {
  try {
    const acc = await server().getAccount(address);
    // Horizon-style balances are not on RPC AccountResponse; read via ledger entries instead.
    void acc;
  } catch { return 0n; }
  return 0n;
}

async function clientFor(contractId: string, secret?: string) {
  const kp = secret ? Keypair.fromSecret(secret) : undefined;
  const signer = kp ? new contract.KeypairSigner(kp, PASSPHRASE) : undefined;
  return contract.Client.from({
    contractId,
    rpcUrl: RPC_URL,
    networkPassphrase: PASSPHRASE,
    publicKey: kp?.publicKey(),
    signTransaction: signer?.signTransaction,
    signAuthEntry: signer?.signAuthEntry,
  });
}

type AnyTx = { result: unknown; signAndSend: () => Promise<{ result: unknown; sendTransactionResponse?: { hash?: string }; getTransactionResponse?: { txHash?: string } }> };

function unwrap(v: unknown): unknown {
  // Contract functions returning Result<T, Error> surface as a Result object.
  if (v && typeof v === "object" && "unwrap" in (v as Record<string, unknown>) && typeof (v as { unwrap: unknown }).unwrap === "function") {
    return (v as { unwrap: () => unknown }).unwrap();
  }
  return v;
}

export function errorMessage(e: unknown): string {
  const msg = e instanceof Error ? e.message : String(e);
  const m = msg.match(/Error\(Contract, #(\d+)\)/);
  return m ? "CONTRACT#" + m[1] : msg;
}

export async function read(contractId: string, method: string, args: Record<string, unknown> = {}): Promise<unknown> {
  const c = (await clientFor(contractId)) as unknown as Record<string, (a?: Record<string, unknown>) => Promise<AnyTx>>;
  const tx = await c[method](args);
  return unwrap(tx.result);
}

export async function invoke(contractId: string, signerSecret: string, method: string, args: Record<string, unknown> = {}): Promise<{ result: unknown; hash?: string }> {
  const c = (await clientFor(contractId, signerSecret)) as unknown as Record<string, (a?: Record<string, unknown>) => Promise<AnyTx>>;
  const tx = await c[method](args);
  const sent = await tx.signAndSend();
  const hash = sent.sendTransactionResponse?.hash ?? sent.getTransactionResponse?.txHash;
  return { result: unwrap(sent.result), hash };
}

export const addr = (a: string) => a;
export { Address, nativeToScVal };
