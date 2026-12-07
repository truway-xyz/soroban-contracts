// Amounts are fixed point with 7 decimals: 1_000_0000000 is 1,000 units.
#![allow(clippy::inconsistent_digit_grouping)]

extern crate std;

use crate::{
    CheckoutCancelled, CheckoutCreated, CheckoutPaid, CheckoutStatus, Error, PaymentGateway,
    PaymentGatewayClient,
};
use soroban_sdk::testutils::{Address as _, Events as _, Ledger as _};
use soroban_sdk::{contract, contractimpl, contracttype, token, Address, BytesN, Env, Event};

/// Stands in for `budget-treasury`: same `fund` signature and behaviour
/// (pull the tokens from `from`, add them to the project's funds).
#[contract]
struct MockTreasury;

#[contracttype]
enum MockKey {
    Token,
    Funds(BytesN<32>, BytesN<32>),
}

#[contractimpl]
impl MockTreasury {
    pub fn __constructor(env: Env, token: Address) {
        env.storage().instance().set(&MockKey::Token, &token);
    }

    pub fn fund(
        env: Env,
        from: Address,
        project: BytesN<32>,
        source: BytesN<32>,
        amount: i128,
    ) -> i128 {
        from.require_auth();
        let token: Address = env.storage().instance().get(&MockKey::Token).unwrap();
        token::TokenClient::new(&env, &token).transfer(
            &from,
            env.current_contract_address(),
            &amount,
        );
        let key = MockKey::Funds(project, source);
        let funds: i128 = env.storage().instance().get(&key).unwrap_or(0) + amount;
        env.storage().instance().set(&key, &funds);
        funds
    }
}

struct Ctx {
    env: Env,
    client: PaymentGatewayClient<'static>,
    token: token::TokenClient<'static>,
    treasury: Address,
    merchant: Address,
    donor: Address,
}

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86_400;

fn id(env: &Env, n: u8) -> BytesN<32> {
    BytesN::from_array(env, &[n; 32])
}
fn project(env: &Env) -> BytesN<32> {
    id(env, 1)
}
fn source(env: &Env) -> BytesN<32> {
    id(env, 2)
}

fn setup() -> Ctx {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().set_timestamp(NOW);
    let sac = env.register_stellar_asset_contract_v2(Address::generate(&env));
    let token_addr = sac.address();
    let donor = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token_addr).mint(&donor, &1_000_0000000);
    let treasury = env.register(MockTreasury, (token_addr.clone(),));
    let gateway = env.register(PaymentGateway, ());
    Ctx {
        client: PaymentGatewayClient::new(&env, &gateway),
        token: token::TokenClient::new(&env, &token_addr),
        treasury,
        merchant: Address::generate(&env),
        donor,
        env,
    }
}

fn open(c: &Ctx, amount: i128, reference: u8) -> u64 {
    c.client.create_checkout(
        &c.merchant,
        &c.treasury,
        &project(&c.env),
        &source(&c.env),
        &amount,
        &id(&c.env, reference),
        &(NOW + DAY),
    )
}

// ---- Happy path ----

#[test]
fn paying_a_checkout_funds_the_treasury() {
    let c = setup();
    let cid = open(&c, 250_0000000, 10);
    assert!(c.client.is_payable(&cid));

    let funds = c.client.pay(&c.donor, &cid);

    assert_eq!(funds, 250_0000000);
    assert_eq!(c.token.balance(&c.treasury), 250_0000000);
    assert_eq!(c.token.balance(&c.donor), 750_0000000);
    // The gateway never holds funds.
    assert_eq!(c.token.balance(&c.client.address), 0);
    let checkout = c.client.checkout(&cid).unwrap();
    assert_eq!(checkout.status, CheckoutStatus::Paid);
    assert_eq!(checkout.payer, Some(c.donor.clone()));
    assert_eq!(checkout.settled_at, NOW);
    assert!(!c.client.is_payable(&cid));
}

#[test]
fn the_payer_authorises_the_payment() {
    let c = setup();
    let cid = open(&c, 1_0000000, 10);
    c.client.pay(&c.donor, &cid);
    let auths = c.env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, c.donor);
}

#[test]
fn two_payments_add_up_in_the_treasury() {
    let c = setup();
    let a = open(&c, 100_0000000, 10);
    let b = open(&c, 50_0000000, 11);
    c.client.pay(&c.donor, &a);
    assert_eq!(c.client.pay(&c.donor, &b), 150_0000000);
}

#[test]
fn a_checkout_is_found_by_its_reference() {
    let c = setup();
    let cid = open(&c, 1_0000000, 10);
    assert_eq!(c.client.checkout_by_reference(&id(&c.env, 10)), Some(cid));
    assert_eq!(c.client.checkout_by_reference(&id(&c.env, 99)), None);
}

// ---- Failure paths ----

#[test]
fn a_checkout_is_paid_only_once() {
    let c = setup();
    let cid = open(&c, 1_0000000, 10);
    c.client.pay(&c.donor, &cid);
    assert_eq!(c.client.try_pay(&c.donor, &cid), Err(Ok(Error::NotOpen)));
    assert_eq!(c.token.balance(&c.treasury), 1_0000000);
}

#[test]
fn an_expired_checkout_cannot_be_paid() {
    let c = setup();
    let cid = open(&c, 1_0000000, 10);
    c.env.ledger().set_timestamp(NOW + DAY);
    assert!(!c.client.is_payable(&cid));
    assert_eq!(c.client.try_pay(&c.donor, &cid), Err(Ok(Error::Expired)));
    assert_eq!(c.token.balance(&c.treasury), 0);
}

#[test]
fn a_cancelled_checkout_cannot_be_paid() {
    let c = setup();
    let cid = open(&c, 1_0000000, 10);
    c.client.cancel(&c.merchant, &cid);
    assert_eq!(
        c.client.checkout(&cid).unwrap().status,
        CheckoutStatus::Cancelled
    );
    assert_eq!(c.client.try_pay(&c.donor, &cid), Err(Ok(Error::NotOpen)));
}

#[test]
fn only_the_merchant_can_cancel() {
    let c = setup();
    let cid = open(&c, 1_0000000, 10);
    assert_eq!(
        c.client.try_cancel(&c.donor, &cid),
        Err(Ok(Error::Unauthorized))
    );
    c.client.pay(&c.donor, &cid);
    assert_eq!(
        c.client.try_cancel(&c.merchant, &cid),
        Err(Ok(Error::NotOpen))
    );
}

#[test]
fn a_payment_the_payer_cannot_cover_reverts_everything() {
    let c = setup();
    let cid = open(&c, 5_000_0000000, 10);
    assert!(c.client.try_pay(&c.donor, &cid).is_err());
    // The checkout stays open and no tokens moved.
    assert!(c.client.is_payable(&cid));
    assert_eq!(c.token.balance(&c.donor), 1_000_0000000);
}

#[test]
fn invalid_checkouts_are_refused() {
    let c = setup();
    let create = |amount: i128, reference: BytesN<32>, expires_at: u64| {
        c.client.try_create_checkout(
            &c.merchant,
            &c.treasury,
            &project(&c.env),
            &source(&c.env),
            &amount,
            &reference,
            &expires_at,
        )
    };
    assert_eq!(
        create(0, id(&c.env, 10), NOW + DAY),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        create(-1, id(&c.env, 10), NOW + DAY),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        create(1, id(&c.env, 10), NOW),
        Err(Ok(Error::InvalidExpiry))
    );
    assert_eq!(
        create(1, id(&c.env, 0), NOW + DAY),
        Err(Ok(Error::ReferenceRequired))
    );
    open(&c, 1, 10);
    assert_eq!(
        create(1, id(&c.env, 10), NOW + DAY),
        Err(Ok(Error::ReferenceAlreadyUsed))
    );
}

#[test]
fn unknown_checkouts_are_not_found() {
    let c = setup();
    assert_eq!(c.client.try_pay(&c.donor, &7), Err(Ok(Error::NotFound)));
    assert_eq!(
        c.client.try_cancel(&c.merchant, &7),
        Err(Ok(Error::NotFound))
    );
    assert!(!c.client.is_payable(&7));
}

// ---- Events ----

#[test]
fn every_step_emits_its_event() {
    let c = setup();
    let addr = c.client.address.clone();
    let cid = open(&c, 2_0000000, 10);
    assert_eq!(
        c.env.events().all().filter_by_contract(&addr),
        [CheckoutCreated {
            id: cid,
            merchant: c.merchant.clone(),
            treasury: c.treasury.clone(),
            project: project(&c.env),
            source: source(&c.env),
            amount: 2_0000000,
            reference: id(&c.env, 10),
            expires_at: NOW + DAY,
        }
        .to_xdr(&c.env, &addr)]
    );

    c.client.pay(&c.donor, &cid);
    assert_eq!(
        c.env.events().all().filter_by_contract(&addr),
        [CheckoutPaid {
            id: cid,
            payer: c.donor.clone(),
            treasury: c.treasury.clone(),
            project: project(&c.env),
            source: source(&c.env),
            amount: 2_0000000,
            reference: id(&c.env, 10),
            funds: 2_0000000,
        }
        .to_xdr(&c.env, &addr)]
    );

    let other = open(&c, 1, 11);
    c.client.cancel(&c.merchant, &other);
    assert_eq!(
        c.env.events().all().filter_by_contract(&addr),
        [CheckoutCancelled {
            id: other,
            merchant: c.merchant.clone(),
        }
        .to_xdr(&c.env, &addr)]
    );
}
