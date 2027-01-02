# Layers — 30-Day Roadmap

Start: 29 Dec 2026 (Day 1). End: 28 Jan 2027 (Day 30). Rust node, Sui Move contracts (switched Day 4, Apache-2.0 stack), Avalanche-style L1. One tested GitHub push per day.

## Agent lanes
1. **Rust Core** — `crates/layers-types`, `crates/layers-consensus`: types, Snowman-style sampling, finality.
2. **Move** — `move/`: tlay, agent account, validator set, identity modules (Sui Move) and test_scenario tests.
3. **Node / DevOps** — `crates/layers-node`, `node/`: node binary, local network, validator operations.
4. **SDK / Explorer** — `sdk/`, `explorer/`: TypeScript SDK, faucet, explorer.
5. **Tests / Security / Docs** — reviews every lane before push, threat model, daily log.

## Week 1 — Rust chain skeleton
- Day 1: Workspace, core types, consensus sampling, Move coin/account modules, node CLI, SDK
- Day 2: Genesis config, validator set, block production in one node
- Day 3: Move VM integration spike: aptos-move crates vs sui-move, decision recorded
- Day 4: Sui Move switch day — rewrite coin/agent_account/validator_set/identity in Sui Move, delete account, object inputs in Rust + SDK, README/roadmap to Apache-2.0 stack (done 1 Jan 2027)
- Day 5: Transaction pool, ed25519 signatures (domain-separated canonical encoding, verify_strict), sequence + object-version conflict checks, admission counters, invariant negative tests
- Day 6: Storage layer, object store design, persistence across restarts
- Day 7: Networking design, peer discovery, block gossip (libp2p evaluation), local single-node smoke test, threat model v1

## Week 2 — Validators and Move execution
- Day 8: 5-validator local network, Snowman sampling between real processes
- Day 9: Move VM executes coin transfer in the Rust node (pinned move-vm-runtime revision + licence inventory recorded; proof gate for any public testnet claim)
- Day 10: Agent account hardening (cap-to-object binding, limits edge cases), Sui Prover spec evaluation
- Day 11: Identity registry hardening (owned registry, consent, revocation, off-chain verification flow)
- Day 12: RPC: submit transaction, query account, query block
- Day 13: SDK against local RPC, faucet
- Day 14: End-to-end demo: wallet to Move transfer to explorer

## Week 3 — Public testnet
- Day 15: Testnet deployment checklist, keys plan, no keys in repo
- Day 16: Validators online on public testnet (needs Kwame approval and servers)
- Day 17: Public RPC and explorer
- Day 18: Staking and validator rewards design in Move
- Day 19: Bridge design to other chains (design only until audited)
- Day 20: Load test, finality and throughput measured and published honestly
- Day 21: Security pass: consensus edge cases, Move module review, key management

## Week 4 — Hardening
- Day 22: Validator upgrades, backups, incident runbook tested
- Day 23: Monitoring and alerts
- Day 24: Developer docs, Move examples
- Day 25: SDK v0.1 release
- Day 26: External review checklist, audit scope
- Day 27: Bug bash, failure modes: validator down, partition, restart
- Day 28: Release v0.1.0-testnet tag
- Day 29: Demo script and recording checklist
- Day 30: Final report, next 30 days, mainnet decision gate (no mainnet without audit, real validator set, legal review and Kwame approval)

## Hard rules
- Testnet only. No mainnet, no real funds, no token sale.
- No private keys, mnemonics or secrets in the repo, ever.
- No claim of audit, and no throughput or finality numbers that were not measured.
- Daily push only if that day's tests pass.
