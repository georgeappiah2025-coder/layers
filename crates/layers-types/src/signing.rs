//! ed25519 transaction signatures: canonical signing bytes and strict
//! verification (Day 5, applying the Day 3/4 research improvement in
//! `docs/RESEARCH-LOG.md`).
//!
//! A signature is only as unambiguous as the bytes it covers, so the
//! signed message is a fixed, domain-separated, length-prefixed
//! encoding ([`SignedTransaction::signing_bytes`]), never a debug
//! string or a concatenation of variable-length fields. The domain
//! string and the network name come first, so a signature made for one
//! network (or for some other Layers purpose later) cannot be replayed
//! as a transaction on another. Every field that can change what
//! executes is inside the encoding: sender, sequence (replay
//! protection), gas budget, payload, and every object input with its
//! owned/shared tag, because swapping an object version or flipping a
//! shared input to mutable changes the call just as surely as swapping
//! the payload does.
//!
//! Verification uses `VerifyingKey::verify_strict` from ed25519-dalek
//! (3.0.0, BSD-3-Clause), not plain `verify`: strict verification
//! rejects weak small-order public keys, small-order signature `R`
//! values and non-canonical encodings that lenient verification
//! accepts. Validators must agree exactly on which signatures are
//! valid; a lenient edge case one node accepts and another rejects is
//! a consensus divergence, not a compatibility feature.
//!
//! Provisional address rule: the sender address bytes must equal the
//! ed25519 public key bytes. That is the simplest rule that binds a
//! signature to the account it spends from, and it is deliberately
//! labelled provisional: a later address design (a hash of the key, a
//! scheme tag byte for other signature schemes, multisig) replaces
//! this equality check, and the `v1` domain string is what keeps
//! signatures under the old rule from being read under a new one.
//!
//! Production code here only verifies. There is no signing function
//! outside `#[cfg(test)]`: the node must never hold user keys, and
//! wallets/SDKs sign on the user's side. Testnet prototype only
//! (`layers-testnet-1`); nothing here has been audited.

use std::fmt;

use ed25519_dalek::{Signature, VerifyingKey};

use crate::execution::{ObjectId, ObjectInput, MAX_EXECUTION_ARGS_TOTAL_BYTES, MAX_OBJECT_INPUTS};
use crate::Transaction;

/// Domain separator for version 1 of the signed-transaction encoding.
///
/// The exact bytes are part of the format: the SDK must reproduce them
/// byte-for-byte, and any change to the layout below needs a new
/// version string (`::v2`), never a silent edit under `v1`.
pub const SIGNED_TRANSACTION_DOMAIN_V1: &[u8] = b"Layers::SignedTransaction::v1";

/// Length in bytes of an ed25519 public key.
pub const PUBLIC_KEY_LEN: usize = 32;
/// Length in bytes of an ed25519 signature.
pub const SIGNATURE_LEN: usize = 64;

/// Why a [`SignedTransaction`] could not be encoded or verified.
///
/// The variants separate the four failure classes a caller (pool
/// admission, RPC) needs to tell apart: the signature does not belong
/// to the sender, the public key itself is unusable, the signature
/// does not verify, or the transaction cannot be canonically encoded
/// at all. Encoding failures are reported before any signature check
/// on the bytes, because there are no canonical bytes to check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigningError {
    /// Sender address bytes differ from the public key bytes, breaking
    /// the provisional address rule (see the module docs). Checked
    /// first: a signature valid for some other key still does not
    /// authorise this sender.
    SenderPublicKeyMismatch,
    /// The public key bytes do not decompress to a curve point, or
    /// they name a weak small-order point. A weak key can carry a
    /// signature that verifies for almost any message, so it is
    /// rejected as a key, not merely as a failed verification.
    InvalidPublicKey,
    /// The signature bytes are not a canonical ed25519 signature, or
    /// strict verification against the signing bytes failed (wrong
    /// key, tampered field, wrong network, malleable encoding).
    InvalidSignature,
    /// The network name is empty. An empty name would sign away the
    /// cross-network replay protection the name exists to provide, so
    /// it is an encoding error rather than a network that matches
    /// nothing.
    EmptyNetworkName,
    /// The network name is longer than the `u32` length prefix can
    /// hold. Unreachable for any real network name; checked so the
    /// encoding never truncates a length.
    NetworkNameTooLong { len: usize },
    /// The payload exceeds the execution bound for argument bytes
    /// ([`MAX_EXECUTION_ARGS_TOTAL_BYTES`]). The payload will carry a
    /// serialised entry-function call, so it is held to the same
    /// provisional testnet limit execution applies; anything larger
    /// is rejected before it can make a node allocate or hash it.
    PayloadTooLarge { len: usize, max: usize },
    /// More object inputs than [`MAX_OBJECT_INPUTS`], the same bound
    /// execution applies, for the same reason: every input is a state
    /// lookup and, for shared objects, a sequencing contention point.
    TooManyObjectInputs { count: usize, max: usize },
    /// The same object id appears in two input slots, whatever the
    /// owned/shared mix. One call naming one object twice would make
    /// ownership and sequencing ambiguous; rejected here as well as
    /// at execution so an ambiguous call is never even signed into
    /// the pool. `index` is the later, duplicate slot.
    DuplicateObjectInput { index: usize, object_id: ObjectId },
}

impl fmt::Display for SigningError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SenderPublicKeyMismatch => {
                write!(f, "sender address does not equal the public key")
            }
            Self::InvalidPublicKey => {
                write!(f, "public key is not a valid non-weak ed25519 key")
            }
            Self::InvalidSignature => {
                write!(f, "signature does not verify for this transaction")
            }
            Self::EmptyNetworkName => write!(f, "network name is empty"),
            Self::NetworkNameTooLong { len } => {
                write!(f, "network name is {len} bytes, over the u32 length limit")
            }
            Self::PayloadTooLarge { len, max } => {
                write!(f, "payload is {len} bytes, over the {max}-byte limit")
            }
            Self::TooManyObjectInputs { count, max } => {
                write!(f, "{count} object inputs, over the {max}-object-input limit")
            }
            Self::DuplicateObjectInput { index, object_id } => {
                write!(
                    f,
                    "object input {index} duplicates an earlier object input id {object_id}"
                )
            }
        }
    }
}

impl std::error::Error for SigningError {}

/// A transaction plus the object inputs it touches and an ed25519
/// signature over both.
///
/// This is a container for untrusted input, so construction validates
/// nothing: a `SignedTransaction` value is not evidence of anything
/// until [`Self::verify_signature`] returns `Ok`. The object inputs
/// live here rather than inside [`Transaction`] because they are part
/// of what the sender authorises (which object versions may be spent,
/// which shared objects may be mutated) and so must be inside the
/// signature, while `Transaction` itself stays the plain
/// sender/sequence/payload/gas record blocks already carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedTransaction {
    transaction: Transaction,
    object_inputs: Vec<ObjectInput>,
    public_key: [u8; PUBLIC_KEY_LEN],
    signature: [u8; SIGNATURE_LEN],
}

impl SignedTransaction {
    /// Assemble a signed transaction from its parts, without checking
    /// them. Call [`Self::verify_signature`] before trusting it.
    pub fn new(
        transaction: Transaction,
        object_inputs: Vec<ObjectInput>,
        public_key: [u8; PUBLIC_KEY_LEN],
        signature: [u8; SIGNATURE_LEN],
    ) -> Self {
        Self {
            transaction,
            object_inputs,
            public_key,
            signature,
        }
    }

    pub fn transaction(&self) -> &Transaction {
        &self.transaction
    }

    /// Objects the call touches, in declaration order, exactly as
    /// signed.
    pub fn object_inputs(&self) -> &[ObjectInput] {
        &self.object_inputs
    }

    pub fn public_key(&self) -> &[u8; PUBLIC_KEY_LEN] {
        &self.public_key
    }

    pub fn signature(&self) -> &[u8; SIGNATURE_LEN] {
        &self.signature
    }

    /// The canonical version-1 signing bytes for `network_name`.
    ///
    /// Layout, exactly (the SDK mirrors this byte-for-byte; all
    /// integers little-endian, all lengths `u32`):
    ///
    /// ```text
    /// b"Layers::SignedTransaction::v1"          domain, no length prefix
    /// u32 len + bytes                           network name (UTF-8)
    /// 32 bytes                                  sender
    /// u64                                       sequence
    /// u64                                       gas
    /// u32 len + bytes                           payload
    /// u32 count                                 object inputs
    /// per object input, in order:
    ///   u8 0, 32-byte id, u64 version, 32-byte digest        owned
    ///   u8 1, 32-byte id, u64 initial_shared_version, u8 0/1 shared
    /// ```
    ///
    /// Length prefixes on the two variable-length fields (network
    /// name, payload) and the input count are what make the encoding
    /// injective: without them, bytes could be moved across a field
    /// boundary (payload into object inputs, say) and produce a
    /// different transaction with the same signed bytes.
    ///
    /// Fails, rather than truncating, when a length overflows `u32`,
    /// the payload or input count exceeds the existing execution
    /// bounds, an object id is duplicated, or the network name is
    /// empty.
    pub fn signing_bytes(&self, network_name: &str) -> Result<Vec<u8>, SigningError> {
        if network_name.is_empty() {
            return Err(SigningError::EmptyNetworkName);
        }
        let network_len = u32::try_from(network_name.len())
            .map_err(|_| SigningError::NetworkNameTooLong {
                len: network_name.len(),
            })?;
        let payload = &self.transaction.payload;
        if payload.len() > MAX_EXECUTION_ARGS_TOTAL_BYTES {
            return Err(SigningError::PayloadTooLarge {
                len: payload.len(),
                max: MAX_EXECUTION_ARGS_TOTAL_BYTES,
            });
        }
        // The execution bound is far below u32::MAX, so this cannot
        // fail today; it stays a checked conversion so raising the
        // bound can never silently truncate the length prefix.
        let payload_len = u32::try_from(payload.len()).map_err(|_| {
            SigningError::PayloadTooLarge {
                len: payload.len(),
                max: MAX_EXECUTION_ARGS_TOTAL_BYTES,
            }
        })?;
        if self.object_inputs.len() > MAX_OBJECT_INPUTS {
            return Err(SigningError::TooManyObjectInputs {
                count: self.object_inputs.len(),
                max: MAX_OBJECT_INPUTS,
            });
        }
        for (i, input) in self.object_inputs.iter().enumerate() {
            if self.object_inputs[..i]
                .iter()
                .any(|earlier| earlier.object_id() == input.object_id())
            {
                return Err(SigningError::DuplicateObjectInput {
                    index: i,
                    object_id: input.object_id(),
                });
            }
        }
        // Bounded by MAX_OBJECT_INPUTS above, so the count fits u32;
        // checked anyway for the same reason as the payload length.
        let input_count = u32::try_from(self.object_inputs.len()).map_err(|_| {
            SigningError::TooManyObjectInputs {
                count: self.object_inputs.len(),
                max: MAX_OBJECT_INPUTS,
            }
        })?;

        let mut out = Vec::with_capacity(
            SIGNED_TRANSACTION_DOMAIN_V1.len()
                + 4
                + network_name.len()
                + 32
                + 8
                + 8
                + 4
                + payload.len()
                + 4
                // Widest per-input encoding is the owned form.
                + self.object_inputs.len() * (1 + 32 + 8 + 32),
        );
        out.extend_from_slice(SIGNED_TRANSACTION_DOMAIN_V1);
        out.extend_from_slice(&network_len.to_le_bytes());
        out.extend_from_slice(network_name.as_bytes());
        out.extend_from_slice(self.transaction.sender.as_bytes());
        out.extend_from_slice(&self.transaction.sequence.to_le_bytes());
        out.extend_from_slice(&self.transaction.gas.to_le_bytes());
        out.extend_from_slice(&payload_len.to_le_bytes());
        out.extend_from_slice(payload);
        out.extend_from_slice(&input_count.to_le_bytes());
        for input in &self.object_inputs {
            match input {
                ObjectInput::Owned(reference) => {
                    out.push(0);
                    out.extend_from_slice(reference.id().as_bytes());
                    out.extend_from_slice(&reference.version().to_le_bytes());
                    out.extend_from_slice(reference.digest());
                }
                ObjectInput::Shared(shared) => {
                    out.push(1);
                    out.extend_from_slice(shared.id().as_bytes());
                    out.extend_from_slice(&shared.initial_shared_version().to_le_bytes());
                    out.push(u8::from(shared.mutable()));
                }
            }
        }
        Ok(out)
    }

    /// Verify the signature against the canonical signing bytes for
    /// `network_name`, the network this node expects (for the
    /// testnet, `"layers-testnet-1"`).
    ///
    /// Checks, in order: the provisional sender-equals-public-key
    /// rule, that the public key is a valid non-weak point, that the
    /// transaction canonically encodes, and finally
    /// `verify_strict` over the encoding. `Ok` means the holder of
    /// the sender's key authorised exactly this transaction, with
    /// exactly these object inputs, on exactly this network. It says
    /// nothing about sequence freshness, balance or object ownership;
    /// those are pool/state checks layered on top.
    pub fn verify_signature(&self, network_name: &str) -> Result<(), SigningError> {
        if self.transaction.sender.as_bytes() != &self.public_key {
            return Err(SigningError::SenderPublicKeyMismatch);
        }
        let verifying_key = VerifyingKey::from_bytes(&self.public_key)
            .map_err(|_| SigningError::InvalidPublicKey)?;
        // verify_strict rejects weak keys too; checking here first is
        // what lets the error name the key as the problem instead of
        // reporting a generic signature failure.
        if verifying_key.is_weak() {
            return Err(SigningError::InvalidPublicKey);
        }
        let message = self.signing_bytes(network_name)?;
        // Infallible in ed25519-dalek 3: the canonical-`s` check is
        // part of verify_strict, which is where a malleable signature
        // encoding is rejected.
        let signature = Signature::from_bytes(&self.signature);
        verifying_key
            .verify_strict(&message, &signature)
            .map_err(|_| SigningError::InvalidSignature)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::{ObjectId, ObjectRef};
    use crate::Address;
    // Signing exists only in tests. Production code above verifies
    // and never touches a secret key; the fixed seeds below are test
    // vectors, not keys anyone uses.
    use ed25519_dalek::{Signer, SigningKey};

    const NETWORK: &str = "layers-testnet-1";

    fn signing_key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed; 32])
    }

    fn object_id(byte: u8) -> ObjectId {
        ObjectId::new([byte; 32]).unwrap()
    }

    fn owned_input(byte: u8, version: u64) -> ObjectInput {
        ObjectInput::owned(ObjectRef::new(object_id(byte), version, [0xaa; 32]).unwrap())
    }

    fn shared_input(byte: u8, mutable: bool) -> ObjectInput {
        ObjectInput::shared(object_id(byte), 3, mutable).unwrap()
    }

    fn transaction_for(key: &SigningKey) -> Transaction {
        Transaction::new(
            Address::new(key.verifying_key().to_bytes()),
            7,
            b"transfer".to_vec(),
            1_000,
        )
    }

    /// Sign `transaction` + `object_inputs` for `NETWORK` with `key`,
    /// the way a wallet would: sender is the key's public bytes.
    fn sign(
        key: &SigningKey,
        transaction: Transaction,
        object_inputs: Vec<ObjectInput>,
    ) -> SignedTransaction {
        let unsigned = SignedTransaction::new(
            transaction,
            object_inputs,
            key.verifying_key().to_bytes(),
            [0u8; SIGNATURE_LEN],
        );
        let message = unsigned.signing_bytes(NETWORK).unwrap();
        let signature = key.sign(&message).to_bytes();
        SignedTransaction::new(
            unsigned.transaction,
            unsigned.object_inputs,
            unsigned.public_key,
            signature,
        )
    }

    fn valid_signed() -> SignedTransaction {
        let key = signing_key(1);
        sign(
            &key,
            transaction_for(&key),
            vec![owned_input(8, 1), shared_input(9, true)],
        )
    }

    /// Cross-language parity vector: the TypeScript SDK asserts this
    /// exact hex for the same inputs in `sdk/test/signing.test.js`
    /// (Day 5). If either side changes the v1 layout, one of the two
    /// tests breaks instead of wallets silently signing bytes the
    /// node rejects.
    #[test]
    fn signing_bytes_match_sdk_known_answer_vector() {
        let tx = Transaction::new(
            Address::new([0xab; 32]),
            7,
            vec![0x01, 0x02, 0x03],
            1_000,
        );
        let inputs = vec![
            ObjectInput::owned(
                ObjectRef::new(object_id(0x11), 5, [0xcd; 32]).unwrap(),
            ),
            ObjectInput::shared(object_id(0x22), 2, true).unwrap(),
        ];
        let signed =
            SignedTransaction::new(tx, inputs, [0xab; 32], [0u8; SIGNATURE_LEN]);
        let bytes = signed.signing_bytes(NETWORK).unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            concat!(
                "4c61796572733a3a5369676e65645472616e73616374696f6e3a3a7631",
                "100000006c61796572732d746573746e65742d31",
                "abababababababababababababababababababababababababababababababab",
                "0700000000000000",
                "e803000000000000",
                "03000000010203",
                "02000000",
                "00",
                "1111111111111111111111111111111111111111111111111111111111111111",
                "0500000000000000",
                "cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd",
                "01",
                "2222222222222222222222222222222222222222222222222222222222222222",
                "0200000000000000",
                "01",
            )
        );
    }

    #[test]
    fn valid_signature_verifies_and_accessors_round_trip() {
        let key = signing_key(1);
        let signed = valid_signed();
        assert_eq!(signed.verify_signature(NETWORK), Ok(()));
        assert_eq!(signed.transaction(), &transaction_for(&key));
        assert_eq!(signed.object_inputs().len(), 2);
        assert_eq!(signed.public_key(), &key.verifying_key().to_bytes());
        assert_ne!(signed.signature(), &[0u8; SIGNATURE_LEN]);
    }

    #[test]
    fn valid_signature_with_no_object_inputs_verifies() {
        let key = signing_key(2);
        let signed = sign(&key, transaction_for(&key), Vec::new());
        assert_eq!(signed.verify_signature(NETWORK), Ok(()));
    }

    #[test]
    fn signing_bytes_match_the_v1_layout_exactly() {
        // Golden layout: built field by field from the spec, so an
        // accidental reorder or width change fails here instead of
        // silently breaking SDK compatibility.
        let key = signing_key(1);
        let signed = valid_signed();
        let mut expected = Vec::new();
        expected.extend_from_slice(b"Layers::SignedTransaction::v1");
        expected.extend_from_slice(&(NETWORK.len() as u32).to_le_bytes());
        expected.extend_from_slice(NETWORK.as_bytes());
        expected.extend_from_slice(&key.verifying_key().to_bytes());
        expected.extend_from_slice(&7u64.to_le_bytes()); // sequence
        expected.extend_from_slice(&1_000u64.to_le_bytes()); // gas
        expected.extend_from_slice(&8u32.to_le_bytes()); // payload len
        expected.extend_from_slice(b"transfer");
        expected.extend_from_slice(&2u32.to_le_bytes()); // input count
        expected.push(0); // owned tag
        expected.extend_from_slice(&[8u8; 32]);
        expected.extend_from_slice(&1u64.to_le_bytes()); // version
        expected.extend_from_slice(&[0xaa; 32]); // digest
        expected.push(1); // shared tag
        expected.extend_from_slice(&[9u8; 32]);
        expected.extend_from_slice(&3u64.to_le_bytes()); // initial shared version
        expected.push(1); // mutable
        assert_eq!(signed.signing_bytes(NETWORK).unwrap(), expected);
        // Deterministic: encoding the same value twice is identical.
        assert_eq!(
            signed.signing_bytes(NETWORK).unwrap(),
            signed.signing_bytes(NETWORK).unwrap()
        );
    }

    #[test]
    fn length_prefixes_prevent_payload_boundary_ambiguity() {
        // Without the payload length prefix and input count, moving
        // an owned input's bytes into the payload (and listing no
        // inputs) would produce the same signed bytes as listing the
        // input. With them, the encodings must differ.
        let key = signing_key(1);
        let mut smuggled = vec![0u8]; // owned tag
        smuggled.extend_from_slice(&[8u8; 32]);
        smuggled.extend_from_slice(&1u64.to_le_bytes());
        smuggled.extend_from_slice(&[0xaa; 32]);

        let mut tx_a = transaction_for(&key);
        tx_a.payload = smuggled;
        let a = SignedTransaction::new(tx_a, Vec::new(), key.verifying_key().to_bytes(), [0; 64]);

        let mut tx_b = transaction_for(&key);
        tx_b.payload = Vec::new();
        let b = SignedTransaction::new(
            tx_b,
            vec![owned_input(8, 1)],
            key.verifying_key().to_bytes(),
            [0; 64],
        );

        assert_ne!(
            a.signing_bytes(NETWORK).unwrap(),
            b.signing_bytes(NETWORK).unwrap()
        );

        // Same for the network/payload boundary: shifting a byte
        // between network name and payload changes the encoding.
        let c = valid_signed();
        assert_ne!(
            c.signing_bytes("layers-testnet-").unwrap(),
            c.signing_bytes(NETWORK).unwrap()
        );
    }

    #[test]
    fn tampering_with_any_signed_field_fails_verification() {
        let base = valid_signed();
        assert_eq!(base.verify_signature(NETWORK), Ok(()));

        let mut tampered_payload = base.clone();
        tampered_payload.transaction.payload = b"transfer!".to_vec();
        assert_eq!(
            tampered_payload.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        let mut tampered_sequence = base.clone();
        tampered_sequence.transaction.sequence += 1;
        assert_eq!(
            tampered_sequence.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        let mut tampered_gas = base.clone();
        tampered_gas.transaction.gas += 1;
        assert_eq!(
            tampered_gas.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        // Wrong network: a signature for layers-testnet-1 must not
        // verify as a transaction on any other network.
        assert_eq!(
            base.verify_signature("layers-testnet-2"),
            Err(SigningError::InvalidSignature)
        );

        // Object inputs are signed too: version, digest, mutability
        // and dropping an input all break the signature.
        let mut tampered_version = base.clone();
        tampered_version.object_inputs[0] = owned_input(8, 2);
        assert_eq!(
            tampered_version.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        let mut tampered_digest = base.clone();
        tampered_digest.object_inputs[0] = ObjectInput::owned(
            ObjectRef::new(object_id(8), 1, [0xbb; 32]).unwrap(),
        );
        assert_eq!(
            tampered_digest.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        let mut tampered_mutable = base.clone();
        tampered_mutable.object_inputs[1] = shared_input(9, false);
        assert_eq!(
            tampered_mutable.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        let mut dropped_input = base.clone();
        dropped_input.object_inputs.pop();
        assert_eq!(
            dropped_input.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        let mut reordered = base.clone();
        reordered.object_inputs.reverse();
        assert_eq!(
            reordered.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );
    }

    #[test]
    fn signature_from_the_wrong_key_fails() {
        // Signed by key 2 over key 1's transaction: sender and public
        // key agree with each other, so this is a plain signature
        // failure, not a mismatch.
        let key_one = signing_key(1);
        let key_two = signing_key(2);
        let unsigned = SignedTransaction::new(
            transaction_for(&key_one),
            Vec::new(),
            key_one.verifying_key().to_bytes(),
            [0u8; SIGNATURE_LEN],
        );
        let message = unsigned.signing_bytes(NETWORK).unwrap();
        let forged = SignedTransaction::new(
            unsigned.transaction,
            unsigned.object_inputs,
            unsigned.public_key,
            key_two.sign(&message).to_bytes(),
        );
        assert_eq!(
            forged.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );

        // An all-zero signature is not a canonical signature for
        // anything (its R is the small-order identity point, which
        // verify_strict rejects).
        let zeroed = SignedTransaction::new(
            transaction_for(&key_one),
            Vec::new(),
            key_one.verifying_key().to_bytes(),
            [0u8; SIGNATURE_LEN],
        );
        assert_eq!(
            zeroed.verify_signature(NETWORK),
            Err(SigningError::InvalidSignature)
        );
    }

    #[test]
    fn sender_must_equal_public_key_even_with_a_valid_signature() {
        // Key 2 signs correctly, but the transaction spends from key
        // 1's address: the provisional address rule rejects it before
        // the (valid) signature is even checked.
        let key_one = signing_key(1);
        let key_two = signing_key(2);
        let signed_by_two = sign(&key_two, transaction_for(&key_one), Vec::new());
        assert_eq!(
            signed_by_two.verify_signature(NETWORK),
            Err(SigningError::SenderPublicKeyMismatch)
        );
    }

    #[test]
    fn weak_small_order_public_key_is_rejected_as_a_key() {
        // The identity point, compressed: y = 1, sign bit 0. It is a
        // real curve point of order 1, so it decompresses, but it is
        // weak: signatures under it can verify for almost any
        // message under lenient verification. Strict verification
        // (and the is_weak pre-check) reject it as a key.
        let mut weak_key = [0u8; PUBLIC_KEY_LEN];
        weak_key[0] = 1;
        let transaction = Transaction::new(Address::new(weak_key), 0, b"x".to_vec(), 1);
        let signed =
            SignedTransaction::new(transaction, Vec::new(), weak_key, [0u8; SIGNATURE_LEN]);
        assert_eq!(
            signed.verify_signature(NETWORK),
            Err(SigningError::InvalidPublicKey)
        );

        // Bytes that do not decompress to any curve point at all
        // (compressed y = 2 has no x) are the same error class.
        let mut not_a_point = [0u8; PUBLIC_KEY_LEN];
        not_a_point[0] = 2;
        let transaction = Transaction::new(Address::new(not_a_point), 0, b"x".to_vec(), 1);
        let signed =
            SignedTransaction::new(transaction, Vec::new(), not_a_point, [0u8; SIGNATURE_LEN]);
        assert_eq!(
            signed.verify_signature(NETWORK),
            Err(SigningError::InvalidPublicKey)
        );
    }

    #[test]
    fn duplicate_object_ids_are_rejected_in_encoding_and_verification() {
        let key = signing_key(1);
        // Same id owned and shared is still a duplicate.
        let signed = SignedTransaction::new(
            transaction_for(&key),
            vec![owned_input(8, 1), shared_input(8, true)],
            key.verifying_key().to_bytes(),
            [0u8; SIGNATURE_LEN],
        );
        let expected = SigningError::DuplicateObjectInput {
            index: 1,
            object_id: object_id(8),
        };
        assert_eq!(signed.signing_bytes(NETWORK), Err(expected.clone()));
        assert_eq!(signed.verify_signature(NETWORK), Err(expected));
    }

    #[test]
    fn encoding_bounds_are_enforced() {
        let key = signing_key(1);
        let public_key = key.verifying_key().to_bytes();

        // Empty network name.
        let signed = valid_signed();
        assert_eq!(
            signed.signing_bytes(""),
            Err(SigningError::EmptyNetworkName)
        );
        assert_eq!(
            signed.verify_signature(""),
            Err(SigningError::EmptyNetworkName)
        );

        // Payload over the execution bound; exactly at it encodes.
        let mut tx = transaction_for(&key);
        tx.payload = vec![0u8; MAX_EXECUTION_ARGS_TOTAL_BYTES];
        let at_bound = SignedTransaction::new(tx.clone(), Vec::new(), public_key, [0; 64]);
        assert!(at_bound.signing_bytes(NETWORK).is_ok());
        tx.payload.push(0);
        let over_bound = SignedTransaction::new(tx, Vec::new(), public_key, [0; 64]);
        assert_eq!(
            over_bound.signing_bytes(NETWORK),
            Err(SigningError::PayloadTooLarge {
                len: MAX_EXECUTION_ARGS_TOTAL_BYTES + 1,
                max: MAX_EXECUTION_ARGS_TOTAL_BYTES,
            })
        );

        // Object inputs over the execution bound; exactly at it
        // encodes.
        let at_limit: Vec<ObjectInput> =
            (1..=MAX_OBJECT_INPUTS as u8).map(|b| owned_input(b, 1)).collect();
        let signed = SignedTransaction::new(
            transaction_for(&key),
            at_limit.clone(),
            public_key,
            [0; 64],
        );
        assert!(signed.signing_bytes(NETWORK).is_ok());
        let mut over_limit = at_limit;
        over_limit.push(owned_input(200, 1));
        let signed =
            SignedTransaction::new(transaction_for(&key), over_limit, public_key, [0; 64]);
        assert_eq!(
            signed.signing_bytes(NETWORK),
            Err(SigningError::TooManyObjectInputs {
                count: MAX_OBJECT_INPUTS + 1,
                max: MAX_OBJECT_INPUTS,
            })
        );
    }
}
