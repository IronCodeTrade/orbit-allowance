// Local simulation of the Orbit Allowance contract, used by the "Local demo" mode.
// It mirrors the rules in contracts/orbit-allowance/src/lib.rs so the dashboard can be
// tried without a wallet or network. It is NOT on-chain; the Testnet mode talks to the real contract.

export const DAY = 86_400;
export const UNIT = 10_000_000n; // 7 decimals

export const ERRORS: Record<number, string> = {
  1: "Already initialized",
  2: "Not initialized",
  3: "Vault is paused",
  4: "Amount must be positive",
  5: "Agent has no allowance",
  6: "Agent is revoked",
  7: "Allowance is not valid yet",
  8: "Allowance has expired",
  9: "Over the per-payment limit",
  10: "Over the daily limit",
  11: "Merchant is not on the allowlist",
  12: "Vault balance is too low",
  13: "Too many merchants",
  14: "Text is too long",
  15: "Invalid validity window",
  16: "Invalid limits",
  17: "Request not found",
  18: "Request is not pending",
  19: "Too many agents",
};

export class PolicyError extends Error {
  code: number;
  constructor(code: number) {
    super(ERRORS[code] ?? "Error " + code);
    this.code = code;
  }
}

export interface Allowance {
  agent: string;
  label: string;
  per_payment_limit: bigint;
  daily_limit: bigint;
  approval_above: bigint;
  allow_any_merchant: boolean;
  merchants: string[];
  valid_from: number;
  valid_until: number;
  active: boolean;
  total_spent: bigint;
  payments_count: number;
}

export interface DayUsage { day: number; spent: bigint; reserved: bigint }
export type RequestStatus = "Pending" | "Approved" | "Rejected" | "Cancelled";
export interface PaymentRequest {
  id: number; agent: string; merchant: string; amount: bigint; memo: string;
  created_at: number; day: number; status: RequestStatus;
}
export interface PaymentRecord {
  id: number; agent: string; merchant: string; amount: bigint; memo: string;
  timestamp: number; approved_by_owner: boolean;
}
export interface Preview { allowed: boolean; needs_approval: boolean; error_code: number; remaining_today: bigint }

export class SimVault {
  paused = false;
  balance = 0n;
  totalPaid = 0n;
  now: number;
  allowances = new Map<string, Allowance>();
  usage = new Map<string, DayUsage>();
  requests: PaymentRequest[] = [];
  payments: PaymentRecord[] = [];
  private nextReq = 1;
  private nextPay = 1;

  owner: string;
  token: string;
  constructor(owner: string, token: string, now = Math.floor(Date.now() / 1000)) {
    this.owner = owner;
    this.token = token;
    this.now = now;
  }

  private day() { return Math.floor(this.now / DAY); }

  deposit(amount: bigint) {
    if (amount <= 0n) throw new PolicyError(4);
    this.balance += amount;
  }

  withdraw(amount: bigint) {
    if (amount <= 0n) throw new PolicyError(4);
    if (this.balance < amount) throw new PolicyError(12);
    this.balance -= amount;
  }

  setPaused(p: boolean) { this.paused = p; }

  setAllowance(a: Omit<Allowance, "active" | "total_spent" | "payments_count">) {
    if (a.per_payment_limit <= 0n || a.daily_limit <= 0n || a.per_payment_limit > a.daily_limit || a.approval_above < 0n) throw new PolicyError(16);
    if (a.valid_until !== 0 && a.valid_from !== 0 && a.valid_until <= a.valid_from) throw new PolicyError(15);
    if (a.merchants.length > 50) throw new PolicyError(13);
    const prev = this.allowances.get(a.agent);
    this.allowances.set(a.agent, { ...a, merchants: [...a.merchants], active: true, total_spent: prev?.total_spent ?? 0n, payments_count: prev?.payments_count ?? 0 });
  }

  revoke(agent: string) {
    const a = this.allowances.get(agent);
    if (!a) throw new PolicyError(5);
    a.active = false;
  }

  getUsage(agent: string): DayUsage {
    const u = this.usage.get(agent);
    const d = this.day();
    return u && u.day === d ? u : { day: d, spent: 0n, reserved: 0n };
  }

  remainingToday(agent: string): bigint {
    const a = this.allowances.get(agent);
    if (!a) throw new PolicyError(5);
    const u = this.getUsage(agent);
    const r = a.daily_limit - u.spent - u.reserved;
    return r > 0n ? r : 0n;
  }

  private check(agent: string, merchant: string, amount: bigint): boolean {
    if (this.paused) throw new PolicyError(3);
    if (amount <= 0n) throw new PolicyError(4);
    const a = this.allowances.get(agent);
    if (!a) throw new PolicyError(5);
    if (!a.active) throw new PolicyError(6);
    if (a.valid_from !== 0 && this.now < a.valid_from) throw new PolicyError(7);
    if (a.valid_until !== 0 && this.now > a.valid_until) throw new PolicyError(8);
    if (amount > a.per_payment_limit) throw new PolicyError(9);
    if (!a.allow_any_merchant && !a.merchants.includes(merchant)) throw new PolicyError(11);
    const u = this.getUsage(agent);
    if (u.spent + u.reserved + amount > a.daily_limit) throw new PolicyError(10);
    return a.approval_above > 0n && amount > a.approval_above;
  }

  preview(agent: string, merchant: string, amount: bigint): Preview {
    let remaining = 0n;
    try { remaining = this.remainingToday(agent); } catch { /* unknown agent */ }
    try {
      const needs = this.check(agent, merchant, amount);
      if (!needs && this.balance < amount) return { allowed: false, needs_approval: false, error_code: 12, remaining_today: remaining };
      return { allowed: true, needs_approval: needs, error_code: 0, remaining_today: remaining };
    } catch (e) {
      return { allowed: false, needs_approval: false, error_code: e instanceof PolicyError ? e.code : 0, remaining_today: remaining };
    }
  }

  private execute(agent: string, merchant: string, amount: bigint, memo: string, approved: boolean): number {
    if (this.balance < amount) throw new PolicyError(12);
    this.balance -= amount;
    const a = this.allowances.get(agent)!;
    a.total_spent += amount;
    a.payments_count += 1;
    this.totalPaid += amount;
    const id = this.nextPay++;
    this.payments.push({ id, agent, merchant, amount, memo, timestamp: this.now, approved_by_owner: approved });
    if (this.payments.length > 100) this.payments.shift();
    return id;
  }

  pay(agent: string, merchant: string, amount: bigint, memo: string): { executed: boolean; id: number } {
    if (memo.length > 64) throw new PolicyError(14);
    const needs = this.check(agent, merchant, amount);
    const u = { ...this.getUsage(agent) };
    if (needs) {
      const id = this.nextReq++;
      this.requests.push({ id, agent, merchant, amount, memo, created_at: this.now, day: this.day(), status: "Pending" });
      u.reserved += amount;
      this.usage.set(agent, u);
      return { executed: false, id };
    }
    const id = this.execute(agent, merchant, amount, memo, false);
    u.spent += amount;
    this.usage.set(agent, u);
    return { executed: true, id };
  }

  private pending(id: number): PaymentRequest {
    const r = this.requests.find((x) => x.id === id);
    if (!r) throw new PolicyError(17);
    if (r.status !== "Pending") throw new PolicyError(18);
    return r;
  }

  approve(id: number): number {
    const r = this.pending(id);
    if (this.paused) throw new PolicyError(3);
    const a = this.allowances.get(r.agent);
    if (!a) throw new PolicyError(5);
    if (!a.active) throw new PolicyError(6);
    if (a.valid_until !== 0 && this.now > a.valid_until) throw new PolicyError(8);
    const pid = this.execute(r.agent, r.merchant, r.amount, r.memo, true);
    const u = { ...this.getUsage(r.agent) };
    if (r.day === u.day) u.reserved -= r.amount;
    u.spent += r.amount;
    this.usage.set(r.agent, u);
    r.status = "Approved";
    return pid;
  }

  private close(id: number, status: RequestStatus) {
    const r = this.pending(id);
    const u = { ...this.getUsage(r.agent) };
    if (r.day === u.day && u.reserved >= r.amount) {
      u.reserved -= r.amount;
      this.usage.set(r.agent, u);
    }
    r.status = status;
  }

  reject(id: number) { this.close(id, "Rejected"); }

  cancel(agent: string, id: number) {
    const r = this.requests.find((x) => x.id === id);
    if (!r || r.agent !== agent) throw new PolicyError(17);
    this.close(id, "Cancelled");
  }

  listPending() { return this.requests.filter((r) => r.status === "Pending"); }
  listAgents() { return [...this.allowances.values()]; }
}

export function parseAmount(s: string): bigint {
  const t = s.trim().replace(",", ".");
  if (!/^\d+(\.\d{1,7})?$/.test(t)) throw new Error("Enter a positive amount with up to 7 decimals");
  const [w, f = ""] = t.split(".");
  return BigInt(w) * UNIT + BigInt((f + "0000000").slice(0, 7));
}

export function formatAmount(v: bigint): string {
  const neg = v < 0n;
  const a = neg ? -v : v;
  const w = a / UNIT;
  const f = (a % UNIT).toString().padStart(7, "0").replace(/0+$/, "");
  return (neg ? "-" : "") + w.toString() + (f ? "." + f : "");
}
