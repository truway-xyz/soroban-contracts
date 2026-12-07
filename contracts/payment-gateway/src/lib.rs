//! # payment-gateway
//!
//! Payment links for Truway treasuries. An organisation opens a checkout for
//! an amount, a project and a funding source; whoever pays it (a donor, a
//! company, a crowdfunding backer) funds the `budget-treasury` instance in the
//! same transaction:
//!
//! * the payment goes through the treasury's own `fund`, so the money is
//!   earmarked exactly as a direct deposit and the treasury still emits
//!   `project_funded` for Proof of Spend readers;
//! * the gateway never holds funds: tokens move from the payer to the treasury;
//! * each checkout has a unique order `reference` (idempotency), an expiry,
//!   and can be paid once or cancelled by its merchant.
#![no_std]

mod contract;
mod events;
mod storage;
mod types;

#[cfg(test)]
mod test;

pub use contract::{PaymentGateway, PaymentGatewayClient, TreasuryClient};
pub use events::{CheckoutCancelled, CheckoutCreated, CheckoutPaid};
pub use storage::DataKey;
pub use types::{Checkout, CheckoutStatus, Error};
