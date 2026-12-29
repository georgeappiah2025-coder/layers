# Layers

A Layer 1 like Avalanche, built in Rust with Move smart contracts.

**Status:** Day 1. Testnet prototype only. No mainnet, no token sale, no real funds, not audited.

## Design

Layers takes the Avalanche idea and rebuilds it in Rust and Move:
- **Own validator set, own rules.** A sovereign Layer 1, not a rollup and not a contract on another chain.
- **Snowman-style consensus.** Validators repeatedly sample each other until a block preference snowballs into finality, the Avalanche family approach, implemented in Rust in `crates/layers-consensus`.
- **Move execution.** Smart contracts are Move modules in `move/`, chosen for resource safety: assets cannot be copied or dropped by accident.
- **Rust node.** Networking, storage, consensus and RPC in a Rust workspace in `crates/`.
- **Sub-second finality target** on testnet, measured honestly once the local network runs.

## Provisional testnet parameters
- Network: `layers-testnet-1`
- Native testnet gas coin: `tLAY`, 8 decimals, testnet only, no value
- Validators: 5 local first
- Move dialect: Aptos-style Move as the reference while the Move VM integration is spiked

## Layout
- `crates/layers-types` core types: blocks, transactions, validators (Rust Core agent)
- `crates/layers-consensus` Snowman-style sampling and finality (Rust Core agent)
- `crates/layers-node` node binary and CLI (Node agent)
- `move/` Move framework modules: coin, account, agent account, identity (Move agent)
- `sdk/` TypeScript SDK (SDK/Explorer agent)
- `explorer/` explorer and faucet design (SDK/Explorer agent)
- `node/` validator operations (Node agent)
- `docs/` roadmap, architecture, daily log

## Daily rule
One tested increment pushed to GitHub every day for 30 days. No filler commits. If tests fail, nothing is pushed and the blocker is reported.
