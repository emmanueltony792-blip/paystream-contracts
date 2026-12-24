// SPDX-License-Identifier: Apache-2.0

use crate::types::{PendingUpgrade, TokenDataKey, TokenMetadata};
use soroban_sdk::{Address, Env, Vec};

/// TOK-16: extend TTL when remaining TTL drops below ~1 year.
pub const TTL_THRESHOLD: u32 = 6_307_200;
/// TOK-16: extend TTL to ~2 years.
pub const TTL_EXTEND_TO: u32 = 12_614_400;

/// TOK-18: 24-hour upgrade time-lock, in seconds.
pub const UPGRADE_TIMELOCK: u64 = 86_400;

/// TOK-30: 24-hour emergency drain time-lock, in seconds.
pub const DRAIN_TIMELOCK: u64 = 86_400;

pub fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(TTL_THRESHOLD, TTL_EXTEND_TO);
}

pub fn balance_of(env: &Env, owner: &Address) -> i128 {
    let key = TokenDataKey::Balance(owner.clone());
    let balance = env.storage().persistent().get(&key);
    if balance.is_some() {
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    }
    balance.unwrap_or(0)
}

pub fn set_balance(env: &Env, owner: &Address, amount: i128) {
    let key = TokenDataKey::Balance(owner.clone());
    env.storage().persistent().set(&key, &amount);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

/// Returns `(amount, expiration_ledger)`; `(0, 0)` if no allowance is stored.
///
/// Expired allowances (`ledger > expiration_ledger`) report an amount of 0.
pub fn allowance(env: &Env, owner: &Address, spender: &Address) -> (i128, u32) {
    let key = TokenDataKey::Allowance(owner.clone(), spender.clone());
    let (amount, expiration_ledger): (i128, u32) =
        env.storage().temporary().get(&key).unwrap_or((0, 0));
    if env.ledger().sequence() > expiration_ledger {
        return (0, expiration_ledger);
    }
    extend_allowance_ttl(env, &key, expiration_ledger);
    (amount, expiration_ledger)
}

/// Keep the temporary allowance entry alive until its expiration ledger.
fn extend_allowance_ttl(env: &Env, key: &TokenDataKey, expiration_ledger: u32) {
    let live_for = expiration_ledger.saturating_sub(env.ledger().sequence());
    if live_for > 0 && env.storage().temporary().has(key) {
        env.storage().temporary().extend_ttl(key, live_for, live_for);
    }
}

pub fn set_allowance(
    env: &Env,
    owner: &Address,
    spender: &Address,
    amount: i128,
    expiration_ledger: u32,
) {
    let key = TokenDataKey::Allowance(owner.clone(), spender.clone());
    env.storage()
        .temporary()
        .set(&key, &(amount, expiration_ledger));
    extend_allowance_ttl(env, &key, expiration_ledger);

    // TOK-28: keep the per-owner spender index in sync with stored allowances.
    let is_live = amount != 0 && env.ledger().sequence() <= expiration_ledger;
    if is_live {
        index_add_spender(env, owner, spender);
    } else {
        index_remove_spender(env, owner, spender);
    }
}

/// TOK-28: returns the spender index for `owner`, if any.
fn spender_index(env: &Env, owner: &Address) -> Vec<Address> {
    let key = TokenDataKey::AllowanceSpenders(owner.clone());
    env.storage().temporary().get(&key).unwrap_or(Vec::new(env))
}

fn store_spender_index(env: &Env, owner: &Address, spenders: &Vec<Address>) {
    let key = TokenDataKey::AllowanceSpenders(owner.clone());
    if spenders.is_empty() {
        env.storage().temporary().remove(&key);
        return;
    }
    env.storage().temporary().set(&key, spenders);
    env.storage()
        .temporary()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
}

fn index_add_spender(env: &Env, owner: &Address, spender: &Address) {
    let mut spenders = spender_index(env, owner);
    if !spenders.contains(spender) {
        spenders.push_back(spender.clone());
        store_spender_index(env, owner, &spenders);
    }
}

fn index_remove_spender(env: &Env, owner: &Address, spender: &Address) {
    let spenders = spender_index(env, owner);
    if !spenders.contains(spender) {
        return;
    }
    let mut filtered = Vec::new(env);
    for existing in spenders.iter() {
        if existing != *spender {
            filtered.push_back(existing);
        }
    }
    store_spender_index(env, owner, &filtered);
}

/// TOK-28: read-only, bounded enumeration of live allowances for `owner`.
///
/// Returns up to `limit` `(spender, amount, expiration_ledger)` entries,
/// starting at `offset` in the owner's spender index. Entries that are
/// expired (`expiration_ledger < current ledger sequence`) or revoked
/// (amount == 0) are skipped and pruned from the index.
pub fn allowance_entries(
    env: &Env,
    owner: &Address,
    offset: u32,
    limit: u32,
) -> Vec<(Address, i128, u32)> {
    let mut result = Vec::new(env);
    if limit == 0 {
        return result;
    }
    let spenders = spender_index(env, owner);
    let current = env.ledger().sequence();
    let mut live = Vec::new(env);
    let mut index: u32 = 0;
    for spender in spenders.iter() {
        let key = TokenDataKey::Allowance(owner.clone(), spender.clone());
        let (amount, expiration_ledger): (i128, u32) =
            env.storage().temporary().get(&key).unwrap_or((0, 0));
        let is_live = amount != 0 && current <= expiration_ledger;
        if is_live {
            live.push_back(spender.clone());
            if index >= offset && result.len() < limit {
                result.push_back((spender, amount, expiration_ledger));
            }
            index = index.saturating_add(1);
        }
    }
    if live.len() != spenders.len() {
        store_spender_index(env, owner, &live);
    }
    result
}

pub fn total_supply(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&TokenDataKey::TotalSupply)
        .unwrap_or(0)
}

pub fn set_total_supply(env: &Env, supply: i128) {
    env.storage()
        .instance()
        .set(&TokenDataKey::TotalSupply, &supply);
}

pub fn has_admin(env: &Env) -> bool {
    env.storage().instance().has(&TokenDataKey::Admin)
}

pub fn get_admin(env: &Env) -> Address {
    env.storage()
        .instance()
        .get(&TokenDataKey::Admin)
        .expect("admin not set")
}

pub fn set_admin(env: &Env, admin: &Address) {
    env.storage().instance().set(&TokenDataKey::Admin, admin);
}

pub fn get_pending_admin(env: &Env) -> Option<Address> {
    env.storage().instance().get(&TokenDataKey::PendingAdmin)
}

pub fn set_pending_admin(env: &Env, admin: &Address) {
    env.storage()
        .instance()
        .set(&TokenDataKey::PendingAdmin, admin);
}

pub fn clear_pending_admin(env: &Env) {
    env.storage().instance().remove(&TokenDataKey::PendingAdmin);
}

pub fn admin_nonce(env: &Env) -> u64 {
    env.storage()
        .instance()
        .get(&TokenDataKey::AdminNonce)
        .unwrap_or(0)
}

/// Asserts `nonce` matches the stored admin nonce, then increments it.
pub fn consume_admin_nonce(env: &Env, nonce: u64) {
    let current = admin_nonce(env);
    assert!(nonce == current, "invalid nonce");
    env.storage()
        .instance()
        .set(&TokenDataKey::AdminNonce, &(current + 1));
}

pub fn is_paused(env: &Env) -> bool {
    env.storage()
        .instance()
        .get(&TokenDataKey::Paused)
        .unwrap_or(false)
}

pub fn set_paused(env: &Env, paused: bool) {
    env.storage().instance().set(&TokenDataKey::Paused, &paused);
}

/// TOK-15/TOK-21: 0 means uncapped.
pub fn max_supply(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&TokenDataKey::MaxSupply)
        .unwrap_or(0)
}

/// TOK-22: persist the cap; 0 means uncapped.
pub fn set_max_supply(env: &Env, cap: i128) {
    env.storage().instance().set(&TokenDataKey::MaxSupply, &cap);
}

/// TOK-24: read the live allowance for `(owner, spender)` and, if `amount` is
/// covered, decrement it in place. Returns `false` when the allowance is
/// missing, expired, or insufficient. Expiry semantics match `allowance`.
pub fn try_consume_allowance(
    env: &Env,
    owner: &Address,
    spender: &Address,
    amount: i128,
) -> bool {
    let key = TokenDataKey::Allowance(owner.clone(), spender.clone());
    let (current, expiration_ledger): (i128, u32) =
        env.storage().temporary().get(&key).unwrap_or((0, 0));
    if env.ledger().sequence() > expiration_ledger {
        return false;
    }
    if amount < 0 || current < amount {
        return false;
    }
    let remaining = current - amount;
    env.storage()
        .temporary()
        .set(&key, &(remaining, expiration_ledger));
    extend_allowance_ttl(env, &key, expiration_ledger);
    true
}

/// TOK-32: write-once SEP-41 metadata.
pub fn has_metadata(env: &Env) -> bool {
    env.storage().instance().has(&TokenDataKey::Metadata)
}

pub fn get_metadata(env: &Env) -> Option<TokenMetadata> {
    env.storage().instance().get(&TokenDataKey::Metadata)
}

pub fn store_metadata(env: &Env, metadata: &TokenMetadata) {
    env.storage().instance().set(&TokenDataKey::Metadata, metadata);
}

/// TOK-18/TOK-10: pending upgrade bookkeeping.
pub fn get_pending_upgrade(env: &Env) -> Option<PendingUpgrade> {
    env.storage().instance().get(&TokenDataKey::PendingUpgrade)
}

pub fn set_pending_upgrade(env: &Env, pending: &PendingUpgrade) {
    env.storage()
        .instance()
        .set(&TokenDataKey::PendingUpgrade, pending);
}

pub fn clear_pending_upgrade(env: &Env) {
    env.storage().instance().remove(&TokenDataKey::PendingUpgrade);
}

/// TOK-18: stamped contract version, 0 if never set.
pub fn version(env: &Env) -> u32 {
    env.storage().instance().get(&TokenDataKey::Version).unwrap_or(0)
}

pub fn set_version(env: &Env, version: u32) {
    env.storage().instance().set(&TokenDataKey::Version, &version);
}

/// TOK-33: optional per-recipient cap for `mint_to_batch`; 0 (default) means
/// no cap is enforced.
pub fn recipient_cap(env: &Env) -> i128 {
    env.storage()
        .instance()
        .get(&TokenDataKey::RecipientCap)
        .unwrap_or(0)
}

pub fn set_recipient_cap(env: &Env, cap: i128) {
    env.storage()
        .instance()
        .set(&TokenDataKey::RecipientCap, &cap);
}
