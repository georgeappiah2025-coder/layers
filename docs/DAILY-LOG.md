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
