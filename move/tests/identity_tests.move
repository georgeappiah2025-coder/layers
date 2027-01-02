#[test_only]
module layers::identity_tests;

use layers::identity::{Self, IdentityRegistry};
use std::unit_test::assert_eq;
use sui::test_scenario;

const SUBJECT: address = @0xA;
const DAY_MS: u64 = 86_400_000;

fun commitment(seed: u8): vector<u8> {
    vector[
        seed, seed, seed, seed, seed, seed, seed, seed,
        seed, seed, seed, seed, seed, seed, seed, seed,
        seed, seed, seed, seed, seed, seed, seed, seed,
        seed, seed, seed, seed, seed, seed, seed, seed,
    ]
}

fun setup(): test_scenario::Scenario {
    let mut scenario = test_scenario::begin(SUBJECT);
    scenario.create_system_objects();
    identity::create_registry(scenario.ctx());
    scenario.next_tx(SUBJECT);
    scenario
}

#[test]
fun grant_replace_revoke_and_version() {
    let scenario = setup();
    {
        let mut registry = scenario.take_from_sender<IdentityRegistry>();
        assert_eq!(registry.subject(), SUBJECT);
        registry.grant(b"layers:income_band:v1", commitment(1), 0);
        assert!(registry.is_valid(b"layers:income_band:v1"));
        assert_eq!(registry.version_of(b"layers:income_band:v1"), 1);
        assert_eq!(registry.record_count(), 1);

        // Replace bumps version and stays valid.
        registry.grant(b"layers:income_band:v1", commitment(2), 0);
        assert!(registry.is_valid(b"layers:income_band:v1"));
        assert_eq!(registry.version_of(b"layers:income_band:v1"), 2);
        assert_eq!(registry.record_count(), 1);

        registry.revoke(b"layers:income_band:v1");
        assert!(!registry.is_valid(b"layers:income_band:v1"));
        assert_eq!(registry.version_of(b"layers:income_band:v1"), 3);

        // Re-grant after revoke clears revocation (consent re-given).
        registry.grant(b"layers:income_band:v1", commitment(3), 0);
        assert!(registry.is_valid(b"layers:income_band:v1"));
        assert_eq!(registry.version_of(b"layers:income_band:v1"), 4);

        scenario.return_to_sender(registry);
    };
    scenario.end();
}

#[test]
fun expiry_uses_clock_milliseconds() {
    let mut scenario = setup();
    {
        let mut registry = scenario.take_from_sender<IdentityRegistry>();
        // Clock starts at 0 in tests; expiry at 1 day in ms.
        registry.grant(b"layers:business:v1", commitment(9), DAY_MS);
        assert!(registry.is_valid(b"layers:business:v1"));
        scenario.return_to_sender(registry);
    };
    // Advance chain time to exactly the expiry: no longer valid.
    let builder = scenario.ctx_builder().increment_clock_timestamp(DAY_MS);
    scenario.next_with_context(builder);
    {
        let registry = scenario.take_from_sender<IdentityRegistry>();
        assert!(!registry.is_valid(b"layers:business:v1"));
        scenario.return_to_sender(registry);
    };
    scenario.end();
}

#[test]
fun revoke_all_invalidates_everything() {
    let scenario = setup();
    {
        let mut registry = scenario.take_from_sender<IdentityRegistry>();
        registry.grant(b"layers:income_band:v1", commitment(1), 0);
        registry.grant(b"layers:business:v1", commitment(2), 0);
        registry.revoke(b"layers:business:v1");
        registry.revoke_all();
        assert!(!registry.is_valid(b"layers:income_band:v1"));
        assert!(!registry.is_valid(b"layers:business:v1"));
        // Income bumped by revoke_all; business was already revoked,
        // so revoke_all leaves its version alone.
        assert_eq!(registry.version_of(b"layers:income_band:v1"), 2);
        assert_eq!(registry.version_of(b"layers:business:v1"), 2);
        scenario.return_to_sender(registry);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 6, location = layers::identity)] // E_COMMITMENT_TOO_SHORT
fun short_commitment_aborts() {
    let scenario = setup();
    {
        let mut registry = scenario.take_from_sender<IdentityRegistry>();
        registry.grant(b"layers:income_band:v1", b"too-short", 0);
        scenario.return_to_sender(registry);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 4, location = layers::identity)] // E_EMPTY_RECORD_TYPE
fun empty_record_type_aborts() {
    let scenario = setup();
    {
        let mut registry = scenario.take_from_sender<IdentityRegistry>();
        registry.grant(b"", commitment(1), 0);
        scenario.return_to_sender(registry);
    };
    scenario.end();
}

#[test, expected_failure(abort_code = 3, location = layers::identity)] // E_RECORD_NOT_FOUND
fun revoke_missing_record_aborts() {
    let scenario = setup();
    {
        let mut registry = scenario.take_from_sender<IdentityRegistry>();
        registry.revoke(b"layers:missing:v1");
        scenario.return_to_sender(registry);
    };
    scenario.end();
}
