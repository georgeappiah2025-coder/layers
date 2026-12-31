/// tLAY testnet coin, Sui-dialect spike for Layers.
/// Testnet only, no value. Mirrors the Aptos-dialect coin module's
/// intent (8 decimals, framework-held mint capability) using Sui's
/// object model: the TreasuryCap is an owned object, not a resource
/// stored under a framework account.
module layers_spike::tlay;

use sui::coin::{Self, Coin, TreasuryCap};

/// One-time witness: name must match the module name in uppercase.
/// The runtime passes it to `init` exactly once at publish.
public struct TLAY has drop {}

#[allow(deprecated_usage)]
fun init(witness: TLAY, ctx: &mut TxContext) {
    let (treasury_cap, metadata) = coin::create_currency(
        witness,
        8, // decimals, matching layers-testnet-1 tLAY
        b"tLAY",
        b"Layers Testnet Coin",
        b"Testnet coin for Layers. No value.",
        option::none(),
        ctx,
    );
    transfer::public_freeze_object(metadata);
    transfer::public_transfer(treasury_cap, ctx.sender());
}

/// Only the TreasuryCap holder can mint. In Layers this cap would be
/// held by the framework/treasury, never by a user.
public fun mint(
    treasury_cap: &mut TreasuryCap<TLAY>,
    amount: u64,
    recipient: address,
    ctx: &mut TxContext,
) {
    coin::mint_and_transfer(treasury_cap, amount, recipient, ctx);
}

public fun burn(treasury_cap: &mut TreasuryCap<TLAY>, coin: Coin<TLAY>) {
    coin::burn(treasury_cap, coin);
}
