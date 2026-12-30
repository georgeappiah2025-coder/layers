/// Genesis validator registry for Layers. Testnet only.
///
/// This mirrors the Rust genesis validator set: the
/// `layers-testnet-1` genesis template has 5 validators with
/// voting power (weight) 20 each. The real validator keys are
/// generated offline by whoever runs a validator and are never
/// committed to this repo; only their addresses and weights are
/// registered here.
///
/// This is the genesis registry only. It is framework-managed:
/// only @layers can initialise it or add validators. There is no
/// staking, delegation, slashing, or validator rotation by stake
/// here; the staking design is Day 18 work and will replace or
/// extend this module then.
module layers::validator_set {
    use std::signer;
    use std::vector;

    /// Only the framework account may initialise or add validators.
    const E_NOT_FRAMEWORK: u64 = 1;
    /// ValidatorSet already exists.
    const E_ALREADY_INITIALIZED: u64 = 2;
    /// ValidatorSet does not exist yet.
    const E_NOT_INITIALIZED: u64 = 3;
    /// Voting power must be greater than zero.
    const E_ZERO_VOTING_POWER: u64 = 4;
    /// Validator address must not be the zero address.
    const E_ZERO_ADDRESS: u64 = 5;
    /// Address is already in the validator set.
    const E_DUPLICATE_VALIDATOR: u64 = 6;
    /// Adding this voting power would overflow the total.
    const E_VOTING_POWER_OVERFLOW: u64 = 7;
    /// No validators registered, so no proposer can be chosen.
    const E_EMPTY_VALIDATOR_SET: u64 = 8;

    /// Largest u64 value, for the overflow guard in add_validator.
    const MAX_U64: u64 = 18446744073709551615;

    /// One genesis validator: its address and voting power.
    struct Validator has copy, drop, store {
        addr: address,
        voting_power: u64,
    }

    /// The genesis validator set, stored at @layers.
    struct ValidatorSet has key {
        validators: vector<Validator>,
        total_voting_power: u64,
    }

    /// One-time framework initialisation. Creates an empty set at
    /// the framework address; genesis validators are then added
    /// with add_validator.
    public entry fun initialize(framework: &signer) {
        let addr = signer::address_of(framework);
        assert!(addr == @layers, E_NOT_FRAMEWORK);
        assert!(!exists<ValidatorSet>(addr), E_ALREADY_INITIALIZED);
        move_to(framework, ValidatorSet {
            validators: vector::empty(),
            total_voting_power: 0,
        });
    }

    public fun is_initialized(): bool {
        exists<ValidatorSet>(@layers)
    }

    /// Add a genesis validator. Framework only, set must already be
    /// initialised, voting power must be positive, the address must
    /// not be zero or already registered.
    public entry fun add_validator(
        framework: &signer,
        addr: address,
        voting_power: u64,
    ) acquires ValidatorSet {
        assert!(signer::address_of(framework) == @layers, E_NOT_FRAMEWORK);
        assert!(exists<ValidatorSet>(@layers), E_NOT_INITIALIZED);
        assert!(voting_power > 0, E_ZERO_VOTING_POWER);
        assert!(addr != @0x0, E_ZERO_ADDRESS);

        let set = borrow_global_mut<ValidatorSet>(@layers);
        let i = 0;
        let len = vector::length(&set.validators);
        while (i < len) {
            assert!(
                vector::borrow(&set.validators, i).addr != addr,
                E_DUPLICATE_VALIDATOR,
            );
            i = i + 1;
        };

        // Checked addition: Move arithmetic aborts on overflow, but
        // assert first so the failure carries a named abort code.
        assert!(
            set.total_voting_power <= MAX_U64 - voting_power,
            E_VOTING_POWER_OVERFLOW,
        );
        set.total_voting_power = set.total_voting_power + voting_power;
        vector::push_back(&mut set.validators, Validator { addr, voting_power });
    }

    /// True if `addr` is in the set. False before initialisation.
    public fun is_validator(addr: address): bool acquires ValidatorSet {
        if (!exists<ValidatorSet>(@layers)) { return false };
        let set = borrow_global<ValidatorSet>(@layers);
        let i = 0;
        let len = vector::length(&set.validators);
        while (i < len) {
            if (vector::borrow(&set.validators, i).addr == addr) {
                return true
            };
            i = i + 1;
        };
        false
    }

    /// Number of registered validators. Zero before initialisation.
    public fun validator_count(): u64 acquires ValidatorSet {
        if (!exists<ValidatorSet>(@layers)) { return 0 };
        vector::length(&borrow_global<ValidatorSet>(@layers).validators)
    }

    /// Sum of all voting power. Zero before initialisation.
    public fun total_voting_power(): u64 acquires ValidatorSet {
        if (!exists<ValidatorSet>(@layers)) { return 0 };
        borrow_global<ValidatorSet>(@layers).total_voting_power
    }

    /// Voting power of `addr`, or zero if it is not a validator.
    public fun voting_power_of(addr: address): u64 acquires ValidatorSet {
        if (!exists<ValidatorSet>(@layers)) { return 0 };
        let set = borrow_global<ValidatorSet>(@layers);
        let i = 0;
        let len = vector::length(&set.validators);
        while (i < len) {
            let validator = vector::borrow(&set.validators, i);
            if (validator.addr == addr) {
                return validator.voting_power
            };
            i = i + 1;
        };
        0
    }

    /// Provisional proposer for a block height: deterministic
    /// round-robin, validators[height % count], mirroring the Rust
    /// `ValidatorSet::proposer_for_height`. This is a placeholder
    /// for the testnet prototype, not stake-weighted sampling, and
    /// it says nothing about finality; the real selection rule
    /// comes with the consensus and staking design (Day 18).
    /// Aborts if the set is empty or not yet initialised.
    public fun proposer_for_height(height: u64): address acquires ValidatorSet {
        assert!(exists<ValidatorSet>(@layers), E_EMPTY_VALIDATOR_SET);
        let set = borrow_global<ValidatorSet>(@layers);
        let count = vector::length(&set.validators);
        assert!(count > 0, E_EMPTY_VALIDATOR_SET);
        vector::borrow(&set.validators, height % count).addr
    }

    #[test]
    fun test_initialize_add_five_and_proposer_rotation() acquires ValidatorSet {
        let framework = std::unit_test::create_signer_for_testing(@layers);

        initialize(&framework);
        // Genesis template shape: 5 validators, weight 20 each.
        add_validator(&framework, @0x1001, 20);
        add_validator(&framework, @0x1002, 20);
        add_validator(&framework, @0x1003, 20);
        add_validator(&framework, @0x1004, 20);
        add_validator(&framework, @0x1005, 20);

        assert!(validator_count() == 5, 100);
        assert!(total_voting_power() == 100, 101);
        assert!(is_validator(@0x1003), 102);
        assert!(!is_validator(@0x9999), 103);
        assert!(voting_power_of(@0x1004) == 20, 104);
        assert!(voting_power_of(@0x9999) == 0, 105);

        // Round-robin by height, wrapping after the last validator.
        assert!(proposer_for_height(0) == @0x1001, 106);
        assert!(proposer_for_height(1) == @0x1002, 107);
        assert!(proposer_for_height(4) == @0x1005, 108);
        assert!(proposer_for_height(5) == @0x1001, 109);
        assert!(proposer_for_height(7) == @0x1003, 110);
    }

    #[test]
    #[expected_failure(abort_code = E_DUPLICATE_VALIDATOR)]
    fun test_duplicate_validator_rejected() acquires ValidatorSet {
        let framework = std::unit_test::create_signer_for_testing(@layers);
        initialize(&framework);
        add_validator(&framework, @0x1001, 20);
        add_validator(&framework, @0x1001, 20);
    }

    #[test]
    #[expected_failure(abort_code = E_ZERO_VOTING_POWER)]
    fun test_zero_voting_power_rejected() acquires ValidatorSet {
        let framework = std::unit_test::create_signer_for_testing(@layers);
        initialize(&framework);
        add_validator(&framework, @0x1001, 0);
    }

    #[test]
    #[expected_failure(abort_code = E_NOT_FRAMEWORK)]
    fun test_non_framework_cannot_add_validator() acquires ValidatorSet {
        let framework = std::unit_test::create_signer_for_testing(@layers);
        let alice = std::unit_test::create_signer_for_testing(@0xA11CE);
        initialize(&framework);
        add_validator(&alice, @0x1001, 20);
    }
}
