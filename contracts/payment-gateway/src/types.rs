use soroban_sdk::{contracterror, contracttype, Address, BytesN};

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CheckoutStatus {
    /// Waiting for a payer. It can still expire or be cancelled.
    Open,
    /// Paid: the treasury received the funds.
    Paid,
    /// Withdrawn by the merchant before anyone paid it.
    Cancelled,
}

/// A payment link. Paying it calls `fund` on `treasury`, so the money lands
/// earmarked for `project` by funding `source`, exactly as a direct deposit.
/// Amounts are fixed point with 7 decimals in the treasury asset.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkout {
    pub id: u64,
    /// Who opened the link (e.g. the organisation's admin). Only they can cancel it.
    pub merchant: Address,
    /// The `budget-treasury` instance that receives the payment.
    pub treasury: Address,
    pub project: BytesN<32>,
    pub source: BytesN<32>,
    pub amount: i128,
    /// SHA-256 of the merchant's order id. Unique, so a link is never created
    /// twice for the same order (idempotency) and can be looked up by it.
    pub reference: BytesN<32>,
    /// Ledger timestamp (seconds) from which it can no longer be paid.
    pub expires_at: u64,
    pub status: CheckoutStatus,
    pub payer: Option<Address>,
    pub created_at: u64,
    pub settled_at: u64,
}

/// Error codes are part of the public interface: never renumber them.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    NotFound = 1,
    InvalidAmount = 2,
    /// `expires_at` is not in the future.
    InvalidExpiry = 3,
    /// Every checkout needs a non-zero `reference`.
    ReferenceRequired = 4,
    /// Another checkout already uses this `reference`.
    ReferenceAlreadyUsed = 5,
    /// The checkout was already paid or cancelled.
    NotOpen = 6,
    /// The checkout reached `expires_at` unpaid.
    Expired = 7,
    /// Only the merchant who opened a checkout can cancel it.
    Unauthorized = 8,
}
