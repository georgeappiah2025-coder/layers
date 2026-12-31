# Research Log

After the daily code ships, each lane researches its area and records three
sourced findings, what it learned, and one improvement to apply the next day.
The next run applies or explicitly rejects each improvement.

## Day 3 — 31 Dec 2026 (Move VM spike)

### Rust Core — Snowman, Move VM, Rust consensus

1. **Mempool admission and execution are separate gates.** Aptos mempool
   checks signature, balance covering max gas, and sequence number greater
   than or equal to the account's; a transaction commits only when its
   sequence equals the account's, and execution increments it, rejecting
   replay. Learned: admit future-sequence transactions, release only the
   exact next sequence.
   https://aptos.dev/network/blockchain/blockchain-deep-dive
2. **Use `verify_strict` for ed25519.** Plain `verify` accepts weak
   small-order public keys and malleable encodings; validators must agree
   exactly on which signatures are valid, so lenient edge cases are a
   divergence risk. https://docs.rs/ed25519-dalek/3.0.0/ed25519_dalek/struct.VerifyingKey.html
3. **Snowman splits alpha.** AvalancheGo separates `alphaPreference` from
   `alphaConfidence` (defaults k=20, alpha=15, beta=20); our single-alpha
   local preset (k=5, alpha=4, beta=5) is a simplification to revisit before
   scaling the validator set. Abort (u64 code, state reverted) and
   out-of-gas are distinct Move outcomes, modelled today as failure with
   and without a code. https://docs.avax.network/docs/nodes/architecture/consensus

**Improvement for Day 4:** sign a canonical domain-separated encoding
(network name prefix, then sender, sequence, entry id, args, max gas in
fixed order and width) and verify with `verify_strict` at pool admission.

### Move — security patterns, Aptos/Sui modules, formal verification

1. **Abilities are permissions.** `copy` on a token enables replication;
   `drop` on an obligation lets it be discarded. Our `Coin` and
   `MintCapability` already follow this; the type system does not check who
   may call a public function, so signer and capability checks remain ours.
   https://aptos.dev/build/smart-contracts/move-security-guidelines
2. **Sui removed global storage.** State is objects with `id: UID` passed as
   arguments and authorised by ownership; Aptos Move keeps resources under
   addresses via `move_to`/`borrow_global` with signer auth. Choosing
   sui-move means rewriting every module's storage and auth model.
   https://docs.sui.io/develop/objects
3. **Move Prover proves only the specs written.** Specification language
   (`ensures`, `aborts_if`, invariants) is verified for all inputs, unlike
   unit tests, but a missing `aborts_if` is a gap in the proof.
   https://aptos-labs.github.io/move-book/spec-lang.html

**Improvement for Day 4:** write the missing `agent_account` unit tests
(per-transaction and daily limits, allowlist, pause, non-agent execute,
owner withdrawal while paused) using signer injection; it is the
highest-risk module and the only one with zero coverage.

### Node/DevOps — validator operations, networking, observability

1. **Poll success rate is the primary consensus-health alert, with blind
   spots.** Avalanche docs name query failure rate as the most sensitive
   indicator (healthy near 100%, warning below 95%, paging below 90%), but
   it misses disk-full, bad-block rejection and validator balance
   exhaustion; each needs its own alert.
   https://docs.avax.network/docs/nodes/maintain/recommended-metrics
2. **Watch a small named metric set.** Aptos operators watch consensus
   proposals, last committed round, timeouts, state-sync version,
   connection counts and mempool index size via a local Prometheus
   endpoint, ignoring most metrics.
   https://aptos.dev/network/nodes/measure/important-metrics
3. **Gossipsub gives no peer discovery.** rust-libp2p gossipsub is only the
   pubsub mesh; discovery must be composed separately (Kademlia, Identify),
   so a Day 6 design picking gossipsub must budget for discovery too.
   https://libp2p.github.io/rust-libp2p/libp2p/gossipsub/index.html

**Improvement for Day 4:** admission counters in the transaction pool from
day one (accepted, rejected by reason, pool size) in the same JSON style as
the `vm` command; pool growth is the earliest congestion and flood signal.

### SDK/Explorer — wallet SDKs, explorers, developer experience

1. **Build, simulate, sign, submit, wait.** Aptos splits the lifecycle and
   previews gas and effects by simulation; argument bytes are BCS-encoded
   per ABI with no type info, so our JSON args pass-through is a placeholder
   and the explorer will need module ABIs.
   https://aptos.dev/build/sdks/ts-sdk/building-transactions
2. **Derive gas from a dry run.** Sui's SDK estimates the gas budget by
   simulation by default and returns effects, balance changes and events;
   callers should not have to guess `maxGasUnits`.
   https://docs.sui.io/develop/transactions/ptbs/building-ptb
3. **Abort codes are u64, not small integers.** Aptos packs category and
   reason into low bytes and uses codes far beyond JavaScript safe
   integers; explorers surface the aborting module and a human-readable
   status. Today's safe-integer `abortCode` would reject real codes.
   https://aptos.dev/build/smart-contracts/error-codes

**Improvement for Day 4:** carry `abortCode` on the wire as a decimal-string
u64 parsed to BigInt, with a test above 2^53, before signing locks the
transaction and result format.

### Tests/Security/Docs — audits, fuzzing, L1 launch

1. **Audits are scope-and-commit bound.** Sui Foundation reports cover only
   the commits they name; later framework changes are outside the audit.
   Day 26 scope must pin commit and exact crates and modules.
   https://docs.sui.io/develop/security/best-practices
2. **Fuzz the byte-parsing surfaces first.** cargo-fuzz targets should be
   transaction decoding, signature and sequence checks and native inputs,
   not whole-node fuzzing. https://rust-fuzz.github.io/book/print.html
3. **An L1 is sovereign, and launch shape matters.** Avalanche frames an L1
   as owning its VM, fees, state, networking and security, with 5+
   validators across regions for production; invariant lists separate a
   demo from a launch. https://www.openzeppelin.com/readiness-guide

**Improvement for Day 4:** write the invariant list before code hardens
(replay impossible, signer only for the authenticated sender, abort leaves
state unchanged, supply equals sum of balances) as negative tests plus a
cargo-fuzz target plan for transaction decoding.

**Best finding of the day:** aptos-core is not Apache-2.0 today. Its
Innovation-Enabling Source Code License restricts using the code to launch
another blockchain outside personal non-commercial environments, converting
to Apache-2.0 four years after each piece was uploaded. The technical
decision is Aptos Move; the legal gate (commercial licence, an
Apache-2.0-converted revision, or switching to Apache-2.0 Sui) must be
cleared before any public testnet or fundraising claim. See
`docs/MOVE-VM-SPIKE.md`.
