/// Agent vault, Sui-dialect spike for Layers.
///
/// Same rules as the Aptos-dialect agent_account module:
/// - per-transaction limit
/// - per-day limit (rolling window, reset by chain time)
/// - recipient allowlist
/// - owner can pause instantly and withdraw at any time
///
/// Difference in shape: on Sui the vault is a *shared object* that
/// both owner and agent reference in transactions, instead of a
/// resource stored under the owner's account address. Funds sit in
/// a `Balance<TLAY>` inside the object; every spend splits coins out
/// explicitly, so funds still cannot be copied or dropped.
module layers_spike::agent_vault;

use layers_spike::tlay::TLAY;
use sui::balance::{Self, Balance};
use sui::clock;
use sui::coin::{Self, Coin};

const E_NOT_OWNER: u64 = 1;
const E_NOT_AGENT: u64 = 2;
const E_PAUSED: u64 = 3;
const E_OVER_PER_TX_LIMIT: u64 = 4;
const E_OVER_DAILY_LIMIT: u64 = 5;
const E_RECIPIENT_NOT_ALLOWED: u64 = 6;
const E_BAD_LIMITS: u64 = 7;
const E_ZERO_AMOUNT: u64 = 8;
const E_AGENT_IS_OWNER: u64 = 9;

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

/// Owner creates the vault; it is shared so the agent can reference
/// it in spend transactions. Sender becomes the owner.
public fun create(
    agent: address,
    per_tx_limit: u64,
    daily_limit: u64,
    ctx: &mut TxContext,
) {
    let owner = ctx.sender();
    assert!(agent != owner, E_AGENT_IS_OWNER);
    assert!(per_tx_limit > 0, E_BAD_LIMITS);
    assert!(daily_limit >= per_tx_limit, E_BAD_LIMITS);
    transfer::share_object(AgentVault {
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
    });
}

public fun deposit(vault: &mut AgentVault, coin: Coin<TLAY>) {
    vault.funds.join(coin.into_balance());
}

public fun balance(vault: &AgentVault): u64 {
    vault.funds.value()
}

public fun is_paused(vault: &AgentVault): bool {
    vault.paused
}

public fun spent_in_window(vault: &AgentVault): u64 {
    vault.spent_in_window
}

fun assert_owner(vault: &AgentVault, ctx: &TxContext) {
    assert!(ctx.sender() == vault.owner, E_NOT_OWNER);
}

public fun add_allowlist(vault: &mut AgentVault, recipient: address, ctx: &TxContext) {
    vault.assert_owner(ctx);
    if (!vault.allowlist.contains(&recipient)) {
        vault.allowlist.push_back(recipient);
    };
}

public fun set_paused(vault: &mut AgentVault, paused: bool, ctx: &TxContext) {
    vault.assert_owner(ctx);
    vault.paused = paused;
}

/// Owner withdraws at any time, paused or not.
public fun withdraw(vault: &mut AgentVault, amount: u64, ctx: &mut TxContext) {
    vault.assert_owner(ctx);
    assert!(amount > 0, E_ZERO_AMOUNT);
    let coin = coin::from_balance(vault.funds.split(amount), ctx);
    transfer::public_transfer(coin, vault.owner);
}

/// The agent spends inside the owner's rules. Chain time comes from
/// `sui::clock::borrow()`, the current framework idiom: no Clock
/// object argument for callers to pass (the shared 0x6 object).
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
    assert!(vault.spent_in_window + amount <= vault.daily_limit, E_OVER_DAILY_LIMIT);
    vault.spent_in_window = vault.spent_in_window + amount;

    let coin = coin::from_balance(vault.funds.split(amount), ctx);
    transfer::public_transfer(coin, recipient);
}
