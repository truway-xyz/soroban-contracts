import { Buffer } from "buffer";
import { Address } from "@stellar/stellar-sdk";
import {
  AssembledTransaction,
  Client as ContractClient,
  ClientOptions as ContractClientOptions,
  MethodOptions,
  Result,
  Spec as ContractSpec,
} from "@stellar/stellar-sdk/contract";
import type {
  u32,
  i32,
  u64,
  i64,
  u128,
  i128,
  u256,
  i256,
  Option,
  Timepoint,
  Duration,
} from "@stellar/stellar-sdk/contract";
export * from "@stellar/stellar-sdk";
export * as contract from "@stellar/stellar-sdk/contract";
export * as rpc from "@stellar/stellar-sdk/rpc";

if (typeof window !== "undefined") {
  //@ts-ignore Buffer exists
  window.Buffer = window.Buffer || Buffer;
}




/**
 * What a member may do.
 * 
 * * `Admin`: propose any action; approve or reject any proposal.
 * * `Approver`: approve or reject budgets, expenses and payments.
 * * `Operator`: propose expenses and payments only.
 * * `Agent`: an automated member (an AI agent or a keeper) with its own key.
 * It may only propose the kinds its [`AgentPolicy`] lists, up to a daily
 * cap, and can never approve or reject anything but its own proposals.
 * Agents are added only through `Action::SetAgent`, so none exists
 * without a policy.
 */
export type Role = {tag: "Admin", values: void} | {tag: "Approver", values: void} | {tag: "Operator", values: void} | {tag: "Agent", values: void};

/**
 * Error codes are part of the public interface: never renumber them.
 */
export const Errors = {
  1: {message:"Unauthorized"},
  2: {message:"SelfApproval"},
  3: {message:"NotFound"},
  4: {message:"InvalidAmount"},
  5: {message:"BudgetExceeded"},
  6: {message:"InsufficientFunds"},
  7: {message:"InvalidState"},
  8: {message:"LineNotFound"},
  9: {message:"BudgetBelowPaid"},
  10: {message:"ChartMismatch"},
  /**
   * The treasury would have no admin, or fewer than two members able to
   * approve, which would lock it. Also raised at construction with fewer
   * than two distinct admins.
   */
  11: {message:"QuorumLost"},
  12: {message:"NoAdmins"},
  /**
   * The supporting document already backs another executed expense or payment.
   */
  13: {message:"ReceiptAlreadyUsed"},
  /**
   * Every expense and payment needs a supporting document.
   */
  14: {message:"ReceiptRequired"},
  /**
   * The operation's currency does not match its budget line (or the treasury asset).
   */
  15: {message:"CurrencyMismatch"},
  /**
   * Members live in instance storage, loaded on every call, so their
   * number is capped at `MAX_MEMBERS`.
   */
  16: {message:"TooManyMembers"},
  /**
   * The agent's policy does not list this kind of proposal, or the kind
   * can never be delegated to an agent.
   */
  17: {message:"AgentNotAllowed"},
  /**
   * The agent already opened `daily_cap` proposals today (UTC).
   */
  18: {message:"AgentDailyCap"},
  /**
   * Agents are added with `SetAgent`, which carries their policy, never
   * with `AddMember`. Also raised for an empty policy or a zero cap.
   */
  19: {message:"AgentPolicyRequired"},
  /**
   * The vault is not on the allow list.
   */
  20: {message:"VaultNotAllowed"},
  /**
   * The move would put more of the fund in the vault than its cap.
   */
  21: {message:"ReserveCapExceeded"},
  /**
   * A refund larger than the returns the source has earned.
   */
  22: {message:"YieldExceeded"}
}

/**
 * Everything that changes state goes through a proposal.
 */
export type Action = {tag: "SetBudget", values: readonly [BudgetChange]} | {tag: "RecordExpense", values: readonly [Expense]} | {tag: "Pay", values: readonly [Payment]} | {tag: "AddMember", values: readonly [MemberChange]} | {tag: "RemoveMember", values: readonly [string]} | {tag: "Upgrade", values: readonly [Buffer]} | {tag: "SetAgent", values: readonly [AgentGrant]} | {tag: "AllowVault", values: readonly [VaultGrant]} | {tag: "Invest", values: readonly [ReserveMove]} | {tag: "RefundYield", values: readonly [Refund]};


export interface Refund {
  amount: i128;
  project: Buffer;
  reference: Buffer;
  source: Buffer;
  to: string;
}


/**
 * An expense paid outside the ledger (bank transfer, cash) and recorded
 * against its budget line. No funds move.
 */
export interface Expense {
  /**
 * Account the expense books to; may be an auxiliary of the line's account.
 */
account: string;
  amount: i128;
  /**
 * Must match the chart of the budget line.
 */
chart: string;
  line: Buffer;
  /**
 * SHA-256 of the payee identifier (e.g. tax id). Never the identifier itself.
 */
payee_ref: Buffer;
  /**
 * SHA-256 of the external payment evidence (transfer receipt, cash voucher id).
 */
payment_ref: Buffer;
  project: Buffer;
  /**
 * SHA-256 of the supporting document (invoice, receipt). Required.
 */
receipt_hash: Buffer;
  source: Buffer;
}


/**
 * A payment that leaves the treasury on the ledger.
 */
export interface Payment {
  account: string;
  amount: i128;
  /**
 * Must match the chart of the budget line.
 */
chart: string;
  line: Buffer;
  project: Buffer;
  /**
 * SHA-256 of the supporting document. Required.
 */
receipt_hash: Buffer;
  /**
 * Off-chain reference (e.g. SHA-256 of the payment UUID).
 */
reference: Buffer;
  source: Buffer;
  to: string;
}


export interface Proposal {
  action: Action;
  created_at: u64;
  decided_at: u64;
  decided_by: Option<string>;
  id: u64;
  proposer: string;
  status: ProposalStatus;
}


/**
 * Grants (or updates) an agent membership with its policy.
 */
export interface AgentGrant {
  agent: string;
  policy: AgentPolicy;
}


/**
 * A budget line of a project, funded by one source. Amounts are fixed point
 * with 7 decimals in `currency` (45,000 COP is `450_000_000_000`).
 */
export interface BudgetLine {
  /**
 * Default account code in that chart, e.g. `5135`.
 */
account: string;
  budget: i128;
  /**
 * Chart of accounts the line books to, e.g. `CO_PUC` or `IFRS`.
 */
chart: string;
  /**
 * Currency of the budget, e.g. `COP` or `USDC`.
 */
currency: string;
  paid: i128;
}


export interface VaultGrant {
  /**
 * 0 removes the vault from the allow list.
 */
max_bps: u32;
  vault: string;
}


/**
 * What an agent may propose. `allowed` holds proposal kinds (`expense`,
 * `pay`); `daily_cap` bounds how many proposals it can open per UTC day, so
 * a compromised or misbehaving agent can at most flood the queue a little.
 */
export interface AgentPolicy {
  allowed: Array<string>;
  daily_cap: u32;
}


export interface ReserveMove {
  amount: i128;
  project: Buffer;
  source: Buffer;
  vault: string;
}


export interface BudgetChange {
  account: string;
  amount: i128;
  chart: string;
  currency: string;
  line: Buffer;
  project: Buffer;
  source: Buffer;
}


export interface MemberChange {
  member: string;
  role: Role;
}

export type ProposalStatus = {tag: "Pending", values: void} | {tag: "Executed", values: void} | {tag: "Rejected", values: void};

















export interface Client {
  /**
   * Construct and simulate a fund transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Moves `amount` of the treasury asset from `from` into the treasury,
   * earmarked for `project` by funding `source`. Anyone may fund (e.g. the
   * funder directly). Returns what this source now holds for the project.
   */
  fund: ({from, project, source, amount}: {from: string, project: Buffer, source: Buffer, amount: i128}, options?: MethodOptions) => Promise<AssembledTransaction<Result<i128>>>

  /**
   * Construct and simulate a line transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  line: ({project, line, source}: {project: Buffer, line: Buffer, source: Buffer}, options?: MethodOptions) => Promise<AssembledTransaction<Option<BudgetLine>>>

  /**
   * Construct and simulate a role transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  role: ({member}: {member: string}, options?: MethodOptions) => Promise<AssembledTransaction<Option<Role>>>

  /**
   * Construct and simulate a funds transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  funds: ({project, source}: {project: Buffer, source: Buffer}, options?: MethodOptions) => Promise<AssembledTransaction<i128>>

  /**
   * Construct and simulate a token transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  token: (options?: MethodOptions) => Promise<AssembledTransaction<string>>

  /**
   * Construct and simulate a divest transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Brings funds back from a vault into the treasury. Any member may call
   * it, agents included, with no second signature: the money can only
   * return to this contract, so it cannot be diverted. Whatever exceeds
   * the principal is booked as returns of that source.
   */
  divest: ({caller, project, source, vault, amount}: {caller: string, project: Buffer, source: Buffer, vault: string, amount: i128}, options?: MethodOptions) => Promise<AssembledTransaction<Result<i128>>>

  /**
   * Construct and simulate a reject transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Rejects a pending proposal. Admins and approvers may reject what they
   * could approve; anyone may withdraw their own proposal.
   */
  reject: ({member, id}: {member: string, id: u64}, options?: MethodOptions) => Promise<AssembledTransaction<Result<void>>>

  /**
   * Construct and simulate a approve transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Approves and executes a proposal. The approver is never the proposer;
   * membership and code changes need an admin approver.
   */
  approve: ({approver, id}: {approver: string, id: u64}, options?: MethodOptions) => Promise<AssembledTransaction<Result<void>>>

  /**
   * Construct and simulate a members transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  members: (options?: MethodOptions) => Promise<AssembledTransaction<Map<string, Role>>>

  /**
   * Construct and simulate a propose transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Opens a proposal. Admins may propose anything; operators may propose
   * expenses and payments; approvers may not propose. Every action is
   * validated here, so invalid proposals are never stored, and again when
   * it is approved, because state may have changed in between.
   */
  propose: ({proposer, action}: {proposer: string, action: Action}, options?: MethodOptions) => Promise<AssembledTransaction<Result<u64>>>

  /**
   * Construct and simulate a reserve transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Principal, shares and current value of a source's position in a vault.
   */
  reserve: ({project, source, vault}: {project: Buffer, source: Buffer, vault: string}, options?: MethodOptions) => Promise<AssembledTransaction<readonly [i128, i128, i128]>>

  /**
   * Construct and simulate a version transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  version: (options?: MethodOptions) => Promise<AssembledTransaction<string>>

  /**
   * Construct and simulate a proposal transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  proposal: ({id}: {id: u64}, options?: MethodOptions) => Promise<AssembledTransaction<Option<Proposal>>>

  /**
   * Construct and simulate a yield_of transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Returns earned by a source and not yet refunded.
   */
  yield_of: ({project, source}: {project: Buffer, source: Buffer}, options?: MethodOptions) => Promise<AssembledTransaction<i128>>

  /**
   * Construct and simulate a vault_cap transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Cap of an allowed vault in basis points (0 if not allowed).
   */
  vault_cap: ({vault}: {vault: string}, options?: MethodOptions) => Promise<AssembledTransaction<u32>>

  /**
   * Construct and simulate a agent_usage transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Proposals `agent` has opened today (UTC) and its cap.
   */
  agent_usage: ({agent}: {agent: string}, options?: MethodOptions) => Promise<AssembledTransaction<readonly [u32, u32]>>

  /**
   * Construct and simulate a receipt_use transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   * Proposal id of the executed expense or payment a supporting document backs.
   */
  receipt_use: ({receipt_hash}: {receipt_hash: Buffer}, options?: MethodOptions) => Promise<AssembledTransaction<Option<u64>>>

  /**
   * Construct and simulate a agent_policy transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  agent_policy: ({agent}: {agent: string}, options?: MethodOptions) => Promise<AssembledTransaction<Option<AgentPolicy>>>

  /**
   * Construct and simulate a token_symbol transaction. Returns an `AssembledTransaction` object which will have a `result` field containing the result of the simulation. If this transaction changes contract state, you will need to call `signAndSend()` on the returned object.
   */
  token_symbol: (options?: MethodOptions) => Promise<AssembledTransaction<string>>

}
export class Client extends ContractClient {
  static async deploy<T = Client>(
        /** Constructor/Initialization Args for the contract's `__constructor` method */
        {admins, token, token_symbol}: {admins: Array<string>, token: string, token_symbol: string},
    /** Options for initializing a Client as well as for calling a method, with extras specific to deploying. */
    options: MethodOptions &
      Omit<ContractClientOptions, "contractId"> & {
        /** The hash of the Wasm blob, which must already be installed on-chain. */
        wasmHash: Buffer | string;
        /** Salt used to generate the contract's ID. Passed through to {@link Operation.createCustomContract}. Default: random. */
        salt?: Buffer | Uint8Array;
        /** The format used to decode `wasmHash`, if it's provided as a string. */
        format?: "hex" | "base64";
      }
  ): Promise<AssembledTransaction<T>> {
    return ContractClient.deploy({admins, token, token_symbol}, options)
  }
  constructor(public readonly options: ContractClientOptions) {
    super(
      new ContractSpec([ "AAAAAgAAAfFXaGF0IGEgbWVtYmVyIG1heSBkby4KCiogYEFkbWluYDogcHJvcG9zZSBhbnkgYWN0aW9uOyBhcHByb3ZlIG9yIHJlamVjdCBhbnkgcHJvcG9zYWwuCiogYEFwcHJvdmVyYDogYXBwcm92ZSBvciByZWplY3QgYnVkZ2V0cywgZXhwZW5zZXMgYW5kIHBheW1lbnRzLgoqIGBPcGVyYXRvcmA6IHByb3Bvc2UgZXhwZW5zZXMgYW5kIHBheW1lbnRzIG9ubHkuCiogYEFnZW50YDogYW4gYXV0b21hdGVkIG1lbWJlciAoYW4gQUkgYWdlbnQgb3IgYSBrZWVwZXIpIHdpdGggaXRzIG93biBrZXkuCkl0IG1heSBvbmx5IHByb3Bvc2UgdGhlIGtpbmRzIGl0cyBbYEFnZW50UG9saWN5YF0gbGlzdHMsIHVwIHRvIGEgZGFpbHkKY2FwLCBhbmQgY2FuIG5ldmVyIGFwcHJvdmUgb3IgcmVqZWN0IGFueXRoaW5nIGJ1dCBpdHMgb3duIHByb3Bvc2Fscy4KQWdlbnRzIGFyZSBhZGRlZCBvbmx5IHRocm91Z2ggYEFjdGlvbjo6U2V0QWdlbnRgLCBzbyBub25lIGV4aXN0cwp3aXRob3V0IGEgcG9saWN5LgAAAAAAAAAAAAAEUm9sZQAAAAQAAAAAAAAAAAAAAAVBZG1pbgAAAAAAAAAAAAAAAAAACEFwcHJvdmVyAAAAAAAAAAAAAAAIT3BlcmF0b3IAAAAAAAAAAAAAAAVBZ2VudAAAAA==",
        "AAAABAAAAEJFcnJvciBjb2RlcyBhcmUgcGFydCBvZiB0aGUgcHVibGljIGludGVyZmFjZTogbmV2ZXIgcmVudW1iZXIgdGhlbS4AAAAAAAAAAAAFRXJyb3IAAAAAAAAWAAAAAAAAAAxVbmF1dGhvcml6ZWQAAAABAAAAAAAAAAxTZWxmQXBwcm92YWwAAAACAAAAAAAAAAhOb3RGb3VuZAAAAAMAAAAAAAAADUludmFsaWRBbW91bnQAAAAAAAAEAAAAAAAAAA5CdWRnZXRFeGNlZWRlZAAAAAAABQAAAAAAAAARSW5zdWZmaWNpZW50RnVuZHMAAAAAAAAGAAAAAAAAAAxJbnZhbGlkU3RhdGUAAAAHAAAAAAAAAAxMaW5lTm90Rm91bmQAAAAIAAAAAAAAAA9CdWRnZXRCZWxvd1BhaWQAAAAACQAAAAAAAAANQ2hhcnRNaXNtYXRjaAAAAAAAAAoAAACiVGhlIHRyZWFzdXJ5IHdvdWxkIGhhdmUgbm8gYWRtaW4sIG9yIGZld2VyIHRoYW4gdHdvIG1lbWJlcnMgYWJsZSB0bwphcHByb3ZlLCB3aGljaCB3b3VsZCBsb2NrIGl0LiBBbHNvIHJhaXNlZCBhdCBjb25zdHJ1Y3Rpb24gd2l0aCBmZXdlcgp0aGFuIHR3byBkaXN0aW5jdCBhZG1pbnMuAAAAAAAKUXVvcnVtTG9zdAAAAAAACwAAAAAAAAAITm9BZG1pbnMAAAAMAAAASlRoZSBzdXBwb3J0aW5nIGRvY3VtZW50IGFscmVhZHkgYmFja3MgYW5vdGhlciBleGVjdXRlZCBleHBlbnNlIG9yIHBheW1lbnQuAAAAAAASUmVjZWlwdEFscmVhZHlVc2VkAAAAAAANAAAANkV2ZXJ5IGV4cGVuc2UgYW5kIHBheW1lbnQgbmVlZHMgYSBzdXBwb3J0aW5nIGRvY3VtZW50LgAAAAAAD1JlY2VpcHRSZXF1aXJlZAAAAAAOAAAAUFRoZSBvcGVyYXRpb24ncyBjdXJyZW5jeSBkb2VzIG5vdCBtYXRjaCBpdHMgYnVkZ2V0IGxpbmUgKG9yIHRoZSB0cmVhc3VyeSBhc3NldCkuAAAAEEN1cnJlbmN5TWlzbWF0Y2gAAAAPAAAAY01lbWJlcnMgbGl2ZSBpbiBpbnN0YW5jZSBzdG9yYWdlLCBsb2FkZWQgb24gZXZlcnkgY2FsbCwgc28gdGhlaXIKbnVtYmVyIGlzIGNhcHBlZCBhdCBgTUFYX01FTUJFUlNgLgAAAAAOVG9vTWFueU1lbWJlcnMAAAAAABAAAABnVGhlIGFnZW50J3MgcG9saWN5IGRvZXMgbm90IGxpc3QgdGhpcyBraW5kIG9mIHByb3Bvc2FsLCBvciB0aGUga2luZApjYW4gbmV2ZXIgYmUgZGVsZWdhdGVkIHRvIGFuIGFnZW50LgAAAAAPQWdlbnROb3RBbGxvd2VkAAAAABEAAAA7VGhlIGFnZW50IGFscmVhZHkgb3BlbmVkIGBkYWlseV9jYXBgIHByb3Bvc2FscyB0b2RheSAoVVRDKS4AAAAADUFnZW50RGFpbHlDYXAAAAAAAAASAAAAhEFnZW50cyBhcmUgYWRkZWQgd2l0aCBgU2V0QWdlbnRgLCB3aGljaCBjYXJyaWVzIHRoZWlyIHBvbGljeSwgbmV2ZXIKd2l0aCBgQWRkTWVtYmVyYC4gQWxzbyByYWlzZWQgZm9yIGFuIGVtcHR5IHBvbGljeSBvciBhIHplcm8gY2FwLgAAABNBZ2VudFBvbGljeVJlcXVpcmVkAAAAABMAAAAjVGhlIHZhdWx0IGlzIG5vdCBvbiB0aGUgYWxsb3cgbGlzdC4AAAAAD1ZhdWx0Tm90QWxsb3dlZAAAAAAUAAAAPlRoZSBtb3ZlIHdvdWxkIHB1dCBtb3JlIG9mIHRoZSBmdW5kIGluIHRoZSB2YXVsdCB0aGFuIGl0cyBjYXAuAAAAAAASUmVzZXJ2ZUNhcEV4Y2VlZGVkAAAAAAAVAAAAN0EgcmVmdW5kIGxhcmdlciB0aGFuIHRoZSByZXR1cm5zIHRoZSBzb3VyY2UgaGFzIGVhcm5lZC4AAAAADVlpZWxkRXhjZWVkZWQAAAAAAAAW",
        "AAAAAgAAADZFdmVyeXRoaW5nIHRoYXQgY2hhbmdlcyBzdGF0ZSBnb2VzIHRocm91Z2ggYSBwcm9wb3NhbC4AAAAAAAAAAAAGQWN0aW9uAAAAAAAKAAAAAQAAAAAAAAAJU2V0QnVkZ2V0AAAAAAAAAQAAB9AAAAAMQnVkZ2V0Q2hhbmdlAAAAAQAAAAAAAAANUmVjb3JkRXhwZW5zZQAAAAAAAAEAAAfQAAAAB0V4cGVuc2UAAAAAAQAAAAAAAAADUGF5AAAAAAEAAAfQAAAAB1BheW1lbnQAAAAAAQAAAAAAAAAJQWRkTWVtYmVyAAAAAAAAAQAAB9AAAAAMTWVtYmVyQ2hhbmdlAAAAAQAAAAAAAAAMUmVtb3ZlTWVtYmVyAAAAAQAAABMAAAABAAAAAAAAAAdVcGdyYWRlAAAAAAEAAAPuAAAAIAAAAAEAAAA/QWRkZWQgaW4gMC41LiBBcHBlbmRlZCBzbyBwcm9wb3NhbHMgc3RvcmVkIGJ5IDAuNCBzdGlsbCBkZWNvZGUuAAAAAAhTZXRBZ2VudAAAAAEAAAfQAAAACkFnZW50R3JhbnQAAAAAAAEAAACGQWxsb3dzIGEgU0VQLTU2IHZhdWx0IGFzIGEgcmVzZXJ2ZSBkZXN0aW5hdGlvbiwgd2l0aCB0aGUgbW9zdCBvZiBhCmZ1bmQgKGluIGJhc2lzIHBvaW50cykgdGhhdCBtYXkgc2l0IGluIGl0LiBTZW5zaXRpdmUuIEFkZGVkIGluIDAuNS4AAAAAAApBbGxvd1ZhdWx0AAAAAAABAAAH0AAAAApWYXVsdEdyYW50AAAAAAABAAAAQ01vdmVzIGlkbGUgZnVuZHMgb2Ygb25lIHNvdXJjZSBpbnRvIGFuIGFsbG93ZWQgdmF1bHQuIEFkZGVkIGluIDAuNS4AAAAABkludmVzdAAAAAAAAQAAB9AAAAALUmVzZXJ2ZU1vdmUAAAAAAQAAAJ5SZXR1cm5zIGZpbmFuY2lhbCByZXR1cm5zIGVhcm5lZCBieSBhIHNvdXJjZSdzIGZ1bmRzIHRvIHdob2V2ZXIgdGhlCmZ1bmRlciBkZXNpZ25hdGVzIChwdWJsaWMgbW9uZXk6IHJldHVybnMgZ28gYmFjayB0byB0aGUgdHJlYXN1cnkgb2YKb3JpZ2luKS4gQWRkZWQgaW4gMC41LgAAAAAAC1JlZnVuZFlpZWxkAAAAAAEAAAfQAAAABlJlZnVuZAAA",
        "AAAAAQAAAAAAAAAAAAAABlJlZnVuZAAAAAAABQAAAAAAAAAGYW1vdW50AAAAAAALAAAAAAAAAAdwcm9qZWN0AAAAA+4AAAAgAAAAAAAAAAlyZWZlcmVuY2UAAAAAAAPuAAAAIAAAAAAAAAAGc291cmNlAAAAAAPuAAAAIAAAAAAAAAACdG8AAAAAABM=",
        "AAAAAQAAAG1BbiBleHBlbnNlIHBhaWQgb3V0c2lkZSB0aGUgbGVkZ2VyIChiYW5rIHRyYW5zZmVyLCBjYXNoKSBhbmQgcmVjb3JkZWQKYWdhaW5zdCBpdHMgYnVkZ2V0IGxpbmUuIE5vIGZ1bmRzIG1vdmUuAAAAAAAAAAAAAAdFeHBlbnNlAAAAAAkAAABIQWNjb3VudCB0aGUgZXhwZW5zZSBib29rcyB0bzsgbWF5IGJlIGFuIGF1eGlsaWFyeSBvZiB0aGUgbGluZSdzIGFjY291bnQuAAAAB2FjY291bnQAAAAAEQAAAAAAAAAGYW1vdW50AAAAAAALAAAAKE11c3QgbWF0Y2ggdGhlIGNoYXJ0IG9mIHRoZSBidWRnZXQgbGluZS4AAAAFY2hhcnQAAAAAAAARAAAAAAAAAARsaW5lAAAD7gAAACAAAABLU0hBLTI1NiBvZiB0aGUgcGF5ZWUgaWRlbnRpZmllciAoZS5nLiB0YXggaWQpLiBOZXZlciB0aGUgaWRlbnRpZmllciBpdHNlbGYuAAAAAAlwYXllZV9yZWYAAAAAAAPuAAAAIAAAAE1TSEEtMjU2IG9mIHRoZSBleHRlcm5hbCBwYXltZW50IGV2aWRlbmNlICh0cmFuc2ZlciByZWNlaXB0LCBjYXNoIHZvdWNoZXIgaWQpLgAAAAAAAAtwYXltZW50X3JlZgAAAAPuAAAAIAAAAAAAAAAHcHJvamVjdAAAAAPuAAAAIAAAAEBTSEEtMjU2IG9mIHRoZSBzdXBwb3J0aW5nIGRvY3VtZW50IChpbnZvaWNlLCByZWNlaXB0KS4gUmVxdWlyZWQuAAAADHJlY2VpcHRfaGFzaAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAg",
        "AAAAAQAAADFBIHBheW1lbnQgdGhhdCBsZWF2ZXMgdGhlIHRyZWFzdXJ5IG9uIHRoZSBsZWRnZXIuAAAAAAAAAAAAAAdQYXltZW50AAAAAAkAAAAAAAAAB2FjY291bnQAAAAAEQAAAAAAAAAGYW1vdW50AAAAAAALAAAAKE11c3QgbWF0Y2ggdGhlIGNoYXJ0IG9mIHRoZSBidWRnZXQgbGluZS4AAAAFY2hhcnQAAAAAAAARAAAAAAAAAARsaW5lAAAD7gAAACAAAAAAAAAAB3Byb2plY3QAAAAD7gAAACAAAAAtU0hBLTI1NiBvZiB0aGUgc3VwcG9ydGluZyBkb2N1bWVudC4gUmVxdWlyZWQuAAAAAAAADHJlY2VpcHRfaGFzaAAAA+4AAAAgAAAAN09mZi1jaGFpbiByZWZlcmVuY2UgKGUuZy4gU0hBLTI1NiBvZiB0aGUgcGF5bWVudCBVVUlEKS4AAAAACXJlZmVyZW5jZQAAAAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAgAAAAAAAAAAJ0bwAAAAAAEw==",
        "AAAAAQAAAAAAAAAAAAAACFByb3Bvc2FsAAAABwAAAAAAAAAGYWN0aW9uAAAAAAfQAAAABkFjdGlvbgAAAAAAAAAAAApjcmVhdGVkX2F0AAAAAAAGAAAAAAAAAApkZWNpZGVkX2F0AAAAAAAGAAAAAAAAAApkZWNpZGVkX2J5AAAAAAPoAAAAEwAAAAAAAAACaWQAAAAAAAYAAAAAAAAACHByb3Bvc2VyAAAAEwAAAAAAAAAGc3RhdHVzAAAAAAfQAAAADlByb3Bvc2FsU3RhdHVzAAA=",
        "AAAAAQAAADhHcmFudHMgKG9yIHVwZGF0ZXMpIGFuIGFnZW50IG1lbWJlcnNoaXAgd2l0aCBpdHMgcG9saWN5LgAAAAAAAAAKQWdlbnRHcmFudAAAAAAAAgAAAAAAAAAFYWdlbnQAAAAAAAATAAAAAAAAAAZwb2xpY3kAAAAAB9AAAAALQWdlbnRQb2xpY3kA",
        "AAAAAQAAAIpBIGJ1ZGdldCBsaW5lIG9mIGEgcHJvamVjdCwgZnVuZGVkIGJ5IG9uZSBzb3VyY2UuIEFtb3VudHMgYXJlIGZpeGVkIHBvaW50CndpdGggNyBkZWNpbWFscyBpbiBgY3VycmVuY3lgICg0NSwwMDAgQ09QIGlzIGA0NTBfMDAwXzAwMF8wMDBgKS4AAAAAAAAAAAAKQnVkZ2V0TGluZQAAAAAABQAAADBEZWZhdWx0IGFjY291bnQgY29kZSBpbiB0aGF0IGNoYXJ0LCBlLmcuIGA1MTM1YC4AAAAHYWNjb3VudAAAAAARAAAAAAAAAAZidWRnZXQAAAAAAAsAAAA9Q2hhcnQgb2YgYWNjb3VudHMgdGhlIGxpbmUgYm9va3MgdG8sIGUuZy4gYENPX1BVQ2Agb3IgYElGUlNgLgAAAAAAAAVjaGFydAAAAAAAABEAAAAtQ3VycmVuY3kgb2YgdGhlIGJ1ZGdldCwgZS5nLiBgQ09QYCBvciBgVVNEQ2AuAAAAAAAACGN1cnJlbmN5AAAAEQAAAAAAAAAEcGFpZAAAAAs=",
        "AAAAAQAAAAAAAAAAAAAAClZhdWx0R3JhbnQAAAAAAAIAAAAoMCByZW1vdmVzIHRoZSB2YXVsdCBmcm9tIHRoZSBhbGxvdyBsaXN0LgAAAAdtYXhfYnBzAAAAAAQAAAAAAAAABXZhdWx0AAAAAAAAEw==",
        "AAAAAQAAANhXaGF0IGFuIGFnZW50IG1heSBwcm9wb3NlLiBgYWxsb3dlZGAgaG9sZHMgcHJvcG9zYWwga2luZHMgKGBleHBlbnNlYCwKYHBheWApOyBgZGFpbHlfY2FwYCBib3VuZHMgaG93IG1hbnkgcHJvcG9zYWxzIGl0IGNhbiBvcGVuIHBlciBVVEMgZGF5LCBzbwphIGNvbXByb21pc2VkIG9yIG1pc2JlaGF2aW5nIGFnZW50IGNhbiBhdCBtb3N0IGZsb29kIHRoZSBxdWV1ZSBhIGxpdHRsZS4AAAAAAAAAC0FnZW50UG9saWN5AAAAAAIAAAAAAAAAB2FsbG93ZWQAAAAD6gAAABEAAAAAAAAACWRhaWx5X2NhcAAAAAAAAAQ=",
        "AAAAAQAAAAAAAAAAAAAAC1Jlc2VydmVNb3ZlAAAAAAQAAAAAAAAABmFtb3VudAAAAAAACwAAAAAAAAAHcHJvamVjdAAAAAPuAAAAIAAAAAAAAAAGc291cmNlAAAAAAPuAAAAIAAAAAAAAAAFdmF1bHQAAAAAAAAT",
        "AAAAAQAAAAAAAAAAAAAADEJ1ZGdldENoYW5nZQAAAAcAAAAAAAAAB2FjY291bnQAAAAAEQAAAAAAAAAGYW1vdW50AAAAAAALAAAAAAAAAAVjaGFydAAAAAAAABEAAAAAAAAACGN1cnJlbmN5AAAAEQAAAAAAAAAEbGluZQAAA+4AAAAgAAAAAAAAAAdwcm9qZWN0AAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAg",
        "AAAAAQAAAAAAAAAAAAAADE1lbWJlckNoYW5nZQAAAAIAAAAAAAAABm1lbWJlcgAAAAAAEwAAAAAAAAAEcm9sZQAAB9AAAAAEUm9sZQ==",
        "AAAAAgAAAAAAAAAAAAAADlByb3Bvc2FsU3RhdHVzAAAAAAADAAAAAAAAAAAAAAAHUGVuZGluZwAAAAAAAAAAAAAAAAhFeGVjdXRlZAAAAAAAAAAAAAAACFJlamVjdGVk",
        "AAAABQAAAGhUb3BpY3M6IGAoImFnZW50X3NldCIsIGFnZW50KWAuIEFuIGFnZW50IHdhcyBncmFudGVkIG1lbWJlcnNoaXAgb3IgaGFkIGl0cwpwb2xpY3kgY2hhbmdlZC4gQWRkZWQgaW4gMC41LgAAAAAAAAAIQWdlbnRTZXQAAAABAAAACWFnZW50X3NldAAAAAAAAAYAAAAAAAAABWFnZW50AAAAAAAAEwAAAAEAAAAAAAAAB2FsbG93ZWQAAAAD6gAAABEAAAAAAAAAAAAAAAlkYWlseV9jYXAAAAAAAAAEAAAAAAAAAAAAAAALcHJvcG9zYWxfaWQAAAAABgAAAAAAAAAAAAAACHByb3Bvc2VyAAAAEwAAAAAAAAAAAAAACGFwcHJvdmVyAAAAEwAAAAAAAAAC",
        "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",
        "AAAABQAAAHFUb3BpY3M6IGAoInBheW1lbnRfZXhlY3V0ZWQiLCBwcm9qZWN0KWAuIEEgcGF5bWVudCB0aGF0IGxlZnQgdGhlIHRyZWFzdXJ5Cm9uIHRoZSBsZWRnZXIsIHdpdGggaXRzIHByb29mIG9mIHNwZW5kLgAAAAAAAAAAAAAPUGF5bWVudEV4ZWN1dGVkAAAAAAEAAAAQcGF5bWVudF9leGVjdXRlZAAAABAAAAAAAAAAB3Byb2plY3QAAAAD7gAAACAAAAABAAAAAAAAAARsaW5lAAAD7gAAACAAAAAAAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAgAAAAAAAAAAAAAAALcHJvcG9zYWxfaWQAAAAABgAAAAAAAAAAAAAAAnRvAAAAAAATAAAAAAAAAAAAAAAGYW1vdW50AAAAAAALAAAAAAAAAAAAAAAIY3VycmVuY3kAAAARAAAAAAAAAAAAAAAFY2hhcnQAAAAAAAARAAAAAAAAAAAAAAAHYWNjb3VudAAAAAARAAAAAAAAAAAAAAAMcmVjZWlwdF9oYXNoAAAD7gAAACAAAAAAAAAAAAAAAAlyZWZlcmVuY2UAAAAAAAPuAAAAIAAAAAAAAAAAAAAACHByb3Bvc2VyAAAAEwAAAAAAAAAAAAAACGFwcHJvdmVyAAAAEwAAAAAAAAAAAAAACWxpbmVfcGFpZAAAAAAAAAsAAAAAAAAAAAAAAAtsaW5lX2J1ZGdldAAAAAALAAAAAAAAAAAAAAAMc291cmNlX2Z1bmRzAAAACwAAAAAAAAAC",
        "AAAABQAAACNUb3BpY3M6IGAoInByb3Bvc2FsX2NyZWF0ZWQiLCBpZClgLgAAAAAAAAAAD1Byb3Bvc2FsQ3JlYXRlZAAAAAABAAAAEHByb3Bvc2FsX2NyZWF0ZWQAAAADAAAAAAAAAAJpZAAAAAAABgAAAAEAAAAAAAAACHByb3Bvc2VyAAAAEwAAAAAAAAAAAAAABGtpbmQAAAARAAAAAAAAAAI=",
        "AAAABQAAAJBUb3BpY3M6IGAoImNvbnRyYWN0X3VwZ3JhZGVkIiwgcHJvcG9zYWxfaWQpYC4gRW1pdHRlZCBiZWZvcmUgdGhlIGNvZGUgaXMKcmVwbGFjZWQsIHNvIGEgcmVhZGVyIGtub3dzIHRoZSBydWxlcyBtYXkgaGF2ZSBjaGFuZ2VkIGZyb20gdGhpcyBwb2ludC4AAAAAAAAAEENvbnRyYWN0VXBncmFkZWQAAAABAAAAEWNvbnRyYWN0X3VwZ3JhZGVkAAAAAAAABAAAAAAAAAALcHJvcG9zYWxfaWQAAAAABgAAAAEAAAAAAAAACXdhc21faGFzaAAAAAAAA+4AAAAgAAAAAAAAAAAAAAAIcHJvcG9zZXIAAAATAAAAAAAAAAAAAAAIYXBwcm92ZXIAAAATAAAAAAAAAAI=",
        "AAAABQAAAHlUb3BpY3M6IGAoInByb3Bvc2FsX2V4ZWN1dGVkIiwgaWQpYC4gRW1pdHRlZCBmb3IgZXZlcnkgZXhlY3V0ZWQgcHJvcG9zYWwsCnNvIGdvdmVybmFuY2UgY2FuIGJlIGF1ZGl0ZWQgZnJvbSBldmVudHMgYWxvbmUuAAAAAAAAAAAAABBQcm9wb3NhbEV4ZWN1dGVkAAAAAQAAABFwcm9wb3NhbF9leGVjdXRlZAAAAAAAAAQAAAAAAAAAAmlkAAAAAAAGAAAAAQAAAAAAAAAEa2luZAAAABEAAAAAAAAAAAAAAAhwcm9wb3NlcgAAABMAAAAAAAAAAAAAAAhhcHByb3ZlcgAAABMAAAAAAAAAAg==",
        "AAAABQAAACRUb3BpY3M6IGAoInByb3Bvc2FsX3JlamVjdGVkIiwgaWQpYC4AAAAAAAAAEFByb3Bvc2FsUmVqZWN0ZWQAAAABAAAAEXByb3Bvc2FsX3JlamVjdGVkAAAAAAAAAgAAAAAAAAACaWQAAAAAAAYAAAABAAAAAAAAAAtyZWplY3RlZF9ieQAAAAATAAAAAAAAAAI=",
        "AAAAAAAAANBNb3ZlcyBgYW1vdW50YCBvZiB0aGUgdHJlYXN1cnkgYXNzZXQgZnJvbSBgZnJvbWAgaW50byB0aGUgdHJlYXN1cnksCmVhcm1hcmtlZCBmb3IgYHByb2plY3RgIGJ5IGZ1bmRpbmcgYHNvdXJjZWAuIEFueW9uZSBtYXkgZnVuZCAoZS5nLiB0aGUKZnVuZGVyIGRpcmVjdGx5KS4gUmV0dXJucyB3aGF0IHRoaXMgc291cmNlIG5vdyBob2xkcyBmb3IgdGhlIHByb2plY3QuAAAABGZ1bmQAAAAEAAAAAAAAAARmcm9tAAAAEwAAAAAAAAAHcHJvamVjdAAAAAPuAAAAIAAAAAAAAAAGc291cmNlAAAAAAPuAAAAIAAAAAAAAAAGYW1vdW50AAAAAAALAAAAAQAAA+kAAAALAAAAAw==",
        "AAAAAAAAAAAAAAAEbGluZQAAAAMAAAAAAAAAB3Byb2plY3QAAAAD7gAAACAAAAAAAAAABGxpbmUAAAPuAAAAIAAAAAAAAAAGc291cmNlAAAAAAPuAAAAIAAAAAEAAAPoAAAH0AAAAApCdWRnZXRMaW5lAAA=",
        "AAAAAAAAAAAAAAAEcm9sZQAAAAEAAAAAAAAABm1lbWJlcgAAAAAAEwAAAAEAAAPoAAAH0AAAAARSb2xl",
        "AAAAAAAAAAAAAAAFZnVuZHMAAAAAAAACAAAAAAAAAAdwcm9qZWN0AAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAgAAAAAQAAAAs=",
        "AAAAAAAAAAAAAAAFdG9rZW4AAAAAAAAAAAAAAQAAABM=",
        "AAAAAAAAAP5CcmluZ3MgZnVuZHMgYmFjayBmcm9tIGEgdmF1bHQgaW50byB0aGUgdHJlYXN1cnkuIEFueSBtZW1iZXIgbWF5IGNhbGwKaXQsIGFnZW50cyBpbmNsdWRlZCwgd2l0aCBubyBzZWNvbmQgc2lnbmF0dXJlOiB0aGUgbW9uZXkgY2FuIG9ubHkKcmV0dXJuIHRvIHRoaXMgY29udHJhY3QsIHNvIGl0IGNhbm5vdCBiZSBkaXZlcnRlZC4gV2hhdGV2ZXIgZXhjZWVkcwp0aGUgcHJpbmNpcGFsIGlzIGJvb2tlZCBhcyByZXR1cm5zIG9mIHRoYXQgc291cmNlLgAAAAAABmRpdmVzdAAAAAAABQAAAAAAAAAGY2FsbGVyAAAAAAATAAAAAAAAAAdwcm9qZWN0AAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAgAAAAAAAAAAV2YXVsdAAAAAAAABMAAAAAAAAABmFtb3VudAAAAAAACwAAAAEAAAPpAAAACwAAAAM=",
        "AAAAAAAAAHxSZWplY3RzIGEgcGVuZGluZyBwcm9wb3NhbC4gQWRtaW5zIGFuZCBhcHByb3ZlcnMgbWF5IHJlamVjdCB3aGF0IHRoZXkKY291bGQgYXBwcm92ZTsgYW55b25lIG1heSB3aXRoZHJhdyB0aGVpciBvd24gcHJvcG9zYWwuAAAABnJlamVjdAAAAAAAAgAAAAAAAAAGbWVtYmVyAAAAAAATAAAAAAAAAAJpZAAAAAAABgAAAAEAAAPpAAAAAgAAAAM=",
        "AAAAAAAAAHlBcHByb3ZlcyBhbmQgZXhlY3V0ZXMgYSBwcm9wb3NhbC4gVGhlIGFwcHJvdmVyIGlzIG5ldmVyIHRoZSBwcm9wb3NlcjsKbWVtYmVyc2hpcCBhbmQgY29kZSBjaGFuZ2VzIG5lZWQgYW4gYWRtaW4gYXBwcm92ZXIuAAAAAAAAB2FwcHJvdmUAAAAAAgAAAAAAAAAIYXBwcm92ZXIAAAATAAAAAAAAAAJpZAAAAAAABgAAAAEAAAPpAAAAAgAAAAM=",
        "AAAAAAAAAAAAAAAHbWVtYmVycwAAAAAAAAAAAQAAA+wAAAATAAAH0AAAAARSb2xl",
        "AAAAAAAAAQdPcGVucyBhIHByb3Bvc2FsLiBBZG1pbnMgbWF5IHByb3Bvc2UgYW55dGhpbmc7IG9wZXJhdG9ycyBtYXkgcHJvcG9zZQpleHBlbnNlcyBhbmQgcGF5bWVudHM7IGFwcHJvdmVycyBtYXkgbm90IHByb3Bvc2UuIEV2ZXJ5IGFjdGlvbiBpcwp2YWxpZGF0ZWQgaGVyZSwgc28gaW52YWxpZCBwcm9wb3NhbHMgYXJlIG5ldmVyIHN0b3JlZCwgYW5kIGFnYWluIHdoZW4KaXQgaXMgYXBwcm92ZWQsIGJlY2F1c2Ugc3RhdGUgbWF5IGhhdmUgY2hhbmdlZCBpbiBiZXR3ZWVuLgAAAAAHcHJvcG9zZQAAAAACAAAAAAAAAAhwcm9wb3NlcgAAABMAAAAAAAAABmFjdGlvbgAAAAAH0AAAAAZBY3Rpb24AAAAAAAEAAAPpAAAABgAAAAM=",
        "AAAAAAAAAEZQcmluY2lwYWwsIHNoYXJlcyBhbmQgY3VycmVudCB2YWx1ZSBvZiBhIHNvdXJjZSdzIHBvc2l0aW9uIGluIGEgdmF1bHQuAAAAAAAHcmVzZXJ2ZQAAAAADAAAAAAAAAAdwcm9qZWN0AAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAgAAAAAAAAAAV2YXVsdAAAAAAAABMAAAABAAAD7QAAAAMAAAALAAAACwAAAAs=",
        "AAAAAAAAAAAAAAAHdmVyc2lvbgAAAAAAAAAAAQAAABA=",
        "AAAAAAAAAAAAAAAIcHJvcG9zYWwAAAABAAAAAAAAAAJpZAAAAAAABgAAAAEAAAPoAAAH0AAAAAhQcm9wb3NhbA==",
        "AAAAAAAAADBSZXR1cm5zIGVhcm5lZCBieSBhIHNvdXJjZSBhbmQgbm90IHlldCByZWZ1bmRlZC4AAAAIeWllbGRfb2YAAAACAAAAAAAAAAdwcm9qZWN0AAAAA+4AAAAgAAAAAAAAAAZzb3VyY2UAAAAAA+4AAAAgAAAAAQAAAAs=",
        "AAAAAAAAADtDYXAgb2YgYW4gYWxsb3dlZCB2YXVsdCBpbiBiYXNpcyBwb2ludHMgKDAgaWYgbm90IGFsbG93ZWQpLgAAAAAJdmF1bHRfY2FwAAAAAAAAAQAAAAAAAAAFdmF1bHQAAAAAAAATAAAAAQAAAAQ=",
        "AAAAAAAAADVQcm9wb3NhbHMgYGFnZW50YCBoYXMgb3BlbmVkIHRvZGF5IChVVEMpIGFuZCBpdHMgY2FwLgAAAAAAAAthZ2VudF91c2FnZQAAAAABAAAAAAAAAAVhZ2VudAAAAAAAABMAAAABAAAD7QAAAAIAAAAEAAAABA==",
        "AAAAAAAAAEtQcm9wb3NhbCBpZCBvZiB0aGUgZXhlY3V0ZWQgZXhwZW5zZSBvciBwYXltZW50IGEgc3VwcG9ydGluZyBkb2N1bWVudCBiYWNrcy4AAAAAC3JlY2VpcHRfdXNlAAAAAAEAAAAAAAAADHJlY2VpcHRfaGFzaAAAA+4AAAAgAAAAAQAAA+gAAAAG",
        "AAAAAAAAAAAAAAAMYWdlbnRfcG9saWN5AAAAAQAAAAAAAAAFYWdlbnQAAAAAAAATAAAAAQAAA+gAAAfQAAAAC0FnZW50UG9saWN5AA==",
        "AAAAAAAAAAAAAAAMdG9rZW5fc3ltYm9sAAAAAAAAAAEAAAAR",
        "AAAAAAAAAW5DcmVhdGVzIHRoZSB0cmVhc3VyeSBmb3Igb25lIG9yZ2FuaXNhdGlvbi4gYGFkbWluc2AgYXJlIHRoZQpvcmdhbmlzYXRpb24ncyBvd24gcGVvcGxlOyBUcnV3YXksIGFzIGRlcGxveWVyLCBpcyBub3QgYSBtZW1iZXIuCmB0b2tlbmAgaXMgdGhlIGFzc2V0IGhlbGQgb24gdGhlIGxlZGdlciBhbmQgYHRva2VuX3N5bWJvbGAgaXRzIGNvZGUKKGUuZy4gYFVTRENgKSwgd2hpY2ggcGF5bWVudCBidWRnZXQgbGluZXMgbXVzdCB1c2UuCkF0IGxlYXN0IHR3byBkaXN0aW5jdCBhZG1pbnMgYXJlIHJlcXVpcmVkLCBzbyB0aGF0IHRoZSBmaXJzdCBwcm9wb3NhbApjYW4gYmUgYXBwcm92ZWQgYnkgc29tZW9uZSBvdGhlciB0aGFuIGl0cyBwcm9wb3Nlci4AAAAAAA1fX2NvbnN0cnVjdG9yAAAAAAAAAwAAAAAAAAAGYWRtaW5zAAAAAAPqAAAAEwAAAAAAAAAFdG9rZW4AAAAAAAATAAAAAAAAAAx0b2tlbl9zeW1ib2wAAAARAAAAAA==" ]),
      options
    )
  }
  public readonly fromJSON = {
    fund: this.txFromJSON<Result<i128>>,
        line: this.txFromJSON<Option<BudgetLine>>,
        role: this.txFromJSON<Option<Role>>,
        funds: this.txFromJSON<i128>,
        token: this.txFromJSON<string>,
        divest: this.txFromJSON<Result<i128>>,
        reject: this.txFromJSON<Result<void>>,
        approve: this.txFromJSON<Result<void>>,
        members: this.txFromJSON<Map<string, Role>>,
        propose: this.txFromJSON<Result<u64>>,
        reserve: this.txFromJSON<readonly [i128, i128, i128]>,
        version: this.txFromJSON<string>,
        proposal: this.txFromJSON<Option<Proposal>>,
        yield_of: this.txFromJSON<i128>,
        vault_cap: this.txFromJSON<u32>,
        agent_usage: this.txFromJSON<readonly [u32, u32]>,
        receipt_use: this.txFromJSON<Option<u64>>,
        agent_policy: this.txFromJSON<Option<AgentPolicy>>,
        token_symbol: this.txFromJSON<string>
  }
}