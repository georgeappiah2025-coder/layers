//! Single-node, in-memory block production for Layers Day 2.
//!
//! Testnet prototype only: network `layers-testnet-1`, native testnet coin
//! `tLAY` (8 decimals, no value). No mainnet, no real funds, no token sale,
//! and no claim of audit.
//!
//! Scope limits, deliberately:
//! - In-memory only. Nothing is persisted; persistence is Day 5 work.
//! - No networking and no consensus finality. Peer networking is Day 6 work
//!   and networked Snowman-style finality is Day 8 work; the proposer here
//!   is picked by simple round-robin over the validator set.
//! - No Move execution. Move VM integration is Day 9 work.
//! - Transactions are carried unexecuted and unsigned until Day 4 adds
//!   signatures, so a block here proves ordering and linkage only, never
//!   that its transactions are authentic or were applied.

use layers_types::{Address, Block, GenesisConfig, Transaction, Validator, ValidatorSet};

/// An in-memory chain produced by a single node process.
///
/// Holds the genesis configuration it was seeded from, the validator set
/// derived from that genesis, and every block from genesis (height 0) to
/// the current tip. Dropping the value drops the chain; nothing is written
/// to disk.
#[derive(Debug, Clone)]
pub struct SingleNodeChain {
    genesis: GenesisConfig,
    validator_set: ValidatorSet,
    blocks: Vec<Block>,
}

impl SingleNodeChain {
    /// Create a chain from `genesis`, seeded with its genesis block.
    ///
    /// Returns every problem found if the genesis configuration is invalid,
    /// its validator set cannot be built, or its genesis block cannot be
    /// constructed; in that case no chain is created.
    pub fn new(genesis: GenesisConfig) -> Result<Self, Vec<String>> {
        let problems = genesis.validate();
        if !problems.is_empty() {
            return Err(problems);
        }
        let validator_set = genesis.validator_set()?;
        let genesis_block = genesis.genesis_block()?;
        Ok(Self {
            genesis,
            validator_set,
            blocks: vec![genesis_block],
        })
    }

    /// Create a development chain with five clearly-dev validators.
    ///
    /// The validator addresses are the obvious placeholders
    /// `Address::new([i; 32])` for `i` in 1..=5, each with stake weight 20.
    /// These are not real keys, control nothing, and must never be used for
    /// a network anyone else joins; real validators generate keys offline.
    /// `timestamp` is the genesis block's unix timestamp in seconds.
    pub fn dev(timestamp: u64) -> Result<Self, Vec<String>> {
        let validators = (1..=5u8)
            .map(|i| Validator::new(Address::new([i; 32]), 20))
            .collect();
        Self::new(GenesisConfig::testnet(validators, timestamp))
    }

    /// The genesis configuration this chain was seeded from.
    pub fn genesis(&self) -> &GenesisConfig {
        &self.genesis
    }

    /// The validator set derived from genesis.
    pub fn validator_set(&self) -> &ValidatorSet {
        &self.validator_set
    }

    /// Every block from genesis (height 0) to the tip, in height order.
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// The most recent block. Always exists: the genesis block seeds the
    /// chain at construction.
    pub fn tip(&self) -> &Block {
        self.blocks
            .last()
            .expect("chain is always seeded with a genesis block")
    }

    /// Height of the tip; 0 for a chain holding only its genesis block.
    pub fn height(&self) -> u64 {
        self.tip().height
    }

    /// Produce the next block carrying `txs` and append it to the chain.
    ///
    /// The proposer is chosen round-robin by height from the validator set
    /// (height 0 is the first validator, so the first produced block at
    /// height 1 is proposed by the second), the parent is the current tip,
    /// and the candidate block must pass `Block::validate_next` against the
    /// tip before it is appended. `timestamp` is unix seconds and must not
    /// be earlier than the tip's timestamp.
    ///
    /// On any problem the block is rejected, the chain is left unchanged,
    /// and every problem found is returned. Transactions are carried
    /// unexecuted and unsigned (see the module docs).
    pub fn produce_block(
        &mut self,
        txs: Vec<Transaction>,
        timestamp: u64,
    ) -> Result<Block, Vec<String>> {
        let next_height = self.height() + 1;
        let mut problems = Vec::new();
        if timestamp < self.tip().timestamp {
            problems.push(format!(
                "timestamp {timestamp} is earlier than tip timestamp {}",
                self.tip().timestamp
            ));
        }
        let proposer = match self.validator_set.proposer_for_height(next_height) {
            Some(validator) => validator.id,
            None => {
                problems.push(format!(
                    "no proposer available for height {next_height}: validator set is empty"
                ));
                return Err(problems);
            }
        };

        let block = Block {
            height: next_height,
            parent_hash: self.tip().hash(),
            txs,
            timestamp,
            proposer,
        };
        problems.extend(block.validate_next(self.tip()));
        if !problems.is_empty() {
            return Err(problems);
        }

        self.blocks.push(block.clone());
        Ok(block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENESIS_TS: u64 = 1_700_000_000;

    #[test]
    fn dev_chain_is_seeded_with_genesis_at_height_zero() {
        let chain = SingleNodeChain::dev(GENESIS_TS).expect("dev genesis is valid");
        assert_eq!(chain.height(), 0);
        assert_eq!(chain.blocks().len(), 1);
        assert_eq!(chain.tip().height, 0);
        assert_eq!(chain.tip().timestamp, GENESIS_TS);
        assert_eq!(chain.validator_set().len(), 5);
        assert_eq!(chain.validator_set().total_stake_weight(), 100);
        // Height 0 round-robin proposer is the first dev validator.
        assert_eq!(chain.tip().proposer, Address::new([1; 32]));
    }

    #[test]
    fn produces_three_blocks_with_parent_linkage_and_proposer_rotation() {
        let mut chain = SingleNodeChain::dev(GENESIS_TS).expect("dev genesis is valid");
        let mut produced = Vec::new();
        for i in 1..=3u64 {
            let block = chain
                .produce_block(Vec::new(), GENESIS_TS + i)
                .expect("empty block at increasing timestamp is valid");
            produced.push(block);
        }

        assert_eq!(chain.height(), 3);
        assert_eq!(chain.blocks().len(), 4);
        for (index, block) in produced.iter().enumerate() {
            let height = index as u64 + 1;
            assert_eq!(block.height, height);
            // Parent linkage: each block points at the previous block's hash.
            assert_eq!(block.parent_hash, chain.blocks()[index].hash());
            assert_eq!(&chain.blocks()[index + 1], block);
            // Round-robin by height, height 0 = first validator, so
            // heights 1..=3 are proposed by dev validators 2, 3 and 4.
            let expected = Address::new([(height as u8) + 1; 32]);
            assert_eq!(block.proposer, expected);
            assert!(chain.validator_set().contains(block.proposer));
        }
        // Rotation actually rotates: all three proposers differ.
        assert_ne!(produced[0].proposer, produced[1].proposer);
        assert_ne!(produced[1].proposer, produced[2].proposer);
    }

    #[test]
    fn backwards_timestamp_is_rejected_and_chain_unchanged() {
        let mut chain = SingleNodeChain::dev(GENESIS_TS).expect("dev genesis is valid");
        chain
            .produce_block(Vec::new(), GENESIS_TS + 10)
            .expect("first block is valid");
        let height_before = chain.height();
        let tip_hash_before = chain.tip().hash();
        let len_before = chain.blocks().len();

        let problems = chain
            .produce_block(Vec::new(), GENESIS_TS + 9)
            .expect_err("timestamp earlier than the tip must be rejected");
        assert!(!problems.is_empty(), "{problems:?}");
        assert_eq!(chain.height(), height_before);
        assert_eq!(chain.tip().hash(), tip_hash_before);
        assert_eq!(chain.blocks().len(), len_before);
    }

    #[test]
    fn invalid_genesis_is_rejected() {
        // Empty validator set.
        let empty = GenesisConfig::testnet(Vec::new(), GENESIS_TS);
        let problems = SingleNodeChain::new(empty).expect_err("empty validator set is invalid");
        assert!(!problems.is_empty(), "{problems:?}");

        // Duplicate validator addresses.
        let duplicate = GenesisConfig::testnet(
            vec![
                Validator::new(Address::new([7; 32]), 20),
                Validator::new(Address::new([7; 32]), 20),
            ],
            GENESIS_TS,
        );
        let problems =
            SingleNodeChain::new(duplicate).expect_err("duplicate validators are invalid");
        assert!(!problems.is_empty(), "{problems:?}");
    }
}
