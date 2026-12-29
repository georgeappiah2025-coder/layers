/// tLAY, the Layers testnet gas coin. Testnet only, no value.
///
/// Resource safety is the point of Move here: `Coin` has no `copy`
/// and no `drop`, so a coin value cannot be duplicated or silently
/// discarded. It must be deposited, transferred, or burned explicitly.
/// Minting requires the `MintCapability`, held by the framework
/// account (@layers) inside `CoinInfo`.
module layers::coin {
    use std::signer;

    /// Only the framework account may initialise or mint.
    const E_NOT_FRAMEWORK: u64 = 1;
    /// CoinInfo already exists.
    const E_ALREADY_INITIALIZED: u64 = 2;
    /// CoinInfo does not exist yet.
    const E_NOT_INITIALIZED: u64 = 3;
    /// Account has not registered a coin store.
    const E_NOT_REGISTERED: u64 = 4;
    /// Account already registered a coin store.
    const E_ALREADY_REGISTERED: u64 = 5;
    /// Balance too low for the requested amount.
    const E_INSUFFICIENT_BALANCE: u64 = 6;
    /// Amount must be greater than zero.
    const E_ZERO_AMOUNT: u64 = 7;

    const DECIMALS: u8 = 8;

    /// A tLAY coin value. Linear resource: no copy, no drop.
    struct Coin has store {
        value: u64,
    }

    /// Capability to mint. Only stored inside CoinInfo at @layers.
    struct MintCapability has store {}

    struct CoinInfo has key {
        mint_cap: MintCapability,
        total_supply: u64,
    }

    struct CoinStore has key {
        coin: Coin,
    }

    // Event payloads. Emission needs the framework event API, which
    // depends on the Day 3 VM spike (aptos-move vs sui-move), so these
    // structs define the shape now and are wired to emit then.
    struct MintEvent has drop, store {
        to: address,
        amount: u64,
    }

    struct TransferEvent has drop, store {
        from: address,
        to: address,
        amount: u64,
    }

    public fun decimals(): u8 { DECIMALS }

    /// A zero-value coin, for initialising vaults. Harmless: it
    /// carries no value and cannot be turned into value except by
    /// merging real coins into it.
    public fun zero(): Coin { Coin { value: 0 } }

    public fun value(coin: &Coin): u64 { coin.value }

    /// Merge `other` into `coin`, consuming `other`.
    public fun merge(coin: &mut Coin, other: Coin) {
        let Coin { value } = other;
        coin.value = coin.value + value;
    }

    /// Split `amount` out of `coin` into a new Coin resource.
    public fun extract(coin: &mut Coin, amount: u64): Coin {
        assert!(coin.value >= amount, E_INSUFFICIENT_BALANCE);
        coin.value = coin.value - amount;
        Coin { value: amount }
    }

    /// One-time framework initialisation. Creates CoinInfo with the
    /// mint capability at the framework address.
    public entry fun initialize(framework: &signer) {
        let addr = signer::address_of(framework);
        assert!(addr == @layers, E_NOT_FRAMEWORK);
        assert!(!exists<CoinInfo>(addr), E_ALREADY_INITIALIZED);
        move_to(framework, CoinInfo {
            mint_cap: MintCapability {},
            total_supply: 0,
        });
    }

    public fun is_initialized(): bool {
        exists<CoinInfo>(@layers)
    }

    public fun total_supply(): u64 acquires CoinInfo {
        assert!(exists<CoinInfo>(@layers), E_NOT_INITIALIZED);
        borrow_global<CoinInfo>(@layers).total_supply
    }

    /// Every account registers once before it can hold tLAY.
    public entry fun register(account: &signer) {
        let addr = signer::address_of(account);
        assert!(!exists<CoinStore>(addr), E_ALREADY_REGISTERED);
        move_to(account, CoinStore { coin: Coin { value: 0 } });
    }

    public fun is_registered(addr: address): bool {
        exists<CoinStore>(addr)
    }

    public fun balance(addr: address): u64 acquires CoinStore {
        if (!exists<CoinStore>(addr)) { return 0 };
        borrow_global<CoinStore>(addr).coin.value
    }

    /// Mint new tLAY to a registered account. Framework only.
    /// Testnet faucet supply comes from here; there is no sale.
    public entry fun mint(framework: &signer, to: address, amount: u64)
        acquires CoinInfo, CoinStore
    {
        assert!(signer::address_of(framework) == @layers, E_NOT_FRAMEWORK);
        assert!(amount > 0, E_ZERO_AMOUNT);
        assert!(exists<CoinInfo>(@layers), E_NOT_INITIALIZED);
        assert!(exists<CoinStore>(to), E_NOT_REGISTERED);

        // Borrow the capability to prove mint authority exists in
        // framework storage; it never leaves CoinInfo.
        let info = borrow_global_mut<CoinInfo>(@layers);
        let _cap: &MintCapability = &info.mint_cap;
        info.total_supply = info.total_supply + amount;

        let store = borrow_global_mut<CoinStore>(to);
        store.coin.value = store.coin.value + amount;
    }

    /// Withdraw a Coin resource from the signer's store.
    public fun withdraw(account: &signer, amount: u64): Coin acquires CoinStore {
        let addr = signer::address_of(account);
        assert!(exists<CoinStore>(addr), E_NOT_REGISTERED);
        let store = borrow_global_mut<CoinStore>(addr);
        assert!(store.coin.value >= amount, E_INSUFFICIENT_BALANCE);
        store.coin.value = store.coin.value - amount;
        Coin { value: amount }
    }

    /// Deposit a Coin resource into an account's store.
    public fun deposit(to: address, coin: Coin) acquires CoinStore {
        assert!(exists<CoinStore>(to), E_NOT_REGISTERED);
        let Coin { value } = coin;
        let store = borrow_global_mut<CoinStore>(to);
        store.coin.value = store.coin.value + value;
    }

    public entry fun transfer(from: &signer, to: address, amount: u64)
        acquires CoinStore
    {
        assert!(amount > 0, E_ZERO_AMOUNT);
        let coin = withdraw(from, amount);
        deposit(to, coin);
    }

    /// Burn coins from the signer's store, reducing total supply.
    public entry fun burn(account: &signer, amount: u64)
        acquires CoinInfo, CoinStore
    {
        assert!(amount > 0, E_ZERO_AMOUNT);
        let coin = withdraw(account, amount);
        let Coin { value } = coin;
        let info = borrow_global_mut<CoinInfo>(@layers);
        info.total_supply = info.total_supply - value;
    }

    #[test]
    fun test_register_mint_transfer() acquires CoinInfo, CoinStore {
        let framework = std::unit_test::create_signer_for_testing(@layers);
        let alice = std::unit_test::create_signer_for_testing(@0xA11CE);
        let bob = std::unit_test::create_signer_for_testing(@0xB0B);

        initialize(&framework);
        register(&alice);
        register(&bob);
        mint(&framework, @0xA11CE, 1000);
        assert!(balance(@0xA11CE) == 1000, 100);
        assert!(total_supply() == 1000, 101);

        transfer(&alice, @0xB0B, 400);
        assert!(balance(@0xA11CE) == 600, 102);
        assert!(balance(@0xB0B) == 400, 103);
    }

    #[test]
    #[expected_failure(abort_code = E_NOT_FRAMEWORK)]
    fun test_non_framework_cannot_mint() acquires CoinInfo, CoinStore {
        let framework = std::unit_test::create_signer_for_testing(@layers);
        let alice = std::unit_test::create_signer_for_testing(@0xA11CE);
        initialize(&framework);
        register(&alice);
        mint(&alice, @0xA11CE, 1);
    }
}
