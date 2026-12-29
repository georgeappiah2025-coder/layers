/// Consent-based hashed identity records.
///
/// A subject stores commitments (hashes) about themselves, for
/// example a hash of a verified income band or a business
/// registration reference. Rules:
/// - Only the subject can grant, replace, or revoke their records.
///   There is no admin who can write records about someone else.
/// - No raw personal data on chain, ever. Only salted hashes.
///   Never store an unsalted hash of low-entropy data (a phone
///   number, a date of birth): it can be brute-forced.
/// - Revocation marks a record invalid from then on. It does not
///   erase chain history, and this module does not claim otherwise.
/// - Self-asserted is not verified, and a hash is not a ZK proof.
///   Verification and ZK are later, separate work.
module layers::identity {
    use std::signer;
    use std::vector;

    const E_REGISTRY_EXISTS: u64 = 1;
    const E_REGISTRY_NOT_FOUND: u64 = 2;
    const E_RECORD_NOT_FOUND: u64 = 3;
    const E_EMPTY_RECORD_TYPE: u64 = 4;
    const E_EMPTY_COMMITMENT: u64 = 5;
    const E_COMMITMENT_TOO_SHORT: u64 = 6;

    /// Commitments should be full hashes, e.g. 32-byte SHA-256.
    const MIN_COMMITMENT_LENGTH: u64 = 32;

    struct Record has store {
        /// Namespaced type, e.g. b"layers:income_band:v1".
        record_type: vector<u8>,
        /// Salted hash commitment. Never raw personal data.
        commitment: vector<u8>,
        /// Unix seconds. 0 means no expiry.
        expires_at_secs: u64,
        /// Increments on every replace and revoke.
        version: u64,
        revoked: bool,
    }

    struct IdentityRegistry has key {
        records: vector<Record>,
    }

    /// Subject creates their own registry. Nobody else can.
    public entry fun create_registry(subject: &signer) {
        let addr = signer::address_of(subject);
        assert!(!exists<IdentityRegistry>(addr), E_REGISTRY_EXISTS);
        move_to(subject, IdentityRegistry { records: vector::empty() });
    }

    public fun has_registry(addr: address): bool {
        exists<IdentityRegistry>(addr)
    }

    fun find_index(
        registry: &IdentityRegistry,
        record_type: &vector<u8>,
    ): (bool, u64) {
        let i = 0;
        let len = vector::length(&registry.records);
        while (i < len) {
            if (&vector::borrow(&registry.records, i).record_type == record_type) {
                return (true, i)
            };
            i = i + 1;
        };
        (false, 0)
    }

    /// Grant or replace a record. Replacing bumps the version and
    /// clears any previous revocation: consent is re-given.
    public entry fun grant(
        subject: &signer,
        record_type: vector<u8>,
        commitment: vector<u8>,
        expires_at_secs: u64,
    ) acquires IdentityRegistry {
        assert!(!vector::is_empty(&record_type), E_EMPTY_RECORD_TYPE);
        assert!(!vector::is_empty(&commitment), E_EMPTY_COMMITMENT);
        assert!(
            vector::length(&commitment) >= MIN_COMMITMENT_LENGTH,
            E_COMMITMENT_TOO_SHORT,
        );
        let addr = signer::address_of(subject);
        assert!(exists<IdentityRegistry>(addr), E_REGISTRY_NOT_FOUND);
        let registry = borrow_global_mut<IdentityRegistry>(addr);
        let (found, index) = find_index(registry, &record_type);
        if (found) {
            let record = vector::borrow_mut(&mut registry.records, index);
            record.commitment = commitment;
            record.expires_at_secs = expires_at_secs;
            record.version = record.version + 1;
            record.revoked = false;
        } else {
            vector::push_back(&mut registry.records, Record {
                record_type,
                commitment,
                expires_at_secs,
                version: 1,
                revoked: false,
            });
        };
    }

    /// Revoke one record. Valid checks fail from now on.
    public entry fun revoke(
        subject: &signer,
        record_type: vector<u8>,
    ) acquires IdentityRegistry {
        let addr = signer::address_of(subject);
        assert!(exists<IdentityRegistry>(addr), E_REGISTRY_NOT_FOUND);
        let registry = borrow_global_mut<IdentityRegistry>(addr);
        let (found, index) = find_index(registry, &record_type);
        assert!(found, E_RECORD_NOT_FOUND);
        let record = vector::borrow_mut(&mut registry.records, index);
        record.revoked = true;
        record.version = record.version + 1;
    }

    /// Revoke everything. Note: loops over all records, so gas grows
    /// with record count; fine for this prototype, revisit if
    /// registries grow large.
    public entry fun revoke_all(subject: &signer) acquires IdentityRegistry {
        let addr = signer::address_of(subject);
        assert!(exists<IdentityRegistry>(addr), E_REGISTRY_NOT_FOUND);
        let registry = borrow_global_mut<IdentityRegistry>(addr);
        let i = 0;
        let len = vector::length(&registry.records);
        while (i < len) {
            let record = vector::borrow_mut(&mut registry.records, i);
            if (!record.revoked) {
                record.revoked = true;
                record.version = record.version + 1;
            };
            i = i + 1;
        };
    }

    /// Is there a live record of this type for this subject?
    /// `now_secs` must come from chain time in the node.
    public fun is_valid(
        subject: address,
        record_type: vector<u8>,
        now_secs: u64,
    ): bool acquires IdentityRegistry {
        if (!exists<IdentityRegistry>(subject)) { return false };
        let registry = borrow_global<IdentityRegistry>(subject);
        let (found, index) = find_index(registry, &record_type);
        if (!found) { return false };
        let record = vector::borrow(&registry.records, index);
        if (record.revoked) { return false };
        if (record.expires_at_secs != 0 && now_secs >= record.expires_at_secs) {
            return false
        };
        true
    }

    public fun version_of(
        subject: address,
        record_type: vector<u8>,
    ): u64 acquires IdentityRegistry {
        assert!(exists<IdentityRegistry>(subject), E_REGISTRY_NOT_FOUND);
        let registry = borrow_global<IdentityRegistry>(subject);
        let (found, index) = find_index(registry, &record_type);
        assert!(found, E_RECORD_NOT_FOUND);
        vector::borrow(&registry.records, index).version
    }

    #[test]
    fun test_grant_and_revoke() acquires IdentityRegistry {
        let alice = std::unit_test::create_signer_for_testing(@0xA11CE);
        create_registry(&alice);
        let commitment = vector[
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
            17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32,
        ];
        grant(&alice, b"layers:income_band:v1", commitment, 0);
        assert!(is_valid(@0xA11CE, b"layers:income_band:v1", 1000), 100);
        assert!(version_of(@0xA11CE, b"layers:income_band:v1") == 1, 101);

        revoke(&alice, b"layers:income_band:v1");
        assert!(!is_valid(@0xA11CE, b"layers:income_band:v1", 1000), 102);
        assert!(version_of(@0xA11CE, b"layers:income_band:v1") == 2, 103);
    }

    #[test]
    fun test_expiry() acquires IdentityRegistry {
        let alice = std::unit_test::create_signer_for_testing(@0xA11CE);
        create_registry(&alice);
        let commitment = vector[
            9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9,
            9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9,
        ];
        grant(&alice, b"layers:business:v1", commitment, 2000);
        assert!(is_valid(@0xA11CE, b"layers:business:v1", 1999), 100);
        assert!(!is_valid(@0xA11CE, b"layers:business:v1", 2000), 101);
    }
}
