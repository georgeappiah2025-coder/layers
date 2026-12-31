#[test_only]
module layers_spike::agent_vault_tests;

use layers_spike::agent_vault::{Self, AgentVault};
use layers_spike::tlay::TLAY;
use std::unit_test::assert_eq;
use sui::coin::{Self, Coin};
use sui::test_scenario;

const OWNER: address = @0xA;
const AGENT: address = @0xB;
const RECIPIENT: address = @0xC;
const DAY_MS: u64 = 86_400_000;

/// Owner creates a vault (per-tx 100, daily 150), funds it with
/// 1_000 tLAY (test-minted) and allowlists RECIPIENT.
fun setup(): test_scenario::Scenario {
    let mut scenario = test_scenario::begin(OWNER);
    scenario.create_system_objects();
    agent_vault::create(AGENT, 100, 150, scenario.ctx());
    scenario.next_tx(OWNER);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        let funds = coin::mint_for_testing<TLAY>(1_000, scenario.ctx());
        vault.deposit(funds);
        vault.add_allowlist(RECIPIENT, scenario.ctx());
        assert_eq!(vault.balance(), 1_000);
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

#[test, expected_failure(abort_code = 3, location = layers_spike::agent_vault)] // E_PAUSED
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
fun daily_limit_resets_next_day() {
    let mut scenario = setup();
    // Spend 100 + 50 = daily limit of 150.
    scenario.next_tx(AGENT);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(100, RECIPIENT, scenario.ctx());
        vault.spend(50, RECIPIENT, scenario.ctx());
        assert_eq!(vault.spent_in_window(), 150);
        test_scenario::return_shared(vault);
    };
    // Next day the window resets and the agent can spend again.
    let builder = scenario.ctx_builder().increment_clock_timestamp(DAY_MS + 1_000);
    scenario.next_with_context(builder);
    {
        let mut vault = scenario.take_shared<AgentVault>();
        vault.spend(100, RECIPIENT, scenario.ctx());
        assert_eq!(vault.spent_in_window(), 100);
        assert_eq!(vault.balance(), 750);
        test_scenario::return_shared(vault);
    };
    scenario.end();
}
