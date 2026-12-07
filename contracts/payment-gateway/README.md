# payment-gateway

Payment links for Truway treasuries. An organisation opens a **checkout** for an amount, a
project and a funding source; whoever pays it (a donor, a company, a crowdfunding backer) funds
the organisation's [`budget-treasury`](../budget-treasury/README.md) in the same transaction.

```
merchant ── create_checkout ──► payment-gateway ──► link / QR for the payer
payer ───── pay(id) ──────────► payment-gateway ── fund() ──► budget-treasury
                                                               └─ project_funded (Proof of Spend)
```

- **The gateway never holds funds.** `pay` calls the treasury's own `fund`, so tokens move from
  the payer straight into the treasury, earmarked for the project and source, and the treasury
  emits `project_funded` as with any direct deposit.
- **One order, one link.** `reference` is the SHA-256 of the merchant's order id; it must be
  non-zero and unique (idempotency), and `checkout_by_reference` finds the link from it.
- **Paid once, or cancelled, or expired.** A checkout has an `expires_at` ledger timestamp; once
  paid or cancelled it can't be paid again. Only its merchant can cancel it.
- **All or nothing.** If the payer can't cover the amount or the treasury refuses the deposit,
  the whole transaction reverts and the checkout stays open.

Design decisions: [ADR 0005](../../docs/adr/0005-payment-links-fund-treasuries.md).

## Interface

| Function | Auth | Description |
|---|---|---|
| `create_checkout(merchant, treasury, project, source, amount, reference, expires_at) -> u64` | `merchant` | Opens a payment link |
| `pay(payer, id) -> i128` | `payer` | Pays it into the treasury; returns the source's funds for the project |
| `cancel(merchant, id)` | `merchant` | Withdraws an open checkout |
| `checkout(id) -> Option<Checkout>` | none | Reads a checkout |
| `checkout_by_reference(reference) -> Option<u64>` | none | Finds a checkout by order reference |
| `is_payable(id) -> bool` | none | Open and not expired |

Errors: `NotFound` (1), `InvalidAmount` (2), `InvalidExpiry` (3), `ReferenceRequired` (4),
`ReferenceAlreadyUsed` (5), `NotOpen` (6), `Expired` (7), `Unauthorized` (8).

Events: `checkout_created`, `checkout_paid` and `checkout_cancelled`, each with the checkout id
as topic.

## Known limits

- **Anyone can open a link to any treasury.** That can't steal funds (payments only ever go into
  the treasury, for the stated project and source), but a payer should check that the treasury
  address is the organisation's, as listed by Truway.
- **Fixed amount, single payer.** Open amounts and partial payments are not supported yet.
- **No refunds in the gateway.** Once paid, the money belongs to the treasury and leaves it only
  through a two-signer proposal there.

## Test

```bash
cargo test -p payment-gateway
```

The tests use a stand-in treasury with the same `fund` signature and behaviour as
`budget-treasury`.
