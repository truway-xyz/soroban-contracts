use soroban_sdk::auth::{ContractContext, InvokerContractAuthEntry, SubContractInvocation};
use soroban_sdk::{
    contract, contractclient, contractimpl, contractmeta, panic_with_error, symbol_short, token,
    vec, Address, BytesN, ContractExecutable, Env, IntoVal, Map, String, Symbol, Vec,
};
use truway_common::ttl;

use crate::events::{
    AgentProposed, AgentSet, BudgetSet, ContractUpgraded, ExpenseRecorded, MemberAdded,
    MemberRemoved, PaymentExecuted, ProjectFunded, ProposalCreated, ProposalExecuted,
    ProposalRejected, ReserveMoved, VaultAllowed, YieldAccrued, YieldRefunded,
};
use crate::storage;
use crate::types::{
    Action, AgentGrant, AgentPolicy, BudgetChange, BudgetLine, Error, Expense, FundKey, LineKey,
    MemberChange, Payment, Proposal, ProposalStatus, Refund, ReserveMove, Role, VaultGrant,
};

// Declares the open standard this contract implements, so indexers, auditors
// and government systems can recognise it without asking Truway.
contractmeta!(key = "event_schema", val = "proof-of-spend/1");

/// Members are kept in instance storage, which is loaded on every call, so
/// their number is bounded. A treasury has a handful of signers; field teams
/// that only propose expenses fit comfortably.
pub const MAX_MEMBERS: u32 = 32;

/// Version of this code. Read by off-chain services to know which features
/// are live (the WASM hash says *that* the code changed, this says *what*).
pub const VERSION: &str = "0.5.0";

/// Highest daily cap an agent policy may carry.
pub const MAX_AGENT_DAILY_CAP: u32 = 500;

const DAY_SECONDS: u64 = 86_400;

/// The part of SEP-56 the reserve uses. Any compliant vault works.
#[allow(dead_code)]
#[contractclient(name = "VaultClient")]
pub trait Sep56Vault {
    fn deposit(env: Env, assets: i128, receiver: Address, from: Address, operator: Address)
        -> i128;
    fn withdraw(
        env: Env,
        assets: i128,
        receiver: Address,
        owner: Address,
        operator: Address,
    ) -> i128;
    fn convert_to_assets(env: Env, shares: i128) -> i128;
}

fn fund_key(project: &BytesN<32>, source: &BytesN<32>) -> FundKey {
    FundKey {
        project: project.clone(),
        source: source.clone(),
    }
}

fn check_vault_grant(g: &VaultGrant) -> Result<(), Error> {
    if g.max_bps > 10_000 {
        return Err(Error::InvalidAmount);
    }
    Ok(())
}

/// An investment needs an allowed vault, liquid funds, and room under the
/// vault's cap measured against everything the source holds.
fn check_invest(env: &Env, m: &ReserveMove) -> Result<(), Error> {
    if m.amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    let cap = storage::vault_cap(env, &m.vault);
    if cap == 0 {
        return Err(Error::VaultNotAllowed);
    }
    let fund = fund_key(&m.project, &m.source);
    let liquid = storage::funds(env, &fund);
    if liquid < m.amount {
        return Err(Error::InsufficientFunds);
    }
    let pos = storage::reserve(env, &fund, &m.vault);
    let held = liquid + pos.principal;
    if (pos.principal + m.amount) * 10_000 > held * cap as i128 {
        return Err(Error::ReserveCapExceeded);
    }
    Ok(())
}

fn check_refund(env: &Env, r: &Refund) -> Result<(), Error> {
    if r.amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    if r.amount > storage::yield_of(env, &fund_key(&r.project, &r.source)) {
        return Err(Error::YieldExceeded);
    }
    Ok(())
}

#[contract]
pub struct BudgetTreasury;

fn role_of(env: &Env, who: &Address) -> Option<Role> {
    storage::members(env).get(who.clone())
}

fn kind_of(action: &Action) -> Symbol {
    match action {
        Action::SetBudget(_) => symbol_short!("budget"),
        Action::RecordExpense(_) => symbol_short!("expense"),
        Action::Pay(_) => symbol_short!("pay"),
        Action::AddMember(_) => symbol_short!("add_mbr"),
        Action::RemoveMember(_) => symbol_short!("rm_mbr"),
        Action::Upgrade(_) => symbol_short!("upgrade"),
        Action::SetAgent(_) => symbol_short!("set_agent"),
        Action::AllowVault(_) => symbol_short!("allow_vlt"),
        Action::Invest(_) => symbol_short!("invest"),
        Action::RefundYield(_) => symbol_short!("refund"),
    }
}

/// Kinds an agent may ever be allowed to propose. Budgets, membership and
/// code changes stay with people.
fn delegable(kind: &Symbol) -> bool {
    *kind == symbol_short!("expense")
        || *kind == symbol_short!("pay")
        || *kind == symbol_short!("invest")
}

fn check_agent_grant(env: &Env, g: &AgentGrant) -> Result<(), Error> {
    if g.policy.allowed.is_empty()
        || g.policy.daily_cap == 0
        || g.policy.daily_cap > MAX_AGENT_DAILY_CAP
    {
        return Err(Error::AgentPolicyRequired);
    }
    if g.policy.allowed.iter().any(|k| !delegable(&k)) {
        return Err(Error::AgentNotAllowed);
    }
    members_with_role(env, &g.agent, Role::Agent).map(|_| ())
}

/// Counts one more proposal against the agent's daily cap, or refuses it.
fn spend_agent_allowance(
    env: &Env,
    agent: &Address,
    kind: &Symbol,
) -> Result<(u32, AgentPolicy), Error> {
    let policy = storage::agent_policy(env, agent).ok_or(Error::AgentPolicyRequired)?;
    if !policy.allowed.contains(kind) || !delegable(kind) {
        return Err(Error::AgentNotAllowed);
    }
    let day = env.ledger().timestamp() / DAY_SECONDS;
    let used = storage::agent_day_count(env, agent, day);
    if used >= policy.daily_cap {
        return Err(Error::AgentDailyCap);
    }
    storage::set_agent_day_count(env, agent, day, used + 1);
    Ok((used + 1, policy))
}

/// Membership and code changes can lock or capture the treasury, so only an
/// admin may propose or approve them.
fn is_sensitive(action: &Action) -> bool {
    matches!(
        action,
        Action::AddMember(_)
            | Action::RemoveMember(_)
            | Action::Upgrade(_)
            | Action::SetAgent(_)
            | Action::AllowVault(_)
    )
}

fn line_key(project: &BytesN<32>, line: &BytesN<32>, source: &BytesN<32>) -> LineKey {
    LineKey {
        project: project.clone(),
        line: line.clone(),
        source: source.clone(),
    }
}

/// Checks shared by expenses and payments: a supporting document that was
/// never used, an existing line in the same chart, and room in its budget.
fn check_spend(
    env: &Env,
    key: &LineKey,
    amount: i128,
    chart: &Symbol,
    receipt_hash: &BytesN<32>,
) -> Result<BudgetLine, Error> {
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    if receipt_hash.to_array() == [0u8; 32] {
        return Err(Error::ReceiptRequired);
    }
    if storage::receipt_use(env, receipt_hash).is_some() {
        return Err(Error::ReceiptAlreadyUsed);
    }
    let line = storage::line(env, key).ok_or(Error::LineNotFound)?;
    if &line.chart != chart {
        return Err(Error::ChartMismatch);
    }
    let new_paid = line.paid.checked_add(amount).ok_or(Error::InvalidAmount)?;
    if new_paid > line.budget {
        return Err(Error::BudgetExceeded);
    }
    Ok(line)
}

fn check_expense(env: &Env, x: &Expense) -> Result<BudgetLine, Error> {
    let key = line_key(&x.project, &x.line, &x.source);
    check_spend(env, &key, x.amount, &x.chart, &x.receipt_hash)
}

/// A payment also needs its line to be in the treasury asset and enough funds
/// from its source for this project.
fn check_payment(env: &Env, p: &Payment) -> Result<BudgetLine, Error> {
    let key = line_key(&p.project, &p.line, &p.source);
    let line = check_spend(env, &key, p.amount, &p.chart, &p.receipt_hash)?;
    if line.currency != storage::token_symbol(env) {
        return Err(Error::CurrencyMismatch);
    }
    let fund = FundKey {
        project: p.project.clone(),
        source: p.source.clone(),
    };
    if storage::funds(env, &fund) < p.amount {
        return Err(Error::InsufficientFunds);
    }
    Ok(line)
}

fn check_budget(env: &Env, b: &BudgetChange) -> Result<(), Error> {
    if b.amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    if let Some(l) = storage::line(env, &line_key(&b.project, &b.line, &b.source)) {
        if b.amount < l.paid {
            return Err(Error::BudgetBelowPaid);
        }
        if l.paid > 0 && l.currency != b.currency {
            return Err(Error::CurrencyMismatch);
        }
    }
    Ok(())
}

/// The treasury must always keep at least one admin and two members able to
/// approve; otherwise no proposal could ever pass again.
fn keeps_quorum(members: &Map<Address, Role>) -> bool {
    let admins = members
        .values()
        .iter()
        .filter(|r| *r == Role::Admin)
        .count();
    let deciders = members
        .values()
        .iter()
        .filter(|r| *r == Role::Admin || *r == Role::Approver)
        .count();
    admins >= 1 && deciders >= 2
}

/// Members after adding `m` (or changing its role), if the result is valid.
fn members_with(env: &Env, m: &MemberChange) -> Result<Map<Address, Role>, Error> {
    if m.role == Role::Agent {
        return Err(Error::AgentPolicyRequired);
    }
    members_with_role(env, &m.member, m.role)
}

fn members_with_role(env: &Env, member: &Address, role: Role) -> Result<Map<Address, Role>, Error> {
    let mut members = storage::members(env);
    members.set(member.clone(), role);
    if members.len() > MAX_MEMBERS {
        return Err(Error::TooManyMembers);
    }
    // Adding never breaks quorum, but changing an existing role can.
    if !keeps_quorum(&members) {
        return Err(Error::QuorumLost);
    }
    Ok(members)
}

/// Members after removing `member`, if the result is valid.
fn members_without(env: &Env, member: &Address) -> Result<Map<Address, Role>, Error> {
    let mut members = storage::members(env);
    if members.remove(member.clone()).is_none() {
        return Err(Error::NotFound);
    }
    if !keeps_quorum(&members) {
        return Err(Error::QuorumLost);
    }
    Ok(members)
}

/// Checks that `action` can be executed against the current state.
fn validate(env: &Env, action: &Action) -> Result<(), Error> {
    match action {
        Action::SetBudget(b) => check_budget(env, b),
        Action::RecordExpense(x) => check_expense(env, x).map(|_| ()),
        Action::Pay(p) => check_payment(env, p).map(|_| ()),
        Action::AddMember(m) => members_with(env, m).map(|_| ()),
        Action::RemoveMember(member) => members_without(env, member).map(|_| ()),
        Action::SetAgent(g) => check_agent_grant(env, g),
        Action::AllowVault(g) => check_vault_grant(g),
        Action::Invest(m) => check_invest(env, m),
        Action::RefundYield(r) => check_refund(env, r),
        Action::Upgrade(_) => Ok(()),
    }
}

#[contractimpl]
impl BudgetTreasury {
    /// Creates the treasury for one organisation. `admins` are the
    /// organisation's own people; Truway, as deployer, is not a member.
    /// `token` is the asset held on the ledger and `token_symbol` its code
    /// (e.g. `USDC`), which payment budget lines must use.
    /// At least two distinct admins are required, so that the first proposal
    /// can be approved by someone other than its proposer.
    pub fn __constructor(env: Env, admins: Vec<Address>, token: Address, token_symbol: Symbol) {
        if admins.is_empty() {
            panic_with_error!(&env, Error::NoAdmins);
        }
        let mut members = Map::new(&env);
        for a in admins.iter() {
            members.set(a, Role::Admin);
        }
        if members.len() > MAX_MEMBERS {
            panic_with_error!(&env, Error::TooManyMembers);
        }
        if !keeps_quorum(&members) {
            panic_with_error!(&env, Error::QuorumLost);
        }
        storage::set_members(&env, &members);
        storage::set_token(&env, &token, &token_symbol);
        ttl::extend_instance(&env);
    }

    /// Moves `amount` of the treasury asset from `from` into the treasury,
    /// earmarked for `project` by funding `source`. Anyone may fund (e.g. the
    /// funder directly). Returns what this source now holds for the project.
    pub fn fund(
        env: Env,
        from: Address,
        project: BytesN<32>,
        source: BytesN<32>,
        amount: i128,
    ) -> Result<i128, Error> {
        from.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        token::TokenClient::new(&env, &storage::token(&env)).transfer(
            &from,
            env.current_contract_address(),
            &amount,
        );
        let key = FundKey {
            project: project.clone(),
            source: source.clone(),
        };
        let funds = storage::funds(&env, &key)
            .checked_add(amount)
            .ok_or(Error::InvalidAmount)?;
        storage::set_funds(&env, &key, funds);
        ttl::extend_instance(&env);
        ProjectFunded {
            project,
            source,
            from,
            amount,
            funds,
        }
        .publish(&env);
        Ok(funds)
    }

    /// Opens a proposal. Admins may propose anything; operators may propose
    /// expenses and payments; approvers may not propose. Every action is
    /// validated here, so invalid proposals are never stored, and again when
    /// it is approved, because state may have changed in between.
    pub fn propose(env: Env, proposer: Address, action: Action) -> Result<u64, Error> {
        proposer.require_auth();
        let role = role_of(&env, &proposer).ok_or(Error::Unauthorized)?;
        let kind = kind_of(&action);
        let allowed = match &action {
            Action::RecordExpense(_) | Action::Pay(_) => role != Role::Approver,
            // An agent may propose an investment if its policy allows it.
            Action::Invest(_) => role == Role::Admin || role == Role::Agent,
            _ => role == Role::Admin,
        };
        if role == Role::Agent {
            // Authorization before validation: an agent learns nothing about
            // state it may not touch.
            let policy =
                storage::agent_policy(&env, &proposer).ok_or(Error::AgentPolicyRequired)?;
            if !delegable(&kind) || !policy.allowed.contains(&kind) {
                return Err(Error::AgentNotAllowed);
            }
        }
        if !allowed {
            return Err(Error::Unauthorized);
        }
        validate(&env, &action)?;
        // Checked after validation, so a rejected action does not use up
        // the agent's allowance.
        let agent_use = if role == Role::Agent {
            Some(spend_agent_allowance(&env, &proposer, &kind)?)
        } else {
            None
        };
        let id = storage::next_id(&env);
        let proposal = Proposal {
            id,
            proposer: proposer.clone(),
            action,
            status: ProposalStatus::Pending,
            decided_by: None,
            created_at: env.ledger().timestamp(),
            decided_at: 0,
        };
        storage::set_proposal(&env, &proposal);
        ttl::extend_instance(&env);
        if let Some((used_today, policy)) = agent_use {
            AgentProposed {
                agent: proposer.clone(),
                proposal_id: id,
                kind: kind.clone(),
                used_today,
                daily_cap: policy.daily_cap,
            }
            .publish(&env);
        }
        ProposalCreated { id, proposer, kind }.publish(&env);
        Ok(id)
    }

    /// Approves and executes a proposal. The approver is never the proposer;
    /// membership and code changes need an admin approver.
    pub fn approve(env: Env, approver: Address, id: u64) -> Result<(), Error> {
        approver.require_auth();
        let role = role_of(&env, &approver).ok_or(Error::Unauthorized)?;
        if role == Role::Operator || role == Role::Agent {
            return Err(Error::Unauthorized);
        }
        let mut proposal = storage::proposal(&env, id).ok_or(Error::NotFound)?;
        if proposal.status != ProposalStatus::Pending {
            return Err(Error::InvalidState);
        }
        if proposal.proposer == approver {
            return Err(Error::SelfApproval);
        }
        if is_sensitive(&proposal.action) && role != Role::Admin {
            return Err(Error::Unauthorized);
        }
        Self::execute(&env, &proposal, &approver)?;
        proposal.status = ProposalStatus::Executed;
        proposal.decided_by = Some(approver.clone());
        proposal.decided_at = env.ledger().timestamp();
        storage::set_proposal(&env, &proposal);
        ttl::extend_instance(&env);
        ProposalExecuted {
            id,
            kind: kind_of(&proposal.action),
            proposer: proposal.proposer.clone(),
            approver,
        }
        .publish(&env);
        Ok(())
    }

    /// Rejects a pending proposal. Admins and approvers may reject what they
    /// could approve; anyone may withdraw their own proposal.
    pub fn reject(env: Env, member: Address, id: u64) -> Result<(), Error> {
        member.require_auth();
        let role = role_of(&env, &member).ok_or(Error::Unauthorized)?;
        let mut proposal = storage::proposal(&env, id).ok_or(Error::NotFound)?;
        if proposal.status != ProposalStatus::Pending {
            return Err(Error::InvalidState);
        }
        let own = proposal.proposer == member;
        let may_decide = match role {
            Role::Admin => true,
            Role::Approver => !is_sensitive(&proposal.action),
            Role::Operator | Role::Agent => false,
        };
        if !own && !may_decide {
            return Err(Error::Unauthorized);
        }
        proposal.status = ProposalStatus::Rejected;
        proposal.decided_by = Some(member.clone());
        proposal.decided_at = env.ledger().timestamp();
        storage::set_proposal(&env, &proposal);
        ttl::extend_instance(&env);
        ProposalRejected {
            id,
            rejected_by: member,
        }
        .publish(&env);
        Ok(())
    }

    fn execute(env: &Env, proposal: &Proposal, approver: &Address) -> Result<(), Error> {
        match &proposal.action {
            Action::SetBudget(b) => {
                check_budget(env, b)?;
                let key = line_key(&b.project, &b.line, &b.source);
                let paid = storage::line(env, &key).map(|l| l.paid).unwrap_or(0);
                storage::set_line(
                    env,
                    &key,
                    &BudgetLine {
                        chart: b.chart.clone(),
                        account: b.account.clone(),
                        currency: b.currency.clone(),
                        budget: b.amount,
                        paid,
                    },
                );
                BudgetSet {
                    project: b.project.clone(),
                    line: b.line.clone(),
                    source: b.source.clone(),
                    chart: b.chart.clone(),
                    account: b.account.clone(),
                    currency: b.currency.clone(),
                    budget: b.amount,
                    proposal_id: proposal.id,
                    proposer: proposal.proposer.clone(),
                    approver: approver.clone(),
                }
                .publish(env);
            }
            Action::RecordExpense(x) => {
                let mut line = check_expense(env, x)?;
                line.paid += x.amount;
                storage::set_line(env, &line_key(&x.project, &x.line, &x.source), &line);
                storage::set_receipt_use(env, &x.receipt_hash, proposal.id);
                ExpenseRecorded {
                    project: x.project.clone(),
                    line: x.line.clone(),
                    source: x.source.clone(),
                    proposal_id: proposal.id,
                    amount: x.amount,
                    currency: line.currency.clone(),
                    chart: x.chart.clone(),
                    account: x.account.clone(),
                    receipt_hash: x.receipt_hash.clone(),
                    payment_ref: x.payment_ref.clone(),
                    payee_ref: x.payee_ref.clone(),
                    proposer: proposal.proposer.clone(),
                    approver: approver.clone(),
                    line_paid: line.paid,
                    line_budget: line.budget,
                }
                .publish(env);
            }
            Action::Pay(p) => {
                let mut line = check_payment(env, p)?;
                token::TokenClient::new(env, &storage::token(env)).transfer(
                    &env.current_contract_address(),
                    &p.to,
                    &p.amount,
                );
                line.paid += p.amount;
                storage::set_line(env, &line_key(&p.project, &p.line, &p.source), &line);
                let fund = FundKey {
                    project: p.project.clone(),
                    source: p.source.clone(),
                };
                let source_funds = storage::funds(env, &fund) - p.amount;
                storage::set_funds(env, &fund, source_funds);
                storage::set_receipt_use(env, &p.receipt_hash, proposal.id);
                PaymentExecuted {
                    project: p.project.clone(),
                    line: p.line.clone(),
                    source: p.source.clone(),
                    proposal_id: proposal.id,
                    to: p.to.clone(),
                    amount: p.amount,
                    currency: line.currency.clone(),
                    chart: p.chart.clone(),
                    account: p.account.clone(),
                    receipt_hash: p.receipt_hash.clone(),
                    reference: p.reference.clone(),
                    proposer: proposal.proposer.clone(),
                    approver: approver.clone(),
                    line_paid: line.paid,
                    line_budget: line.budget,
                    source_funds,
                }
                .publish(env);
            }
            Action::AddMember(m) => {
                storage::set_members(env, &members_with(env, m)?);
                MemberAdded {
                    member: m.member.clone(),
                    role: m.role,
                }
                .publish(env);
            }
            Action::RemoveMember(member) => {
                storage::set_members(env, &members_without(env, member)?);
                storage::remove_agent_policy(env, member);
                MemberRemoved {
                    member: member.clone(),
                }
                .publish(env);
            }
            Action::Upgrade(hash) => {
                ContractUpgraded {
                    proposal_id: proposal.id,
                    wasm_hash: hash.clone(),
                    proposer: proposal.proposer.clone(),
                    approver: approver.clone(),
                }
                .publish(env);
                env.deployer()
                    .update_current_contract(ContractExecutable::Wasm(hash.clone()));
            }
            Action::AllowVault(g) => {
                check_vault_grant(g)?;
                storage::set_vault_cap(env, &g.vault, g.max_bps);
                VaultAllowed {
                    vault: g.vault.clone(),
                    max_bps: g.max_bps,
                    proposal_id: proposal.id,
                }
                .publish(env);
            }
            Action::Invest(m) => {
                check_invest(env, m)?;
                let me = env.current_contract_address();
                let token = storage::token(env);
                // The vault pulls the assets from this contract, a call this
                // contract does not make itself, so it authorises it ahead.
                env.authorize_as_current_contract(vec![
                    env,
                    InvokerContractAuthEntry::Contract(SubContractInvocation {
                        context: ContractContext {
                            contract: token,
                            fn_name: Symbol::new(env, "transfer"),
                            args: (me.clone(), m.vault.clone(), m.amount).into_val(env),
                        },
                        sub_invocations: vec![env],
                    }),
                ]);
                let shares = VaultClient::new(env, &m.vault).deposit(&m.amount, &me, &me, &me);
                let fund = fund_key(&m.project, &m.source);
                storage::set_funds(env, &fund, storage::funds(env, &fund) - m.amount);
                let mut pos = storage::reserve(env, &fund, &m.vault);
                pos.principal += m.amount;
                pos.shares += shares;
                storage::set_reserve(env, &fund, &m.vault, &pos);
                ReserveMoved {
                    project: m.project.clone(),
                    source: m.source.clone(),
                    vault: m.vault.clone(),
                    direction: symbol_short!("in"),
                    amount: m.amount,
                    principal: pos.principal,
                    shares: pos.shares,
                    by: approver.clone(),
                }
                .publish(env);
            }
            Action::RefundYield(r) => {
                check_refund(env, r)?;
                let fund = fund_key(&r.project, &r.source);
                let remaining = storage::yield_of(env, &fund) - r.amount;
                storage::set_yield(env, &fund, remaining);
                token::TokenClient::new(env, &storage::token(env)).transfer(
                    &env.current_contract_address(),
                    &r.to,
                    &r.amount,
                );
                YieldRefunded {
                    project: r.project.clone(),
                    source: r.source.clone(),
                    to: r.to.clone(),
                    amount: r.amount,
                    reference: r.reference.clone(),
                    remaining,
                    proposal_id: proposal.id,
                    proposer: proposal.proposer.clone(),
                    approver: approver.clone(),
                }
                .publish(env);
            }
            Action::SetAgent(g) => {
                check_agent_grant(env, g)?;
                storage::set_members(env, &members_with_role(env, &g.agent, Role::Agent)?);
                storage::set_agent_policy(env, &g.agent, &g.policy);
                AgentSet {
                    agent: g.agent.clone(),
                    allowed: g.policy.allowed.clone(),
                    daily_cap: g.policy.daily_cap,
                    proposal_id: proposal.id,
                    proposer: proposal.proposer.clone(),
                    approver: approver.clone(),
                }
                .publish(env);
            }
        }
        Ok(())
    }

    /// Brings funds back from a vault into the treasury. Any member may call
    /// it, agents included, with no second signature: the money can only
    /// return to this contract, so it cannot be diverted. Whatever exceeds
    /// the principal is booked as returns of that source.
    pub fn divest(
        env: Env,
        caller: Address,
        project: BytesN<32>,
        source: BytesN<32>,
        vault: Address,
        amount: i128,
    ) -> Result<i128, Error> {
        caller.require_auth();
        role_of(&env, &caller).ok_or(Error::Unauthorized)?;
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let fund = fund_key(&project, &source);
        let mut pos = storage::reserve(&env, &fund, &vault);
        let vc = VaultClient::new(&env, &vault);
        let value = if pos.shares > 0 {
            vc.convert_to_assets(&pos.shares)
        } else {
            0
        };
        if amount > value {
            return Err(Error::InsufficientFunds);
        }
        let me = env.current_contract_address();
        let burned = vc.withdraw(&amount, &me, &me, &me);
        // Principal leaves in proportion to the share of the position taken.
        let principal_part = if amount == value {
            pos.principal
        } else {
            pos.principal * amount / value
        };
        let earned = amount - principal_part;
        pos.principal -= principal_part;
        pos.shares -= burned;
        storage::set_reserve(&env, &fund, &vault, &pos);
        storage::set_funds(&env, &fund, storage::funds(&env, &fund) + principal_part);
        ReserveMoved {
            project: project.clone(),
            source: source.clone(),
            vault: vault.clone(),
            direction: symbol_short!("out"),
            amount,
            principal: pos.principal,
            shares: pos.shares,
            by: caller,
        }
        .publish(&env);
        if earned > 0 {
            let total = storage::yield_of(&env, &fund) + earned;
            storage::set_yield(&env, &fund, total);
            YieldAccrued {
                project,
                source,
                vault,
                amount: earned,
                total,
            }
            .publish(&env);
        }
        ttl::extend_instance(&env);
        Ok(earned)
    }

    // ---- Reads ----

    /// Cap of an allowed vault in basis points (0 if not allowed).
    pub fn vault_cap(env: Env, vault: Address) -> u32 {
        storage::vault_cap(&env, &vault)
    }

    /// Principal, shares and current value of a source's position in a vault.
    pub fn reserve(
        env: Env,
        project: BytesN<32>,
        source: BytesN<32>,
        vault: Address,
    ) -> (i128, i128, i128) {
        let pos = storage::reserve(&env, &fund_key(&project, &source), &vault);
        let value = if pos.shares > 0 {
            VaultClient::new(&env, &vault).convert_to_assets(&pos.shares)
        } else {
            0
        };
        (pos.principal, pos.shares, value)
    }

    /// Returns earned by a source and not yet refunded.
    pub fn yield_of(env: Env, project: BytesN<32>, source: BytesN<32>) -> i128 {
        storage::yield_of(&env, &fund_key(&project, &source))
    }

    pub fn version(env: Env) -> String {
        String::from_str(&env, VERSION)
    }

    pub fn agent_policy(env: Env, agent: Address) -> Option<AgentPolicy> {
        storage::agent_policy(&env, &agent)
    }

    /// Proposals `agent` has opened today (UTC) and its cap.
    pub fn agent_usage(env: Env, agent: Address) -> (u32, u32) {
        let day = env.ledger().timestamp() / DAY_SECONDS;
        let cap = storage::agent_policy(&env, &agent)
            .map(|p| p.daily_cap)
            .unwrap_or(0);
        (storage::agent_day_count(&env, &agent, day), cap)
    }

    pub fn token(env: Env) -> Address {
        storage::token(&env)
    }

    pub fn token_symbol(env: Env) -> Symbol {
        storage::token_symbol(&env)
    }

    pub fn role(env: Env, member: Address) -> Option<Role> {
        role_of(&env, &member)
    }

    pub fn members(env: Env) -> Map<Address, Role> {
        storage::members(&env)
    }

    pub fn line(
        env: Env,
        project: BytesN<32>,
        line: BytesN<32>,
        source: BytesN<32>,
    ) -> Option<BudgetLine> {
        storage::line(&env, &line_key(&project, &line, &source))
    }

    pub fn funds(env: Env, project: BytesN<32>, source: BytesN<32>) -> i128 {
        storage::funds(&env, &FundKey { project, source })
    }

    /// Proposal id of the executed expense or payment a supporting document backs.
    pub fn receipt_use(env: Env, receipt_hash: BytesN<32>) -> Option<u64> {
        storage::receipt_use(&env, &receipt_hash)
    }

    pub fn proposal(env: Env, id: u64) -> Option<Proposal> {
        storage::proposal(&env, id)
    }
}
