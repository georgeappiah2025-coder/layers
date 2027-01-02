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

## Day 4 — 1 Jan 2027 (Sui Move switch day)

Yesterday's improvements: Move agent-account tests **applied** (12 tests),
SDK BigInt abort codes **applied**, invariant list **applied**
(`docs/INVARIANTS.md`); Rust domain-separated signing + `verify_strict` and
Node admission counters **deferred to Day 5** (switch displaced the old
Day 4 transaction-pool plan; both are Day 5 scope now).

### Rust Core — Snowman, Move VM embedding, Rust consensus

1. **Snowman validity precedes voting.** Consensus never includes a
   transaction determined invalid; pool admission is a validity gate, not
   storage, and consensus orders already-admissible transactions.
   https://build.avax.network/docs/primary-network/avalanche-consensus
2. **Sui execution needs an adapter around the VM.** Sui's runtime resolves
   object references from its object pool, binds arguments, verifies/links
   packages and runs initializers before invoking the VM; `move-vm-runtime`
   is a workspace path crate, not a stable standalone embedding API. Pin and
   inventory the exact revision; keep object resolution, gas, natives and
   state Layers-owned.
   https://docs.sui.io/doc/sui.pdf
   https://github.com/MystenLabs/sui/blob/main/crates/sui-move/Cargo.toml
3. **Separate dissemination from ordering.** Bullshark/Narwhal (Rust, Tokio,
   RocksDB, ed25519-dalek) split DAG mempool dissemination from deterministic
   ordering. Even with Snowman, separating pool/admission, dissemination and
   ordering makes each layer testable and observable.
   https://sonnino.com/slides/alberto-sonnino/bullshark-v3.pdf

**Improvement for Day 5:** admission as an ordered pipeline — canonical
domain-separated signing bytes (network id + tx type), `verify_strict`, then
sender-sequence and (object_id, object_version) conflict checks with
reservation indexes, a counter per rejection reason, duplicate/equivocation
tests.

### Move — Sui security patterns, object model, formal verification

1. **Capability abilities control transferability.** `key`-only caps transfer
   only via the defining module; `key + store` permits public transfer.
   TreasuryCap/UpgradeCap are security-critical: multisig or dedicated
   custody, validate object relationships in privileged functions, emit
   events for admin/mint/burn. Possessing a cap is not enough; verify it
   governs the specific object being modified.
   https://docs.sui.io/develop/security/best-practices
2. **Shared objects need explicit authorization and consensus ordering.**
   Anyone can reference a shared object; code must enforce sender/cap checks.
   Address-owned objects take the lower-contention path, shared objects are
   sequenced — the shared vault is a contention boundary, owned identity is
   the right default, immutable coin metadata avoids versioning.
   https://docs.sui.io/develop/objects/object-ownership
3. **Sui Prover proves specs across all inputs** (balance preservation,
   non-drainable pools), unlike scenario tests. Highest-value early specs:
   vault solvency, withdrawal authorization, supply conservation; evaluate
   tooling before CI reliance.
   https://www.sui.io/blog/asymptotic-move-prover-formal-verification

**Improvement for Day 10/11 hardening:** bind each AdminCap to its governed
object ID, reject mismatched caps in privileged functions, test that a cap
for one object cannot administer another.

### Node/DevOps — validator operations, networking, observability

1. **Validator health needs blind-spot alerts.** Poll/query failure rate is
   the primary consensus signal, but disk exhaustion, bad blocks and balance
   depletion need separate alerts.
   https://docs.avax.network/docs/nodes/maintain/recommended-metrics
2. **Bounded standard metrics.** Prometheus `/metrics` on a non-public
   interface, prefixed names, base units, `_total` counters, height gauge,
   version/identity metrics, `/health` with sync/startup state.
   https://handbook.chorus.one/node-software/monitoring.html
3. **Resource thresholds before consensus degrades.** Avalanche warns at 80%
   disk, 70% sustained CPU, 80% memory, 80% bandwidth; disk exhaustion is
   the most common validator issue.
   https://build.avax.network/docs/nodes/system-requirements

**Improvement for Days 5-7:** one `NodeMetrics` registry on Day 5
(tx-pool pending gauge; admitted/rejected/expired counters with bounded
rejection-reason labels), reused for storage and networking, exposed via
node status/health. (libp2p-specific search was rate-limited; no unverified
source cited.)

### SDK/Explorer — wallet SDKs, explorers, developer experience

1. **Standard-based wallet discovery.** Sui dApp Kit splits framework-agnostic
   core from React bindings; Wallet Standard wallets auto-detect, with a
   development burner wallet. Layers SDK should expose a small signer/wallet
   interface now so building stays wallet-agnostic and testable.
   https://docs.sui.io/onchain-finance/asset-custody/wallets/self-custody
2. **Explorers are object- and PTB-first.** Sui explorers show each
   transaction's input/output objects and give every object a page; address
   pages separate coins from other owned objects. Object lineage is how
   developers debug coin selection, versioning and aborts.
   https://www.mystenlabs.com/blog/new-era-for-sui-explorers
3. **GraphQL-backed custom-RPC explorer tooling** (devxplorer) covers
   transactions, effects, objects, events, packages and types against local
   RPC. Define the explorer data contract around effects/events/object
   changes early so one UI serves local node and testnet.
   https://docs.sui.io/getting-started/tooling

**Improvement for tomorrow:** SDK `dryRun`/effects preview type returning
selected coin objects, object inputs with versions, expected
created/mutated/deleted objects and decoded BigInt abort code.

### Tests/Security/Docs — audits, fuzzing, licence inventories, launch

1. **cargo-fuzz/libFuzzer** is the recommended Rust fuzzer (nightly,
   `fuzz/fuzz_targets/`, arbitrary bytes). Fuzzing finds crashes unless
   harnesses assert invariants (decode/encode round-trip, no value
   creation); keep corpus/crashes as regression inputs.
   https://rust-fuzz.github.io/book/print.html
2. **Licence inventory via cargo-deny:** `cargo deny check licenses`
   enforces an SPDX allow-list over every crate; also bans, advisories and
   sources in CI. Directly protects the Apache-2.0 switch from a
   non-permissive transitive dependency surfacing at fundraising.
   https://docs.rs/cargo-deny/0.13.9/cargo_deny/
3. **Sui Prover for audit readiness** is listed in Sui tooling and open
   source; proofs cover only written specs, so supply conservation and
   capability-only mint/burn must be specified before any assurance claim.
   https://docs.sui.io/getting-started/tooling
   https://www.sui.io/blog/asymptotic-move-prover-formal-verification

**Improvement for Day 5:** add `deny.toml` allowing only
MIT/Apache-2.0/BSD/ISC/Unicode, run `cargo deny check licenses advisories
sources`, commit the licence inventory before the pinned VM dependencies land.

**Best finding of the day:** capability possession is not authorization
scope — a `key + store` AdminCap can be transferred and presented anywhere,
so privileged functions must verify the cap governs the specific object.
That is a Day 10/11 hardening item we would otherwise have shipped without.

## Day 5 — 2 Jan 2027 (transaction pool and signatures)

Yesterday's improvements: Rust admission pipeline **applied**, Node
metrics registry **applied**, SDK dryRun **applied**, deny.toml
**applied** (cargo-deny not installed yet, gate unenforced); Move
cap-to-object binding remains Day 10/11.

### Rust Core — storage, VM embedding, consensus

1. **Separate versioned objects, transactions/effects and checkpoints**
   in the permanent store; historical object versions prune
   independently of execution data. Learned: separate tables, not one
   whole-chain blob. https://docs.sui.io/operators/data-management/managing-data
2. **redb: pure-Rust ACID embedded store**, copy-on-write B+trees,
   MVCC, atomic multi-table commits, no native C++ dependency.
   https://github.com/cberner/redb
3. **Jellyfish Merkle Tree version-prefixed keys** support historical
   state and reduce LSM I/O. Learned: no full JMT Day 6, but record a
   state version per height now.
   https://developers.diem.com/papers/jellyfish-merkle-tree/2021-01-14.pdf

**Improvement for Day 6:** `Storage` trait with redb backend
(meta/blocks/transactions/objects/latest_objects), one atomic write
transaction per block commit, restart + stale-version tests.

### Move — security patterns, object model, formal verification

1. **Cap-bound authorization for shared objects:** anyone can reference
   one, so privileged functions require a cap bound to the target
   object ID, with revocation/rotation and events.
   https://docs.sui.io/develop/security/best-practices
2. **Dynamic-field collections** (`Table`/`Bag`, `ObjectTable` for
   explorer-visible objects) avoid unbounded vectors in one object and
   block deletion while non-empty.
   https://docs.sui.io/develop/objects/dynamic-fields
3. **Sui Prover** (Boogie + Z3) verifies written specs; complements
   scenario tests, proves only what is specified.
   https://github.com/asymptotic-code/sui-prover

**Improvement:** registry storage via `Table`/`ObjectTable` with
duplicate/missing/non-empty-destruction tests — coordinator note: Day 6
is Rust storage, so this applies at Day 10/11 hardening, not Day 6.

### Node/DevOps — validator operations, networking, observability

1. **Separate retention** for objects vs transactions/checkpoints by
   node role; pruning is logical first, disk reclaimed by compaction
   later. https://docs.sui.io/operators/data-management/managing-data
2. **Snapshots trade disk for bootstrap speed** (Avalanche: snapshot
   every 4,096 blocks, ~500 GB active state to 750 GB–1 TB with
   snapshots vs 13 TB+ archival). Interval/retention must be explicit
   and bounded. https://build.avax.network/docs/nodes/node-storage/chain-state-management
3. **Disk exhaustion is its own health signal:** AvalancheGo unhealthy
   below 10% free disk, fatal below 3%, while consensus looks fine.
   https://docs.avax.network/docs/nodes/maintain/recommended-metrics

**Improvement for Day 6:** separate namespaces for latest state,
blocks/transactions and snapshots; explicit retention config; disk-free
health beside admission counters; restart-recovery and
pruning-never-removes-latest tests.

### SDK/Explorer — wallet SDKs, explorers, developer experience

1. **Sui intent signing:** 3-byte intent (scope/version/app) prepended
   to BCS transaction data, hashed before signing. Learned: bind
   scope, version and network identity — Day 5 domain + network name
   does this; golden vectors lock the preimage.
   https://docs.sui.io/develop/transactions/transaction-auth/intent-signing
2. **Submission is not commitment:** build → simulate → sign → submit
   → wait, then check success/vm_status. SDK must distinguish
   accepted, committed-success, committed-failure, timeout.
   https://aptos.dev/build/sdks/ts-sdk/building-transactions
3. **Structured Move errors:** abort code, constant name, module,
   function, message, line — typed errors, not parsed strings.
   https://docs.sui.io/references/sui-api/sui-graphql/beta/reference/types/objects/execution-error

**Improvement for Day 6:** persist structured transaction outcomes
(digest, status kind, gas used, changed objects, decoded error fields)
so Day 12 RPC / Day 13 SDK read typed effects.

### Tests/Security/Docs — audits, fuzzing, licence inventories, launch

1. **Fuzz tx decoding raw + structure-aware:** raw bytes prove no
   panic/unbounded allocation; structured `Arbitrary` reaches valid
   fields for round-trip invariants. Seed corpus with Day 5 txs.
   https://rust-fuzz.github.io/book/cargo-fuzz/structure-aware-fuzzing.html
2. **Atomic block/state/head updates:** redb ACID commits; never
   acknowledge a block before its commit succeeds, or a crash leaves
   head pointing at missing state. https://github.com/cberner/redb
3. **Licence/advisory inventory before adding the storage dependency:**
   cargo-deny checks licences, advisories, bans, sources; Day 5
   deny.toml is policy until the tool runs.
   https://microsoft.github.io/RustTraining/engineering-book/ch06-dependency-management-and-supply-chain-s.html

**Improvement for Day 6:** crash/corruption suite — atomic commit,
reopen and verify head/block/state agree; interrupted commit rolls
back; flipped/truncated bytes fail closed at startup.

**Best finding of the day:** submission is not commitment, and
admission is not execution — the same honesty line runs through the
pool, the SDK lifecycle and storage acknowledgement. Each layer must
say exactly which state a transaction has reached.
