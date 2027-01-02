/// tLAY, the native testnet coin of Layers (network layers-testnet-1).
///
/// Testnet only, no value, no token sale, not audited.
///
/// Sui object model: publishing this package runs `init` exactly once
/// with the one-time witness. `init` creates the currency (8 decimals),
/// freezes the CoinMetadata so name/symbol/decimals cannot change, and
/// transfers the TreasuryCap to the publisher. Only the TreasuryCap
/// holder can mint or burn, so custody of that one object is the whole
/// mint authority: at genesis it must go to multisig/cold custody, never
/// a hot wallet. There is no register-before-receiving step; anyone can
/// hold Coin<TLAY> objects.
module layers::tlay;

use sui::coin::{Self, Coin, TreasuryCap};
use sui::event;

/// One-time witness: name must match the module name in uppercase.
/// The runtime passes it to `init` exactly once at publish, which is
/// what guarantees a single TreasuryCap for TLAY.
public struct TLAY has drop {}

/// Emitted on mint. Amount is in base units (8 decimals).
public struct Minted has copy, drop {
    amount: u64,
    recipient: address,
}

/// Emitted on burn. Amount is in base units (8 decimals).
public struct Burned has copy, drop {
    amount: u64,
}

#[allow(deprecated_usage)]
fun init(witness: TLAY, ctx: &mut TxContext) {
    let (treasury_cap, metadata) = coin::create_currency(
        witness,
        8, // decimals, matching layers-testnet-1 tLAY
        b"tLAY",
        b"Layers Testnet Coin",
        b"Testnet coin for Layers (layers-testnet-1). No value.",
        option::none(),
        ctx,
    );
    transfer::public_freeze_object(metadata);
    transfer::public_transfer(treasury_cap, ctx.sender());
}

/// Mint `amount` base units to `recipient`. TreasuryCap holder only,
/// enforced by possession of the cap object, not by an address check.
public fun mint(
    treasury_cap: &mut TreasuryCap<TLAY>,
    amount: u64,
    recipient: address,
    ctx: &mut TxContext,
) {
    event::emit(Minted { amount, recipient });
    coin::mint_and_transfer(treasury_cap, amount, recipient, ctx);
}

/// Burn a coin, reducing total supply. Returns the amount burned.
/// TreasuryCap holder only.
public fun burn(treasury_cap: &mut TreasuryCap<TLAY>, coin: Coin<TLAY>): u64 {
    let amount = coin.value();
    event::emit(Burned { amount });
    coin::burn(treasury_cap, coin)
}

/// Current total supply in base units.
public fun total_supply(treasury_cap: &TreasuryCap<TLAY>): u64 {
    coin::total_supply(treasury_cap)
}

#[test_only]
/// Test-only entry to `init` so test_scenario tests can exercise the
/// real publish flow (TreasuryCap to publisher, frozen metadata).
public fun init_for_testing(ctx: &mut TxContext) {
    init(TLAY {}, ctx);
}
