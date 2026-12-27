#![no_std]
//! Orbit Allowance: a spending-policy vault for AI agents and team members on Stellar.
//!
//! An owner funds the vault with one Stellar token (XLM or any SEP-41 token such as USDC).
//! The owner then grants allowances to agents: each allowance has a per-payment cap,
//! a daily cap, an optional merchant allowlist, a validity window, and an optional
//! "needs owner approval above" threshold. An agent can only move funds within its
//! allowance, and the owner can pause everything or revoke any agent instantly.

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env, String,
    Vec,
};

const DAY: u64 = 86_400;
const MAX_MERCHANTS: u32 = 50;
const MAX_MEMO_LEN: u32 = 64;
const MAX_LIST: u32 = 100;
/// Storage TTL is bumped on every touch (about 30 days of ledgers).
const TTL_THRESHOLD: u32 = 17_280 * 7;
const TTL_EXTEND: u32 = 17_280 * 30;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Paused = 3,
    InvalidAmount = 4,
    AgentNotFound = 5,
    AgentRevoked = 6,
    NotYetValid = 7,
    Expired = 8,
    OverPerPaymentLimit = 9,
    OverDailyLimit = 10,
    MerchantNotAllowed = 11,
    InsufficientVaultBalance = 12,
    TooManyMerchants = 13,
    MemoTooLong = 14,
    InvalidWindow = 15,
    InvalidLimits = 16,
    RequestNotFound = 17,
    RequestNotPending = 18,
    ListTooLong = 19,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub owner: Address,
    pub token: Address,
    pub paused: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Allowance {
    pub agent: Address,
    /// Human label, e.g. "invoice-bot".
    pub label: String,
    pub per_payment_limit: i128,
    pub daily_limit: i128,
    /// Payments strictly above this amount wait for the owner. 0 = never require approval.
    pub approval_above: i128,
    /// If true, the agent may pay any address; otherwise only merchants.
    pub allow_any_merchant: bool,
    pub merchants: Vec<Address>,
    /// Unix seconds; 0 = immediately.
    pub valid_from: u64,
    /// Unix seconds; 0 = no expiry.
    pub valid_until: u64,
    pub active: bool,
    pub total_spent: i128,
    pub payments_count: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DayUsage {
    pub day: u64,
    pub spent: i128,
    /// Amount locked by pending approval requests created today.
    pub reserved: i128,
}

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum RequestStatus {
    Pending = 0,
    Approved = 1,
    Rejected = 2,
    Cancelled = 3,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRequest {
    pub id: u64,
    pub agent: Address,
    pub merchant: Address,
    pub amount: i128,
    pub memo: String,
    pub created_at: u64,
    pub day: u64,
    pub status: RequestStatus,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaymentRecord {
    pub id: u64,
    pub agent: Address,
    pub merchant: Address,
    pub amount: i128,
    pub memo: String,
    pub timestamp: u64,
    /// True if the payment went through the owner-approval flow.
    pub approved_by_owner: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayResult {
    /// True when the payment was executed immediately.
    pub executed: bool,
    /// Payment id when executed, request id when queued.
    pub id: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preview {
    pub allowed: bool,
    pub needs_approval: bool,
    /// 0 when allowed, otherwise the Error code that would be raised.
    pub error_code: u32,
    pub remaining_today: i128,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Config,
    Agents,
    Allowance(Address),
    Usage(Address),
    NextRequestId,
    Request(u64),
    PendingIds,
    NextPaymentId,
    Payment(u64),
    RecentPayments,
    TotalPaid,
}

#[contractevent]
pub struct Initialized {
    #[topic]
    pub owner: Address,
    pub token: Address,
}

#[contractevent]
pub struct Deposited {
    #[topic]
    pub from: Address,
    pub amount: i128,
}

#[contractevent]
pub struct Withdrawn {
    #[topic]
    pub to: Address,
    pub amount: i128,
}

#[contractevent]
pub struct PausedSet {
    pub paused: bool,
}

#[contractevent]
pub struct AllowanceSet {
    #[topic]
    pub agent: Address,
    pub daily_limit: i128,
    pub per_payment_limit: i128,
}

#[contractevent]
pub struct AgentRevoked {
    #[topic]
    pub agent: Address,
}

#[contractevent]
pub struct Paid {
    #[topic]
    pub agent: Address,
    #[topic]
    pub merchant: Address,
    pub amount: i128,
    pub payment_id: u64,
}

#[contractevent]
pub struct ApprovalRequested {
    #[topic]
    pub agent: Address,
    #[topic]
    pub merchant: Address,
    pub amount: i128,
    pub request_id: u64,
}

#[contractevent]
pub struct RequestResolved {
    #[topic]
    pub request_id: u64,
    pub status: RequestStatus,
}

#[contractevent]
pub struct OwnershipTransferred {
    #[topic]
    pub new_owner: Address,
}

fn config(env: &Env) -> Result<Config, Error> {
    env.storage()
        .instance()
        .get(&DataKey::Config)
        .ok_or(Error::NotInitialized)
}

fn require_owner(env: &Env) -> Result<Config, Error> {
    let c = config(env)?;
    c.owner.require_auth();
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND);
    Ok(c)
}

fn bump<K: soroban_sdk::IntoVal<Env, soroban_sdk::Val>>(env: &Env, key: &K) {
    if env.storage().persistent().has(key) {
        env.storage()
            .persistent()
            .extend_ttl(key, TTL_THRESHOLD, TTL_EXTEND);
    }
}

fn load_allowance(env: &Env, agent: &Address) -> Result<Allowance, Error> {
    let key = DataKey::Allowance(agent.clone());
    let a: Allowance = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::AgentNotFound)?;
    bump(env, &key);
    Ok(a)
}

fn today(env: &Env) -> u64 {
    env.ledger().timestamp() / DAY
}

fn usage(env: &Env, agent: &Address) -> DayUsage {
    let key = DataKey::Usage(agent.clone());
    let d = today(env);
    let u: Option<DayUsage> = env.storage().persistent().get(&key);
    match u {
        Some(u) if u.day == d => u,
        _ => DayUsage {
            day: d,
            spent: 0,
            reserved: 0,
        },
    }
}

fn save_usage(env: &Env, agent: &Address, u: &DayUsage) {
    let key = DataKey::Usage(agent.clone());
    env.storage().persistent().set(&key, u);
    bump(env, &key);
}

fn push_unique(list: &mut Vec<Address>, a: &Address) {
    if !list.contains(a) {
        list.push_back(a.clone());
    }
}

fn agents(env: &Env) -> Vec<Address> {
    env.storage()
        .persistent()
        .get(&DataKey::Agents)
        .unwrap_or(Vec::new(env))
}

fn pending_ids(env: &Env) -> Vec<u64> {
    env.storage()
        .persistent()
        .get(&DataKey::PendingIds)
        .unwrap_or(Vec::new(env))
}

fn remove_pending(env: &Env, id: u64) {
    let ids = pending_ids(env);
    let mut out = Vec::new(env);
    for x in ids.iter() {
        if x != id {
            out.push_back(x);
        }
    }
    env.storage().persistent().set(&DataKey::PendingIds, &out);
}

fn vault_balance(env: &Env, c: &Config) -> i128 {
    token::Client::new(env, &c.token).balance(&env.current_contract_address())
}

/// Checks policy for amount to merchant. Returns Ok(needs_approval) or the blocking error.
fn check_policy(
    env: &Env,
    c: &Config,
    a: &Allowance,
    merchant: &Address,
    amount: i128,
) -> Result<bool, Error> {
    if c.paused {
        return Err(Error::Paused);
    }
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    if !a.active {
        return Err(Error::AgentRevoked);
    }
    let now = env.ledger().timestamp();
    if a.valid_from != 0 && now < a.valid_from {
        return Err(Error::NotYetValid);
    }
    if a.valid_until != 0 && now > a.valid_until {
        return Err(Error::Expired);
    }
    if amount > a.per_payment_limit {
        return Err(Error::OverPerPaymentLimit);
    }
    if !a.allow_any_merchant && !a.merchants.contains(merchant) {
        return Err(Error::MerchantNotAllowed);
    }
    let u = usage(env, &a.agent);
    let used = u.spent.checked_add(u.reserved).ok_or(Error::OverDailyLimit)?;
    if used.checked_add(amount).ok_or(Error::OverDailyLimit)? > a.daily_limit {
        return Err(Error::OverDailyLimit);
    }
    Ok(a.approval_above > 0 && amount > a.approval_above)
}

fn execute_payment(
    env: &Env,
    c: &Config,
    a: &mut Allowance,
    merchant: &Address,
    amount: i128,
    memo: String,
    approved_by_owner: bool,
) -> Result<u64, Error> {
    if vault_balance(env, c) < amount {
        return Err(Error::InsufficientVaultBalance);
    }
    token::Client::new(env, &c.token).transfer(
        &env.current_contract_address(),
        merchant,
        &amount,
    );

    let id: u64 = env
        .storage()
        .instance()
        .get(&DataKey::NextPaymentId)
        .unwrap_or(1);
    env.storage()
        .instance()
        .set(&DataKey::NextPaymentId, &(id + 1));

    let rec = PaymentRecord {
        id,
        agent: a.agent.clone(),
        merchant: merchant.clone(),
        amount,
        memo,
        timestamp: env.ledger().timestamp(),
        approved_by_owner,
    };
    let pkey = DataKey::Payment(id);
    env.storage().persistent().set(&pkey, &rec);
    bump(env, &pkey);

    let mut recent: Vec<u64> = env
        .storage()
        .persistent()
        .get(&DataKey::RecentPayments)
        .unwrap_or(Vec::new(env));
    recent.push_back(id);
    while recent.len() > MAX_LIST {
        recent.pop_front();
    }
    env.storage()
        .persistent()
        .set(&DataKey::RecentPayments, &recent);

    let total: i128 = env
        .storage()
        .instance()
        .get(&DataKey::TotalPaid)
        .unwrap_or(0);
    env.storage()
        .instance()
        .set(&DataKey::TotalPaid, &(total + amount));

    a.total_spent += amount;
    a.payments_count += 1;
    env.storage()
        .persistent()
        .set(&DataKey::Allowance(a.agent.clone()), a);

    Paid {
        agent: a.agent.clone(),
        merchant: merchant.clone(),
        amount,
        payment_id: id,
    }
    .publish(env);
    Ok(id)
}

fn load_request(env: &Env, id: u64) -> Result<PaymentRequest, Error> {
    let key = DataKey::Request(id);
    let r = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::RequestNotFound)?;
    bump(env, &key);
    Ok(r)
}

fn save_request(env: &Env, r: &PaymentRequest) {
    let key = DataKey::Request(r.id);
    env.storage().persistent().set(&key, r);
    bump(env, &key);
}

#[contract]
pub struct OrbitAllowance;

#[contractimpl]
impl OrbitAllowance {
    /// Sets the owner and the single token this vault holds. Can be called once.
    pub fn initialize(env: Env, owner: Address, token: Address) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Config) {
            return Err(Error::AlreadyInitialized);
        }
        owner.require_auth();
        let c = Config {
            owner: owner.clone(),
            token: token.clone(),
            paused: false,
        };
        env.storage().instance().set(&DataKey::Config, &c);
        Initialized { owner, token }.publish(&env);
        Ok(())
    }

    /// Anyone may top up the vault.
    pub fn deposit(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        let c = config(&env)?;
        from.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        token::Client::new(&env, &c.token).transfer(
            &from,
            &env.current_contract_address(),
            &amount,
        );
        Deposited { from, amount }.publish(&env);
        Ok(())
    }

    /// Owner withdraws unused funds.
    pub fn withdraw(env: Env, to: Address, amount: i128) -> Result<(), Error> {
        let c = require_owner(&env)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        if vault_balance(&env, &c) < amount {
            return Err(Error::InsufficientVaultBalance);
        }
        token::Client::new(&env, &c.token).transfer(
            &env.current_contract_address(),
            &to,
            &amount,
        );
        Withdrawn { to, amount }.publish(&env);
        Ok(())
    }

    /// Emergency stop: blocks agent payments and approvals while paused.
    pub fn set_paused(env: Env, paused: bool) -> Result<(), Error> {
        require_owner(&env)?;
        let mut c = config(&env)?;
        c.paused = paused;
        env.storage().instance().set(&DataKey::Config, &c);
        PausedSet { paused }.publish(&env);
        Ok(())
    }

    pub fn transfer_ownership(env: Env, new_owner: Address) -> Result<(), Error> {
        require_owner(&env)?;
        new_owner.require_auth();
        let mut c = config(&env)?;
        c.owner = new_owner.clone();
        env.storage().instance().set(&DataKey::Config, &c);
        OwnershipTransferred { new_owner }.publish(&env);
        Ok(())
    }

    /// Creates or replaces an agent's allowance.
    #[allow(clippy::too_many_arguments)]
    pub fn set_allowance(
        env: Env,
        agent: Address,
        label: String,
        per_payment_limit: i128,
        daily_limit: i128,
        approval_above: i128,
        allow_any_merchant: bool,
        merchants: Vec<Address>,
        valid_from: u64,
        valid_until: u64,
    ) -> Result<(), Error> {
        require_owner(&env)?;
        if per_payment_limit <= 0 || daily_limit <= 0 || per_payment_limit > daily_limit {
            return Err(Error::InvalidLimits);
        }
        if approval_above < 0 {
            return Err(Error::InvalidLimits);
        }
        if valid_until != 0 && valid_from != 0 && valid_until <= valid_from {
            return Err(Error::InvalidWindow);
        }
        if merchants.len() > MAX_MERCHANTS {
            return Err(Error::TooManyMerchants);
        }
        if label.len() > MAX_MEMO_LEN {
            return Err(Error::MemoTooLong);
        }
        let prev: Option<Allowance> = env
            .storage()
            .persistent()
            .get(&DataKey::Allowance(agent.clone()));
        let (total_spent, payments_count) = prev
            .map(|p| (p.total_spent, p.payments_count))
            .unwrap_or((0, 0));
        let a = Allowance {
            agent: agent.clone(),
            label,
            per_payment_limit,
            daily_limit,
            approval_above,
            allow_any_merchant,
            merchants,
            valid_from,
            valid_until,
            active: true,
            total_spent,
            payments_count,
        };
        let key = DataKey::Allowance(agent.clone());
        env.storage().persistent().set(&key, &a);
        bump(&env, &key);

        let mut list = agents(&env);
        push_unique(&mut list, &agent);
        if list.len() > MAX_LIST {
            return Err(Error::ListTooLong);
        }
        env.storage().persistent().set(&DataKey::Agents, &list);

        AllowanceSet {
            agent,
            daily_limit,
            per_payment_limit,
        }
        .publish(&env);
        Ok(())
    }

    /// Deactivates an agent. Pending requests from that agent can no longer be approved.
    pub fn revoke_agent(env: Env, agent: Address) -> Result<(), Error> {
        require_owner(&env)?;
        let mut a = load_allowance(&env, &agent)?;
        a.active = false;
        env.storage()
            .persistent()
            .set(&DataKey::Allowance(agent.clone()), &a);
        AgentRevoked { agent }.publish(&env);
        Ok(())
    }

    /// Agent pays a merchant. Executes immediately, or queues an approval request
    /// when the amount is above the allowance's approval_above threshold.
    pub fn pay(
        env: Env,
        agent: Address,
        merchant: Address,
        amount: i128,
        memo: String,
    ) -> Result<PayResult, Error> {
        let c = config(&env)?;
        agent.require_auth();
        if memo.len() > MAX_MEMO_LEN {
            return Err(Error::MemoTooLong);
        }
        let mut a = load_allowance(&env, &agent)?;
        let needs_approval = check_policy(&env, &c, &a, &merchant, amount)?;

        if needs_approval {
            let id: u64 = env
                .storage()
                .instance()
                .get(&DataKey::NextRequestId)
                .unwrap_or(1);
            env.storage()
                .instance()
                .set(&DataKey::NextRequestId, &(id + 1));
            let day = today(&env);
            let r = PaymentRequest {
                id,
                agent: agent.clone(),
                merchant: merchant.clone(),
                amount,
                memo,
                created_at: env.ledger().timestamp(),
                day,
                status: RequestStatus::Pending,
            };
            save_request(&env, &r);
            let mut u = usage(&env, &agent);
            u.reserved += amount;
            save_usage(&env, &agent, &u);
            let mut ids = pending_ids(&env);
            ids.push_back(id);
            env.storage().persistent().set(&DataKey::PendingIds, &ids);
            ApprovalRequested {
                agent,
                merchant,
                amount,
                request_id: id,
            }
            .publish(&env);
            return Ok(PayResult {
                executed: false,
                id,
            });
        }

        let mut u = usage(&env, &agent);
        u.spent += amount;
        let id = execute_payment(&env, &c, &mut a, &merchant, amount, memo, false)?;
        save_usage(&env, &agent, &u);
        Ok(PayResult { executed: true, id })
    }

    /// Owner approves a pending request; the payment is executed now.
    /// Policy is re-checked, so a revoked, expired or paused allowance cannot be approved.
    pub fn approve(env: Env, request_id: u64) -> Result<u64, Error> {
        let c = require_owner(&env)?;
        let mut r = load_request(&env, request_id)?;
        if r.status != RequestStatus::Pending {
            return Err(Error::RequestNotPending);
        }
        if c.paused {
            return Err(Error::Paused);
        }
        let mut a = load_allowance(&env, &r.agent)?;
        if !a.active {
            return Err(Error::AgentRevoked);
        }
        let now = env.ledger().timestamp();
        if a.valid_until != 0 && now > a.valid_until {
            return Err(Error::Expired);
        }
        let mut u = usage(&env, &r.agent);
        if r.day == u.day {
            u.reserved -= r.amount;
        }
        u.spent += r.amount;
        let pid = execute_payment(
            &env,
            &c,
            &mut a,
            &r.merchant,
            r.amount,
            r.memo.clone(),
            true,
        )?;
        save_usage(&env, &r.agent, &u);
        r.status = RequestStatus::Approved;
        save_request(&env, &r);
        remove_pending(&env, request_id);
        RequestResolved {
            request_id,
            status: RequestStatus::Approved,
        }
        .publish(&env);
        Ok(pid)
    }

    /// Owner rejects a pending request and frees its reserved daily budget.
    pub fn reject(env: Env, request_id: u64) -> Result<(), Error> {
        require_owner(&env)?;
        Self::close_request(&env, request_id, RequestStatus::Rejected)
    }

    /// Agent cancels its own pending request.
    pub fn cancel(env: Env, agent: Address, request_id: u64) -> Result<(), Error> {
        agent.require_auth();
        let r = load_request(&env, request_id)?;
        if r.agent != agent {
            return Err(Error::RequestNotFound);
        }
        Self::close_request(&env, request_id, RequestStatus::Cancelled)
    }

    pub fn get_config(env: Env) -> Result<Config, Error> {
        config(&env)
    }

    pub fn vault_balance(env: Env) -> Result<i128, Error> {
        let c = config(&env)?;
        Ok(vault_balance(&env, &c))
    }

    pub fn total_paid(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::TotalPaid)
            .unwrap_or(0)
    }

    pub fn list_agents(env: Env) -> Vec<Address> {
        agents(&env)
    }

    pub fn get_allowance(env: Env, agent: Address) -> Result<Allowance, Error> {
        load_allowance(&env, &agent)
    }

    pub fn get_usage(env: Env, agent: Address) -> DayUsage {
        usage(&env, &agent)
    }

    pub fn remaining_today(env: Env, agent: Address) -> Result<i128, Error> {
        let a = load_allowance(&env, &agent)?;
        let u = usage(&env, &agent);
        Ok((a.daily_limit - u.spent - u.reserved).max(0))
    }

    /// Dry-run of pay for wallets, dashboards and agents. Never changes state.
    pub fn preview_pay(env: Env, agent: Address, merchant: Address, amount: i128) -> Preview {
        let fail = |code: u32| Preview {
            allowed: false,
            needs_approval: false,
            error_code: code,
            remaining_today: 0,
        };
        let c = match config(&env) {
            Ok(c) => c,
            Err(e) => return fail(e as u32),
        };
        let a = match load_allowance(&env, &agent) {
            Ok(a) => a,
            Err(e) => return fail(e as u32),
        };
        let u = usage(&env, &agent);
        let remaining = (a.daily_limit - u.spent - u.reserved).max(0);
        match check_policy(&env, &c, &a, &merchant, amount) {
            Ok(needs) => {
                if !needs && vault_balance(&env, &c) < amount {
                    Preview {
                        allowed: false,
                        needs_approval: false,
                        error_code: Error::InsufficientVaultBalance as u32,
                        remaining_today: remaining,
                    }
                } else {
                    Preview {
                        allowed: true,
                        needs_approval: needs,
                        error_code: 0,
                        remaining_today: remaining,
                    }
                }
            }
            Err(e) => Preview {
                allowed: false,
                needs_approval: false,
                error_code: e as u32,
                remaining_today: remaining,
            },
        }
    }

    pub fn get_request(env: Env, request_id: u64) -> Result<PaymentRequest, Error> {
        load_request(&env, request_id)
    }

    pub fn list_pending(env: Env) -> Vec<PaymentRequest> {
        let mut out = Vec::new(&env);
        for id in pending_ids(&env).iter() {
            if let Ok(r) = load_request(&env, id) {
                out.push_back(r);
            }
        }
        out
    }

    pub fn get_payment(env: Env, payment_id: u64) -> Option<PaymentRecord> {
        env.storage()
            .persistent()
            .get(&DataKey::Payment(payment_id))
    }

    /// The most recent payments (up to 100), oldest first.
    pub fn recent_payments(env: Env) -> Vec<PaymentRecord> {
        let ids: Vec<u64> = env
            .storage()
            .persistent()
            .get(&DataKey::RecentPayments)
            .unwrap_or(Vec::new(&env));
        let mut out = Vec::new(&env);
        for id in ids.iter() {
            if let Some(p) = env
                .storage()
                .persistent()
                .get::<_, PaymentRecord>(&DataKey::Payment(id))
            {
                out.push_back(p);
            }
        }
        out
    }
}

impl OrbitAllowance {
    fn close_request(env: &Env, request_id: u64, status: RequestStatus) -> Result<(), Error> {
        let mut r = load_request(env, request_id)?;
        if r.status != RequestStatus::Pending {
            return Err(Error::RequestNotPending);
        }
        let mut u = usage(env, &r.agent);
        if r.day == u.day && u.reserved >= r.amount {
            u.reserved -= r.amount;
            save_usage(env, &r.agent, &u);
        }
        r.status = status;
        save_request(env, &r);
        remove_pending(env, request_id);
        RequestResolved { request_id, status }.publish(env);
        Ok(())
    }
}

#[cfg(test)]
mod test;
