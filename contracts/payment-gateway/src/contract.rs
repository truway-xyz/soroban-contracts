use soroban_sdk::{contract, contractclient, contractimpl, Address, BytesN, Env};
use truway_common::ttl;

use crate::events::{CheckoutCancelled, CheckoutCreated, CheckoutPaid};
use crate::storage;
use crate::types::{Checkout, CheckoutStatus, Error};

/// The part of `budget-treasury` the gateway calls. Declared here instead of
/// importing the crate, so the gateway works with any treasury that exposes
/// the same `fund`.
#[allow(dead_code)] // only its generated client is used
#[contractclient(name = "TreasuryClient")]
pub trait Treasury {
    fn fund(env: Env, from: Address, project: BytesN<32>, source: BytesN<32>, amount: i128)
        -> i128;
}

#[contract]
pub struct PaymentGateway;

#[contractimpl]
impl PaymentGateway {
    /// Opens a payment link for `amount`, paid into `treasury` for `project`
    /// and `source`. `reference` is the SHA-256 of the merchant's order id and
    /// may be used only once. Returns the checkout id.
    #[allow(clippy::too_many_arguments)]
    pub fn create_checkout(
        env: Env,
        merchant: Address,
        treasury: Address,
        project: BytesN<32>,
        source: BytesN<32>,
        amount: i128,
        reference: BytesN<32>,
        expires_at: u64,
    ) -> Result<u64, Error> {
        merchant.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let now = env.ledger().timestamp();
        if expires_at <= now {
            return Err(Error::InvalidExpiry);
        }
        if reference.to_array() == [0u8; 32] {
            return Err(Error::ReferenceRequired);
        }
        if storage::reference(&env, &reference).is_some() {
            return Err(Error::ReferenceAlreadyUsed);
        }
        let id = storage::next_id(&env);
        let checkout = Checkout {
            id,
            merchant: merchant.clone(),
            treasury: treasury.clone(),
            project: project.clone(),
            source: source.clone(),
            amount,
            reference: reference.clone(),
            expires_at,
            status: CheckoutStatus::Open,
            payer: None,
            created_at: now,
            settled_at: 0,
        };
        storage::set_checkout(&env, &checkout);
        storage::set_reference(&env, &reference, id);
        ttl::extend_instance(&env);
        CheckoutCreated {
            id,
            merchant,
            treasury,
            project,
            source,
            amount,
            reference,
            expires_at,
        }
        .publish(&env);
        Ok(id)
    }

    /// Pays an open checkout: moves `amount` from `payer` into the treasury
    /// through its `fund`, in the same transaction. Returns what the source
    /// holds for the project afterwards.
    pub fn pay(env: Env, payer: Address, id: u64) -> Result<i128, Error> {
        payer.require_auth();
        let mut checkout = storage::checkout(&env, id).ok_or(Error::NotFound)?;
        if checkout.status != CheckoutStatus::Open {
            return Err(Error::NotOpen);
        }
        let now = env.ledger().timestamp();
        if now >= checkout.expires_at {
            return Err(Error::Expired);
        }
        // State changes before the external call. If the treasury fails, the
        // whole transaction reverts and the checkout stays open.
        checkout.status = CheckoutStatus::Paid;
        checkout.payer = Some(payer.clone());
        checkout.settled_at = now;
        storage::set_checkout(&env, &checkout);
        ttl::extend_instance(&env);

        let funds = TreasuryClient::new(&env, &checkout.treasury).fund(
            &payer,
            &checkout.project,
            &checkout.source,
            &checkout.amount,
        );
        CheckoutPaid {
            id,
            payer,
            treasury: checkout.treasury,
            project: checkout.project,
            source: checkout.source,
            amount: checkout.amount,
            reference: checkout.reference,
            funds,
        }
        .publish(&env);
        Ok(funds)
    }

    /// Withdraws an open checkout. Only its merchant can do it.
    pub fn cancel(env: Env, merchant: Address, id: u64) -> Result<(), Error> {
        merchant.require_auth();
        let mut checkout = storage::checkout(&env, id).ok_or(Error::NotFound)?;
        if checkout.merchant != merchant {
            return Err(Error::Unauthorized);
        }
        if checkout.status != CheckoutStatus::Open {
            return Err(Error::NotOpen);
        }
        checkout.status = CheckoutStatus::Cancelled;
        checkout.settled_at = env.ledger().timestamp();
        storage::set_checkout(&env, &checkout);
        ttl::extend_instance(&env);
        CheckoutCancelled { id, merchant }.publish(&env);
        Ok(())
    }

    // ---- Reads ----

    pub fn checkout(env: Env, id: u64) -> Option<Checkout> {
        storage::checkout(&env, id)
    }

    /// Checkout id for a merchant's order reference.
    pub fn checkout_by_reference(env: Env, reference: BytesN<32>) -> Option<u64> {
        storage::reference(&env, &reference)
    }

    /// True while the checkout is open and has not expired.
    pub fn is_payable(env: Env, id: u64) -> bool {
        storage::checkout(&env, id).is_some_and(|c| {
            c.status == CheckoutStatus::Open && env.ledger().timestamp() < c.expires_at
        })
    }
}
