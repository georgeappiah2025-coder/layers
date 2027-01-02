#[test_only]
module layers::validator_set_tests;

use layers::validator_set::{Self, AdminCap, ValidatorSet};
use std::unit_test::assert_eq;
use sui::test_scenario;

const PUBLISHER: address = @0xA;

fun setup(): test_scenario::Scenario {
    let mut scenario = test_scenario::begin(PUBLISHER);
    validator_set::init_for_testing(scenario.ctx());
    scenario.next_tx(PUBLISHER);
    scenario
}

#[test]
fun add_five_genesis_validators_and_proposer_wraps() {
    let scenario = setup();
    {
        let cap = scenario.take_from_sender<AdminCap>();
        let mut set = scenario.take_shared<ValidatorSet>();
        // Genesis template shape: 5 validators, weight 20 each.
        validator_set::add_validator(&cap, &mut set, @0x1001, 20);
        validator_set::add_validator(&cap, &mut set, @0x1002, 20);
        validator_set::add_validator(&cap, &mut set, @0x1003, 20);
        validator_set::add_validator(&cap, &mut set, @0x1004, 20);
        validator_set::add_validator(&cap, &mut set, @0x1005, 20);

        assert_eq!(set.count(), 5);
        assert_eq!(set.total_voting_power(), 100);
        assert!(set.is_validator(@0x1003));
        assert!(!set.is_validator(@0x9999));
        assert_eq!(set.voting_power_of(@0x1004), 20);
        assert_eq!(set.voting_power_of(@0x9999), 0);
        assert_eq!(set.validators().length(), 5);

        // Round-robin by height, wrapping after the last validator.
        assert_eq!(set.proposer_for_height(0), @0x1001);
        assert_eq!(set.proposer_for_height(1), @0x1002);
        assert_eq!(set.proposer_for_height(4), @0x1005);
        assert_eq!(set.proposer_for_height(5), @0x1001);
        assert_eq!(set.proposer_for_height(7), @0x1003);

        test_scenario::return_shared(set);
        scenario.return_to_sender(cap);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 6, location = layers::validator_set)] // E_DUPLICATE_VALIDATOR
fun duplicate_validator_aborts() {
    let scenario = setup();
    {
        let cap = scenario.take_from_sender<AdminCap>();
        let mut set = scenario.take_shared<ValidatorSet>();
        validator_set::add_validator(&cap, &mut set, @0x1001, 20);
        validator_set::add_validator(&cap, &mut set, @0x1001, 20);
        test_scenario::return_shared(set);
        scenario.return_to_sender(cap);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 4, location = layers::validator_set)] // E_ZERO_VOTING_POWER
fun zero_voting_power_aborts() {
    let scenario = setup();
    {
        let cap = scenario.take_from_sender<AdminCap>();
        let mut set = scenario.take_shared<ValidatorSet>();
        validator_set::add_validator(&cap, &mut set, @0x1001, 0);
        test_scenario::return_shared(set);
        scenario.return_to_sender(cap);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 5, location = layers::validator_set)] // E_ZERO_ADDRESS
fun zero_address_aborts() {
    let scenario = setup();
    {
        let cap = scenario.take_from_sender<AdminCap>();
        let mut set = scenario.take_shared<ValidatorSet>();
        validator_set::add_validator(&cap, &mut set, @0x0, 20);
        test_scenario::return_shared(set);
        scenario.return_to_sender(cap);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 7, location = layers::validator_set)] // E_VOTING_POWER_OVERFLOW
fun voting_power_overflow_aborts() {
    let scenario = setup();
    {
        let cap = scenario.take_from_sender<AdminCap>();
        let mut set = scenario.take_shared<ValidatorSet>();
        validator_set::add_validator(&cap, &mut set, @0x1001, 18446744073709551615);
        validator_set::add_validator(&cap, &mut set, @0x1002, 1);
        test_scenario::return_shared(set);
        scenario.return_to_sender(cap);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 8, location = layers::validator_set)] // E_EMPTY_VALIDATOR_SET
fun proposer_of_empty_set_aborts() {
    let scenario = setup();
    {
        let set = scenario.take_shared<ValidatorSet>();
        set.proposer_for_height(0);
        test_scenario::return_shared(set);
    };
    scenario.end();
}
