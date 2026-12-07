//! Events of `payment-gateway`. The deposit itself is also reported by the
//! treasury as `project_funded`, so Proof of Spend readers see it unchanged.

use soroban_sdk::{contractevent, Address, BytesN};

/// Topics: `("checkout_created", id)`.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckoutCreated {
    #[topic]
    pub id: u64,
    pub merchant: Address,
    pub treasury: Address,
    pub project: BytesN<32>,
    pub source: BytesN<32>,
    pub amount: i128,
    pub reference: BytesN<32>,
    pub expires_at: u64,
}

/// Topics: `("checkout_paid", id)`. `funds` is what the source holds for the
/// project in the treasury after the payment.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckoutPaid {
    #[topic]
    pub id: u64,
    pub payer: Address,
    pub treasury: Address,
    pub project: BytesN<32>,
    pub source: BytesN<32>,
    pub amount: i128,
    pub reference: BytesN<32>,
    pub funds: i128,
}

/// Topics: `("checkout_cancelled", id)`.
#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckoutCancelled {
    #[topic]
    pub id: u64,
    pub merchant: Address,
}
