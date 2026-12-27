use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    token, vec, Address, Env, String,
};

const UNIT: i128 = 10_000_000; // 1 token with 7 decimals

struct F<'a> {
    env: Env,
    c: OrbitAllowanceClient<'a>,
    token: token::Client<'a>,
    owner: Address,
    agent: Address,
    shop: Address,
    other: Address,
}

fn setup<'a>() -> F<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_800_000_000);
    let issuer = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(issuer);
    let token_addr = sac.address();
    let owner = Address::generate(&env);
    let agent = Address::generate(&env);
    let shop = Address::generate(&env);
    let other = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_addr).mint(&owner, &(1_000 * UNIT));
    let id = env.register(OrbitAllowance, ());
    let c = OrbitAllowanceClient::new(&env, &id);
    c.initialize(&owner, &token_addr);
    let token = token::Client::new(&env, &token_addr);
    F { env, c, token, owner, agent, shop, other }
}

fn fund_and_allow(f: &F, allow_any: bool) {
    f.c.deposit(&f.owner, &(500 * UNIT));
    let merchants = if allow_any { vec![&f.env] } else { vec![&f.env, f.shop.clone()] };
    f.c.set_allowance(
        &f.agent,
        &String::from_str(&f.env, "invoice-bot"),
        &(20 * UNIT),
        &(50 * UNIT),
        &(10 * UNIT),
        &allow_any,
        &merchants,
        &0,
        &0,
    );
}

fn memo(f: &F) -> String {
    String::from_str(&f.env, "api credits")
}

#[test]
fn initialize_once_and_deposit() {
    let f = setup();
    assert_eq!(f.c.get_config().owner, f.owner);
    assert_eq!(
        f.c.try_initialize(&f.owner, &f.token.address),
        Err(Ok(Error::AlreadyInitialized))
    );
    f.c.deposit(&f.owner, &(100 * UNIT));
    assert_eq!(f.c.vault_balance(), 100 * UNIT);
    assert_eq!(f.token.balance(&f.owner), 900 * UNIT);
    assert_eq!(f.c.try_deposit(&f.owner, &0), Err(Ok(Error::InvalidAmount)));
}

#[test]
fn agent_pays_allowed_merchant() {
    let f = setup();
    fund_and_allow(&f, false);
    let r = f.c.pay(&f.agent, &f.shop, &(5 * UNIT), &memo(&f));
    assert!(r.executed);
    assert_eq!(r.id, 1);
    assert_eq!(f.token.balance(&f.shop), 5 * UNIT);
    assert_eq!(f.c.vault_balance(), 495 * UNIT);
    assert_eq!(f.c.remaining_today(&f.agent), 45 * UNIT);
    let a = f.c.get_allowance(&f.agent);
    assert_eq!(a.total_spent, 5 * UNIT);
    assert_eq!(a.payments_count, 1);
    let recent = f.c.recent_payments();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent.get(0).unwrap().memo, memo(&f));
    assert_eq!(f.c.total_paid(), 5 * UNIT);
}

#[test]
fn rejects_unknown_merchant_and_limits() {
    let f = setup();
    fund_and_allow(&f, false);
    assert_eq!(
        f.c.try_pay(&f.agent, &f.other, &UNIT, &memo(&f)),
        Err(Ok(Error::MerchantNotAllowed))
    );
    assert_eq!(
        f.c.try_pay(&f.agent, &f.shop, &(21 * UNIT), &memo(&f)),
        Err(Ok(Error::OverPerPaymentLimit))
    );
    assert_eq!(
        f.c.try_pay(&f.agent, &f.shop, &0, &memo(&f)),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(f.token.balance(&f.other), 0);
}

#[test]
fn daily_limit_resets_next_day() {
    let f = setup();
    fund_and_allow(&f, false);
    for _ in 0..5 {
        f.c.pay(&f.agent, &f.shop, &(10 * UNIT), &memo(&f));
    }
    assert_eq!(f.c.remaining_today(&f.agent), 0);
    assert_eq!(
        f.c.try_pay(&f.agent, &f.shop, &UNIT, &memo(&f)),
        Err(Ok(Error::OverDailyLimit))
    );
    f.env.ledger().with_mut(|l| l.timestamp += DAY);
    assert_eq!(f.c.remaining_today(&f.agent), 50 * UNIT);
    f.c.pay(&f.agent, &f.shop, &UNIT, &memo(&f));
    assert_eq!(f.token.balance(&f.shop), 51 * UNIT);
}

#[test]
fn large_payment_waits_for_owner_approval() {
    let f = setup();
    fund_and_allow(&f, false);
    let r = f.c.pay(&f.agent, &f.shop, &(15 * UNIT), &memo(&f));
    assert!(!r.executed);
    assert_eq!(f.token.balance(&f.shop), 0);
    // Reserved against the daily limit while pending.
    assert_eq!(f.c.remaining_today(&f.agent), 35 * UNIT);
    assert_eq!(f.c.list_pending().len(), 1);

    let pid = f.c.approve(&r.id);
    assert_eq!(pid, 1);
    assert_eq!(f.token.balance(&f.shop), 15 * UNIT);
    assert_eq!(f.c.remaining_today(&f.agent), 35 * UNIT);
    assert_eq!(f.c.list_pending().len(), 0);
    assert!(f.c.get_payment(&pid).unwrap().approved_by_owner);
    assert_eq!(f.c.get_request(&r.id).status, RequestStatus::Approved);
    assert_eq!(
        f.c.try_approve(&r.id),
        Err(Ok(Error::RequestNotPending))
    );
}

#[test]
fn reject_and_cancel_free_reserved_budget() {
    let f = setup();
    fund_and_allow(&f, false);
    let r1 = f.c.pay(&f.agent, &f.shop, &(15 * UNIT), &memo(&f));
    let r2 = f.c.pay(&f.agent, &f.shop, &(15 * UNIT), &memo(&f));
    assert_eq!(f.c.remaining_today(&f.agent), 20 * UNIT);
    f.c.reject(&r1.id);
    assert_eq!(f.c.remaining_today(&f.agent), 35 * UNIT);
    f.c.cancel(&f.agent, &r2.id);
    assert_eq!(f.c.remaining_today(&f.agent), 50 * UNIT);
    assert_eq!(f.c.get_request(&r2.id).status, RequestStatus::Cancelled);
    assert_eq!(f.c.list_pending().len(), 0);
    assert_eq!(f.token.balance(&f.shop), 0);
}

#[test]
fn revoked_agent_and_pause_block_payments() {
    let f = setup();
    fund_and_allow(&f, false);
    f.c.set_paused(&true);
    assert_eq!(
        f.c.try_pay(&f.agent, &f.shop, &UNIT, &memo(&f)),
        Err(Ok(Error::Paused))
    );
    f.c.set_paused(&false);
    let r = f.c.pay(&f.agent, &f.shop, &(15 * UNIT), &memo(&f));
    f.c.revoke_agent(&f.agent);
    assert_eq!(
        f.c.try_pay(&f.agent, &f.shop, &UNIT, &memo(&f)),
        Err(Ok(Error::AgentRevoked))
    );
    // A pending request from a revoked agent cannot be approved.
    assert_eq!(f.c.try_approve(&r.id), Err(Ok(Error::AgentRevoked)));
}

#[test]
fn validity_window_is_enforced() {
    let f = setup();
    f.c.deposit(&f.owner, &(100 * UNIT));
    let now = f.env.ledger().timestamp();
    f.c.set_allowance(
        &f.agent,
        &String::from_str(&f.env, "temp"),
        &(10 * UNIT),
        &(10 * UNIT),
        &0,
        &true,
        &vec![&f.env],
        &(now + 100),
        &(now + 200),
    );
    assert_eq!(
        f.c.try_pay(&f.agent, &f.other, &UNIT, &memo(&f)),
        Err(Ok(Error::NotYetValid))
    );
    f.env.ledger().with_mut(|l| l.timestamp = now + 150);
    f.c.pay(&f.agent, &f.other, &UNIT, &memo(&f));
    f.env.ledger().with_mut(|l| l.timestamp = now + 201);
    assert_eq!(
        f.c.try_pay(&f.agent, &f.other, &UNIT, &memo(&f)),
        Err(Ok(Error::Expired))
    );
}

#[test]
fn preview_matches_pay_outcome() {
    let f = setup();
    fund_and_allow(&f, false);
    let ok = f.c.preview_pay(&f.agent, &f.shop, &(5 * UNIT));
    assert!(ok.allowed && !ok.needs_approval && ok.error_code == 0);
    let big = f.c.preview_pay(&f.agent, &f.shop, &(15 * UNIT));
    assert!(big.allowed && big.needs_approval);
    let bad = f.c.preview_pay(&f.agent, &f.other, &UNIT);
    assert!(!bad.allowed && bad.error_code == Error::MerchantNotAllowed as u32);
    let unknown = Address::generate(&f.env);
    let none = f.c.preview_pay(&unknown, &f.shop, &UNIT);
    assert_eq!(none.error_code, Error::AgentNotFound as u32);
    // preview never changes state
    assert_eq!(f.c.vault_balance(), 500 * UNIT);
}

#[test]
fn vault_cannot_overspend_and_owner_can_withdraw() {
    let f = setup();
    f.c.deposit(&f.owner, &(3 * UNIT));
    f.c.set_allowance(
        &f.agent,
        &String::from_str(&f.env, "bot"),
        &(20 * UNIT),
        &(50 * UNIT),
        &0,
        &true,
        &vec![&f.env],
        &0,
        &0,
    );
    assert_eq!(
        f.c.try_pay(&f.agent, &f.shop, &(5 * UNIT), &memo(&f)),
        Err(Ok(Error::InsufficientVaultBalance))
    );
    f.c.withdraw(&f.owner, &(3 * UNIT));
    assert_eq!(f.c.vault_balance(), 0);
    assert_eq!(
        f.c.try_withdraw(&f.owner, &UNIT),
        Err(Ok(Error::InsufficientVaultBalance))
    );
}

#[test]
fn invalid_allowance_settings_are_rejected() {
    let f = setup();
    let label = String::from_str(&f.env, "x");
    assert_eq!(
        f.c.try_set_allowance(&f.agent, &label, &(30 * UNIT), &(10 * UNIT), &0, &true, &vec![&f.env], &0, &0),
        Err(Ok(Error::InvalidLimits))
    );
    assert_eq!(
        f.c.try_set_allowance(&f.agent, &label, &UNIT, &(10 * UNIT), &0, &true, &vec![&f.env], &500, &400),
        Err(Ok(Error::InvalidWindow))
    );
    assert_eq!(f.c.list_agents().len(), 0);
}

#[test]
fn unknown_agent_cannot_pay() {
    let f = setup();
    f.c.deposit(&f.owner, &(10 * UNIT));
    assert_eq!(
        f.c.try_pay(&f.other, &f.shop, &UNIT, &memo(&f)),
        Err(Ok(Error::AgentNotFound))
    );
}
