//! Minimal SEP-56 tokenized vault (testnet only).
//!
//! It implements the part of SEP-56 a treasury needs (`deposit`, `withdraw`,
//! `convert_to_*`, `total_*`, `query_asset`, share balances) with no strategy:
//! assets just sit in the vault. Returns are simulated with `accrue`, which
//! anyone may call to add assets without minting shares, raising the value of
//! every share. On mainnet a treasury points at an audited strategy vault
//! (e.g. DeFindex) with the same interface instead.
#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
};

#[contracttype]
enum Key {
    Asset,
    Supply,
    Shares(Address),
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    InvalidAmount = 1,
    InsufficientShares = 2,
}

/// SEP-56 `Deposit` event.
#[contractevent]
pub struct Deposit {
    #[topic]
    pub operator: Address,
    #[topic]
    pub from: Address,
    #[topic]
    pub receiver: Address,
    pub assets: i128,
    pub shares: i128,
}

/// SEP-56 `Withdraw` event.
#[contractevent]
pub struct Withdraw {
    #[topic]
    pub operator: Address,
    #[topic]
    pub receiver: Address,
    #[topic]
    pub owner: Address,
    pub assets: i128,
    pub shares: i128,
}

/// Simulated returns added to the vault.
#[contractevent]
pub struct Accrued {
    #[topic]
    pub from: Address,
    pub assets: i128,
    pub total_assets: i128,
}

#[contract]
pub struct ReserveVault;

fn asset(e: &Env) -> Address {
    e.storage().instance().get(&Key::Asset).unwrap()
}
fn supply(e: &Env) -> i128 {
    e.storage().instance().get(&Key::Supply).unwrap_or(0)
}
fn shares_of(e: &Env, who: &Address) -> i128 {
    e.storage()
        .persistent()
        .get(&Key::Shares(who.clone()))
        .unwrap_or(0)
}
fn set_shares(e: &Env, who: &Address, v: i128) {
    e.storage().persistent().set(&Key::Shares(who.clone()), &v);
}
fn total(e: &Env) -> i128 {
    token::TokenClient::new(e, &asset(e)).balance(&e.current_contract_address())
}
/// Rounds down: deposits never mint more than they paid for.
fn to_shares_down(e: &Env, assets: i128) -> i128 {
    let (s, t) = (supply(e), total(e));
    if s == 0 || t == 0 {
        assets
    } else {
        assets * s / t
    }
}
/// Rounds up: withdrawals never burn less than they take.
fn to_shares_up(e: &Env, assets: i128) -> i128 {
    let (s, t) = (supply(e), total(e));
    if s == 0 || t == 0 {
        assets
    } else {
        (assets * s + t - 1) / t
    }
}

#[contractimpl]
impl ReserveVault {
    pub fn __constructor(e: Env, asset: Address) {
        e.storage().instance().set(&Key::Asset, &asset);
    }

    pub fn query_asset(e: Env) -> Address {
        asset(&e)
    }
    pub fn total_assets(e: Env) -> i128 {
        total(&e)
    }
    pub fn total_supply(e: Env) -> i128 {
        supply(&e)
    }
    pub fn balance(e: Env, owner: Address) -> i128 {
        shares_of(&e, &owner)
    }
    pub fn convert_to_shares(e: Env, assets: i128) -> i128 {
        to_shares_down(&e, assets)
    }
    pub fn convert_to_assets(e: Env, shares: i128) -> i128 {
        let (s, t) = (supply(&e), total(&e));
        if s == 0 {
            shares
        } else {
            shares * t / s
        }
    }

    pub fn deposit(
        e: Env,
        assets: i128,
        receiver: Address,
        from: Address,
        operator: Address,
    ) -> Result<i128, Error> {
        operator.require_auth();
        if assets <= 0 {
            return Err(Error::InvalidAmount);
        }
        let shares = to_shares_down(&e, assets);
        if shares <= 0 {
            return Err(Error::InvalidAmount);
        }
        token::TokenClient::new(&e, &asset(&e)).transfer(
            &from,
            e.current_contract_address(),
            &assets,
        );
        set_shares(&e, &receiver, shares_of(&e, &receiver) + shares);
        e.storage()
            .instance()
            .set(&Key::Supply, &(supply(&e) + shares));
        Deposit {
            operator,
            from,
            receiver,
            assets,
            shares,
        }
        .publish(&e);
        Ok(shares)
    }

    pub fn withdraw(
        e: Env,
        assets: i128,
        receiver: Address,
        owner: Address,
        operator: Address,
    ) -> Result<i128, Error> {
        operator.require_auth();
        if operator != owner {
            owner.require_auth();
        }
        if assets <= 0 {
            return Err(Error::InvalidAmount);
        }
        let shares = to_shares_up(&e, assets);
        let held = shares_of(&e, &owner);
        if shares > held {
            return Err(Error::InsufficientShares);
        }
        set_shares(&e, &owner, held - shares);
        e.storage()
            .instance()
            .set(&Key::Supply, &(supply(&e) - shares));
        token::TokenClient::new(&e, &asset(&e)).transfer(
            &e.current_contract_address(),
            &receiver,
            &assets,
        );
        Withdraw {
            operator,
            receiver,
            owner,
            assets,
            shares,
        }
        .publish(&e);
        Ok(shares)
    }

    /// Testnet only: adds returns to the vault without minting shares.
    pub fn accrue(e: Env, from: Address, assets: i128) -> Result<i128, Error> {
        from.require_auth();
        if assets <= 0 {
            return Err(Error::InvalidAmount);
        }
        token::TokenClient::new(&e, &asset(&e)).transfer(
            &from,
            e.current_contract_address(),
            &assets,
        );
        let total_assets = total(&e);
        Accrued {
            from,
            assets,
            total_assets,
        }
        .publish(&e);
        Ok(total_assets)
    }
}

#[cfg(test)]
mod test {
    extern crate std;
    use super::*;
    use soroban_sdk::testutils::Address as _;

    #[test]
    fn shares_gain_value_when_returns_accrue() {
        let e = Env::default();
        e.mock_all_auths();
        let sac = e.register_stellar_asset_contract_v2(Address::generate(&e));
        let usdc = sac.address();
        let a = Address::generate(&e);
        let donor = Address::generate(&e);
        token::StellarAssetClient::new(&e, &usdc).mint(&a, &1_000);
        token::StellarAssetClient::new(&e, &usdc).mint(&donor, &100);
        let v = ReserveVaultClient::new(&e, &e.register(ReserveVault, (usdc.clone(),)));
        assert_eq!(v.deposit(&1_000, &a, &a, &a), 1_000);
        v.accrue(&donor, &100);
        assert_eq!(v.convert_to_assets(&1_000), 1_100);
        v.withdraw(&1_100, &a, &a, &a);
        assert_eq!(v.balance(&a), 0);
        assert_eq!(token::TokenClient::new(&e, &usdc).balance(&a), 1_100);
    }

    #[test]
    fn cannot_take_more_than_owned() {
        let e = Env::default();
        e.mock_all_auths();
        let sac = e.register_stellar_asset_contract_v2(Address::generate(&e));
        let a = Address::generate(&e);
        token::StellarAssetClient::new(&e, &sac.address()).mint(&a, &10);
        let v = ReserveVaultClient::new(&e, &e.register(ReserveVault, (sac.address(),)));
        v.deposit(&10, &a, &a, &a);
        assert_eq!(
            v.try_withdraw(&11, &a, &a, &a),
            Err(Ok(Error::InsufficientShares))
        );
    }
}
