import { test } from "node:test";
import assert from "node:assert/strict";
import { SimVault, PolicyError, parseAmount, formatAmount, UNIT, DAY } from "./sim.ts";

const OWNER = "GOWNER", AGENT = "GAGENT", SHOP = "GSHOP", OTHER = "GOTHER";
const U = (n: number) => BigInt(n) * UNIT;

function setup(allowAny = false) {
  const v = new SimVault(OWNER, "CTOKEN", 1_800_000_000);
  v.deposit(U(500));
  v.setAllowance({ agent: AGENT, label: "invoice-bot", per_payment_limit: U(20), daily_limit: U(50), approval_above: U(10), allow_any_merchant: allowAny, merchants: allowAny ? [] : [SHOP], valid_from: 0, valid_until: 0 });
  return v;
}

test("agent pays allowed merchant", () => {
  const v = setup();
  const r = v.pay(AGENT, SHOP, U(5), "api");
  assert.equal(r.executed, true);
  assert.equal(v.balance, U(495));
  assert.equal(v.remainingToday(AGENT), U(45));
  assert.equal(v.payments.length, 1);
});

test("policy rejections", () => {
  const v = setup();
  assert.throws(() => v.pay(AGENT, OTHER, U(1), ""), (e: unknown) => e instanceof PolicyError && e.code === 11);
  assert.throws(() => v.pay(AGENT, SHOP, U(21), ""), (e: unknown) => e instanceof PolicyError && e.code === 9);
  assert.throws(() => v.pay(OTHER, SHOP, U(1), ""), (e: unknown) => e instanceof PolicyError && e.code === 5);
});

test("daily limit and reset", () => {
  const v = setup();
  for (let i = 0; i < 5; i++) v.pay(AGENT, SHOP, U(10), "");
  assert.throws(() => v.pay(AGENT, SHOP, U(1), ""), (e: unknown) => e instanceof PolicyError && e.code === 10);
  v.now += DAY;
  assert.equal(v.remainingToday(AGENT), U(50));
});

test("approval flow reserves and releases budget", () => {
  const v = setup();
  const r = v.pay(AGENT, SHOP, U(15), "big");
  assert.equal(r.executed, false);
  assert.equal(v.remainingToday(AGENT), U(35));
  v.approve(r.id);
  assert.equal(v.balance, U(485));
  assert.equal(v.remainingToday(AGENT), U(35));
  assert.equal(v.payments[0].approved_by_owner, true);
  assert.throws(() => v.approve(r.id), (e: unknown) => e instanceof PolicyError && e.code === 18);

  const r2 = v.pay(AGENT, SHOP, U(15), "");
  v.reject(r2.id);
  assert.equal(v.remainingToday(AGENT), U(35));
  const r3 = v.pay(AGENT, SHOP, U(15), "");
  v.cancel(AGENT, r3.id);
  assert.equal(v.remainingToday(AGENT), U(35));
});

test("pause and revoke block", () => {
  const v = setup();
  v.setPaused(true);
  assert.throws(() => v.pay(AGENT, SHOP, U(1), ""), (e: unknown) => e instanceof PolicyError && e.code === 3);
  v.setPaused(false);
  const r = v.pay(AGENT, SHOP, U(15), "");
  v.revoke(AGENT);
  assert.throws(() => v.approve(r.id), (e: unknown) => e instanceof PolicyError && e.code === 6);
});

test("preview mirrors pay", () => {
  const v = setup();
  assert.deepEqual(v.preview(AGENT, SHOP, U(5)), { allowed: true, needs_approval: false, error_code: 0, remaining_today: U(50) });
  assert.equal(v.preview(AGENT, SHOP, U(15)).needs_approval, true);
  assert.equal(v.preview(AGENT, OTHER, U(1)).error_code, 11);
});

test("amount parsing", () => {
  assert.equal(parseAmount("1.5"), 15_000_000n);
  assert.equal(parseAmount("0,0000001"), 1n);
  assert.equal(formatAmount(15_000_000n), "1.5");
  assert.equal(formatAmount(U(42)), "42");
  assert.throws(() => parseAmount("1.12345678"));
});
