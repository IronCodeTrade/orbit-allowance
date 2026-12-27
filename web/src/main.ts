import {
  SimVault, PolicyError, ERRORS, parseAmount, formatAmount,
  type Allowance, type PaymentRecord, type PaymentRequest, type Preview,
} from "./sim";
import * as chain from "./chain";

type Mode = "demo" | "testnet";

interface View {
  balance: bigint;
  totalPaid: bigint;
  paused: boolean;
  owner: string;
  token: string;
  agents: Allowance[];
  remaining: Map<string, bigint>;
  pending: PaymentRequest[];
  payments: PaymentRecord[];
}

const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const short = (a: string) => (a && a.length > 12 ? a.slice(0, 5) + "…" + a.slice(-4) : a);

let mode: Mode = "demo";
let contractId = localStorage.getItem("orbit-allowance-contract") ?? "";
let keys = chain.loadOrCreateKeys();

// Demo identities (fake addresses, only used by the local simulation).
const DEMO = {
  owner: "GOWNERDEMOAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
  agent: "GAGENTINVOICEBOTAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
  merchant: "GMERCHANTAPIPROVIDERAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
  other: "GUNKNOWNMERCHANTAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
};

const sim = new SimVault(DEMO.owner, "CDDEMOXLMTOKEN");
sim.deposit(parseAmount("500"));
sim.setAllowance({
  agent: DEMO.agent, label: "invoice-bot",
  per_payment_limit: parseAmount("20"), daily_limit: parseAmount("50"), approval_above: parseAmount("10"),
  allow_any_merchant: false, merchants: [DEMO.merchant], valid_from: 0, valid_until: 0,
});

function log(msg: string, hash?: string) {
  const li = document.createElement("li");
  const t = new Date().toLocaleTimeString();
  li.textContent = t + " · " + msg + " ";
  if (hash) {
    const a = document.createElement("a");
    a.href = chain.EXPLORER_TX + hash;
    a.target = "_blank";
    a.rel = "noopener";
    a.textContent = "tx " + hash.slice(0, 10) + "…";
    li.appendChild(a);
  }
  $("log").prepend(li);
}

function explain(e: unknown): string {
  if (e instanceof PolicyError) return e.message;
  const m = chain.errorMessage(e);
  const c = m.match(/^CONTRACT#(\d+)$/);
  if (c) return ERRORS[Number(c[1])] ?? m;
  return m;
}

// ---------- data access ----------

function normAllowance(x: Record<string, unknown>): Allowance {
  return {
    agent: String(x.agent),
    label: String(x.label),
    per_payment_limit: BigInt(x.per_payment_limit as bigint),
    daily_limit: BigInt(x.daily_limit as bigint),
    approval_above: BigInt(x.approval_above as bigint),
    allow_any_merchant: Boolean(x.allow_any_merchant),
    merchants: ((x.merchants as unknown[]) ?? []).map(String),
    valid_from: Number(x.valid_from),
    valid_until: Number(x.valid_until),
    active: Boolean(x.active),
    total_spent: BigInt(x.total_spent as bigint),
    payments_count: Number(x.payments_count),
  };
}

async function loadView(): Promise<View> {
  if (mode === "demo") {
    const agents = sim.listAgents();
    const remaining = new Map<string, bigint>();
    for (const a of agents) remaining.set(a.agent, sim.remainingToday(a.agent));
    return {
      balance: sim.balance, totalPaid: sim.totalPaid, paused: sim.paused, owner: sim.owner, token: sim.token,
      agents, remaining, pending: sim.listPending(), payments: [...sim.payments].reverse(),
    };
  }
  if (!contractId) throw new Error("Enter the deployed contract ID and press Connect.");
  const cfg = (await chain.read(contractId, "get_config")) as Record<string, unknown>;
  const balance = BigInt((await chain.read(contractId, "vault_balance")) as bigint);
  const totalPaid = BigInt((await chain.read(contractId, "total_paid")) as bigint);
  const agentAddrs = ((await chain.read(contractId, "list_agents")) as unknown[]).map(String);
  const agents: Allowance[] = [];
  const remaining = new Map<string, bigint>();
  for (const a of agentAddrs) {
    agents.push(normAllowance((await chain.read(contractId, "get_allowance", { agent: a })) as Record<string, unknown>));
    remaining.set(a, BigInt((await chain.read(contractId, "remaining_today", { agent: a })) as bigint));
  }
  const pending = ((await chain.read(contractId, "list_pending")) as Record<string, unknown>[]).map((r) => ({
    id: Number(r.id), agent: String(r.agent), merchant: String(r.merchant), amount: BigInt(r.amount as bigint),
    memo: String(r.memo), created_at: Number(r.created_at), day: Number(r.day), status: "Pending" as const,
  }));
  const payments = ((await chain.read(contractId, "recent_payments")) as Record<string, unknown>[]).map((p) => ({
    id: Number(p.id), agent: String(p.agent), merchant: String(p.merchant), amount: BigInt(p.amount as bigint),
    memo: String(p.memo), timestamp: Number(p.timestamp), approved_by_owner: Boolean(p.approved_by_owner),
  })).reverse();
  return { balance, totalPaid, paused: Boolean(cfg.paused), owner: String(cfg.owner), token: String(cfg.token), agents, remaining, pending, payments };
}

/** Runs a state-changing action in the current mode. */
async function act(label: string, demoFn: () => unknown, method: string, signer: string, args: Record<string, unknown>): Promise<unknown> {
  if (mode === "demo") {
    const r = demoFn();
    log(label + " (local demo)");
    return r;
  }
  const { result, hash } = await chain.invoke(contractId, signer, method, args);
  log(label + " on testnet", hash);
  return result;
}

// ---------- rendering ----------

function esc(s: string) { return s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]!)); }

function render(v: View) {
  $("stats").innerHTML = [
    ["Vault balance", formatAmount(v.balance)],
    ["Total paid out", formatAmount(v.totalPaid)],
    ["Status", v.paused ? '<span class="pill bad">Paused</span>' : '<span class="pill ok">Active</span>'],
    ["Agents", String(v.agents.length)],
    ["Pending approvals", String(v.pending.length)],
  ].map(([k, val]) => '<div class="stat"><span>' + k + "</span><b>" + val + "</b></div>").join("");
  $("btn-pause").textContent = v.paused ? "Unpause vault" : "Pause vault";
  ($("btn-pause") as HTMLButtonElement).dataset.paused = String(v.paused);

  $("agents").innerHTML = v.agents.length === 0 ? '<p class="empty">No agents yet.</p>' :
    "<table><tr><th>Agent</th><th>Limits</th><th>Left today</th><th>State</th></tr>" + v.agents.map((a) => {
      const left = v.remaining.get(a.agent) ?? 0n;
      const pct = a.daily_limit > 0n ? Number((left * 100n) / a.daily_limit) : 0;
      return "<tr><td><b>" + esc(a.label) + '</b><br><span class="mono" title="' + esc(a.agent) + '">' + short(a.agent) + "</span></td>" +
        "<td>≤ " + formatAmount(a.per_payment_limit) + " / payment<br>≤ " + formatAmount(a.daily_limit) + " / day" +
        (a.approval_above > 0n ? "<br>approval &gt; " + formatAmount(a.approval_above) : "") +
        "<br>" + (a.allow_any_merchant ? "any merchant" : a.merchants.length + " allowed merchant(s)") + "</td>" +
        "<td>" + formatAmount(left) + '<div class="bar"><i style="width:' + pct + '%"></i></div></td>' +
        "<td>" + (a.active ? '<span class="pill ok">active</span>' : '<span class="pill bad">revoked</span>') + "</td></tr>";
    }).join("") + "</table>";

  $("pending").innerHTML = v.pending.length === 0 ? '<p class="empty">Nothing waiting for approval.</p>' :
    "<table><tr><th>#</th><th>Agent → merchant</th><th>Amount</th><th></th></tr>" + v.pending.map((r) =>
      "<tr><td>" + r.id + '</td><td class="mono">' + short(r.agent) + " → " + short(r.merchant) + "<br>" + esc(r.memo) + "</td><td>" + formatAmount(r.amount) + "</td>" +
      '<td><button class="small" data-approve="' + r.id + '">Approve</button> <button class="small secondary" data-reject="' + r.id + '">Reject</button></td></tr>').join("") + "</table>";

  $("payments").innerHTML = v.payments.length === 0 ? '<p class="empty">No payments yet.</p>' :
    "<table><tr><th>#</th><th>Agent → merchant</th><th>Amount</th><th>Memo</th></tr>" + v.payments.map((p) =>
      "<tr><td>" + p.id + '</td><td class="mono">' + short(p.agent) + " → " + short(p.merchant) + "</td><td>" + formatAmount(p.amount) +
      (p.approved_by_owner ? ' <span class="pill warn">owner-approved</span>' : "") + "</td><td>" + esc(p.memo) + "</td></tr>").join("") + "</table>";
}

async function refresh() {
  try {
    render(await loadView());
  } catch (e) {
    log("Could not load vault: " + explain(e));
  }
}

function renderBanner() {
  const b = $("banner");
  if (mode === "demo") {
    b.className = "banner demo";
    b.textContent = "Local demo: the dashboard runs a faithful in-browser simulation of the contract rules. Nothing here is on-chain. Switch to Stellar testnet to use the deployed contract.";
    $("testnet-setup").classList.add("hidden");
  } else {
    b.className = "banner testnet";
    b.innerHTML = 'Stellar testnet: reads and writes go to the deployed Orbit Allowance contract through public RPC. Demo keys are generated in this browser and hold only free testnet XLM.' +
      (contractId ? ' Contract: <a class="mono" target="_blank" rel="noopener" href="' + chain.EXPLORER_CONTRACT + esc(contractId) + '">' + esc(contractId) + "</a>" : "");
    $("testnet-setup").classList.remove("hidden");
  }
}

function fillDefaults() {
  const ids = mode === "demo"
    ? DEMO
    : { owner: chain.pub(keys.owner), agent: chain.pub(keys.agent), merchant: chain.pub(keys.merchant), other: chain.pub(keys.other) };
  ($("al-agent") as HTMLInputElement).value = ids.agent;
  ($("pay-agent") as HTMLInputElement).value = ids.agent;
  ($("pay-merchant") as HTMLInputElement).value = ids.merchant;
  ($("al-merchants") as HTMLTextAreaElement).value = ids.merchant;
  if (mode === "testnet") {
    $("accounts").innerHTML = (["owner", "agent", "merchant", "other"] as const)
      .map((r) => "<div>" + r + ': <span class="mono">' + ids[r] + "</span></div>").join("");
  }
}

// ---------- wiring ----------

function val(id: string) { return ($(id) as HTMLInputElement).value.trim(); }

async function run(btn: string, fn: () => Promise<void>) {
  const b = $(btn) as HTMLButtonElement;
  b.disabled = true;
  try {
    await fn();
    await refresh();
  } catch (e) {
    log("✖ " + explain(e));
  } finally {
    b.disabled = false;
  }
}

function wire() {
  $("mode").addEventListener("change", async () => {
    mode = ($("mode") as HTMLSelectElement).value as Mode;
    renderBanner();
    fillDefaults();
    await refresh();
  });

  $("btn-connect").addEventListener("click", () => run("btn-connect", async () => {
    contractId = val("contract-id");
    localStorage.setItem("orbit-allowance-contract", contractId);
    renderBanner();
    log("Connected to " + contractId);
  }));

  $("btn-fund").addEventListener("click", () => run("btn-fund", async () => {
    for (const r of ["owner", "agent", "merchant", "other"] as const) {
      const funded = await chain.fundIfNeeded(chain.pub(keys[r]));
      log((funded ? "Funded " : "Already funded ") + r + " " + short(chain.pub(keys[r])));
    }
  }));

  $("btn-newkeys").addEventListener("click", () => run("btn-newkeys", async () => {
    const deployed = await chain.loadDeployedDemoKeys();
    if (deployed) {
      keys = deployed;
      fillDefaults();
      log("Using the testnet demo keys created by the deploy script");
      return;
    }
    chain.resetKeys();
    keys = chain.loadOrCreateKeys();
    fillDefaults();
    log("Created new testnet demo keys");
  }));

  $("btn-deposit").addEventListener("click", () => run("btn-deposit", async () => {
    const amount = parseAmount(val("deposit-amount"));
    await act("Deposit " + formatAmount(amount), () => sim.deposit(amount), "deposit", keys.owner, { from: chain.pub(keys.owner), amount });
  }));

  $("btn-withdraw").addEventListener("click", () => run("btn-withdraw", async () => {
    const amount = parseAmount(val("withdraw-amount"));
    const to = mode === "demo" ? DEMO.owner : chain.pub(keys.owner);
    await act("Withdraw " + formatAmount(amount), () => sim.withdraw(amount), "withdraw", keys.owner, { to, amount });
  }));

  $("btn-pause").addEventListener("click", () => run("btn-pause", async () => {
    const paused = ($("btn-pause") as HTMLButtonElement).dataset.paused !== "true";
    await act(paused ? "Pause vault" : "Unpause vault", () => sim.setPaused(paused), "set_paused", keys.owner, { paused });
  }));

  $("btn-allowance").addEventListener("click", () => run("btn-allowance", async () => {
    const agent = val("al-agent");
    const merchants = ($("al-merchants") as HTMLTextAreaElement).value.split(/\s+/).map((s) => s.trim()).filter(Boolean);
    const args = {
      agent, label: val("al-label"),
      per_payment_limit: parseAmount(val("al-per")), daily_limit: parseAmount(val("al-daily")),
      approval_above: val("al-approve") ? parseAmount(val("al-approve")) : 0n,
      allow_any_merchant: ($("al-any") as HTMLInputElement).checked,
      merchants: ($("al-any") as HTMLInputElement).checked ? [] : merchants,
      valid_from: 0n, valid_until: 0n,
    };
    await act("Saved allowance for " + short(agent), () => sim.setAllowance({ ...args, valid_from: 0, valid_until: 0 }), "set_allowance", keys.owner, args);
  }));

  $("btn-revoke").addEventListener("click", () => run("btn-revoke", async () => {
    const agent = val("al-agent");
    await act("Revoked " + short(agent), () => sim.revoke(agent), "revoke_agent", keys.owner, { agent });
  }));

  $("btn-preview").addEventListener("click", async () => {
    try {
      const agent = val("pay-agent"), merchant = val("pay-merchant"), amount = parseAmount(val("pay-amount"));
      let p: Preview;
      if (mode === "demo") p = sim.preview(agent, merchant, amount);
      else {
        const r = (await chain.read(contractId, "preview_pay", { agent, merchant, amount })) as Record<string, unknown>;
        p = { allowed: Boolean(r.allowed), needs_approval: Boolean(r.needs_approval), error_code: Number(r.error_code), remaining_today: BigInt(r.remaining_today as bigint) };
      }
      $("preview").innerHTML = p.allowed
        ? (p.needs_approval ? '<span class="pill warn">Allowed, needs owner approval</span>' : '<span class="pill ok">Allowed, pays instantly</span>')
        : '<span class="pill bad">Blocked: ' + esc(ERRORS[p.error_code] ?? String(p.error_code)) + "</span>";
      $("preview").innerHTML += ' <span class="hint">left today: ' + formatAmount(p.remaining_today) + "</span>";
    } catch (e) {
      $("preview").textContent = explain(e);
    }
  });

  $("btn-pay").addEventListener("click", () => run("btn-pay", async () => {
    const agent = val("pay-agent"), merchant = val("pay-merchant"), amount = parseAmount(val("pay-amount")), memo = val("pay-memo");
    const r = (await act("Agent payment " + formatAmount(amount) + " → " + short(merchant), () => sim.pay(agent, merchant, amount, memo), "pay", keys.agent, { agent, merchant, amount, memo })) as { executed: boolean; id: number } | undefined;
    if (r && typeof r === "object" && "executed" in r) {
      log(r.executed ? "Paid instantly (payment #" + r.id + ")" : "Queued for owner approval (request #" + r.id + ")");
    }
  }));

  document.body.addEventListener("click", (ev) => {
    const t = ev.target as HTMLElement;
    const ap = t.dataset?.approve, rj = t.dataset?.reject;
    if (ap) run("btn-pay", async () => { const id = BigInt(ap); await act("Approved request #" + ap, () => sim.approve(Number(ap)), "approve", keys.owner, { request_id: id }); });
    if (rj) run("btn-pay", async () => { const id = BigInt(rj); await act("Rejected request #" + rj, () => sim.reject(Number(rj)), "reject", keys.owner, { request_id: id }); });
  });
}

async function boot() {
  for (const id of ["pay-amount", "pay-merchant", "pay-agent"]) {
    $(id).addEventListener("input", () => { $("preview").innerHTML = ""; });
  }
  try {
    const cfg = await fetch("/config.json").then((r) => (r.ok ? r.json() : null));
    if (cfg?.contractId && !contractId) contractId = cfg.contractId;
  } catch { /* optional */ }
  const deployed = await chain.loadDeployedDemoKeys();
  if (deployed) keys = deployed;
  ($("contract-id") as HTMLInputElement).value = contractId;
  renderBanner();
  fillDefaults();
  wire();
  log("Orbit Allowance ready");
  await refresh();
}

boot();
