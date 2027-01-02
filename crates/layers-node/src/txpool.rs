//! Transaction pool admission for Layers Day 5.
//!
//! Testnet prototype only: network `layers-testnet-1`, native testnet coin
//! `tLAY` (8 decimals, no value). No mainnet, no real funds, no token sale,
//! and no claim of audit.
//!
//! Scope limits, deliberately:
//! - In-memory only. Nothing is persisted and no peer ever sees these
//!   transactions; persistence and networking are later roadmap work, so
//!   dropping the pool drops every pending transaction.
//! - Admission is not execution. An admitted transaction has a valid
//!   signature, a non-stale sequence and no owned-object conflict with
//!   another pending transaction. It has not been checked against account
//!   balances or object ownership in state, and no Move code has run; the
//!   VM is not embedded yet (see `vm.rs`).
//! - The expected-sequence map is seeded by the caller
//!   ([`TxPool::set_expected_sequence`]) from committed state. Until state
//!   exists to seed it from, an unseen sender is assumed to be at sequence
//!   0, which is a provisional default, not a fact about the account.

use std::collections::{BTreeMap, HashMap};

use layers_types::{Address, ObjectId, ObjectInput, SignedTransaction};

/// Network this pool admits transactions for unless configured otherwise.
/// Signatures are verified against this name, so a transaction signed for
/// another network is rejected as an invalid signature here.
pub const DEFAULT_NETWORK: &str = "layers-testnet-1";

/// Provisional pending-transaction bound. Generous for a single-node
/// testnet prototype, small enough that admission stays a cheap in-memory
/// check; revisit with real load measurements, not before.
pub const DEFAULT_CAPACITY: usize = 10_000;

/// Why a transaction was refused admission.
///
/// A closed enum on purpose: these variants are the bounded label set for
/// the `rejected_by_reason` metric, so a rejection reason can never carry
/// attacker-controlled text (sender, payload, object id) into metrics.
/// Adding a variant means adding a label in [`RejectionReason::ALL`] and
/// [`RejectionReason::label`]; nothing else may invent a reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RejectionReason {
    /// The pool already holds its configured capacity. Checked first, so
    /// a full pool does no signature work for anyone.
    PoolFull,
    /// Signature verification failed: wrong network, sender bytes not
    /// equal to the public key, or a signature `verify_strict` refuses.
    InvalidSignature,
    /// Sequence below the sender's expected next sequence: already
    /// committed or superseded, so admitting it would allow replay.
    StaleSequence,
    /// The exact same signed transaction (same sender, sequence, payload,
    /// object inputs and signature) is already pending. Harmless
    /// resubmission, counted separately from equivocation.
    DuplicateIdentical,
    /// Same sender and sequence as a pending transaction, but different
    /// contents or signature: the sender signed two transactions for one
    /// sequence slot. The first one stays; this one is refused.
    Equivocation,
    /// An owned object id+version is already reserved by a pending
    /// transaction (or listed twice in this one). Two pending
    /// transactions must never spend the same owned-object version.
    OwnedObjectConflict,
}

impl RejectionReason {
    /// Every reason, in admission-pipeline order. This is the complete,
    /// bounded label set for rejection metrics.
    pub const ALL: [Self; 6] = [
        Self::PoolFull,
        Self::InvalidSignature,
        Self::StaleSequence,
        Self::DuplicateIdentical,
        Self::Equivocation,
        Self::OwnedObjectConflict,
    ];

    /// Stable metric label. Bounded by construction: only these six
    /// strings can ever appear, never anything from the transaction.
    pub const fn label(self) -> &'static str {
        match self {
            Self::PoolFull => "pool_full",
            Self::InvalidSignature => "invalid_signature",
            Self::StaleSequence => "stale_sequence",
            Self::DuplicateIdentical => "duplicate_identical",
            Self::Equivocation => "equivocation",
            Self::OwnedObjectConflict => "owned_object_conflict",
        }
    }

    const fn index(self) -> usize {
        match self {
            Self::PoolFull => 0,
            Self::InvalidSignature => 1,
            Self::StaleSequence => 2,
            Self::DuplicateIdentical => 3,
            Self::Equivocation => 4,
            Self::OwnedObjectConflict => 5,
        }
    }
}

/// What admission decided about an accepted transaction, beyond "yes".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Admission {
    /// True when the transaction touches a shared object, so consensus
    /// must sequence it against other calls using that object. False for
    /// owned-only transactions, whose pinned object versions already fix
    /// what they spend. This records the requirement; nothing here
    /// implements the sequencing itself.
    pub requires_sequencing: bool,
}

/// A transaction held in the pool, with the admission facts the pool
/// derived for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PooledTransaction {
    transaction: SignedTransaction,
    requires_sequencing: bool,
}

impl PooledTransaction {
    pub fn transaction(&self) -> &SignedTransaction {
        &self.transaction
    }

    pub fn sender(&self) -> Address {
        sender_of(&self.transaction)
    }

    pub fn sequence(&self) -> u64 {
        sequence_of(&self.transaction)
    }

    /// See [`Admission::requires_sequencing`].
    pub fn requires_sequencing(&self) -> bool {
        self.requires_sequencing
    }
}

/// Outcome of [`TxPool::mark_committed`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkCommitted {
    /// Whether the named transaction was actually pending and removed.
    /// False is not an error: the transaction may have committed without
    /// ever entering this pool (for example after a restart, since the
    /// pool persists nothing). The expected sequence still advances.
    pub removed: bool,
    /// Pending transactions from the same sender dropped because the
    /// advanced expected sequence left them stale. Counted as expired in
    /// the metrics.
    pub dropped_stale: usize,
}

/// Admission counters, in the registry style the Day 4 research settled
/// on: a pending gauge, admitted/rejected counters, and rejections split
/// by the bounded [`RejectionReason`] label set.
///
/// This is a snapshot, not a live registry: [`TxPool::metrics`] builds
/// one on demand. There is no metrics endpoint serving it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeMetrics {
    /// Network the pool admits for, for context in the JSON report.
    pub network: String,
    /// Gauge: transactions pending right now.
    pub pending: usize,
    /// Configured capacity the gauge is bounded by.
    pub capacity: usize,
    /// Transactions admitted since the pool was created.
    pub admitted_total: u64,
    /// Transactions refused admission since the pool was created. Always
    /// the sum of `rejected_by_reason`.
    pub rejected_total: u64,
    /// Rejections per reason, one entry per [`RejectionReason::ALL`]
    /// variant, including zeroes, so consumers see the full label set.
    pub rejected_by_reason: Vec<(RejectionReason, u64)>,
    /// Pending transactions removed by `mark_committed`.
    pub committed_total: u64,
    /// Pending transactions dropped as stale when a commit advanced the
    /// sender's expected sequence past them.
    pub expired_total: u64,
}

impl NodeMetrics {
    /// Rejections counted under one reason.
    pub fn rejected_for(&self, reason: RejectionReason) -> u64 {
        self.rejected_by_reason
            .iter()
            .find(|(r, _)| *r == reason)
            .map(|(_, count)| *count)
            .unwrap_or(0)
    }

    /// This snapshot as JSON, hand-rolled like the `vm` report in
    /// `vm.rs` so the node gains no new dependency for one report.
    pub fn to_json(&self) -> String {
        let mut reasons = String::new();
        for (i, (reason, count)) in self.rejected_by_reason.iter().enumerate() {
            if i > 0 {
                reasons.push_str(",\n");
            }
            reasons.push_str(&format!(
                "      \"{}\": {}",
                reason.label(),
                count
            ));
        }
        format!(
            "{{\n  \"network\": {},\n  \"txpool\": {{\n    \"pending\": {},\n    \"capacity\": {},\n    \"admitted_total\": {},\n    \"rejected_total\": {},\n    \"rejected_by_reason\": {{\n{}\n    }},\n    \"committed_total\": {},\n    \"expired_total\": {}\n  }},\n  \"warning\": \"Testnet prototype only. In-memory pool; nothing persisted, no peers, no Move execution. No mainnet, no real funds, not audited.\"\n}}\n",
            json_string(&self.network),
            self.pending,
            self.capacity,
            self.admitted_total,
            self.rejected_total,
            reasons,
            self.committed_total,
            self.expired_total,
        )
    }
}

/// Quote and escape a string as a JSON string literal.
fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if (ch as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", ch as u32)),
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

// Access to `SignedTransaction` is funnelled through these helpers so the
// pool has exactly one place that knows its field layout.
fn sender_of(tx: &SignedTransaction) -> Address {
    tx.transaction().sender
}

fn sequence_of(tx: &SignedTransaction) -> u64 {
    tx.transaction().sequence
}

fn object_inputs_of(tx: &SignedTransaction) -> &[ObjectInput] {
    tx.object_inputs()
}

/// Whether two signed transactions are byte-for-byte the same submission:
/// same transaction contents, object inputs, public key and signature.
/// Anything else at the same sender+sequence is equivocation.
fn identical(a: &SignedTransaction, b: &SignedTransaction) -> bool {
    a.transaction() == b.transaction()
        && a.object_inputs() == b.object_inputs()
        && a.public_key() == b.public_key()
        && a.signature() == b.signature()
}

/// Owned-object reservation key: one exact version of one object.
type ObjectKey = (ObjectId, u64);
/// Pending-transaction key: one sequence slot of one sender.
type TxKey = (Address, u64);

/// Bounded in-memory transaction pool with admission checks and counters.
///
/// Admission runs in a fixed order, cheapest and most decisive first, and
/// every refusal is counted under exactly one [`RejectionReason`]:
///
/// 1. pool full,
/// 2. signature verification (`verify_strict`, sender bytes equal to the
///    public key, domain-separated by network name),
/// 3. stale sequence (below the sender's expected next sequence; future
///    sequences are admitted and simply not ready yet),
/// 4. duplicate sender+sequence, split into identical resubmission and
///    equivocation,
/// 5. owned-object id+version already reserved by a pending transaction.
///    Shared inputs never conflict here; they mark the transaction as
///    requiring sequencing instead.
#[derive(Debug)]
pub struct TxPool {
    network_name: String,
    capacity: usize,
    /// Pending transactions keyed by (sender, sequence). A `BTreeMap` so
    /// iteration order is deterministic: sender, then sequence.
    pending: BTreeMap<TxKey, PooledTransaction>,
    /// Expected next sequence per sender, seeded from committed state by
    /// the caller. Absent means 0 (see the module docs).
    expected_sequence: HashMap<Address, u64>,
    /// Owned-object versions reserved by pending transactions, mapped to
    /// the reserving transaction's key so commit/expiry can release
    /// exactly its own reservations.
    reservations: HashMap<ObjectKey, TxKey>,
    admitted_total: u64,
    rejected_total: u64,
    rejected_by_reason: [u64; RejectionReason::ALL.len()],
    committed_total: u64,
    expired_total: u64,
}

impl Default for TxPool {
    fn default() -> Self {
        Self::new()
    }
}

impl TxPool {
    /// A pool for `layers-testnet-1` with [`DEFAULT_CAPACITY`].
    pub fn new() -> Self {
        Self::with_config(DEFAULT_CAPACITY, DEFAULT_NETWORK)
    }

    /// A pool for `layers-testnet-1` holding at most `capacity` pending
    /// transactions. A capacity of zero is allowed and refuses
    /// everything as pool-full; it is a configuration, not an error.
    pub fn with_capacity(capacity: usize) -> Self {
        Self::with_config(capacity, DEFAULT_NETWORK)
    }

    /// A pool with explicit capacity and network name. The network name
    /// is part of signature verification, so this is also how a pool for
    /// a future testnet would refuse this testnet's transactions.
    pub fn with_config(capacity: usize, network_name: impl Into<String>) -> Self {
        Self {
            network_name: network_name.into(),
            capacity,
            pending: BTreeMap::new(),
            expected_sequence: HashMap::new(),
            reservations: HashMap::new(),
            admitted_total: 0,
            rejected_total: 0,
            rejected_by_reason: [0; RejectionReason::ALL.len()],
            committed_total: 0,
            expired_total: 0,
        }
    }

    pub fn network_name(&self) -> &str {
        &self.network_name
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Seed (or correct) the expected next sequence for `sender` from
    /// committed state. Call this when loading state, before admitting
    /// that sender's transactions. It does not drop already-pending
    /// transactions that the new value leaves stale; they stop being
    /// ready and are dropped as expired on the next `mark_committed`
    /// for that sender.
    pub fn set_expected_sequence(&mut self, sender: Address, sequence: u64) {
        self.expected_sequence.insert(sender, sequence);
    }

    /// The sequence `sender`'s next committed transaction must carry.
    /// Zero for a sender the pool has never been seeded with.
    pub fn expected_sequence(&self, sender: Address) -> u64 {
        self.expected_sequence.get(&sender).copied().unwrap_or(0)
    }

    /// Run the admission pipeline (see the type docs for the order) and,
    /// on success, hold the transaction as pending and reserve its owned
    /// object versions.
    pub fn admit(&mut self, tx: SignedTransaction) -> Result<Admission, RejectionReason> {
        // 1. Capacity first: a full pool does no signature work.
        if self.pending.len() >= self.capacity {
            return Err(self.reject(RejectionReason::PoolFull));
        }

        // 2. Signature, strict, domain-separated by network name. This
        // also binds sender bytes to the public key, so nobody can sign
        // as an address they do not hold the key for.
        if tx.verify_signature(&self.network_name).is_err() {
            return Err(self.reject(RejectionReason::InvalidSignature));
        }

        let sender = sender_of(&tx);
        let sequence = sequence_of(&tx);

        // 3. Replay protection. Future sequences are admitted (they may
        // become ready as earlier ones commit); only stale ones refuse.
        if sequence < self.expected_sequence(sender) {
            return Err(self.reject(RejectionReason::StaleSequence));
        }

        // 4. One pending transaction per sender+sequence. An identical
        // resubmission is benign; different contents at the same slot
        // mean the sender equivocated, and the first transaction wins.
        if let Some(existing) = self.pending.get(&(sender, sequence)) {
            let reason = if identical(existing.transaction(), &tx) {
                RejectionReason::DuplicateIdentical
            } else {
                RejectionReason::Equivocation
            };
            return Err(self.reject(reason));
        }

        // 5. Owned-object versions are single-spend while pending. A
        // version reserved by another pending transaction, or listed
        // twice in this one, refuses. Shared inputs are not reserved:
        // they contend, so they are sequenced, not excluded.
        let mut owned_keys: Vec<ObjectKey> = Vec::new();
        let mut requires_sequencing = false;
        for input in object_inputs_of(&tx) {
            match input {
                ObjectInput::Owned(reference) => {
                    let key = (reference.id(), reference.version());
                    if self.reservations.contains_key(&key) || owned_keys.contains(&key) {
                        return Err(self.reject(RejectionReason::OwnedObjectConflict));
                    }
                    owned_keys.push(key);
                }
                ObjectInput::Shared(_) => requires_sequencing = true,
            }
        }

        for key in owned_keys {
            self.reservations.insert(key, (sender, sequence));
        }
        self.pending.insert(
            (sender, sequence),
            PooledTransaction {
                transaction: tx,
                requires_sequencing,
            },
        );
        self.admitted_total = self.admitted_total.saturating_add(1);
        Ok(Admission {
            requires_sequencing,
        })
    }

    /// Record that `(sender, sequence)` committed: remove it if pending,
    /// advance the sender's expected sequence past it, release its
    /// owned-object reservations, and drop any other pending transaction
    /// from that sender the advance leaves stale (counted as expired,
    /// reservations released). The expected sequence never moves
    /// backwards.
    pub fn mark_committed(&mut self, sender: Address, sequence: u64) -> MarkCommitted {
        let removed = self.remove_pending(&(sender, sequence));
        if removed {
            self.committed_total = self.committed_total.saturating_add(1);
        }

        let advanced = sequence.saturating_add(1);
        let expected = self.expected_sequence.entry(sender).or_insert(0);
        if advanced > *expected {
            *expected = advanced;
        }
        let expected = *expected;

        // Anything from this sender below the new expected sequence can
        // never commit now; holding it would only block its object
        // reservations and capacity.
        let stale: Vec<TxKey> = self
            .pending
            .keys()
            .filter(|(s, seq)| *s == sender && *seq < expected)
            .copied()
            .collect();
        let mut dropped_stale = 0;
        for key in stale {
            if self.remove_pending(&key) {
                dropped_stale += 1;
            }
        }
        self.expired_total = self.expired_total.saturating_add(dropped_stale as u64);

        MarkCommitted {
            removed,
            dropped_stale,
        }
    }

    /// Pending transactions that may execute next: sequence exactly equal
    /// to the sender's expected sequence. Deterministic order (sender,
    /// then sequence) from the keyed map, so two nodes holding the same
    /// pool propose the same set in the same order.
    pub fn ready_transactions(&self) -> Vec<&PooledTransaction> {
        self.pending
            .values()
            .filter(|pooled| pooled.sequence() == self.expected_sequence(pooled.sender()))
            .collect()
    }

    /// Every pending transaction from `sender`, in sequence order,
    /// ready or not.
    pub fn pending_for_sender(&self, sender: Address) -> Vec<&PooledTransaction> {
        self.pending
            .values()
            .filter(|pooled| pooled.sender() == sender)
            .collect()
    }

    /// Whether `(sender, sequence)` is currently pending.
    pub fn contains(&self, sender: Address, sequence: u64) -> bool {
        self.pending.contains_key(&(sender, sequence))
    }

    /// A metrics snapshot: pending gauge plus admission counters.
    pub fn metrics(&self) -> NodeMetrics {
        NodeMetrics {
            network: self.network_name.clone(),
            pending: self.pending.len(),
            capacity: self.capacity,
            admitted_total: self.admitted_total,
            rejected_total: self.rejected_total,
            rejected_by_reason: RejectionReason::ALL
                .iter()
                .map(|reason| (*reason, self.rejected_by_reason[reason.index()]))
                .collect(),
            committed_total: self.committed_total,
            expired_total: self.expired_total,
        }
    }

    fn reject(&mut self, reason: RejectionReason) -> RejectionReason {
        self.rejected_total = self.rejected_total.saturating_add(1);
        let slot = &mut self.rejected_by_reason[reason.index()];
        *slot = slot.saturating_add(1);
        reason
    }

    /// Remove one pending transaction and release exactly the
    /// reservations it holds. Returns whether it was pending.
    fn remove_pending(&mut self, key: &TxKey) -> bool {
        let Some(pooled) = self.pending.remove(key) else {
            return false;
        };
        for input in object_inputs_of(pooled.transaction()) {
            if let ObjectInput::Owned(reference) = input {
                let object_key = (reference.id(), reference.version());
                // Only release our own reservation; a key naming another
                // transaction would be a pool bug, not something to
                // silently free here.
                if self.reservations.get(&object_key) == Some(key) {
                    self.reservations.remove(&object_key);
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use layers_types::{ObjectRef, Transaction};

    const NETWORK: &str = "layers-testnet-1";

    /// Deterministic test key from a seed byte. Test-only: these keys
    /// control nothing and never leave this module.
    fn key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed; 32])
    }

    fn sender_of_key(signing_key: &SigningKey) -> Address {
        Address::new(signing_key.verifying_key().to_bytes())
    }

    /// Build a correctly signed transaction for `NETWORK`. The unsigned
    /// placeholder exists only to ask `layers-types` for the canonical
    /// signing bytes; the signature itself is made here, in the test.
    fn signed(
        signing_key: &SigningKey,
        sequence: u64,
        payload: &[u8],
        object_inputs: Vec<ObjectInput>,
    ) -> SignedTransaction {
        let public_key = signing_key.verifying_key().to_bytes();
        let transaction = Transaction::new(
            Address::new(public_key),
            sequence,
            payload.to_vec(),
            1_000,
        );
        let unsigned = SignedTransaction::new(
            transaction.clone(),
            object_inputs.clone(),
            public_key,
            [0u8; 64],
        );
        let signature = signing_key.sign(&unsigned.signing_bytes(NETWORK).unwrap()).to_bytes();
        SignedTransaction::new(transaction, object_inputs, public_key, signature)
    }

    /// The same transaction with one signature byte flipped, so strict
    /// verification must refuse it.
    fn with_corrupted_signature(tx: SignedTransaction) -> SignedTransaction {
        let mut signature = *tx.signature();
        signature[0] ^= 0xff;
        SignedTransaction::new(
            tx.transaction().clone(),
            tx.object_inputs().to_vec(),
            *tx.public_key(),
            signature,
        )
    }

    fn owned(byte: u8, version: u64) -> ObjectInput {
        ObjectInput::owned(
            ObjectRef::new(ObjectId::new([byte; 32]).unwrap(), version, [0xaa; 32]).unwrap(),
        )
    }

    fn shared(byte: u8) -> ObjectInput {
        ObjectInput::shared(ObjectId::new([byte; 32]).unwrap(), 1, true).unwrap()
    }

    #[test]
    fn admits_valid_signed_transaction_and_reports_ready() {
        let mut pool = TxPool::new();
        let alice = key(1);
        let admission = pool
            .admit(signed(&alice, 0, b"transfer", Vec::new()))
            .expect("valid signature at expected sequence admits");
        assert!(!admission.requires_sequencing);
        assert_eq!(pool.len(), 1);
        assert!(!pool.is_empty());
        assert!(pool.contains(sender_of_key(&alice), 0));

        let ready = pool.ready_transactions();
        assert_eq!(ready.len(), 1);
        assert_eq!(ready[0].sender(), sender_of_key(&alice));
        assert_eq!(ready[0].sequence(), 0);
        assert!(!ready[0].requires_sequencing());
        assert_eq!(pool.pending_for_sender(sender_of_key(&alice)).len(), 1);

        let metrics = pool.metrics();
        assert_eq!(metrics.pending, 1);
        assert_eq!(metrics.admitted_total, 1);
        assert_eq!(metrics.rejected_total, 0);
    }

    #[test]
    fn bad_signature_is_rejected_and_counted() {
        let mut pool = TxPool::new();
        let alice = key(1);
        // Corrupt the signature after signing: contents no longer match.
        let tx = with_corrupted_signature(signed(&alice, 0, b"transfer", Vec::new()));
        assert_eq!(
            pool.admit(tx),
            Err(RejectionReason::InvalidSignature)
        );
        assert!(pool.is_empty());

        // A signature made for another network is equally invalid here:
        // the network name is part of the signed bytes.
        let public_key = alice.verifying_key().to_bytes();
        let transaction =
            Transaction::new(Address::new(public_key), 0, b"transfer".to_vec(), 1_000);
        let unsigned =
            SignedTransaction::new(transaction.clone(), Vec::new(), public_key, [0u8; 64]);
        let signature = alice
            .sign(&unsigned.signing_bytes("layers-testnet-2").unwrap())
            .to_bytes();
        let wrong_network =
            SignedTransaction::new(transaction, Vec::new(), public_key, signature);
        assert_eq!(
            pool.admit(wrong_network),
            Err(RejectionReason::InvalidSignature)
        );

        let metrics = pool.metrics();
        assert_eq!(metrics.rejected_total, 2);
        assert_eq!(metrics.rejected_for(RejectionReason::InvalidSignature), 2);
        assert_eq!(metrics.admitted_total, 0);
    }

    #[test]
    fn stale_sequence_is_rejected_as_replay() {
        let mut pool = TxPool::new();
        let alice = key(1);
        pool.set_expected_sequence(sender_of_key(&alice), 5);
        assert_eq!(pool.expected_sequence(sender_of_key(&alice)), 5);

        assert_eq!(
            pool.admit(signed(&alice, 4, b"old", Vec::new())),
            Err(RejectionReason::StaleSequence)
        );
        assert!(pool.is_empty());
        assert_eq!(
            pool.metrics().rejected_for(RejectionReason::StaleSequence),
            1
        );
    }

    #[test]
    fn future_sequence_is_admitted_but_not_ready() {
        let mut pool = TxPool::new();
        let alice = key(1);
        pool.admit(signed(&alice, 3, b"later", Vec::new()))
            .expect("future sequence admits");
        assert_eq!(pool.len(), 1);
        assert!(pool.ready_transactions().is_empty());
        assert_eq!(pool.pending_for_sender(sender_of_key(&alice)).len(), 1);

        // Once the expected sequence catches up it becomes ready without
        // resubmission.
        pool.set_expected_sequence(sender_of_key(&alice), 3);
        assert_eq!(pool.ready_transactions().len(), 1);
    }

    #[test]
    fn duplicate_identical_and_equivocation_are_distinguished() {
        let mut pool = TxPool::new();
        let alice = key(1);
        let tx = signed(&alice, 0, b"transfer", Vec::new());
        pool.admit(tx.clone()).expect("first submission admits");

        assert_eq!(
            pool.admit(tx),
            Err(RejectionReason::DuplicateIdentical),
            "byte-identical resubmission"
        );
        assert_eq!(
            pool.admit(signed(&alice, 0, b"different payload", Vec::new())),
            Err(RejectionReason::Equivocation),
            "same sequence slot, different signed contents"
        );
        // The first transaction still holds the slot.
        assert_eq!(pool.len(), 1);
        let metrics = pool.metrics();
        assert_eq!(
            metrics.rejected_for(RejectionReason::DuplicateIdentical),
            1
        );
        assert_eq!(metrics.rejected_for(RejectionReason::Equivocation), 1);
    }

    #[test]
    fn owned_object_double_spend_conflicts_but_shared_inputs_coexist() {
        let mut pool = TxPool::new();
        let alice = key(1);
        let bob = key(2);

        pool.admit(signed(&alice, 0, b"spend coin", vec![owned(9, 1)]))
            .expect("first spend of the owned version admits");
        assert_eq!(
            pool.admit(signed(&bob, 0, b"spend same coin", vec![owned(9, 1)])),
            Err(RejectionReason::OwnedObjectConflict),
            "same owned id+version already reserved"
        );
        // A different version of the same object is a different
        // reservation key and does not conflict at admission; state
        // checks at execution decide which version is current.
        pool.admit(signed(&bob, 0, b"spend newer version", vec![owned(9, 2)]))
            .expect("different version does not conflict");

        // Shared inputs never conflict: both admit, both flagged as
        // requiring sequencing.
        let carol = key(3);
        let dave = key(4);
        let first = pool
            .admit(signed(&carol, 0, b"use vault", vec![shared(7)]))
            .expect("first shared-input transaction admits");
        let second = pool
            .admit(signed(&dave, 0, b"use vault too", vec![shared(7)]))
            .expect("second shared-input transaction admits");
        assert!(first.requires_sequencing);
        assert!(second.requires_sequencing);

        assert_eq!(
            pool.metrics()
                .rejected_for(RejectionReason::OwnedObjectConflict),
            1
        );
    }

    #[test]
    fn pool_full_is_checked_before_signature_work() {
        let mut pool = TxPool::with_capacity(1);
        let alice = key(1);
        let bob = key(2);
        pool.admit(signed(&alice, 0, b"fill", Vec::new()))
            .expect("first transaction fills the pool");

        // Even an invalidly signed transaction is refused as pool-full:
        // capacity is the first check, so a full pool does no
        // verification work for anyone.
        let bad = with_corrupted_signature(signed(&bob, 0, b"overflow", Vec::new()));
        assert_eq!(pool.admit(bad), Err(RejectionReason::PoolFull));
        assert_eq!(
            pool.admit(signed(&bob, 0, b"overflow", Vec::new())),
            Err(RejectionReason::PoolFull)
        );
        assert_eq!(pool.len(), 1);
        assert_eq!(pool.metrics().rejected_for(RejectionReason::PoolFull), 2);
    }

    #[test]
    fn mark_committed_advances_sequence_releases_reservation_and_drops_stale() {
        let mut pool = TxPool::new();
        let alice = key(1);
        let bob = key(2);
        let alice_addr = sender_of_key(&alice);

        pool.admit(signed(&alice, 0, b"first", vec![owned(9, 1)]))
            .unwrap();
        pool.admit(signed(&alice, 1, b"second", Vec::new())).unwrap();
        pool.admit(signed(&alice, 2, b"third", Vec::new())).unwrap();

        // Committing sequence 1 (as if 0 committed elsewhere) removes it,
        // advances the expected sequence to 2, and drops sequence 0 as
        // stale, releasing its owned-object reservation.
        let outcome = pool.mark_committed(alice_addr, 1);
        assert!(outcome.removed);
        assert_eq!(outcome.dropped_stale, 1);
        assert_eq!(pool.expected_sequence(alice_addr), 2);
        assert!(!pool.contains(alice_addr, 0));
        assert!(!pool.contains(alice_addr, 1));
        assert!(pool.contains(alice_addr, 2));
        assert_eq!(pool.ready_transactions().len(), 1, "sequence 2 is ready");

        // The released reservation lets another transaction use that
        // owned version now.
        pool.admit(signed(&bob, 0, b"reuse released coin", vec![owned(9, 1)]))
            .expect("reservation was released on stale drop");

        // Committing a transaction that was never pending still advances
        // the expected sequence and is not an error.
        let outcome = pool.mark_committed(sender_of_key(&bob), 4);
        assert!(!outcome.removed);
        assert_eq!(outcome.dropped_stale, 1, "bob's pending sequence 0 is now stale");
        assert_eq!(pool.expected_sequence(sender_of_key(&bob)), 5);

        let metrics = pool.metrics();
        assert_eq!(metrics.committed_total, 1);
        assert_eq!(metrics.expired_total, 2);
        assert_eq!(metrics.pending, pool.len());
    }

    #[test]
    fn counters_are_accurate_after_mixed_admissions() {
        let mut pool = TxPool::with_capacity(2);
        let alice = key(1);
        let bob = key(2);
        let carol = key(3);

        pool.admit(signed(&alice, 0, b"a", vec![owned(9, 1)]))
            .unwrap();
        let bad = with_corrupted_signature(signed(&bob, 0, b"b", Vec::new()));
        assert_eq!(
            pool.admit(bad),
            Err(RejectionReason::InvalidSignature)
        );
        assert_eq!(
            pool.admit(signed(&bob, 0, b"b", vec![owned(9, 1)])),
            Err(RejectionReason::OwnedObjectConflict)
        );
        pool.admit(signed(&bob, 0, b"b", Vec::new())).unwrap();
        // Pool is now full (2/2).
        assert_eq!(
            pool.admit(signed(&carol, 0, b"c", Vec::new())),
            Err(RejectionReason::PoolFull)
        );

        let metrics = pool.metrics();
        assert_eq!(metrics.pending, 2);
        assert_eq!(metrics.capacity, 2);
        assert_eq!(metrics.admitted_total, 2);
        assert_eq!(metrics.rejected_total, 3);
        assert_eq!(metrics.rejected_for(RejectionReason::InvalidSignature), 1);
        assert_eq!(
            metrics.rejected_for(RejectionReason::OwnedObjectConflict),
            1
        );
        assert_eq!(metrics.rejected_for(RejectionReason::PoolFull), 1);
        assert_eq!(metrics.rejected_for(RejectionReason::StaleSequence), 0);
        // The per-reason split always sums to the rejected total, and
        // every bounded label is present exactly once.
        assert_eq!(metrics.rejected_by_reason.len(), RejectionReason::ALL.len());
        assert_eq!(
            metrics
                .rejected_by_reason
                .iter()
                .map(|(_, count)| count)
                .sum::<u64>(),
            metrics.rejected_total
        );

        let json = metrics.to_json();
        assert!(json.contains("\"network\": \"layers-testnet-1\""), "{json}");
        assert!(json.contains("\"pending\": 2"), "{json}");
        assert!(json.contains("\"admitted_total\": 2"), "{json}");
        assert!(json.contains("\"rejected_total\": 3"), "{json}");
        assert!(json.contains("\"pool_full\": 1"), "{json}");
        assert!(json.contains("\"invalid_signature\": 1"), "{json}");
        assert!(json.contains("\"owned_object_conflict\": 1"), "{json}");
        assert!(json.contains("\"duplicate_identical\": 0"), "{json}");
        assert!(json.contains("\"equivocation\": 0"), "{json}");
        assert!(json.contains("\"stale_sequence\": 0"), "{json}");
        assert!(json.contains("Testnet prototype only"), "{json}");
        let lower = json.to_lowercase();
        assert!(!lower.contains("private_key"), "{json}");
        assert!(!lower.contains("mnemonic"), "{json}");
    }

    #[test]
    fn ready_transactions_are_in_deterministic_order() {
        let mut pool = TxPool::new();
        let alice = key(1);
        let bob = key(2);
        // Admit in reverse sender order; readiness order follows the
        // (sender, sequence) key, not admission order.
        pool.admit(signed(&bob, 0, b"b", Vec::new())).unwrap();
        pool.admit(signed(&alice, 0, b"a", Vec::new())).unwrap();
        pool.admit(signed(&alice, 1, b"a next", Vec::new())).unwrap();

        let ready = pool.ready_transactions();
        assert_eq!(ready.len(), 2, "only exact next sequences are ready");
        let mut expected = vec![sender_of_key(&alice), sender_of_key(&bob)];
        expected.sort();
        assert_eq!(
            ready.iter().map(|pooled| pooled.sender()).collect::<Vec<_>>(),
            expected
        );
    }
}
