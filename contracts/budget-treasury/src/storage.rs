use soroban_sdk::{contracttype, Address, BytesN, Env, Map, Symbol};
use truway_common::ttl;

use crate::types::{AgentPolicy, BudgetLine, FundKey, LineKey, Proposal, ReservePosition, Role};

/// Storage keys. Variant names are part of the on-ledger encoding: never
/// rename or remove one used by a deployed instance without a migration.
#[contracttype]
pub enum DataKey {
    Token,
    TokenSymbol,
    Members,
    NextId,
    Proposal(u64),
    Line(LineKey),
    Funds(FundKey),
    Receipt(BytesN<32>),
    // Added in 0.5.
    AgentPolicy(Address),
    /// Proposals an agent opened on a UTC day (temporary storage).
    AgentDay(Address, u64),
    /// Allowed vault and its cap in basis points.
    Vault(Address),
    Reserve(FundKey, Address),
    /// Returns earned by a source's funds and not yet refunded.
    Yield(FundKey),
}

pub(crate) fn token(env: &Env) -> Address {
    env.storage().instance().get(&DataKey::Token).unwrap()
}

pub(crate) fn token_symbol(env: &Env) -> Symbol {
    env.storage().instance().get(&DataKey::TokenSymbol).unwrap()
}

pub(crate) fn set_token(env: &Env, token: &Address, symbol: &Symbol) {
    env.storage().instance().set(&DataKey::Token, token);
    env.storage().instance().set(&DataKey::TokenSymbol, symbol);
}

pub(crate) fn members(env: &Env) -> Map<Address, Role> {
    env.storage()
        .instance()
        .get(&DataKey::Members)
        .unwrap_or_else(|| Map::new(env))
}

pub(crate) fn set_members(env: &Env, members: &Map<Address, Role>) {
    env.storage().instance().set(&DataKey::Members, members);
}

pub(crate) fn next_id(env: &Env) -> u64 {
    let id: u64 = env.storage().instance().get(&DataKey::NextId).unwrap_or(1);
    env.storage().instance().set(&DataKey::NextId, &(id + 1));
    id
}

pub(crate) fn proposal(env: &Env, id: u64) -> Option<Proposal> {
    env.storage().persistent().get(&DataKey::Proposal(id))
}

pub(crate) fn set_proposal(env: &Env, proposal: &Proposal) {
    let key = DataKey::Proposal(proposal.id);
    env.storage().persistent().set(&key, proposal);
    ttl::extend_persistent(env, &key);
}

pub(crate) fn line(env: &Env, key: &LineKey) -> Option<BudgetLine> {
    env.storage().persistent().get(&DataKey::Line(key.clone()))
}

pub(crate) fn set_line(env: &Env, key: &LineKey, line: &BudgetLine) {
    let k = DataKey::Line(key.clone());
    env.storage().persistent().set(&k, line);
    ttl::extend_persistent(env, &k);
}

pub(crate) fn funds(env: &Env, key: &FundKey) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::Funds(key.clone()))
        .unwrap_or(0)
}

pub(crate) fn set_funds(env: &Env, key: &FundKey, amount: i128) {
    let k = DataKey::Funds(key.clone());
    env.storage().persistent().set(&k, &amount);
    ttl::extend_persistent(env, &k);
}

/// Proposal id of the executed expense or payment a supporting document backs.
pub(crate) fn receipt_use(env: &Env, hash: &BytesN<32>) -> Option<u64> {
    env.storage()
        .persistent()
        .get(&DataKey::Receipt(hash.clone()))
}

pub(crate) fn set_receipt_use(env: &Env, hash: &BytesN<32>, proposal_id: u64) {
    let k = DataKey::Receipt(hash.clone());
    env.storage().persistent().set(&k, &proposal_id);
    ttl::extend_persistent(env, &k);
}

pub(crate) fn agent_policy(env: &Env, agent: &Address) -> Option<AgentPolicy> {
    env.storage()
        .persistent()
        .get(&DataKey::AgentPolicy(agent.clone()))
}

pub(crate) fn set_agent_policy(env: &Env, agent: &Address, policy: &AgentPolicy) {
    let k = DataKey::AgentPolicy(agent.clone());
    env.storage().persistent().set(&k, policy);
    ttl::extend_persistent(env, &k);
}

pub(crate) fn remove_agent_policy(env: &Env, agent: &Address) {
    env.storage()
        .persistent()
        .remove(&DataKey::AgentPolicy(agent.clone()));
}

/// Ledgers a day counter must outlive: two days at ~5 s per ledger.
const DAY_COUNTER_TTL: u32 = 2 * 17_280;

pub(crate) fn agent_day_count(env: &Env, agent: &Address, day: u64) -> u32 {
    env.storage()
        .temporary()
        .get(&DataKey::AgentDay(agent.clone(), day))
        .unwrap_or(0)
}

pub(crate) fn set_agent_day_count(env: &Env, agent: &Address, day: u64, count: u32) {
    let k = DataKey::AgentDay(agent.clone(), day);
    env.storage().temporary().set(&k, &count);
    env.storage()
        .temporary()
        .extend_ttl(&k, DAY_COUNTER_TTL, DAY_COUNTER_TTL);
}

pub(crate) fn vault_cap(env: &Env, vault: &Address) -> u32 {
    env.storage()
        .persistent()
        .get(&DataKey::Vault(vault.clone()))
        .unwrap_or(0)
}

pub(crate) fn set_vault_cap(env: &Env, vault: &Address, bps: u32) {
    let k = DataKey::Vault(vault.clone());
    if bps == 0 {
        env.storage().persistent().remove(&k);
    } else {
        env.storage().persistent().set(&k, &bps);
        ttl::extend_persistent(env, &k);
    }
}

pub(crate) fn reserve(env: &Env, fund: &FundKey, vault: &Address) -> ReservePosition {
    env.storage()
        .persistent()
        .get(&DataKey::Reserve(fund.clone(), vault.clone()))
        .unwrap_or_default()
}

pub(crate) fn set_reserve(env: &Env, fund: &FundKey, vault: &Address, pos: &ReservePosition) {
    let k = DataKey::Reserve(fund.clone(), vault.clone());
    env.storage().persistent().set(&k, pos);
    ttl::extend_persistent(env, &k);
}

pub(crate) fn yield_of(env: &Env, fund: &FundKey) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::Yield(fund.clone()))
        .unwrap_or(0)
}

pub(crate) fn set_yield(env: &Env, fund: &FundKey, amount: i128) {
    let k = DataKey::Yield(fund.clone());
    env.storage().persistent().set(&k, &amount);
    ttl::extend_persistent(env, &k);
}
