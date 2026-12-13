use soroban_sdk::{contracterror, contracttype, Address, BytesN, Symbol, Vec};

/// What a member may do.
///
/// * `Admin`: propose any action; approve or reject any proposal.
/// * `Approver`: approve or reject budgets, expenses and payments.
/// * `Operator`: propose expenses and payments only.
/// * `Agent`: an automated member (an AI agent or a keeper) with its own key.
///   It may only propose the kinds its [`AgentPolicy`] lists, up to a daily
///   cap, and can never approve or reject anything but its own proposals.
///   Agents are added only through `Action::SetAgent`, so none exists
///   without a policy.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Admin,
    Approver,
    Operator,
    Agent,
}

/// What an agent may propose. `allowed` holds proposal kinds (`expense`,
/// `pay`); `daily_cap` bounds how many proposals it can open per UTC day, so
/// a compromised or misbehaving agent can at most flood the queue a little.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentPolicy {
    pub allowed: Vec<Symbol>,
    pub daily_cap: u32,
}

/// Grants (or updates) an agent membership with its policy.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentGrant {
    pub agent: Address,
    pub policy: AgentPolicy,
}

/// A budget line of a project, funded by one source. Amounts are fixed point
/// with 7 decimals in `currency` (45,000 COP is `450_000_000_000`).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetLine {
    /// Chart of accounts the line books to, e.g. `CO_PUC` or `IFRS`.
    pub chart: Symbol,
    /// Default account code in that chart, e.g. `5135`.
    pub account: Symbol,
    /// Currency of the budget, e.g. `COP` or `USDC`.
    pub currency: Symbol,
    pub budget: i128,
    pub paid: i128,
}

/// Identifies a budget line: project, line and funding source, each the
/// SHA-256 of an opaque identifier.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineKey {
    pub project: BytesN<32>,
    pub line: BytesN<32>,
    pub source: BytesN<32>,
}

/// Identifies the funds one source holds in the treasury for one project.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FundKey {
    pub project: BytesN<32>,
    pub source: BytesN<32>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BudgetChange {
    pub project: BytesN<32>,
    pub line: BytesN<32>,
    pub source: BytesN<32>,
    pub chart: Symbol,
    pub account: Symbol,
    pub currency: Symbol,
    pub amount: i128,
}

/// An expense paid outside the ledger (bank transfer, cash) and recorded
/// against its budget line. No funds move.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Expense {
    pub project: BytesN<32>,
    pub line: BytesN<32>,
    pub source: BytesN<32>,
    pub amount: i128,
    /// Must match the chart of the budget line.
    pub chart: Symbol,
    /// Account the expense books to; may be an auxiliary of the line's account.
    pub account: Symbol,
    /// SHA-256 of the supporting document (invoice, receipt). Required.
    pub receipt_hash: BytesN<32>,
    /// SHA-256 of the external payment evidence (transfer receipt, cash voucher id).
    pub payment_ref: BytesN<32>,
    /// SHA-256 of the payee identifier (e.g. tax id). Never the identifier itself.
    pub payee_ref: BytesN<32>,
}

/// A payment that leaves the treasury on the ledger.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Payment {
    pub project: BytesN<32>,
    pub line: BytesN<32>,
    pub source: BytesN<32>,
    pub to: Address,
    pub amount: i128,
    /// Must match the chart of the budget line.
    pub chart: Symbol,
    pub account: Symbol,
    /// SHA-256 of the supporting document. Required.
    pub receipt_hash: BytesN<32>,
    /// Off-chain reference (e.g. SHA-256 of the payment UUID).
    pub reference: BytesN<32>,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemberChange {
    pub member: Address,
    pub role: Role,
}

/// Everything that changes state goes through a proposal.
// Contract types cannot hold a Box, so the size gap between variants is accepted.
#[allow(clippy::large_enum_variant)]
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    SetBudget(BudgetChange),
    RecordExpense(Expense),
    Pay(Payment),
    AddMember(MemberChange),
    RemoveMember(Address),
    Upgrade(BytesN<32>),
    /// Added in 0.5. Appended so proposals stored by 0.4 still decode.
    SetAgent(AgentGrant),
    /// Allows a SEP-56 vault as a reserve destination, with the most of a
    /// fund (in basis points) that may sit in it. Sensitive. Added in 0.5.
    AllowVault(VaultGrant),
    /// Moves idle funds of one source into an allowed vault. Added in 0.5.
    Invest(ReserveMove),
    /// Returns financial returns earned by a source's funds to whoever the
    /// funder designates (public money: returns go back to the treasury of
    /// origin). Added in 0.5.
    RefundYield(Refund),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultGrant {
    pub vault: Address,
    /// 0 removes the vault from the allow list.
    pub max_bps: u32,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReserveMove {
    pub project: BytesN<32>,
    pub source: BytesN<32>,
    pub vault: Address,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refund {
    pub project: BytesN<32>,
    pub source: BytesN<32>,
    pub to: Address,
    pub amount: i128,
    pub reference: BytesN<32>,
}

/// What one source holds in one vault: what it put in, and the shares.
#[contracttype]
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ReservePosition {
    pub principal: i128,
    pub shares: i128,
}

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProposalStatus {
    Pending,
    Executed,
    Rejected,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Proposal {
    pub id: u64,
    pub proposer: Address,
    pub action: Action,
    pub status: ProposalStatus,
    pub decided_by: Option<Address>,
    pub created_at: u64,
    pub decided_at: u64,
}

/// Error codes are part of the public interface: never renumber them.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    Unauthorized = 1,
    SelfApproval = 2,
    NotFound = 3,
    InvalidAmount = 4,
    BudgetExceeded = 5,
    InsufficientFunds = 6,
    InvalidState = 7,
    LineNotFound = 8,
    BudgetBelowPaid = 9,
    ChartMismatch = 10,
    /// The treasury would have no admin, or fewer than two members able to
    /// approve, which would lock it. Also raised at construction with fewer
    /// than two distinct admins.
    QuorumLost = 11,
    NoAdmins = 12,
    /// The supporting document already backs another executed expense or payment.
    ReceiptAlreadyUsed = 13,
    /// Every expense and payment needs a supporting document.
    ReceiptRequired = 14,
    /// The operation's currency does not match its budget line (or the treasury asset).
    CurrencyMismatch = 15,
    /// Members live in instance storage, loaded on every call, so their
    /// number is capped at `MAX_MEMBERS`.
    TooManyMembers = 16,
    /// The agent's policy does not list this kind of proposal, or the kind
    /// can never be delegated to an agent.
    AgentNotAllowed = 17,
    /// The agent already opened `daily_cap` proposals today (UTC).
    AgentDailyCap = 18,
    /// Agents are added with `SetAgent`, which carries their policy, never
    /// with `AddMember`. Also raised for an empty policy or a zero cap.
    AgentPolicyRequired = 19,
    /// The vault is not on the allow list.
    VaultNotAllowed = 20,
    /// The move would put more of the fund in the vault than its cap.
    ReserveCapExceeded = 21,
    /// A refund larger than the returns the source has earned.
    YieldExceeded = 22,
}
