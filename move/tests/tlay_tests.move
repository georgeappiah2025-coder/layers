#[test_only]
module layers::tlay_tests;

use layers::tlay::{Self, TLAY};
use std::unit_test::assert_eq;
use sui::coin::{Coin, CoinMetadata, TreasuryCap};
use sui::test_scenario;

const PUBLISHER: address = @0xA;
const RECIPIENT: address = @0xC;

#[test]
fun publish_mints_and_burns_via_treasury_cap() {
    let mut scenario = test_scenario::begin(PUBLISHER);
    tlay::init_for_testing(scenario.ctx());
    scenario.next_tx(PUBLISHER);
    {
        // Publisher holds the only TreasuryCap; metadata is frozen.
        let mut cap = scenario.take_from_sender<TreasuryCap<TLAY>>();
        let metadata = scenario.take_immutable<CoinMetadata<TLAY>>();
        assert_eq!(metadata.get_decimals(), 8);
        assert_eq!(tlay::total_supply(&cap), 0);

        tlay::mint(&mut cap, 1_000, RECIPIENT, scenario.ctx());
        assert_eq!(tlay::total_supply(&cap), 1_000);
        test_scenario::return_immutable(metadata);
        scenario.return_to_sender(cap);
    };
    scenario.next_tx(RECIPIENT);
    {
        let coin = scenario.take_from_sender<Coin<TLAY>>();
        assert_eq!(coin.value(), 1_000);
        scenario.return_to_sender(coin);
    };
    // Burn 400 of the minted coin through the cap; supply drops.
    scenario.next_tx(PUBLISHER);
    {
        let mut cap = scenario.take_from_sender<TreasuryCap<TLAY>>();
        let coin = scenario.take_from_address<Coin<TLAY>>(RECIPIENT);
        // Split in the publisher tx by taking the whole coin and
        // burning it, then re-minting the remainder to the recipient.
        let burned = tlay::burn(&mut cap, coin);
        assert_eq!(burned, 1_000);
        assert_eq!(tlay::total_supply(&cap), 0);
        tlay::mint(&mut cap, 600, RECIPIENT, scenario.ctx());
        assert_eq!(tlay::total_supply(&cap), 600);
        scenario.return_to_sender(cap);
    };
    scenario.end();
}
