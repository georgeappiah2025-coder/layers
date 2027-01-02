# Daily Log

## Day 1 — 29 Dec 2026
Layers started: Layer 1 like Avalanche, Rust node, Move contracts, testnet prototype.

- Rust Core: `layers-types` (address, hash, transaction, block, validator, genesis) and `layers-consensus` (Snowman-style repeated subsampling, quorum, confidence, finality). 14 Rust tests pass.
- Move: `coin`, `account`, `agent_account` and `identity` modules. Uncompiled until the Day 3 Move VM spike, no Move compiler installed yet.
- Node/DevOps: `layers-node` CLI with `init`, `status` and `run --dev` stub, genesis template with 5 placeholder validators, local network plan, validator runbook, healthcheck. 3 Rust tests pass.
- SDK/Explorer: TypeScript SDK for `layers-testnet-1` and tLAY, 12/12 tests pass, explorer and faucet design.

Verified: `cargo test --workspace` passes, SDK tests pass, no legacy naming in the repo.
GitHub: private repo georgeappiah2025-coder/layers created by Kwame, Day 1 pushed by Muse.
Tomorrow (Day 2): genesis and validator set hardening, single-node block production.

README rewritten as the product and funding record: problem, solution, architecture, what is built today with test proof, 30-day proof points, business model hypotheses, comparison, security rules. No traction or performance claims added.

## Day 2 — 30 Dec 2026
Genesis config, validator set and single-node block production.

- Rust Core: `ValidatorSet` with validation (empty, zero address, zero weight, duplicates), saturating total stake weight, membership lookup and provisional round-robin proposer rotation; genesis validation now enforces `layers-testnet-1`, `tLAY`, 8 decimals and a non-zero timestamp; `genesis_block()` and `Block::validate_next()` (height, parent hash, timestamp). 15 types tests + 7 consensus tests pass.
- Move: `validator_set` genesis registry module mirroring the Rust set (framework-only initialize/add, duplicate and zero-power rejection, total voting power, round-robin proposer). Still uncompiled, no Move compiler installed; first compile is the Day 3 spike.
- Node/DevOps: `SingleNodeChain` in `layers-node` seeds from the genesis block and produces linked blocks in memory with rotating proposers, rejecting backwards timestamps without appending; `run --dev --blocks N` (default 3, max 1000) prints heights, hashes and proposers. In-memory only: no persistence, networking, consensus finality or Move execution yet. 7 node tests pass, smoke run verified.
- SDK/Explorer: `validators()` and `block(height)` client methods with full response validation, against mocked RPC (no public RPC yet). 17/17 SDK tests pass.
- Tests/Security/Docs: full workspace run verified (29 Rust tests, 17 SDK tests), no legacy naming, no secret fields; README moved to Day 2.

Tomorrow (Day 3): Move VM integration spike, aptos-move crates vs sui-move, decision recorded, first Move compile.

## Day 3 — 31 Dec 2026
Move VM integration spike: decision recorded, first Move compile.

- Rust Core: execution boundary in `layers-types` — `EntryFunctionId` with Move identifier validation and Display/parse round-trip, `ExecutionRequest` with provisional arg and gas bounds, `ExecutionOutcome` enforcing gas and abort-code invariants. 22 types tests + 7 consensus tests pass.
- Move: Aptos CLI 9.7.0 installed from the official release zip with SHA-256 verified against the published digest; no account or keys created. All 5 modules compile (`--fail-on-warning`) and 9 unit tests pass after pinning MoveStdlib to the `aptos-cli-v9.7.0` tag, inlining reference-returning helpers in `agent_account`, and rewriting tests to Move 2 signer injection. `agent_account` still has zero tests. Plain `aptos move compile` on a fresh machine does the full aptos-core git fetch for the stdlib, which is slow; that is recorded in `move/README.md`.
- Node/DevOps: `layers-node vm` reports VM status honestly (aptos-move backend, pinned git dependency, not embedded, execution disabled, Day 9 milestone) with validation that execution cannot be enabled before embedding; `node/VM-INTEGRATION.md` plans the Day 9 pin. 12 node tests pass.
- SDK/Explorer: entry-function identifier validation/formatting and provisional unsigned `moveCall` against mocked RPC with strict response validation. 24/24 SDK tests pass.
- Tests/Security/Docs: `docs/MOVE-VM-SPIKE.md` decision record. Neither Aptos nor Sui publishes Move VM crates to crates.io, so embedding is a pinned git dependency either way; Aptos wins on dialect fit and tooling, Sui would force an object-model rewrite. Critical finding: aptos-core is not Apache-2.0 today — its Innovation-Enabling Source Code License restricts launching another blockchain from the code, converting to Apache-2.0 four years after upload. Legal gate before any public testnet or fundraising claim: commercial licence, Apache-2.0-converted revision, or switch to Sui (Apache-2.0). Research by all five lanes in `docs/RESEARCH-LOG.md`, each with one improvement for Day 4.

Verified: `cargo test --workspace` 41 Rust tests pass, SDK 24 pass, `aptos move test` 9 pass, no legacy naming, no secrets.
Tomorrow (Day 4): transaction pool, ed25519 signatures with domain-separated canonical encoding and strict verification, sequence numbers, pool admission counters; plus agent_account tests and SDK abort-code u64 fix from research.

Sui switch investigation (Kwame directed, 31 Dec evening): licence clean Apache-2.0, module rewrite 3-4.5 days gross (~2 net), Sui coin+vault prototype compiles with 3/3 tests. Recommendation: switch before Day 4. Full record in docs/SUI-SWITCH-INVESTIGATION.md, prototype in spikes/sui-move/. Awaiting Kwame's decision; no switch executed yet.

Decision (Kwame, 31 Dec evening): switch to Sui Move now. Daily schedule updated: Day 4 is switch day, no new Aptos-dialect code, identity owned-registry default, VM embedding via pinned move-vm-runtime.

## Day 4 — 1 Jan 2027
Sui Move switch day. The framework is rewritten in Sui Move; no Aptos-dialect
code remains outside historical records (Day 3 spike, investigation, this log).

- Move: `tlay` (one-time witness, TreasuryCap, 8 decimals, mint/burn events),
  `agent_account` shared vault (per-tx + daily limits, allowlist, owner pause
  and withdraw anytime, set_limits/set_agent/disallow, clock-based window),
  `validator_set` shared set with AdminCap (zero/duplicate/overflow checks,
  round-robin proposer), `identity` owned registry (VecMap records, subject-only,
  expiry in ms, no events for privacy, verification off-chain). `account` and
  `coin` modules deleted. 25 test_scenario tests pass with sui 1.86.1,
  build clean with `--warnings-are-errors`. Caveat: committed `move/Move.toml`
  uses a locally extracted Sui framework because the implicit framework git
  clone hangs through this VM's proxy; fresh clones must remove that dependency
  line on a normal network or vendor the framework (see `move/README.md`,
  `node/scripts/vendor-sui-framework.sh`).
- Rust Core: execution boundary carries Sui object inputs — `ObjectId`,
  `ObjectRef` (version + digest), shared-object inputs with
  `requires_sequencing()`, duplicate object ids rejected, max 32 inputs.
  29 types + 7 consensus tests pass.
- Node/DevOps: `vm` status now reports sui-move (move-vm-runtime), object
  model, Apache-2.0 with pinned-revision inventory pending Day 9, execution
  still disabled; genesis template lists genesis objects (TreasuryCap,
  AdminCap, shared ValidatorSet, Clock; identity owned, not genesis-shared);
  framework vendoring script tested against the local tarball with checksum
  verification. 13 node tests pass.
- SDK/Explorer: object inputs on `moveCall` (owned/shared, validated,
  duplicates rejected), abort codes as decimal-string u64 returned as BigInt
  (breaking change, tested above 2^53), coin-object selection and balance
  summing for fragmented wallets; explorer design is object-centric.
  32 SDK tests pass.
- Tests/Security/Docs: `docs/INVARIANTS.md` written (12 invariants with
  enforcement and test columns, fuzz plan, licence gate); README and roadmap
  moved to Day 4 / Sui Move / Apache-2.0. Yesterday's research improvements:
  Move agent-account tests applied (12 tests), SDK BigInt abort codes applied,
  invariant list applied; Rust domain-separated signing + `verify_strict` and
  Node admission counters explicitly deferred to Day 5, which is now the
  transaction-pool day (switch displaced the old Day 4 plan; roadmap shifted,
  Day 9 VM proof unchanged).

Verified: `cargo test --workspace` 49 Rust tests pass, SDK 32 pass,
`sui move test` 25 pass, no legacy venture naming, no secrets. Still not
built: VM embedding (Day 9), transaction pool, persistence, networking,
consensus finality between processes. Compilation in the Sui harness is not
execution inside Layers.
Tomorrow (Day 5): transaction pool, ed25519 signatures with domain-separated
canonical encoding and `verify_strict`, sequence + object-version conflict
checks, admission counters, invariant negative tests.

## Day 5 — 2 Jan 2027
Transaction pool and ed25519 signatures. Admission is not execution:
signed transactions are verified and pooled, nothing executes them
until the Day 9 VM proof.

- Rust Core: `SignedTransaction` in `layers-types` — domain-separated
  canonical signing bytes v1 (domain, length-prefixed network name,
  sender, sequence, gas, length-prefixed payload, tagged owned/shared
  object inputs), `verify_strict` via ed25519-dalek 3.0.0 pinned exact
  (BSD-3-Clause, first third-party dependency), provisional
  sender = public-key rule, weak-key and duplicate-object rejection.
  Production code only verifies; signing exists only in tests/SDK.
  40 types + 7 consensus tests pass, including a known-answer vector
  asserted byte-identical in Rust and the SDK.
- Node/DevOps: `TxPool` in `layers-node` — bounded capacity (10,000
  provisional), admission pipeline pool-full → signature → stale
  sequence (replay) → duplicate-identical vs equivocation →
  owned-object reservation conflict; shared inputs admitted and flagged
  `requires_sequencing`; `NodeMetrics` counters with bounded
  rejection-reason labels and JSON snapshot; `mark_committed` advances
  expected sequence, releases reservations, drops stale. In-memory
  only. 23 node tests pass.
- Move: sender-auth negative coverage completed — 6 new tests prove
  non-owner withdraw/set_agent/set_limits/allow/disallow abort and the
  old agent cannot spend after rotation. Every owner-only entry point
  now has a non-owner abort test. 31/31 Move tests pass, build clean
  with `--warnings-are-errors`.
- SDK/Explorer: `buildSigningBytes` byte-identical to Rust (shared
  known-answer vector), `signTransaction`/`signWithSigner` via
  node:crypto ed25519 with sender/key mismatch rejection, dry-run
  effects preview validator (selected coins, object inputs with
  versions, created/mutated/deleted, BigInt abort code) against mocked
  RPC. 42 SDK tests pass. Note: static `node:crypto` import makes the
  SDK Node-only until a browser shim is designed.
- Tests/Security/Docs: `deny.toml` licence allow-list (MIT/Apache-2.0/
  BSD/ISC/Unicode/Zlib; MPL-2.0 deliberately excluded; Day 9 git dep
  needs one narrow exception, not pre-allowed), `docs/LICENCE-INVENTORY.md`,
  `docs/TX-POOL.md`. cargo-deny is not installed on this VM, so the
  gate is policy, not yet enforced — install and run before Day 9 deps
  land. Licence inconsistency fixed: `layers-node` now inherits
  workspace MIT and a `LICENSE` file exists. Yesterday's research
  improvements applied: Rust signing pipeline, Node metrics registry,
  SDK dryRun, deny.toml; Move cap-to-object binding remains Day 10/11.

Verified: `cargo test --workspace` 70 Rust tests pass, SDK 42 pass,
`sui move test` 31 pass, no legacy venture naming, no secrets. Still
not built: persistence (Day 6), networking (Day 7), VM embedding
(Day 9), balance/gas-payment checks at admission, time-based pool
expiry. Equivocation evidence is rejected and counted but not retained
yet; retention decision recorded in `docs/TX-POOL.md` for Day 6
persistence.
Tomorrow (Day 6): storage layer, object store design, persistence
across restarts.
