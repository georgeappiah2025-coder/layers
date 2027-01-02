//! Snowman-style consensus for Layers.
//!
//! Layers is a Layer 1 like Avalanche, built in Rust with Sui Move
//! contracts.
//! This crate implements the core of the Avalanche family approach for a
//! linear chain (Snowman, built on Snowball): a validator repeatedly polls
//! a small random sample of other validators, adopts the preference a quorum
//! agrees on, and finalises after enough consecutive successful polls.
//!
//! Testnet prototype only. This is the preference/finality state machine,
//! not networking, sampling or validator authentication. The caller supplies
//! each sample, which keeps this crate deterministic, `std`-only and free of
//! a randomness dependency. Real sampling must be stake-weighted, uniform
//! and unpredictable to an attacker; that is later roadmap work and must not
//! be improvised here.

use layers_types::Hash;

/// Consensus parameters, following Avalanche naming.
///
/// - `k`: sample size, how many validators are polled each round.
/// - `alpha`: quorum, how many of the sample must agree for the poll to
///   count as successful. Must be a strict majority of `k`.
/// - `beta`: decision threshold, how many consecutive successful polls for
///   the same preference finalise it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnowmanParams {
    pub k: usize,
    pub alpha: usize,
    pub beta: u32,
}

impl SnowmanParams {
    pub fn new(k: usize, alpha: usize, beta: u32) -> Result<Self, InvalidParams> {
        let params = Self { k, alpha, beta };
        params.validate()?;
        Ok(params)
    }

    /// Parameters for the first local network: 5 validators, quorum 4,
    /// finalise after 5 consecutive successful polls. Provisional and for
    /// local testing only; a public testnet needs parameters chosen for its
    /// real validator count and adversarial assumptions.
    pub const fn local_testnet() -> Self {
        Self {
            k: 5,
            alpha: 4,
            beta: 5,
        }
    }

    pub fn validate(&self) -> Result<(), InvalidParams> {
        if self.k == 0 {
            return Err(InvalidParams::ZeroSampleSize);
        }
        if self.alpha == 0 || self.alpha > self.k {
            return Err(InvalidParams::QuorumOutOfRange {
                k: self.k,
                alpha: self.alpha,
            });
        }
        if self.alpha * 2 <= self.k {
            return Err(InvalidParams::QuorumNotMajority {
                k: self.k,
                alpha: self.alpha,
            });
        }
        if self.beta == 0 {
            return Err(InvalidParams::ZeroDecisionThreshold);
        }
        Ok(())
    }
}

impl Default for SnowmanParams {
    fn default() -> Self {
        Self::local_testnet()
    }
}

/// Why a [`SnowmanParams`] value was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InvalidParams {
    ZeroSampleSize,
    QuorumOutOfRange { k: usize, alpha: usize },
    QuorumNotMajority { k: usize, alpha: usize },
    ZeroDecisionThreshold,
}

impl std::fmt::Display for InvalidParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroSampleSize => write!(f, "sample size k must be at least 1"),
            Self::QuorumOutOfRange { k, alpha } => {
                write!(f, "quorum alpha ({alpha}) must be between 1 and k ({k})")
            }
            Self::QuorumNotMajority { k, alpha } => {
                write!(f, "quorum alpha ({alpha}) must be a strict majority of k ({k})")
            }
            Self::ZeroDecisionThreshold => {
                write!(f, "decision threshold beta must be at least 1")
            }
        }
    }
}

impl std::error::Error for InvalidParams {}

/// Preference and finality state for one block height.
///
/// Create one per height with an initial preference (usually the first
/// valid block seen for that height), then feed it poll samples with
/// [`Snowman::record_poll`] until it finalises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snowman {
    params: SnowmanParams,
    preference: Hash,
    /// Consecutive successful polls supporting `preference`.
    confidence: u32,
    finalized: bool,
    polls: u64,
}

impl Snowman {
    pub fn new(params: SnowmanParams, initial_preference: Hash) -> Result<Self, InvalidParams> {
        params.validate()?;
        Ok(Self {
            params,
            preference: initial_preference,
            confidence: 0,
            finalized: false,
            polls: 0,
        })
    }

    pub fn params(&self) -> SnowmanParams {
        self.params
    }

    pub fn preference(&self) -> Hash {
        self.preference
    }

    pub fn confidence(&self) -> u32 {
        self.confidence
    }

    pub fn is_finalized(&self) -> bool {
        self.finalized
    }

    /// Total polls recorded, including unsuccessful ones.
    pub fn polls(&self) -> u64 {
        self.polls
    }

    /// Record one poll: the preferences reported by a sampled set of
    /// validators. Returns `true` once the preference is finalised.
    ///
    /// Rules (Snowball):
    /// - If at least `alpha` sampled validators prefer the same block as
    ///   this validator, confidence increases by one.
    /// - If at least `alpha` prefer a different block, this validator
    ///   switches its preference to that block and confidence resets to 1
    ///   (that poll is the first successful poll for the new preference).
    /// - If no block reaches `alpha`, confidence resets to 0 and the
    ///   preference is unchanged.
    /// - Confidence reaching `beta` finalises the preference. A finalised
    ///   preference never changes.
    ///
    /// The sample should contain `k` votes. A shorter sample is still
    /// processed against the same `alpha` quorum, so it can only succeed if
    /// it genuinely reaches quorum; an empty sample counts as an
    /// unsuccessful poll. Votes beyond the first `k` are ignored, so a
    /// caller cannot inflate a quorum by oversampling.
    pub fn record_poll(&mut self, sample: &[Hash]) -> bool {
        if self.finalized {
            return true;
        }
        self.polls += 1;

        let sample = &sample[..sample.len().min(self.params.k)];

        // Find the most-voted preference in the sample. Samples are tiny
        // (k validators), so a simple scan is fine and deterministic:
        // ties keep the earliest-seen preference, and a tie cannot reach a
        // strict-majority quorum for two blocks at once anyway.
        let mut best: Option<(Hash, usize)> = None;
        for vote in sample {
            let count = sample.iter().filter(|v| *v == vote).count();
            if best.map_or(true, |(_, best_count)| count > best_count) {
                best = Some((*vote, count));
            }
        }

        match best {
            Some((winner, count)) if count >= self.params.alpha => {
                if winner == self.preference {
                    self.confidence += 1;
                } else {
                    self.preference = winner;
                    self.confidence = 1;
                }
            }
            _ => {
                self.confidence = 0;
            }
        }

        if self.confidence >= self.params.beta {
            self.finalized = true;
        }
        self.finalized
    }

    /// Convenience wrapper when the caller only knows whether each sampled
    /// validator agrees with this validator's current preference.
    /// `true` counts as a vote for the current preference; `false` votes
    /// are treated as votes for no known block, so they can break a quorum
    /// but cannot cause a preference switch. Use [`Snowman::record_poll`]
    /// when the actual competing preferences are known.
    pub fn record_poll_votes(&mut self, votes: &[bool]) -> bool {
        // Map dissent to a sentinel that cannot be a real preference here:
        // if the current preference is the zero hash, use a different one.
        let dissent = if self.preference == Hash::ZERO {
            Hash::new([0xff; 32])
        } else {
            Hash::ZERO
        };
        let sample: Vec<Hash> = votes
            .iter()
            .map(|agree| if *agree { self.preference } else { dissent })
            .collect();
        // A dissent quorum must not switch preference to the sentinel.
        let before = self.preference;
        let finalized = self.record_poll(&sample);
        if self.preference == dissent && before != dissent {
            self.preference = before;
            self.confidence = 0;
        }
        finalized && self.preference == before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(byte: u8) -> Hash {
        Hash::new([byte; 32])
    }

    fn snowman(beta: u32) -> Snowman {
        Snowman::new(SnowmanParams::new(5, 4, beta).unwrap(), hash(1)).unwrap()
    }

    #[test]
    fn params_validation() {
        assert!(SnowmanParams::new(5, 4, 5).is_ok());
        assert_eq!(
            SnowmanParams::new(0, 0, 1),
            Err(InvalidParams::ZeroSampleSize)
        );
        assert_eq!(
            SnowmanParams::new(5, 6, 1),
            Err(InvalidParams::QuorumOutOfRange { k: 5, alpha: 6 })
        );
        // alpha must be a strict majority: 2 of 5 and 2 of 4 both fail.
        assert_eq!(
            SnowmanParams::new(5, 2, 1),
            Err(InvalidParams::QuorumNotMajority { k: 5, alpha: 2 })
        );
        assert_eq!(
            SnowmanParams::new(4, 2, 1),
            Err(InvalidParams::QuorumNotMajority { k: 4, alpha: 2 })
        );
        assert_eq!(
            SnowmanParams::new(5, 4, 0),
            Err(InvalidParams::ZeroDecisionThreshold)
        );
        assert_eq!(SnowmanParams::local_testnet().k, 5);
    }

    #[test]
    fn finalises_after_beta_successful_polls() {
        let mut consensus = snowman(3);
        let sample = [hash(1), hash(1), hash(1), hash(1), hash(2)];
        assert!(!consensus.record_poll(&sample));
        assert_eq!(consensus.confidence(), 1);
        assert!(!consensus.record_poll(&sample));
        assert_eq!(consensus.confidence(), 2);
        assert!(consensus.record_poll(&sample));
        assert!(consensus.is_finalized());
        assert_eq!(consensus.preference(), hash(1));
        assert_eq!(consensus.polls(), 3);
    }

    #[test]
    fn unsuccessful_poll_resets_confidence() {
        let mut consensus = snowman(3);
        let good = [hash(1); 5];
        let split = [hash(1), hash(1), hash(2), hash(2), hash(3)];
        assert!(!consensus.record_poll(&good));
        assert!(!consensus.record_poll(&good));
        assert_eq!(consensus.confidence(), 2);
        assert!(!consensus.record_poll(&split));
        assert_eq!(consensus.confidence(), 0);
        assert_eq!(consensus.preference(), hash(1));
        // Empty sample is also an unsuccessful poll.
        assert!(!consensus.record_poll(&good));
        assert!(!consensus.record_poll(&[]));
        assert_eq!(consensus.confidence(), 0);
    }

    #[test]
    fn quorum_for_other_block_switches_preference() {
        let mut consensus = snowman(2);
        let for_other = [hash(2), hash(2), hash(2), hash(2), hash(1)];
        assert!(!consensus.record_poll(&for_other));
        assert_eq!(consensus.preference(), hash(2));
        assert_eq!(consensus.confidence(), 1);
        assert!(consensus.record_poll(&for_other));
        assert!(consensus.is_finalized());
        assert_eq!(consensus.preference(), hash(2));
    }

    #[test]
    fn finalised_preference_never_changes() {
        let mut consensus = snowman(1);
        assert!(consensus.record_poll(&[hash(1); 5]));
        // Even a unanimous sample for another block cannot move it.
        assert!(consensus.record_poll(&[hash(2); 5]));
        assert_eq!(consensus.preference(), hash(1));
        assert!(consensus.is_finalized());
    }

    #[test]
    fn oversized_sample_cannot_inflate_quorum() {
        let mut consensus = snowman(1);
        // First k votes are split 2-3, below alpha=4. The extra votes for
        // hash(1) beyond k must be ignored.
        let sample = [
            hash(1),
            hash(1),
            hash(2),
            hash(2),
            hash(2),
            hash(1),
            hash(1),
            hash(1),
            hash(1),
        ];
        assert!(!consensus.record_poll(&sample));
        assert_eq!(consensus.confidence(), 0);
    }

    #[test]
    fn bool_votes_wrapper() {
        let mut consensus = snowman(2);
        assert!(!consensus.record_poll_votes(&[true, true, true, true, false]));
        assert_eq!(consensus.confidence(), 1);
        // Dissent quorum breaks confidence but does not switch preference.
        assert!(!consensus.record_poll_votes(&[false, false, false, false, true]));
        assert_eq!(consensus.preference(), hash(1));
        assert_eq!(consensus.confidence(), 0);
        assert!(!consensus.record_poll_votes(&[true; 5]));
        assert!(consensus.record_poll_votes(&[true; 5]));
        assert!(consensus.is_finalized());
    }
}
