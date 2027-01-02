//! Core types for Layers, a Layer 1 like Avalanche built in Rust with
//! Sui Move smart contracts.
//!
//! Testnet prototype only. No mainnet, no token sale, no real funds.
//!
//! The one external dependency is ed25519-dalek (BSD-3-Clause), used
//! only to verify transaction signatures (see [`signing`]); signing
//! exists only in tests, so the node never holds keys. In particular
//! [`Block::hash`] is still a deterministic, non-cryptographic mixing
//! function for prototype block linking only. It must be replaced with
//! a real hash function before any public testnet.

use std::fmt;
use std::str::FromStr;

pub mod execution;
pub mod signing;

pub use execution::{
    EntryFunctionId, ExecutionOutcome, ExecutionRequest, ObjectId, ObjectInput, ObjectRef,
    SharedObjectInput,
};
pub use signing::{SignedTransaction, SigningError};

/// Length in bytes of an [`Address`] and a [`Hash`].
pub const ADDRESS_LEN: usize = 32;
/// Length in bytes of a [`Hash`].
pub const HASH_LEN: usize = 32;

fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_value(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn parse_hex_32(input: &str) -> Result<[u8; 32], ParseHex32Error> {
    let digits = input.strip_prefix("0x").unwrap_or(input);
    if digits.len() != 64 {
        return Err(ParseHex32Error::InvalidLength {
            expected: 64,
            actual: digits.len(),
        });
    }
    let raw = digits.as_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        let hi = hex_value(raw[2 * i]).ok_or(ParseHex32Error::InvalidHexDigit {
            position: 2 * i,
        })?;
        let lo = hex_value(raw[2 * i + 1]).ok_or(ParseHex32Error::InvalidHexDigit {
            position: 2 * i + 1,
        })?;
        out[i] = (hi << 4) | lo;
    }
    Ok(out)
}

/// Error returned when parsing an [`Address`] or [`Hash`] from hex.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseHex32Error {
    /// Hex string was not exactly 64 digits (after an optional `0x` prefix).
    InvalidLength { expected: usize, actual: usize },
    /// A character was not a hex digit.
    InvalidHexDigit { position: usize },
}

impl fmt::Display for ParseHex32Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { expected, actual } => {
                write!(f, "expected {expected} hex digits, got {actual}")
            }
            Self::InvalidHexDigit { position } => {
                write!(f, "invalid hex digit at position {position}")
            }
        }
    }
}

impl std::error::Error for ParseHex32Error {}

/// A 32-byte account or validator address.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Address(pub [u8; ADDRESS_LEN]);

impl Address {
    pub const ZERO: Self = Self([0u8; ADDRESS_LEN]);

    pub const fn new(bytes: [u8; ADDRESS_LEN]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; ADDRESS_LEN] {
        &self.0
    }

    pub const fn is_zero(&self) -> bool {
        let mut i = 0;
        while i < ADDRESS_LEN {
            if self.0[i] != 0 {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Lowercase `0x`-prefixed hex, 66 characters.
    pub fn to_hex(&self) -> String {
        to_hex(&self.0)
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Address({})", self.to_hex())
    }
}

impl FromStr for Address {
    type Err = ParseHex32Error;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Ok(Self(parse_hex_32(input)?))
    }
}

impl From<[u8; ADDRESS_LEN]> for Address {
    fn from(bytes: [u8; ADDRESS_LEN]) -> Self {
        Self(bytes)
    }
}

/// A 32-byte hash value, used for block parent links and consensus
/// preferences.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Hash(pub [u8; HASH_LEN]);

impl Hash {
    pub const ZERO: Self = Self([0u8; HASH_LEN]);

    pub const fn new(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }

    pub const fn as_bytes(&self) -> &[u8; HASH_LEN] {
        &self.0
    }

    pub const fn is_zero(&self) -> bool {
        let mut i = 0;
        while i < HASH_LEN {
            if self.0[i] != 0 {
                return false;
            }
            i += 1;
        }
        true
    }

    /// Lowercase `0x`-prefixed hex, 66 characters.
    pub fn to_hex(&self) -> String {
        to_hex(&self.0)
    }
}

impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Hash({})", self.to_hex())
    }
}

impl FromStr for Hash {
    type Err = ParseHex32Error;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Ok(Self(parse_hex_32(input)?))
    }
}

impl From<[u8; HASH_LEN]> for Hash {
    fn from(bytes: [u8; HASH_LEN]) -> Self {
        Self(bytes)
    }
}

/// A transaction submitted to Layers.
///
/// `payload` is opaque at this layer: it will later carry a serialised
/// Sui Move entry-function call. A `Transaction` here is unsigned and
/// must not be trusted from the network; the signed form, with the
/// object inputs the sender authorises, is [`SignedTransaction`], and
/// pool admission verifies it before a transaction reaches a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    pub sender: Address,
    /// Per-sender sequence number, starting at 0, for replay protection.
    pub sequence: u64,
    pub payload: Vec<u8>,
    /// Gas budget the sender is willing to spend executing this transaction.
    pub gas: u64,
}

impl Transaction {
    pub fn new(sender: Address, sequence: u64, payload: Vec<u8>, gas: u64) -> Self {
        Self {
            sender,
            sequence,
            payload,
            gas,
        }
    }
}

/// A block in the Layers chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub height: u64,
    pub parent_hash: Hash,
    pub txs: Vec<Transaction>,
    /// Unix timestamp in seconds, as proposed by `proposer`.
    pub timestamp: u64,
    pub proposer: Address,
}

impl Block {
    pub fn new(
        height: u64,
        parent_hash: Hash,
        txs: Vec<Transaction>,
        timestamp: u64,
        proposer: Address,
    ) -> Self {
        Self {
            height,
            parent_hash,
            txs,
            timestamp,
            proposer,
        }
    }

    /// Deterministic identifier for this block, used as the consensus
    /// preference and as the next block's `parent_hash`.
    ///
    /// WARNING: this is a non-cryptographic mixing function (SplitMix64
    /// style) chosen so Day 1 compiles with `std` only. It is not collision
    /// resistant against an attacker. Replace it with a real hash function
    /// before any public testnet.
    pub fn hash(&self) -> Hash {
        fn mix(state: &mut u64, value: u64) {
            *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = *state ^ value;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            *state = z ^ (z >> 31);
        }

        fn mix_bytes(state: &mut u64, bytes: &[u8]) {
            mix(state, bytes.len() as u64);
            for chunk in bytes.chunks(8) {
                let mut word = [0u8; 8];
                word[..chunk.len()].copy_from_slice(chunk);
                mix(state, u64::from_le_bytes(word));
            }
        }

        let mut lanes = [0u64; 4];
        for (i, lane) in lanes.iter_mut().enumerate() {
            let mut state = 0x6c61_7965_7273_0000u64 ^ (i as u64 + 1); // "layers"
            mix(&mut state, self.height);
            mix_bytes(&mut state, self.parent_hash.as_bytes());
            mix(&mut state, self.timestamp);
            mix_bytes(&mut state, self.proposer.as_bytes());
            mix(&mut state, self.txs.len() as u64);
            for tx in &self.txs {
                mix_bytes(&mut state, tx.sender.as_bytes());
                mix(&mut state, tx.sequence);
                mix(&mut state, tx.gas);
                mix_bytes(&mut state, &tx.payload);
            }
            *lane = state;
        }

        let mut out = [0u8; HASH_LEN];
        for (i, lane) in lanes.iter().enumerate() {
            out[i * 8..(i + 1) * 8].copy_from_slice(&lane.to_le_bytes());
        }
        Hash(out)
    }

    /// Check that this block can directly follow `parent`.
    ///
    /// Returns every problem found; an empty vector means the block is a
    /// valid successor on height, parent link and timestamp. This does not
    /// check the proposer, transactions or signatures.
    pub fn validate_next(&self, parent: &Block) -> Vec<String> {
        let mut problems = Vec::new();
        match parent.height.checked_add(1) {
            Some(expected_height) => {
                if self.height != expected_height {
                    problems.push(format!(
                        "height {} does not follow parent height {}",
                        self.height, parent.height
                    ));
                }
            }
            None => {
                problems.push(format!(
                    "parent height {} has no successor height",
                    parent.height
                ));
            }
        }
        if self.parent_hash != parent.hash() {
            problems.push("parent_hash does not match parent block hash".to_string());
        }
        if self.timestamp < parent.timestamp {
            problems.push(format!(
                "timestamp {} is before parent timestamp {}",
                self.timestamp, parent.timestamp
            ));
        }
        problems
    }
}

/// A validator in the Layers validator set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Validator {
    pub id: Address,
    /// Stake weight used for consensus sampling and quorum calculations.
    /// Unit is provisional on Day 1 and defined by the staking design.
    pub stake_weight: u64,
}

impl Validator {
    pub const fn new(id: Address, stake_weight: u64) -> Self {
        Self { id, stake_weight }
    }
}

/// Collect every problem with a proposed validator list.
///
/// Shared by [`ValidatorSet::new`] and [`GenesisConfig::validate`] so both
/// report the same problems in the same words.
fn validate_validators(validators: &[Validator]) -> Vec<String> {
    let mut problems = Vec::new();
    if validators.is_empty() {
        problems.push("validator set is empty".to_string());
    }
    for (i, validator) in validators.iter().enumerate() {
        if validator.id.is_zero() {
            problems.push(format!("validator {i} has the zero address"));
        }
        if validator.stake_weight == 0 {
            problems.push(format!("validator {i} has zero stake weight"));
        }
        if validators[..i]
            .iter()
            .any(|earlier| earlier.id == validator.id)
        {
            problems.push(format!("validator {i} duplicates an earlier validator id"));
        }
    }
    problems
}

/// A validated, non-empty set of validators, kept in the order supplied.
///
/// Construction rejects an empty set, the zero address, zero stake weight
/// and duplicate validator ids, so a `ValidatorSet` value is always usable
/// for proposer selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatorSet {
    validators: Vec<Validator>,
}

impl ValidatorSet {
    /// Build a validator set, collecting every problem found.
    pub fn new(validators: Vec<Validator>) -> Result<Self, Vec<String>> {
        let problems = validate_validators(&validators);
        if problems.is_empty() {
            Ok(Self { validators })
        } else {
            Err(problems)
        }
    }

    /// The validators, in the order they were supplied.
    pub fn validators(&self) -> &[Validator] {
        &self.validators
    }

    pub fn len(&self) -> usize {
        self.validators.len()
    }

    pub fn is_empty(&self) -> bool {
        self.validators.is_empty()
    }

    /// Sum of validator stake weights, saturating on overflow.
    pub fn total_stake_weight(&self) -> u64 {
        self.validators
            .iter()
            .fold(0u64, |acc, v| acc.saturating_add(v.stake_weight))
    }

    pub fn contains(&self, id: Address) -> bool {
        self.validators.iter().any(|v| v.id == id)
    }

    pub fn get(&self, id: Address) -> Option<Validator> {
        self.validators.iter().find(|v| v.id == id).copied()
    }

    /// The proposer for `height`, chosen by deterministic round-robin in
    /// stored order: height 0 is the first validator, height 1 the second,
    /// wrapping around at the end of the set.
    ///
    /// This is provisional proposer selection for single-node and dev use
    /// only. It is not stake-weighted sampling and it provides no finality;
    /// real consensus sampling replaces it later.
    pub fn proposer_for_height(&self, height: u64) -> Option<Validator> {
        if self.validators.is_empty() {
            return None;
        }
        let index = (height % self.validators.len() as u64) as usize;
        Some(self.validators[index])
    }
}

/// Genesis configuration for a Layers network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenesisConfig {
    pub network_name: String,
    pub native_coin_symbol: String,
    pub native_coin_decimals: u8,
    pub validators: Vec<Validator>,
    /// Unix timestamp in seconds of the genesis block.
    pub genesis_timestamp: u64,
}

impl GenesisConfig {
    /// Provisional testnet parameters: `layers-testnet-1`, native testnet
    /// gas coin `tLAY` with 8 decimals, no value.
    pub fn testnet(validators: Vec<Validator>, genesis_timestamp: u64) -> Self {
        Self {
            network_name: "layers-testnet-1".to_string(),
            native_coin_symbol: "tLAY".to_string(),
            native_coin_decimals: 8,
            validators,
            genesis_timestamp,
        }
    }

    /// Sum of validator stake weights, saturating on overflow.
    pub fn total_stake_weight(&self) -> u64 {
        self.validators
            .iter()
            .fold(0u64, |acc, v| acc.saturating_add(v.stake_weight))
    }

    /// Basic sanity checks. Returns every problem found, empty if valid.
    ///
    /// This prototype only supports the `layers-testnet-1` testnet with
    /// native testnet coin `tLAY` at 8 decimals, so any other network name,
    /// symbol or decimals value is rejected rather than silently accepted.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.network_name != "layers-testnet-1" {
            problems.push(format!(
                "network_name must be \"layers-testnet-1\", got {:?}",
                self.network_name
            ));
        }
        if self.native_coin_symbol != "tLAY" {
            problems.push(format!(
                "native_coin_symbol must be \"tLAY\", got {:?}",
                self.native_coin_symbol
            ));
        }
        if self.native_coin_decimals != 8 {
            problems.push(format!(
                "native_coin_decimals must be 8, got {}",
                self.native_coin_decimals
            ));
        }
        if self.genesis_timestamp == 0 {
            problems.push("genesis_timestamp is zero".to_string());
        }
        problems.extend(validate_validators(&self.validators));
        problems
    }

    /// The genesis validators as a validated [`ValidatorSet`].
    pub fn validator_set(&self) -> Result<ValidatorSet, Vec<String>> {
        ValidatorSet::new(self.validators.clone())
    }

    /// The genesis block for this configuration: height 0, zero parent
    /// hash, no transactions, timestamped at `genesis_timestamp` and
    /// proposed by the first validator.
    ///
    /// Validates the whole configuration first and returns every problem
    /// found instead of a block if anything is wrong.
    pub fn genesis_block(&self) -> Result<Block, Vec<String>> {
        let problems = self.validate();
        if !problems.is_empty() {
            return Err(problems);
        }
        // Validation guarantees a non-empty validator set.
        let proposer = self.validators[0].id;
        Ok(Block::new(
            0,
            Hash::ZERO,
            Vec::new(),
            self.genesis_timestamp,
            proposer,
        ))
    }
}

impl Default for GenesisConfig {
    fn default() -> Self {
        Self::testnet(Vec::new(), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(byte: u8) -> Address {
        Address::new([byte; 32])
    }

    #[test]
    fn address_hex_round_trip() {
        let address = addr(0xab);
        let text = address.to_hex();
        assert_eq!(text.len(), 66);
        assert!(text.starts_with("0xabab"));
        assert_eq!(text.parse::<Address>().unwrap(), address);
        assert_eq!(format!("{address}"), text);
    }

    #[test]
    fn address_parse_accepts_no_prefix_and_uppercase() {
        let bare = "AB".repeat(32);
        assert_eq!(bare.parse::<Address>().unwrap(), addr(0xab));
    }

    #[test]
    fn address_parse_rejects_bad_length_and_digits() {
        assert_eq!(
            "0x1234".parse::<Address>(),
            Err(ParseHex32Error::InvalidLength {
                expected: 64,
                actual: 4
            })
        );
        let bad = format!("0x{}zz", "11".repeat(31));
        assert!(matches!(
            bad.parse::<Address>(),
            Err(ParseHex32Error::InvalidHexDigit { .. })
        ));
    }

    #[test]
    fn hash_hex_round_trip_and_zero() {
        assert!(Hash::ZERO.is_zero());
        assert_eq!(Hash::ZERO.to_hex(), format!("0x{}", "00".repeat(32)));
        let hash = Hash::new([0x42; 32]);
        assert_eq!(hash.to_hex().parse::<Hash>().unwrap(), hash);
        assert!(!hash.is_zero());
    }

    #[test]
    fn block_hash_is_deterministic_and_sensitive_to_contents() {
        let tx = Transaction::new(addr(1), 0, b"transfer".to_vec(), 1_000);
        let block = Block::new(1, Hash::ZERO, vec![tx.clone()], 1_700_000_000, addr(2));
        assert_eq!(block.hash(), block.clone().hash());

        let mut other_height = block.clone();
        other_height.height = 2;
        assert_ne!(block.hash(), other_height.hash());

        let mut other_payload = block.clone();
        other_payload.txs[0].payload = b"different".to_vec();
        assert_ne!(block.hash(), other_payload.hash());

        let empty = Block::new(1, Hash::ZERO, Vec::new(), 1_700_000_000, addr(2));
        assert_ne!(block.hash(), empty.hash());
    }

    #[test]
    fn genesis_testnet_defaults() {
        let genesis = GenesisConfig::testnet(
            vec![Validator::new(addr(1), 100), Validator::new(addr(2), 50)],
            1_700_000_000,
        );
        assert_eq!(genesis.network_name, "layers-testnet-1");
        assert_eq!(genesis.native_coin_symbol, "tLAY");
        assert_eq!(genesis.native_coin_decimals, 8);
        assert_eq!(genesis.total_stake_weight(), 150);
        assert!(genesis.validate().is_empty());
    }

    #[test]
    fn genesis_validation_catches_problems() {
        let genesis = GenesisConfig::testnet(
            vec![
                Validator::new(Address::ZERO, 0),
                Validator::new(addr(1), 10),
                Validator::new(addr(1), 10),
            ],
            1_700_000_000,
        );
        let problems = genesis.validate();
        assert_eq!(problems.len(), 3, "{problems:?}");

        let empty = GenesisConfig::default();
        assert!(empty.validate().iter().any(|p| p.contains("empty")));
    }

    #[test]
    fn validator_set_accepts_valid_set_and_looks_up_members() {
        let set = ValidatorSet::new(vec![
            Validator::new(addr(1), 100),
            Validator::new(addr(2), u64::MAX),
        ])
        .unwrap();
        assert_eq!(set.len(), 2);
        assert!(!set.is_empty());
        assert_eq!(set.validators()[0].id, addr(1));
        assert_eq!(set.total_stake_weight(), u64::MAX, "saturating sum");
        assert!(set.contains(addr(2)));
        assert!(!set.contains(addr(3)));
        assert_eq!(set.get(addr(1)), Some(Validator::new(addr(1), 100)));
        assert_eq!(set.get(addr(3)), None);
    }

    #[test]
    fn validator_set_rejects_each_problem_and_collects_all() {
        assert_eq!(
            ValidatorSet::new(Vec::new()).unwrap_err().len(),
            1,
            "empty set"
        );
        assert_eq!(
            ValidatorSet::new(vec![Validator::new(Address::ZERO, 10)])
                .unwrap_err()
                .len(),
            1,
            "zero address"
        );
        assert_eq!(
            ValidatorSet::new(vec![Validator::new(addr(1), 0)])
                .unwrap_err()
                .len(),
            1,
            "zero stake weight"
        );
        assert_eq!(
            ValidatorSet::new(vec![
                Validator::new(addr(1), 10),
                Validator::new(addr(1), 20),
            ])
            .unwrap_err()
            .len(),
            1,
            "duplicate id"
        );

        let all = ValidatorSet::new(vec![
            Validator::new(Address::ZERO, 0),
            Validator::new(addr(1), 10),
            Validator::new(addr(1), 10),
        ])
        .unwrap_err();
        assert_eq!(all.len(), 3, "{all:?}");
    }

    #[test]
    fn proposer_rotates_round_robin_and_wraps() {
        let set = ValidatorSet::new(vec![
            Validator::new(addr(1), 10),
            Validator::new(addr(2), 10),
            Validator::new(addr(3), 10),
        ])
        .unwrap();
        let proposers: Vec<Address> = (0..7)
            .map(|height| set.proposer_for_height(height).unwrap().id)
            .collect();
        assert_eq!(
            proposers,
            vec![
                addr(1),
                addr(2),
                addr(3),
                addr(1),
                addr(2),
                addr(3),
                addr(1)
            ]
        );
        // Height 0 is the first validator, matching the genesis proposer.
        assert_eq!(set.proposer_for_height(0).unwrap().id, addr(1));
    }

    #[test]
    fn genesis_rejects_wrong_network_symbol_decimals_and_zero_timestamp() {
        let valid = || {
            GenesisConfig::testnet(vec![Validator::new(addr(1), 100)], 1_700_000_000)
        };
        assert!(valid().validate().is_empty());

        let mut wrong_network = valid();
        wrong_network.network_name = "layers-mainnet-1".to_string();
        assert_eq!(wrong_network.validate().len(), 1);

        let mut wrong_symbol = valid();
        wrong_symbol.native_coin_symbol = "LAY".to_string();
        assert_eq!(wrong_symbol.validate().len(), 1);

        let mut wrong_decimals = valid();
        wrong_decimals.native_coin_decimals = 18;
        assert_eq!(wrong_decimals.validate().len(), 1);

        let mut zero_timestamp = valid();
        zero_timestamp.genesis_timestamp = 0;
        assert_eq!(zero_timestamp.validate().len(), 1);
    }

    #[test]
    fn genesis_block_contents_and_validator_set() {
        let genesis = GenesisConfig::testnet(
            vec![Validator::new(addr(1), 100), Validator::new(addr(2), 50)],
            1_700_000_000,
        );
        let set = genesis.validator_set().unwrap();
        assert_eq!(set.len(), 2);
        assert_eq!(set.total_stake_weight(), genesis.total_stake_weight());

        let block = genesis.genesis_block().unwrap();
        assert_eq!(block.height, 0);
        assert_eq!(block.parent_hash, Hash::ZERO);
        assert!(block.txs.is_empty());
        assert_eq!(block.timestamp, 1_700_000_000);
        assert_eq!(block.proposer, addr(1));
        assert_eq!(
            block.proposer,
            set.proposer_for_height(0).unwrap().id,
            "genesis proposer matches round-robin height 0"
        );
    }

    #[test]
    fn genesis_block_rejects_invalid_genesis() {
        let no_validators = GenesisConfig::testnet(Vec::new(), 1_700_000_000);
        assert!(no_validators.genesis_block().is_err());
        assert!(no_validators.validator_set().is_err());

        let mut wrong_network = GenesisConfig::testnet(
            vec![Validator::new(addr(1), 100)],
            1_700_000_000,
        );
        wrong_network.network_name = "somewhere-else".to_string();
        let problems = wrong_network.genesis_block().unwrap_err();
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn validate_next_accepts_good_successor() {
        let parent = Block::new(0, Hash::ZERO, Vec::new(), 1_700_000_000, addr(1));
        let next = Block::new(1, parent.hash(), Vec::new(), 1_700_000_000, addr(2));
        assert!(next.validate_next(&parent).is_empty());
        let later = Block::new(1, parent.hash(), Vec::new(), 1_700_000_100, addr(2));
        assert!(later.validate_next(&parent).is_empty());
    }

    #[test]
    fn validate_next_rejects_bad_height_parent_and_backwards_timestamp() {
        let parent = Block::new(5, Hash::ZERO, Vec::new(), 1_700_000_000, addr(1));

        let same_height =
            Block::new(5, parent.hash(), Vec::new(), 1_700_000_000, addr(2));
        assert_eq!(same_height.validate_next(&parent).len(), 1);

        let skipped_height =
            Block::new(7, parent.hash(), Vec::new(), 1_700_000_000, addr(2));
        assert_eq!(skipped_height.validate_next(&parent).len(), 1);

        let wrong_parent =
            Block::new(6, Hash::ZERO, Vec::new(), 1_700_000_000, addr(2));
        assert_eq!(wrong_parent.validate_next(&parent).len(), 1);

        let backwards =
            Block::new(6, parent.hash(), Vec::new(), 1_699_999_999, addr(2));
        assert_eq!(backwards.validate_next(&parent).len(), 1);

        // Every problem is collected, and a max-height parent does not
        // overflow when looking for its successor.
        let max_parent =
            Block::new(u64::MAX, Hash::ZERO, Vec::new(), 1_700_000_000, addr(1));
        let after_max =
            Block::new(0, Hash::ZERO, Vec::new(), 1_699_999_999, addr(2));
        assert_eq!(after_max.validate_next(&max_parent).len(), 3);
    }
}
