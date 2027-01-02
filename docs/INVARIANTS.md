# Layers invariants

Written Day 4 (1 January 2027), applying the Day 3 Tests/Security/Docs
research improvement before the transaction pool hardens these surfaces.
Testnet prototype only (`layers-testnet-1`, `tLAY` no value, not audited).
Each invariant names where it is enforced today and where it must be
enforced once the VM is embedded (Day 9). An invariant with no test is a
wish; the test column is the point.

| # | Invariant | Enforced today | Test / proof |
|---|---|---|---|
| 1 | Replay is impossible: a signed transaction executes at most once | Day 5 pool: stale-sequence rejection, duplicate/equivocation rejection, owned-object reservation; execution-side sequence increment lands with VM Day 9 | Pool negative tests: duplicate identical, equivocation, stale sequence, owned-object double-spend conflict; cross-network replay prevented by domain + network name in signed bytes |
| 2 | Only the authenticated sender can act as sender | Day 5: ed25519 `verify_strict`, sender = public key (provisional); Sui Move `TxContext` sender checks in `agent_account` | Rust tests: wrong key, tampered fields, weak key, sender/key mismatch; Move tests: every owner-only entry point aborts for non-owner, old agent cannot spend after rotation |
| 3 | An abort leaves state unchanged | Move VM semantics (Sui harness today); Layers state adapter must preserve it Day 9 | Move abort tests assert balances after failure paths where harness allows; Day 9 adapter test |
| 4 | tLAY supply equals sum of all coin objects and vault balances | `coin::create_currency` + TreasuryCap-only mint/burn in `tlay` | Move test: mint/burn/total_supply via TreasuryCap |
| 5 | Only the TreasuryCap holder mints or burns; only the AdminCap holder adds validators | Capability types in `tlay` / `validator_set` | Structural (no cap, no call); custody is multisig/cold at genesis, documented in `move/README.md` |
| 6 | Agent spends never exceed per-transaction or daily limits, never to a non-allowlisted recipient, never while paused | `agent_account` shared vault, clock-based window | 12 Move tests incl. limit, allowlist, pause, daily reset |
| 7 | Owner can always pause and withdraw, including while paused | `agent_account` owner functions | Move test: owner withdraw while paused |
| 8 | Identity records are subject-only, revocable, and never raw personal data | Owned `IdentityRegistry`, commitment >= 32 bytes, no events (privacy) | 6 Move tests: grant/replace/revoke/revoke_all, expiry, short commitment abort |
| 9 | Validator set has no zero address, zero power, duplicates, or total-power overflow | `validator_set` checks | 6 Move tests incl. overflow and empty-set proposer abort |
| 10 | Execution is never reported enabled before the VM is embedded and tested | `VmConfig::validate()` in `crates/layers-node/src/vm.rs` | Node unit tests: execution without embedding rejected |
| 11 | Object inputs in one call are unique; shared objects are sequenced | Rust `ExecutionRequest` duplicate rejection, `requires_sequencing()`; SDK duplicate rejection | Rust + SDK unit tests |
| 12 | No secrets, validator keys or mnemonics in the repo, ever | `.gitignore`, review, genesis template placeholders only | Daily grep before push |

## Fuzzing plan (from Day 3 research)

Fuzz the byte-parsing surfaces first, not the whole node:

1. Transaction decoding and canonical signing bytes (Day 5, once the
   encoding exists): decode/encode round-trip, no panics on arbitrary bytes.
2. Signature and sequence/object-version admission checks (Day 5).
3. Execution request argument parsing and object-input validation.
4. Native function inputs, once natives exist (Day 9).

Tool: cargo-fuzz/libFuzzer (nightly). Harnesses must assert invariants
(round-trip, no value creation), not only absence of crashes. Corpus and
crash artifacts are kept as regression inputs. Move side: evaluate Sui
Prover specs for vault solvency and supply conservation at Day 10/11
hardening; a proof covers only the specs written.

## Licence gate

The Sui switch was made for Apache-2.0 certainty. Before the pinned
`move-vm-runtime` revision lands (Day 9), record the exact revision and a
transitive licence inventory of the committed `Cargo.lock`; a
`cargo deny` licence allow-list in CI is the Day 5 candidate from Day 4
research. Exclude Sui `LICENSE-docs` and tree-sitter pockets from any
vendored code.
