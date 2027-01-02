/// Agent account: an owner funds a vault and lets an agent (a person
/// or an AI agent) spend tLAY within hard limits.
///
/// Rules enforced here, in Move, not by the agent's goodwill:
/// - per-transaction limit
/// - per-day limit (rolling 24h window, reset by chain time)
/// - recipient allowlist
/// - owner can pause instantly and withdraw at any time, paused or not
///
/// Sui object model: the vault is a *shared object* that both owner and
/// agent reference in transactions, instead of a resource stored under
/// the owner's account. Funds sit in a `Balance<TLAY>` inside the
/// object; every spend splits coins out explicitly, so funds still
/// cannot be copied or dropped. An owner can create many vaults.
///
/// Contention note: because the vault is shared, every spend, pause and
/// top-up on the same vault serializes through consensus ordering. A
/// single high-frequency agent is bottlenecked by design and clients
/// need version-conflict retries. Contention is per-vault, not global,
/// so it scales across owners.
///
/// Chain time comes from `sui::clock::borrow()` (the shared Clock), so
/// no caller supplies a timestamp. Abort codes keep the numbering of
/// the previous dialect where the rule survives; codes 10 and 11
/// (account exists / not found) are retired because object references
/// replace account lookup, and 13 is new.
module layers::agent_account;

use layers::tlay::TLAY;
use sui::balance::{Self, Balance};
use sui::clock;
use sui::coin::{Self, Coin};
use sui::event;

/// Sender is not the vault owner (owner-only function).
const E_NOT_OWNER: u64 = 1;
/// Sender is not the vault agent (spend only).
const E_NOT_AGENT: u64 = 2;
/// Vault is paused; agent spending is blocked.
const E_PAUSED: u64 = 3;
/// Amount exceeds the per-transaction limit.
const E_OVER_PER_TX_LIMIT: u64 = 4;
/// Amount would exceed the daily limit for the current window.
const E_OVER_DAILY_LIMIT: u64 = 5;
/// Recipient is not on the allowlist.
const E_RECIPIENT_NOT_ALLOWED: u64 = 6;
/// Vault balance is below the requested amount.
const E_INSUFFICIENT_VAULT: u64 = 7;
/// Limits invalid: per-tx must be > 0 and daily >= per-tx.
const E_BAD_LIMITS: u64 = 8;
/// Amount must be greater than zero.
const E_ZERO_AMOUNT: u64 = 9;
/// Agent must differ from the owner.
const E_AGENT_IS_OWNER: u64 = 12;
/// Agent address must not be the zero address.
const E_ZERO_ADDRESS: u64 = 13;

const DAY_MS: u64 = 86_400_000;

public struct AgentVault has key {
    id: UID,
    owner: address,
    agent: address,
    funds: Balance<TLAY>,
    per_tx_limit: u64,
    daily_limit: u64,
    spent_in_window: u64,
    window_start_ms: u64,
    paused: bool,
    allowlist: vector<address>,
}

public struct VaultCreated has copy, drop {
    vault_id: ID,
    owner: address,
    agent: address,
    per_tx_limit: u64,
    daily_limit: u64,
}

public struct Deposited has copy, drop {
    vault_id: ID,
    amount: u64,
}

public struct Spent has copy, drop {
    vault_id: ID,
    recipient: address,
    amount: u64,
    spent_in_window: u64,
}

public struct Withdrawn has copy, drop {
    vault_id: ID,
    amount: u64,
}

public struct PausedChanged has copy, drop {
    vault_id: ID,
    paused: bool,
}

public struct LimitsChanged has copy, drop {
    vault_id: ID,
    per_tx_limit: u64,
    daily_limit: u64,
}

public struct AgentChanged has copy, drop {
    vault_id: ID,
    agent: address,
}

public struct RecipientAllowed has copy, drop {
    vault_id: ID,
    recipient: address,
}

public struct RecipientDisallowed has copy, drop {
    vault_id: ID,
    recipient: address,
}

fun assert_owner(vault: &AgentVault, ctx: &TxContext) {
    assert!(ctx.sender() == vault.owner, E_NOT_OWNER);
}

fun assert_valid_limits(per_tx_limit: u64, daily_limit: u64) {
    assert!(per_tx_limit > 0, E_BAD_LIMITS);
    assert!(daily_limit >= per_tx_limit, E_BAD_LIMITS);
}

fun assert_valid_agent(owner: address, agent: address) {
    assert!(agent != @0x0, E_ZERO_ADDRESS);
    assert!(agent != owner, E_AGENT_IS_OWNER);
}

/// Owner creates a vault; it is shared so the agent can reference it
/// in spend transactions. Sender becomes the owner. The daily window
/// starts at creation chain time.
public fun create(
    agent: address,
    per_tx_limit: u64,
    daily_limit: u64,
    ctx: &mut TxContext,
) {
    let owner = ctx.sender();
    assert_valid_agent(owner, agent);
    assert_valid_limits(per_tx_limit, daily_limit);
    let vault = AgentVault {
        id: object::new(ctx),
        owner,
        agent,
        funds: balance::zero(),
        per_tx_limit,
        daily_limit,
        spent_in_window: 0,
        window_start_ms: clock::borrow().timestamp_ms(),
        paused: false,
        allowlist: vector[],
    };
    event::emit(VaultCreated {
        vault_id: object::id(&vault),
        owner,
        agent,
        per_tx_limit,
        daily_limit,
    });
    transfer::share_object(vault);
}

/// Fund the vault. Anyone may deposit (topping up someone else's vault
/// harms nobody); only the rules above govern money leaving.
public fun deposit(vault: &mut AgentVault, coin: Coin<TLAY>) {
    let amount = coin.value();
    assert!(amount > 0, E_ZERO_AMOUNT);
    vault.funds.join(coin.into_balance());
    event::emit(Deposited { vault_id: object::id(vault), amount });
}

public fun balance(vault: &AgentVault): u64 {
    vault.funds.value()
}

public fun owner(vault: &AgentVault): address {
    vault.owner
}

public fun agent(vault: &AgentVault): address {
    vault.agent
}

public fun is_paused(vault: &AgentVault): bool {
    vault.paused
}

public fun per_tx_limit(vault: &AgentVault): u64 {
    vault.per_tx_limit
}

public fun daily_limit(vault: &AgentVault): u64 {
    vault.daily_limit
}

public fun spent_in_window(vault: &AgentVault): u64 {
    vault.spent_in_window
}

public fun is_allowed(vault: &AgentVault, recipient: address): bool {
    vault.allowlist.contains(&recipient)
}

/// How much the agent can still spend in the current daily window,
/// accounting for a window that has already expired at current chain
/// time (in which case the full daily limit is available again).
public fun remaining_today(vault: &AgentVault): u64 {
    let now_ms = clock::borrow().timestamp_ms();
    if (now_ms >= vault.window_start_ms + DAY_MS) {
        return vault.daily_limit
    };
    if (vault.spent_in_window >= vault.daily_limit) { return 0 };
    vault.daily_limit - vault.spent_in_window
}

/// Owner withdraws at any time, paused or not. This is the escape
/// hatch: pausing stops the agent, never the owner.
public fun withdraw(vault: &mut AgentVault, amount: u64, ctx: &mut TxContext) {
    vault.assert_owner(ctx);
    assert!(amount > 0, E_ZERO_AMOUNT);
    assert!(vault.funds.value() >= amount, E_INSUFFICIENT_VAULT);
    let coin = coin::from_balance(vault.funds.split(amount), ctx);
    event::emit(Withdrawn { vault_id: object::id(vault), amount });
    transfer::public_transfer(coin, vault.owner);
}

/// Owner pauses or unpauses agent spending, effective immediately.
public fun set_paused(vault: &mut AgentVault, paused: bool, ctx: &TxContext) {
    vault.assert_owner(ctx);
    vault.paused = paused;
    event::emit(PausedChanged { vault_id: object::id(vault), paused });
}

/// Owner changes the limits. Takes effect for the next spend; already
/// spent amounts in the current window are not rewritten, so lowering
/// the daily limit below what was spent blocks further spending until
/// the window resets (see remaining_today).
public fun set_limits(
    vault: &mut AgentVault,
    per_tx_limit: u64,
    daily_limit: u64,
    ctx: &TxContext,
) {
    vault.assert_owner(ctx);
    assert_valid_limits(per_tx_limit, daily_limit);
    vault.per_tx_limit = per_tx_limit;
    vault.daily_limit = daily_limit;
    event::emit(LimitsChanged {
        vault_id: object::id(vault),
        per_tx_limit,
        daily_limit,
    });
}

/// Owner replaces the agent. The old agent loses spend rights at once.
public fun set_agent(vault: &mut AgentVault, agent: address, ctx: &TxContext) {
    vault.assert_owner(ctx);
    assert_valid_agent(vault.owner, agent);
    vault.agent = agent;
    event::emit(AgentChanged { vault_id: object::id(vault), agent });
}

/// Owner allowlists a recipient. Idempotent.
public fun allow_recipient(
    vault: &mut AgentVault,
    recipient: address,
    ctx: &TxContext,
) {
    vault.assert_owner(ctx);
    if (!vault.allowlist.contains(&recipient)) {
        vault.allowlist.push_back(recipient);
    };
    event::emit(RecipientAllowed { vault_id: object::id(vault), recipient });
}

/// Owner removes a recipient from the allowlist. Idempotent; the agent
/// can no longer pay that address from the next spend on.
public fun disallow_recipient(
    vault: &mut AgentVault,
    recipient: address,
    ctx: &TxContext,
) {
    vault.assert_owner(ctx);
    let (found, index) = vault.allowlist.index_of(&recipient);
    if (found) {
        vault.allowlist.remove(index);
    };
    event::emit(RecipientDisallowed { vault_id: object::id(vault), recipient });
}

/// The agent spends inside the owner's rules: agent only, not paused,
/// within per-tx and daily limits, allowlisted recipient, sufficient
/// balance. Chain time comes from the shared Clock, never the caller.
public fun spend(
    vault: &mut AgentVault,
    amount: u64,
    recipient: address,
    ctx: &mut TxContext,
) {
    assert!(ctx.sender() == vault.agent, E_NOT_AGENT);
    assert!(!vault.paused, E_PAUSED);
    assert!(amount > 0, E_ZERO_AMOUNT);
    assert!(amount <= vault.per_tx_limit, E_OVER_PER_TX_LIMIT);
    assert!(vault.allowlist.contains(&recipient), E_RECIPIENT_NOT_ALLOWED);

    let now_ms = clock::borrow().timestamp_ms();
    if (now_ms >= vault.window_start_ms + DAY_MS) {
        vault.window_start_ms = now_ms;
        vault.spent_in_window = 0;
    };
    // Subtraction form so a daily limit lowered below the amount
    // already spent aborts cleanly instead of overflowing.
    assert!(
        vault.spent_in_window <= vault.daily_limit
            && amount <= vault.daily_limit - vault.spent_in_window,
        E_OVER_DAILY_LIMIT,
    );
    assert!(vault.funds.value() >= amount, E_INSUFFICIENT_VAULT);

    vault.spent_in_window = vault.spent_in_window + amount;
    let coin = coin::from_balance(vault.funds.split(amount), ctx);
    event::emit(Spent {
        vault_id: object::id(vault),
        recipient,
        amount,
        spent_in_window: vault.spent_in_window,
    });
    transfer::public_transfer(coin, recipient);
}
