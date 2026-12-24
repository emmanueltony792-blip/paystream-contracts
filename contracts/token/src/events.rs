// SPDX-License-Identifier: Apache-2.0

//! SEP-41 token events.
//!
//! Topics and data follow the SEP-41 interface so wallets and indexers that
//! understand the Stellar Asset Contract can follow this token too.
#![allow(deprecated)] // `Events::publish` — topic layout must match SEP-41 exactly.

use crate::types::TransferMuxedData;
use soroban_sdk::{symbol_short, Address, Env};

/// SEP-41 topic tuple for `transfer`: `(symbol_short!("transfer"), from, to)`.
///
/// `to` is always the underlying (unmuxed) address; the muxed id, when present,
/// is carried only in the event data so balances remain keyed by the underlying
/// address (CAP-67 / SEP-41 muxed behavior).
fn transfer_topics<'a>(
    env: &'a Env,
    from: &Address,
    to: &Address,
) -> (soroban_sdk::Symbol, Address, Address) {
    let _ = env;
    (symbol_short!("transfer"), from.clone(), to.clone())
}

/// `["transfer", from, to]` → `amount`, or `{amount, to_muxed_id}` for muxed recipients.
pub fn transfer(env: &Env, from: &Address, to: &Address, to_muxed_id: Option<u64>, amount: i128) {
    let topics = transfer_topics(env, from, to);
    match to_muxed_id {
        Some(id) => env.events().publish(
            topics,
            TransferMuxedData {
                amount,
                to_muxed_id: id,
            },
        ),
        None => env.events().publish(topics, amount),
    }
}

/// `["approve", from, spender]` → `[amount, expiration_ledger]`.
pub fn approve(env: &Env, from: &Address, spender: &Address, amount: i128, expiration_ledger: u32) {
    env.events().publish(
        (symbol_short!("approve"), from.clone(), spender.clone()),
        (amount, expiration_ledger),
    );
}

/// `["burn", from]` → `amount`.
pub fn burn(env: &Env, from: &Address, amount: i128) {
    env.events()
        .publish((symbol_short!("burn"), from.clone()), amount);
}

/// `["mint", to]` → `amount` (admin interface, as on the SAC).
pub fn mint(env: &Env, to: &Address, amount: i128) {
    env.events()
        .publish((symbol_short!("mint"), to.clone()), amount);
}

/// `["em_dr_prp", recipient]` → `()` — an emergency drain has been proposed.
pub fn emergency_drain_proposed(env: &Env, recipient: &Address) {
    env.events()
        .publish((symbol_short!("em_dr_prp"), recipient.clone()), ());
}

/// `["em_dr_drn", recipient]` → `(token, amount)` — an emergency drain executed.
pub fn emergency_drained(env: &Env, recipient: &Address, token: &Address, amount: i128) {
    env.events().publish(
        (symbol_short!("em_dr_drn"), recipient.clone()),
        (token.clone(), amount),
    );
}

/// `["contract_ver"]` → `version` — the running contract version.
///
/// Emitted on `initialize` and `migrate` so indexers can record the running
/// version (and detect upgrades) from events alone. The topic uses the short
/// symbol `contract_ver` because `symbol_short!` is limited to 9 characters.
pub fn contract_version(env: &Env, version: u32) {
    env.events()
        .publish((symbol_short!("contract_ver"),), version);
}

/// `["metadata_set"]` → `(name, symbol, decimals)` — token metadata was updated.
pub fn metadata_set(env: &Env, name: &soroban_sdk::String, symbol: &soroban_sdk::String, decimals: u32) {
    env.events().publish(
        (symbol_short!("metadata_set"),),
        (name.clone(), symbol.clone(), decimals),
    );
}
