/// Agent account: an owner funds a vault and lets an agent (a person
/// or an AI agent) spend tLAY within hard limits.
///
/// Rules enforced here, in Move, not by the agent's goodwill:
/// - per-transaction limit
/// - per-day limit (rolling window reset by chain time)
/// - recipient allowlist
/// - owner can pause instantly and withdraw at any time
///
/// The vault holds a `coin::Coin` resource, so funds cannot be
/// copied or dropped; every spend is an explicit transfer out.
module layers::agent_account {
    use std::signer;
    use std::vector;
    use layers::coin::{Self, Coin};

    const E_NOT_OWNER: u64 = 1;
    const E_NOT_AGENT: u64 = 2;
    const E_PAUSED: u64 = 3;
    const E_OVER_PER_TX_LIMIT: u64 = 4;
    const E_OVER_DAILY_LIMIT: u64 = 5;
    const E_RECIPIENT_NOT_ALLOWED: u64 = 6;
    const E_INSUFFICIENT_VAULT: u64 = 7;
    const E_BAD_LIMITS: u64 = 8;
    const E_ZERO_AMOUNT: u64 = 9;
    const E_AGENT_ACCOUNT_EXISTS: u64 = 10;
    const E_AGENT_ACCOUNT_NOT_FOUND: u64 = 11;
    const E_AGENT_IS_OWNER: u64 = 12;

    const DAY_SECONDS: u64 = 86400;

    struct AgentAccount has key {
        owner: address,
        agent: address,
        vault: Coin,
        per_tx_limit: u64,
        daily_limit: u64,
        spent_in_window: u64,
        window_start_secs: u64,
        paused: bool,
        allowlist: vector<address>,
    }

    /// Owner creates the agent account under the owner's address.
    /// One agent account per owner in this prototype.
    public entry fun create(
        owner: &signer,
        agent: address,
        per_tx_limit: u64,
        daily_limit: u64,
        now_secs: u64,
    ) {
        let owner_addr = signer::address_of(owner);
        assert!(!exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_EXISTS);
        assert!(agent != owner_addr, E_AGENT_IS_OWNER);
        assert!(per_tx_limit > 0, E_BAD_LIMITS);
        assert!(daily_limit >= per_tx_limit, E_BAD_LIMITS);
        move_to(owner, AgentAccount {
            owner: owner_addr,
            agent,
            vault: coin::zero(),
            per_tx_limit,
            daily_limit,
            spent_in_window: 0,
            window_start_secs: now_secs,
            paused: false,
            allowlist: vector::empty(),
        });
    }

    // Note: borrows of the AgentAccount resource are inlined at each
    // call site. Move forbids returning a reference into global
    // storage from a helper function (it is not based on a
    // parameter), which the first compile on Day 3 confirmed.

    public fun vault_balance(owner_addr: address): u64 acquires AgentAccount {
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        coin::value(&borrow_global<AgentAccount>(owner_addr).vault)
    }

    public fun remaining_today(owner_addr: address, now_secs: u64): u64
        acquires AgentAccount
    {
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global<AgentAccount>(owner_addr);
        if (now_secs >= acc.window_start_secs + DAY_SECONDS) {
            return acc.daily_limit
        };
        if (acc.spent_in_window >= acc.daily_limit) { return 0 };
        acc.daily_limit - acc.spent_in_window
    }

    /// Owner funds the vault from the owner's coin store.
    public entry fun fund(owner: &signer, amount: u64) acquires AgentAccount {
        assert!(amount > 0, E_ZERO_AMOUNT);
        let owner_addr = signer::address_of(owner);
        let funds = coin::withdraw(owner, amount);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        coin::merge(&mut acc.vault, funds);
    }

    /// Owner withdraws from the vault at any time, even while paused.
    public entry fun owner_withdraw(owner: &signer, amount: u64)
        acquires AgentAccount
    {
        assert!(amount > 0, E_ZERO_AMOUNT);
        let owner_addr = signer::address_of(owner);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        assert!(coin::value(&acc.vault) >= amount, E_INSUFFICIENT_VAULT);
        let funds = coin::extract(&mut acc.vault, amount);
        coin::deposit(owner_addr, funds);
    }

    public entry fun set_paused(owner: &signer, paused: bool)
        acquires AgentAccount
    {
        let owner_addr = signer::address_of(owner);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        acc.paused = paused;
    }

    public entry fun set_limits(
        owner: &signer,
        per_tx_limit: u64,
        daily_limit: u64,
    ) acquires AgentAccount {
        assert!(per_tx_limit > 0, E_BAD_LIMITS);
        assert!(daily_limit >= per_tx_limit, E_BAD_LIMITS);
        let owner_addr = signer::address_of(owner);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        acc.per_tx_limit = per_tx_limit;
        acc.daily_limit = daily_limit;
    }

    public entry fun set_agent(owner: &signer, agent: address)
        acquires AgentAccount
    {
        let owner_addr = signer::address_of(owner);
        assert!(agent != owner_addr, E_AGENT_IS_OWNER);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        acc.agent = agent;
    }

    public entry fun allow_recipient(owner: &signer, recipient: address)
        acquires AgentAccount
    {
        let owner_addr = signer::address_of(owner);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        if (!vector::contains(&acc.allowlist, &recipient)) {
            vector::push_back(&mut acc.allowlist, recipient);
        };
    }

    public entry fun disallow_recipient(owner: &signer, recipient: address)
        acquires AgentAccount
    {
        let owner_addr = signer::address_of(owner);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(acc.owner == owner_addr, E_NOT_OWNER);
        let (found, index) = vector::index_of(&acc.allowlist, &recipient);
        if (found) {
            vector::remove(&mut acc.allowlist, index);
        };
    }

    /// Agent spends from the vault to an allowlisted recipient.
    /// `now_secs` must come from chain time in the node, never from
    /// the agent: the Day 9/10 integration replaces this parameter
    /// with the framework timestamp once the VM spike lands.
    public entry fun execute(
        agent: &signer,
        owner_addr: address,
        recipient: address,
        amount: u64,
        now_secs: u64,
    ) acquires AgentAccount {
        assert!(amount > 0, E_ZERO_AMOUNT);
        assert!(exists<AgentAccount>(owner_addr), E_AGENT_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<AgentAccount>(owner_addr);
        assert!(signer::address_of(agent) == acc.agent, E_NOT_AGENT);
        assert!(!acc.paused, E_PAUSED);
        assert!(amount <= acc.per_tx_limit, E_OVER_PER_TX_LIMIT);
        assert!(
            vector::contains(&acc.allowlist, &recipient),
            E_RECIPIENT_NOT_ALLOWED,
        );

        if (now_secs >= acc.window_start_secs + DAY_SECONDS) {
            acc.window_start_secs = now_secs;
            acc.spent_in_window = 0;
        };
        assert!(
            acc.spent_in_window + amount <= acc.daily_limit,
            E_OVER_DAILY_LIMIT,
        );
        assert!(coin::value(&acc.vault) >= amount, E_INSUFFICIENT_VAULT);

        acc.spent_in_window = acc.spent_in_window + amount;
        let funds = coin::extract(&mut acc.vault, amount);
        coin::deposit(recipient, funds);
    }
}
