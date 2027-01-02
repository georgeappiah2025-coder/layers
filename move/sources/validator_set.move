/// Genesis validator registry for Layers. Testnet only
/// (layers-testnet-1).
///
/// This mirrors the Rust genesis validator set: the genesis template
/// has 5 validators with voting power (weight) 20 each. The real
/// validator keys are generated offline by whoever runs a validator
/// and are never committed to this repo; only their addresses and
/// weights are registered here.
///
/// Sui object model: publishing this package runs `init` once, which
/// shares an empty ValidatorSet and transfers an AdminCap to the
/// publisher. Adding validators requires presenting the AdminCap, so
/// custody of that one object is the whole admin authority: at genesis
/// it must go to multisig/cold custody, never a hot wallet. There is
/// no framework signer to impersonate and no address check to bypass.
///
/// This is the genesis registry only. There is no staking, delegation,
/// slashing, or validator rotation by stake here; the staking design
/// is later work and will replace or extend this module then.
///
/// Abort codes keep the numbering of the previous dialect where the
/// rule survives; codes 1-3 (not framework / already / not
/// initialised) are retired because the AdminCap type and the shared
/// object reference enforce those properties structurally.
module layers::validator_set;

use sui::event;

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

/// Admin capability: possession is the authority to add validators.
/// `store` so custody can be transferred (e.g. to a multisig) after
/// genesis; treat it like a key.
public struct AdminCap has key, store {
    id: UID,
}

/// One genesis validator: its address and voting power.
public struct Validator has copy, drop, store {
    addr: address,
    voting_power: u64,
}

/// The genesis validator set, a shared object so consensus, SDKs and
/// explorers can all reference it.
public struct ValidatorSet has key {
    id: UID,
    validators: vector<Validator>,
    total_voting_power: u64,
}

public struct ValidatorAdded has copy, drop {
    addr: address,
    voting_power: u64,
    total_voting_power: u64,
}

/// Publish-time initialisation: share the empty set, give the
/// publisher the AdminCap. Genesis then adds validators with
/// add_validator before the network starts.
fun init(ctx: &mut TxContext) {
    transfer::share_object(ValidatorSet {
        id: object::new(ctx),
        validators: vector[],
        total_voting_power: 0,
    });
    transfer::public_transfer(AdminCap { id: object::new(ctx) }, ctx.sender());
}

/// Add a genesis validator. AdminCap required; voting power must be
/// positive, the address must not be zero or already registered, and
/// the total must not overflow.
public fun add_validator(
    _cap: &AdminCap,
    set: &mut ValidatorSet,
    addr: address,
    voting_power: u64,
) {
    assert!(voting_power > 0, E_ZERO_VOTING_POWER);
    assert!(addr != @0x0, E_ZERO_ADDRESS);

    let mut i = 0;
    let len = set.validators.length();
    while (i < len) {
        assert!(set.validators[i].addr != addr, E_DUPLICATE_VALIDATOR);
        i = i + 1;
    };

    // Checked addition: Move arithmetic aborts on overflow, but assert
    // first so the failure carries a named abort code.
    assert!(
        set.total_voting_power <= MAX_U64 - voting_power,
        E_VOTING_POWER_OVERFLOW,
    );
    set.total_voting_power = set.total_voting_power + voting_power;
    set.validators.push_back(Validator { addr, voting_power });
    event::emit(ValidatorAdded {
        addr,
        voting_power,
        total_voting_power: set.total_voting_power,
    });
}

/// True if `addr` is in the set.
public fun is_validator(set: &ValidatorSet, addr: address): bool {
    let mut i = 0;
    let len = set.validators.length();
    while (i < len) {
        if (set.validators[i].addr == addr) { return true };
        i = i + 1;
    };
    false
}

/// Number of registered validators.
public fun count(set: &ValidatorSet): u64 {
    set.validators.length()
}

/// Sum of all voting power.
public fun total_voting_power(set: &ValidatorSet): u64 {
    set.total_voting_power
}

/// Voting power of `addr`, or zero if it is not a validator.
public fun voting_power_of(set: &ValidatorSet, addr: address): u64 {
    let mut i = 0;
    let len = set.validators.length();
    while (i < len) {
        let validator = &set.validators[i];
        if (validator.addr == addr) { return validator.voting_power };
        i = i + 1;
    };
    0
}

/// All registered validators, in registration order.
public fun validators(set: &ValidatorSet): vector<Validator> {
    set.validators
}

public fun validator_addr(validator: &Validator): address {
    validator.addr
}

public fun validator_voting_power(validator: &Validator): u64 {
    validator.voting_power
}

/// Provisional proposer for a block height: deterministic round-robin,
/// validators[height % count], mirroring the Rust
/// `ValidatorSet::proposer_for_height`. This is a placeholder for the
/// testnet prototype, not stake-weighted sampling, and it says nothing
/// about finality; the real selection rule comes with the consensus
/// and staking design. Aborts if the set is empty.
public fun proposer_for_height(set: &ValidatorSet, height: u64): address {
    let count = set.validators.length();
    assert!(count > 0, E_EMPTY_VALIDATOR_SET);
    set.validators[height % count].addr
}

#[test_only]
/// Test-only entry to `init` so test_scenario tests can exercise the
/// real publish flow (shared empty set, AdminCap to publisher).
public fun init_for_testing(ctx: &mut TxContext) {
    init(ctx);
}
