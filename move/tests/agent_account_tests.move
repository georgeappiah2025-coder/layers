#[test_only]
module layers::agent_account_tests;

use layers::agent_account::{Self, AgentVault};
use layers::tlay::TLAY;
use std::unit_test::assert_eq;
use sui::coin::{Self, Coin};
use sui::test_scenario;

const OWNER: address = @0xA;
const AGENT: address = @0xB;
const RECIPIENT: address = @0xC;
const STRANGER: address = @0xD;
const DAY_MS: u64 = 86_400_000;

/// Owner creates a vault (per-tx 100, daily 150), funds it with 1_000
/// tLAY (test-minted) and allowlists RECIPIENT.
fun setup(): test_scenario::Scenario {
    let mut scenario = test_scenario::begin(OWNER);
    scenario.create_system_objects();
    agent_account::create(AGENT, 100, 150, scenario.ctx());
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        let funds = coin::mint_for_testing<TLAY>(1_000, scenario.ctx());
        vault.deposit(funds);
        vault.allow_recipient(RECIPIENT, scenario.ctx());
        assert_eq!(vault.balance(), 1_000);
        assert_eq!(vault.owner(), OWNER);
        assert_eq!(vault.agent(), AGENT);
        assert_eq!(vault.remaining_today(), 150);
        test_scenario::return_shared(vault);
    };
    scenario
}

#[test]
fun agent_spends_within_limits() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(40, RECIPIENT, scenario.ctx());
        assert_eq!(vault.balance(), 960);
        assert_eq!(vault.spent_in_window(), 40);
        assert_eq!(vault.remaining_today(), 110);
        test_scenario::return_shared(vault);
    };
    scenario.next_tx(RECIPIENT);
    {
        let coin = scenario.take_from_sender<Coin<TLAY>>();
        assert_eq!(coin.value(), 40);
        scenario.return_to_sender(coin);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 3, location = layers::agent_account)] // E_PAUSED
fun paused_vault_blocks_agent() {
    let mut scenario = setup();
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.set_paused(true, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(10, RECIPIENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test]
fun owner_withdraws_while_paused() {
    let mut scenario = setup();
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.set_paused(true, scenario.ctx());
        vault.withdraw(250, scenario.ctx());
        assert_eq!(vault.balance(), 750);
        test_scenario::return_shared(vault);
    };
    scenario.next_tx(OWNER);
    {
        let coin = scenario.take_from_sender<Coin<TLAY>>();
        assert_eq!(coin.value(), 250);
        scenario.return_to_sender(coin);
    };
    scenario.end();
}

#[test]
fun daily_limit_resets_next_day() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(100, RECIPIENT, scenario.ctx());
        vault.spend(50, RECIPIENT, scenario.ctx());
        assert_eq!(vault.spent_in_window(), 150);
        assert_eq!(vault.remaining_today(), 0);
        test_scenario::return_shared(vault);
    };
    // Next day the window resets and the agent can spend again.
    let builder = scenario.ctx_builder().increment_clock_timestamp(DAY_MS + 1_000);
    scenario.next_with_context(builder);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        assert_eq!(vault.remaining_today(), 150);
        vault.spend(100, RECIPIENT, scenario.ctx());
        assert_eq!(vault.spent_in_window(), 100);
        assert_eq!(vault.balance(), 750);
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 4, location = layers::agent_account)] // E_OVER_PER_TX_LIMIT
fun per_tx_limit_aborts() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(101, RECIPIENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 5, location = layers::agent_account)] // E_OVER_DAILY_LIMIT
fun daily_limit_aborts() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(100, RECIPIENT, scenario.ctx());
        vault.spend(51, RECIPIENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 6, location = layers::agent_account)] // E_RECIPIENT_NOT_ALLOWED
fun non_allowlisted_recipient_aborts() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(10, STRANGER, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 2, location = layers::agent_account)] // E_NOT_AGENT
fun non_agent_cannot_spend() {
    let mut scenario = setup();
    scenario.next_tx(STRANGER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(10, RECIPIENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 1, location = layers::agent_account)] // E_NOT_OWNER
fun non_owner_cannot_pause() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.set_paused(true, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test]
fun set_limits_set_agent_and_disallow() {
    let mut scenario = setup();
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.set_limits(200, 300, scenario.ctx());
        assert_eq!(vault.per_tx_limit(), 200);
        assert_eq!(vault.daily_limit(), 300);
        vault.set_agent(STRANGER, scenario.ctx());
        assert_eq!(vault.agent(), STRANGER);
        vault.disallow_recipient(RECIPIENT, scenario.ctx());
        assert!(!vault.is_allowed(RECIPIENT));
        // Disallow is idempotent, and re-allowing works.
        vault.disallow_recipient(RECIPIENT, scenario.ctx());
        vault.allow_recipient(RECIPIENT, scenario.ctx());
        assert!(vault.is_allowed(RECIPIENT));
        test_scenario::return_shared(vault);
    };
    // New agent can spend under the new per-tx limit (200 > old 100).
    scenario.next_tx(STRANGER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(200, RECIPIENT, scenario.ctx());
        assert_eq!(vault.balance(), 800);
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 8, location = layers::agent_account)] // E_BAD_LIMITS
fun bad_limits_abort() {
    let mut scenario = setup();
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        // Daily below per-tx is invalid.
        vault.set_limits(200, 100, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 7, location = layers::agent_account)] // E_INSUFFICIENT_VAULT
fun withdraw_over_balance_aborts() {
    let mut scenario = setup();
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.withdraw(1_001, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

// Sender-authentication negative paths (Day 5, invariant 2: only the
// authenticated sender acts as sender). The attacker in each test is
// the AGENT, the strongest insider threat: spend rights must not imply
// any owner right. Together with non_owner_cannot_pause above, every
// owner-only entry point now has a non-owner abort test, so removing
// the assert_owner call from any one of them fails the suite.

#[test, expected_failure(abort_code = 1, location = layers::agent_account)] // E_NOT_OWNER
fun non_owner_cannot_withdraw() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.withdraw(10, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 1, location = layers::agent_account)] // E_NOT_OWNER
fun non_owner_cannot_set_agent() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        // Agent tries to rotate spend rights to an accomplice.
        vault.set_agent(STRANGER, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 1, location = layers::agent_account)] // E_NOT_OWNER
fun non_owner_cannot_set_limits() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        // Agent tries to raise its own per-tx and daily limits.
        vault.set_limits(1_000, 1_000, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 1, location = layers::agent_account)] // E_NOT_OWNER
fun non_owner_cannot_allow_recipient() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        // Agent tries to allowlist itself as a spend recipient.
        vault.allow_recipient(AGENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 1, location = layers::agent_account)] // E_NOT_OWNER
fun non_owner_cannot_disallow_recipient() {
    let mut scenario = setup();
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.disallow_recipient(RECIPIENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 2, location = layers::agent_account)] // E_NOT_AGENT
fun old_agent_cannot_spend_after_rotation() {
    let mut scenario = setup();
    // Owner rotates the agent; the old agent's spend rights end at once
    // (set_limits_set_agent_and_disallow proves the new agent can spend,
    // this proves the old one no longer can).
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.set_agent(STRANGER, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(10, RECIPIENT, scenario.ctx());
        test_scenario::return_shared(vault);
    };
    scenario.end();
}
