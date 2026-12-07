use soroban_sdk::{contracttype, BytesN, Env};
use truway_common::ttl;

use crate::types::Checkout;

/// Storage keys. Variant names are part of the on-ledger encoding: never
/// rename or remove one used by a deployed instance without a migration.
#[contracttype]
pub enum DataKey {
    NextId,
    Checkout(u64),
    Reference(BytesN<32>),
}

pub(crate) fn next_id(env: &Env) -> u64 {
    let id: u64 = env.storage().instance().get(&DataKey::NextId).unwrap_or(1);
    env.storage().instance().set(&DataKey::NextId, &(id + 1));
    id
}

pub(crate) fn checkout(env: &Env, id: u64) -> Option<Checkout> {
    env.storage().persistent().get(&DataKey::Checkout(id))
}

pub(crate) fn set_checkout(env: &Env, checkout: &Checkout) {
    let key = DataKey::Checkout(checkout.id);
    env.storage().persistent().set(&key, checkout);
    ttl::extend_persistent(env, &key);
}

pub(crate) fn reference(env: &Env, reference: &BytesN<32>) -> Option<u64> {
    env.storage()
        .persistent()
        .get(&DataKey::Reference(reference.clone()))
}

pub(crate) fn set_reference(env: &Env, reference: &BytesN<32>, id: u64) {
    let key = DataKey::Reference(reference.clone());
    env.storage().persistent().set(&key, &id);
    ttl::extend_persistent(env, &key);
}
