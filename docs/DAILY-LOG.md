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
