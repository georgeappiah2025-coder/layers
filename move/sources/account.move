/// Layers account resource: sequence number for replay protection
/// and the authentication key the Rust node checks signatures
/// against (ed25519, wired in on Day 4).
module layers::account {
    use std::signer;
    use std::vector;

    const E_ACCOUNT_EXISTS: u64 = 1;
    const E_ACCOUNT_NOT_FOUND: u64 = 2;
    const E_BAD_AUTH_KEY: u64 = 3;

    /// ed25519 public keys are 32 bytes.
    const AUTH_KEY_LENGTH: u64 = 32;

    struct Account has key {
        sequence_number: u64,
        authentication_key: vector<u8>,
    }

    /// Create an account for the signer. In the full node this is
    /// called by genesis / account-creation transactions, not freely
    /// by anyone for anyone else: a signer can only create its own.
    public entry fun create_account(
        account: &signer,
        authentication_key: vector<u8>,
    ) {
        let addr = signer::address_of(account);
        assert!(!exists<Account>(addr), E_ACCOUNT_EXISTS);
        assert!(
            vector::length(&authentication_key) == AUTH_KEY_LENGTH,
            E_BAD_AUTH_KEY,
        );
        move_to(account, Account {
            sequence_number: 0,
            authentication_key,
        });
    }

    public fun exists_at(addr: address): bool {
        exists<Account>(addr)
    }

    public fun sequence_number(addr: address): u64 acquires Account {
        assert!(exists<Account>(addr), E_ACCOUNT_NOT_FOUND);
        borrow_global<Account>(addr).sequence_number
    }

    public fun authentication_key(addr: address): vector<u8> acquires Account {
        assert!(exists<Account>(addr), E_ACCOUNT_NOT_FOUND);
        borrow_global<Account>(addr).authentication_key
    }

    /// Increment after a transaction from this account is accepted.
    /// Only the account itself (via its signer, checked by the node
    /// before execution) can advance its own sequence number.
    public fun increment_sequence_number(account: &signer) acquires Account {
        let addr = signer::address_of(account);
        assert!(exists<Account>(addr), E_ACCOUNT_NOT_FOUND);
        let acc = borrow_global_mut<Account>(addr);
        acc.sequence_number = acc.sequence_number + 1;
    }

    /// Rotate the authentication key. The node must verify the
    /// transaction was signed by the current key before this runs.
    public entry fun rotate_authentication_key(
        account: &signer,
        new_authentication_key: vector<u8>,
    ) acquires Account {
        let addr = signer::address_of(account);
        assert!(exists<Account>(addr), E_ACCOUNT_NOT_FOUND);
        assert!(
            vector::length(&new_authentication_key) == AUTH_KEY_LENGTH,
            E_BAD_AUTH_KEY,
        );
        borrow_global_mut<Account>(addr).authentication_key =
            new_authentication_key;
    }

    #[test]
    fun test_create_and_increment() acquires Account {
        let alice = std::unit_test::create_signer_for_testing(@0xA11CE);
        let key = vector[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
            17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
        ];
        create_account(&alice, key);
        assert!(exists_at(@0xA11CE), 100);
        assert!(sequence_number(@0xA11CE) == 0, 101);
        increment_sequence_number(&alice);
        increment_sequence_number(&alice);
        assert!(sequence_number(@0xA11CE) == 2, 102);
    }
}
