# 5. Payment links fund a treasury through its own `fund`

- **Status:** Proposed
- **Date:** 2026-12-06
- **Related:** [ADR 0003](0003-members-sign-proof-of-spend.md), [Proof of Spend](../proof-of-spend.md), [`payment-gateway`](../../contracts/payment-gateway/README.md)

## Context

Organisations collect money from many small payers: donors, companies sponsoring a project,
crowdfunding backers. Today each payer has to build a `fund` call on the right treasury with the
right project and funding source, which is error prone and not something a donor can do from a
link or a QR code.

A payment gateway has to answer four questions without weakening what ADR 0003 guarantees:

1. Where do the funds sit between the payment and the treasury?
2. How does the merchant reconcile a payment with its own order?
3. What stops a link from being paid twice, or long after the campaign ended?
4. Does any of this change `budget-treasury` or the Proof of Spend events?

Options considered:

- **A. Add checkouts to `budget-treasury`.** Fewer contracts, but it changes the public interface
  and storage of the deployed reference implementation, needs a migration and an internal review
  again, and collides with other open changes to the same contract.
- **B. An escrow gateway** that receives the payment and later forwards it. It adds a place where
  funds wait, a second transfer and a new trust assumption about whoever triggers the forward.
- **C. A separate gateway that calls the treasury's `fund` in the payment transaction.**

## Decision

We take **option C**, in a new contract `payment-gateway`:

1. **The gateway never holds funds.** `pay` calls `fund(payer, project, source, amount)` on the
   checkout's treasury. Tokens move from the payer to the treasury in the same transaction, and
   the treasury emits `project_funded` exactly as for a direct deposit.
2. **One order, one link.** Every checkout carries `reference`, the SHA-256 of the merchant's
   order id. It must be non-zero and unique, which makes creation idempotent and lets the
   merchant find the checkout from its own order (`checkout_by_reference`). No personal data is
   stored.
3. **Paid once, cancelled or expired.** A checkout is `Open`, `Paid` or `Cancelled`, and cannot
   be paid from `expires_at` on. Only its merchant can cancel it. The state changes before the
   call to the treasury; if the treasury or the token transfer fails, the whole transaction
   reverts and the checkout stays open.
4. **The treasury is unchanged.** The gateway depends only on the `fund` signature, declared
   with `contractclient`, so it works with any contract that exposes the same function.
   Proof of Spend events are untouched; the gateway emits its own `checkout_created`,
   `checkout_paid` and `checkout_cancelled`.

## Consequences

- Organisations can share a link or a QR for a fixed amount, and the money lands earmarked in
  their treasury without anyone at Truway or the organisation touching it.
- Funders and auditors keep reading `project_funded` from the treasury; the gateway's events add
  the order reference and the payer for reconciliation.
- **Anyone can open a checkout to any treasury.** It cannot divert funds, since payments only go
  into the treasury for the stated project and source, but wallets and the platform should show
  which organisation a treasury belongs to before the payer signs.
- **Not covered yet:** open or partial amounts, recurring payments, refunds (money in the
  treasury leaves only through a two-signer proposal there) and payments in an asset other than
  the treasury's. A checkout in the wrong asset fails at payment time, when the treasury's token
  transfer does.
- To revisit: an allow-list of treasuries per merchant if spam links become a problem, and
  verified donors once identity attestations land (see the KYC/KYB proposal).
