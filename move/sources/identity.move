/// Consent-based hashed identity records.
///
/// A subject stores commitments (hashes) about themselves, for example
/// a hash of a verified income band or a business registration
/// reference. Rules:
/// - Only the subject can grant, replace, or revoke their records.
///   There is no admin who can write records about someone else.
/// - No raw personal data on chain, ever. Only salted hashes. Never
///   store an unsalted hash of low-entropy data (a phone number, a
///   date of birth): it can be brute-forced.
/// - Revocation marks a record invalid from then on. It does not erase
///   chain history, and this module does not claim otherwise.
/// - Self-asserted is not verified, and a hash is not a ZK proof.
///   Verification and ZK are later, separate work.
///
/// Object model decision (Day 4): the registry is an OWNED object,
/// held by the subject, deliberately not shared. A shared registry
/// would let third parties verify records on chain, but would make
/// record types and grant/revoke timing publicly linkable to the
/// subject. Owned protects privacy; the cost is that verification
/// moves off-chain: the subject presents the registry (or a proof
/// derived from it) to a verifier, who checks the commitment against
/// data the subject reveals to them directly. For the same privacy
/// reason this module emits no events: an event naming a record type
/// would leak exactly what the owned model protects.
///
/// Subject-only is structural, not an address check: the registry has
/// `key` but not `store`, so it cannot be transferred by a generic
/// transaction, and every mutating function takes `&mut
/// IdentityRegistry`, which only the owner can supply as an owned
/// object input.
///
/// Records live in a VecMap keyed by record type, not a Table: VecMap
/// is iterable, which revoke_all needs; Table is not.
///
/// Abort codes keep the numbering of the previous dialect where the
/// rule survives; codes 1 and 2 (registry exists / not found) are
/// retired because the owned object reference replaces lookup.
module layers::identity;

use sui::clock;
use sui::vec_map::{Self, VecMap};

/// No record of that type in the registry.
const E_RECORD_NOT_FOUND: u64 = 3;
/// Record type must not be empty.
const E_EMPTY_RECORD_TYPE: u64 = 4;
/// Commitment must not be empty.
const E_EMPTY_COMMITMENT: u64 = 5;
/// Commitment shorter than MIN_COMMITMENT_LENGTH.
const E_COMMITMENT_TOO_SHORT: u64 = 6;

/// Commitments should be full hashes, e.g. 32-byte SHA-256.
const MIN_COMMITMENT_LENGTH: u64 = 32;

public struct Record has store {
    /// Salted hash commitment. Never raw personal data.
    commitment: vector<u8>,
    /// Expiry as Unix time in MILLISECONDS (chain clock unit).
    /// 0 means no expiry. A record is valid while
    /// clock timestamp_ms < expires_at_ms.
    expires_at_ms: u64,
    /// Increments on every replace and revoke.
    version: u64,
    revoked: bool,
}

/// The subject's registry. Owned by the subject; see module doc for
/// why it is not shared and not transferable.
public struct IdentityRegistry has key {
    id: UID,
    /// The subject who created (and owns) this registry, recorded so
    /// off-chain verifiers can bind the object to an identity.
    subject: address,
    /// Keyed by namespaced record type, e.g. b"layers:income_band:v1".
    records: VecMap<vector<u8>, Record>,
}

/// Subject creates their own registry; it is transferred to the sender
/// as an owned object. Nobody else can create one for them.
public fun create_registry(ctx: &mut TxContext) {
    transfer::transfer(
        IdentityRegistry {
            id: object::new(ctx),
            subject: ctx.sender(),
            records: vec_map::empty(),
        },
        ctx.sender(),
    );
}

public fun subject(registry: &IdentityRegistry): address {
    registry.subject
}

public fun record_count(registry: &IdentityRegistry): u64 {
    registry.records.length()
}

public fun has_record(
    registry: &IdentityRegistry,
    record_type: vector<u8>,
): bool {
    registry.records.contains(&record_type)
}

/// Grant or replace a record. Replacing bumps the version and clears
/// any previous revocation: consent is re-given. `expires_at_ms` is
/// Unix milliseconds, 0 for no expiry.
public fun grant(
    registry: &mut IdentityRegistry,
    record_type: vector<u8>,
    commitment: vector<u8>,
    expires_at_ms: u64,
) {
    assert!(!record_type.is_empty(), E_EMPTY_RECORD_TYPE);
    assert!(!commitment.is_empty(), E_EMPTY_COMMITMENT);
    assert!(commitment.length() >= MIN_COMMITMENT_LENGTH, E_COMMITMENT_TOO_SHORT);
    if (registry.records.contains(&record_type)) {
        let record = registry.records.get_mut(&record_type);
        record.commitment = commitment;
        record.expires_at_ms = expires_at_ms;
        record.version = record.version + 1;
        record.revoked = false;
    } else {
        registry.records.insert(
            record_type,
            Record { commitment, expires_at_ms, version: 1, revoked: false },
        );
    };
}

/// Revoke one record. Validity checks fail from now on.
public fun revoke(registry: &mut IdentityRegistry, record_type: vector<u8>) {
    assert!(registry.records.contains(&record_type), E_RECORD_NOT_FOUND);
    let record = registry.records.get_mut(&record_type);
    record.revoked = true;
    record.version = record.version + 1;
}

/// Revoke everything. Iterates the VecMap, so gas grows with record
/// count; fine for this prototype, revisit if registries grow large.
/// Already-revoked records keep their version.
public fun revoke_all(registry: &mut IdentityRegistry) {
    let mut i = 0;
    let len = registry.records.length();
    while (i < len) {
        let (_, record) = registry.records.get_entry_by_idx_mut(i);
        if (!record.revoked) {
            record.revoked = true;
            record.version = record.version + 1;
        };
        i = i + 1;
    };
}

/// Is there a live record of this type? Chain time comes from the
/// shared Clock, never the caller. Valid means: present, not revoked,
/// and not expired (now_ms < expires_at_ms, or no expiry set).
public fun is_valid(registry: &IdentityRegistry, record_type: vector<u8>): bool {
    if (!registry.records.contains(&record_type)) { return false };
    let record = registry.records.get(&record_type);
    if (record.revoked) { return false };
    if (record.expires_at_ms != 0) {
        let now_ms = clock::borrow().timestamp_ms();
        if (now_ms >= record.expires_at_ms) { return false };
    };
    true
}

/// Current version of a record. Aborts if there is no such record.
public fun version_of(registry: &IdentityRegistry, record_type: vector<u8>): u64 {
    assert!(registry.records.contains(&record_type), E_RECORD_NOT_FOUND);
    registry.records.get(&record_type).version
}
