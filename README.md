# Layers

### A Layer 1 for agent-native finance. Rust node. Sui Move contracts. Avalanche-style finality.

Layers is a sovereign Layer 1 blockchain being built in the open over 30 days, with one tested increment pushed to GitHub every day. It combines three ideas that have not been combined in one chain:

1. **Avalanche-style consensus** — validators repeatedly sample each other until a block preference snowballs into finality, targeting sub-second confirmation without a single leader bottleneck.
2. **A Rust node** — memory-safe, high-performance networking, storage, consensus and RPC, with no garbage collector pauses in the hot path.
3. **Sui Move smart contracts** — assets are resources that cannot be copied, double-spent or silently dropped by a contract bug. The language enforces what EVM developers have to remember.

On top of that base, Layers ships two framework modules most chains leave to applications: **agent accounts** with on-chain spending rules, and **consent-based financial identity**. The first users are builders of payments and AI-agent products in Africa, where mobile money proved the demand and the next step is programmable, cross-border, agent-ready money.

> **Status: Day 5 of 30 — transaction pool and ed25519 signatures.** Testnet prototype. No mainnet, no token sale, no real funds, not audited. Everything below separates what is built and tested today from what is on the roadmap, because this repository is the product record we will raise funding on.

## The problem

Money is becoming programmable and agents are starting to spend it, but the chains underneath were not designed for either:

- **Agent wallets are all-or-nothing.** Giving an AI agent a private key gives it the whole balance. There is no native way to say "spend at most this much, per transaction and per day, only to these recipients, and stop when I say stop."
- **Asset bugs are language bugs.** In account-model contract languages, a coin is just a number in a mapping. Copying, duplicating or losing it is a coding mistake away, and billions have been lost exactly there.
- **Finality and fees fight the product.** Payment products need confirmation in about a second and fees they can quote in advance. Congestion auctions and slow finality make both impossible.
- **Identity does not travel.** A business can transact every day for years and still be invisible to the next lender, partner or platform, because its history lives in silos it does not control.

## The solution

| Layer | What Layers does | Why it matters |
|---|---|---|
| Consensus | Snowman-style repeated subsampling in Rust (`crates/layers-consensus`) | Fast finality, scales with validator count, no leader to stall or censor |
| Execution | Sui Move modules (`move/`), object model | Resource safety: coins cannot be copied or dropped, enforced by the language |
| Node | Rust workspace (`crates/`) | Performance and memory safety for validators running on modest hardware |
| Agent accounts | Move module with per-transaction and daily limits, recipient allowlists, owner pause | AI agents can spend safely inside rules the owner sets on-chain |
| Identity | Consent-based hashed identity records, revocable by the subject | Financial history the owner controls and can carry between products |
| Fees | Predictable fee design with a native testnet coin, `tLAY` | Products can quote a price before the user commits |

Layers is a sovereign Layer 1 with its own validator set and its own rules. It is not a rollup, not a contract on another chain, and not a fork of Avalanche's Primary Network. The consensus family is Avalanche's; the implementation, execution layer and framework are ours.

## Why now

- AI agents are moving from answering questions to taking actions, including payments. The account model for that world does not exist yet on a major chain.
- Move has proven itself in production on Sui, but no Move chain combines it with Avalanche-style sampling consensus and an agent-account framework. Layers builds on Sui Move because its VM, execution and framework code are Apache-2.0 today, with no competing-chain prohibition (decision record: [`docs/SUI-SWITCH-INVESTIGATION.md`](docs/SUI-SWITCH-INVESTIGATION.md)).
- African payment volume is already digital through mobile money. The missing piece is a programmable settlement layer builders can actually build on, with fees and finality that fit the market.
- Rust has become the default language for new chain infrastructure, so validator and contributor talent compounds instead of fighting the stack.

## Architecture

```mermaid
flowchart TD
    A[Wallet / SDK] -->|signed transaction| B[RPC]
    B --> C[Transaction pool]
    C --> D[Snowman-style consensus<br/>repeated validator sampling]
    D --> E[Move VM execution]
    E --> F[Framework modules<br/>tlay · agent account · validator set · identity]
    E --> G[State storage]
    D --> H[Validator set<br/>own rules, own staking design]
```

- `crates/layers-types` — core types: addresses, hashes, transactions, blocks, validators, genesis.
- `crates/layers-consensus` — the Snowman preference and finality state machine: sample size `k`, quorum `alpha`, decision threshold `beta`.
- `crates/layers-node` — node binary and CLI: genesis initialisation, status, dev boot.
- `move/` — framework modules in Sui Move: `tlay` (TreasuryCap coin), `agent_account` (shared vault), `validator_set` (shared set + AdminCap), `identity` (owned registry, off-chain verification).
- `sdk/` — TypeScript SDK for wallets and applications.
- `explorer/`, `node/`, `chain/`, `docs/` — explorer and faucet design, validator operations, genesis template, roadmap and daily log.

## What is built today

Day 5, 2 January 2027, verified by running the tests, not by assertion:

| Component | State | Proof |
|---|---|---|
| Rust core types, genesis, validator set, execution boundary and transaction signing | Built | 40 unit tests pass, including genesis validation, proposer rotation, block-link checks, Sui object inputs, and ed25519 `verify_strict` over domain-separated canonical signing bytes (sender = public key, provisional; known-answer vector shared with the SDK) |
| Snowman-style consensus state machine | Built | 7 unit tests pass, including finalisation, preference switching and confidence reset |
| Rust node CLI, single-node block production and transaction pool | Built | `init`, `status`, `run --dev --blocks N` linked blocks in memory, `vm` reports Sui Move VM status honestly (not embedded, execution disabled); transaction pool with signature/sequence/duplicate/equivocation/owned-object-conflict admission checks and per-reason rejection counters (`docs/TX-POOL.md`); 23 unit tests pass. In-memory only, no persistence, networking or finality yet |
| Sui Move framework modules | Compiled and tested | All 4 modules build with sui 1.86.1 (`--warnings-are-errors`), 31 test_scenario tests pass including 18 agent-vault tests (every owner-only entry point has a non-owner abort test); account module deleted in the switch. VM not embedded in the node until Day 9; builds on this VM use a locally extracted framework (see `move/README.md`) |
| TypeScript SDK | Built | 42 tests pass, including object inputs, BigInt abort codes, coin-object selection, canonical signing bytes byte-identical to Rust, ed25519 sign/verify, and dry-run effects preview validation against mocked RPC (no public RPC yet) |
| Validator operations | Documented | Local network plan, runbook, health check |

Not built yet, and not claimed: networking between validators, Move VM integration, persistent storage, public RPC, public testnet, staking, bridge. The pool admits signed transactions but nothing executes them until the Day 9 VM proof; admission is not execution. Each has a dated milestone below.

## The 30-day build

One tested increment pushed every day from 29 December 2026 to 28 January 2027. Full plan in [`docs/ROADMAP-30-DAYS.md`](docs/ROADMAP-30-DAYS.md), daily record in [`docs/DAILY-LOG.md`](docs/DAILY-LOG.md).

- **Week 1 — Rust chain skeleton.** Genesis, validator set, single-node block production, Move VM spike, Sui Move switch (Day 4), transaction pool with signatures, storage, networking design.
- **Week 2 — Validators and Move execution.** Five-validator local network running Snowman sampling between real processes, Move coin transfers executing, agent account and identity modules tested, RPC, SDK and faucet against the local chain.
- **Week 3 — Public testnet.** Validators online, public RPC and explorer, staking design, bridge design, load test with finality and throughput measured and published, whatever the numbers are.
- **Week 4 — Hardening.** Validator upgrades and incident drills, monitoring, developer docs, SDK v0.1, external review scope, `v0.1.0-testnet` release, mainnet decision gate.

The proof points a funder should hold us to at Day 30: a five-validator network finalising blocks, Move transfers executing end to end, agent spending limits enforced on-chain, a public testnet with explorer and faucet, measured finality and throughput, and an audit scope ready for external review.

## Who it is for

- **Payment builders** who need fast finality, predictable fees and stablecoin-ready accounts.
- **AI agent products** that need agents to hold and spend money inside hard on-chain limits.
- **Fintechs and platforms** that need portable, consent-based financial identity for their users and businesses.
- **Validators** who want a Rust node that runs well on modest hardware and a clear path from testnet to a real validator set.

## Business model, as hypotheses to test

Layers is pre-revenue and pre-token. The models we intend to test, in order, are transaction fees on the network, validator staking economics, hosted RPC and API services for builders, and enterprise or private deployments of the Layers stack. Grants and ecosystem funding are the near-term path while the testnet proves itself. There is no token sale, `tLAY` is a testnet coin with no value, and any future token would be subject to legal review and a separate decision.

## How Layers compares

| | Layers | Avalanche | Aptos / Sui | EVM rollups |
|---|---|---|---|---|
| Consensus | Snowman-style sampling, Rust | Snowman, Go | BFT, Rust | Sequencer, then settlement |
| Contracts | Move | Solidity (EVM) | Move | Solidity (EVM) |
| Asset safety | Resource types | Account mappings | Resource types | Account mappings |
| Agent spending rules | Framework module | Application-built | Application-built | Application-built |
| Sovereign validator set | Yes | Yes, per L1 | Yes | No, inherits base chain |

## Quickstart

```bash
# Rust workspace: core types, consensus, node
cargo test --workspace

# Node CLI
cargo run -p layers-node -- init --out genesis.json
cargo run -p layers-node -- status
cargo run -p layers-node -- run --dev --blocks 3   # single node, in memory

# TypeScript SDK
cd sdk && node --test
```

Move modules live in `move/sources/` and build and test with sui 1.86.1 (`sui move build --warnings-are-errors`, `sui move test`, 31 tests; on the build VM a locally extracted framework is used because the implicit framework git clone hangs through the proxy — see `move/README.md` and `node/scripts/vendor-sui-framework.sh`). Day 4 switched the dialect from Aptos Move to Sui Move: the Sui VM, execution and framework are Apache-2.0 with no competing-chain prohibition, while aptos-core's current licence restricts launching another blockchain. The investigation and decision are recorded in [`docs/SUI-SWITCH-INVESTIGATION.md`](docs/SUI-SWITCH-INVESTIGATION.md). The VM is not embedded in the Rust node yet; embedding uses a pinned git revision of `move-vm-runtime` with Layers-owned state, gas and natives, and is proven only when a coin transfer executes in the node on Day 9.

## Testnet parameters

- Network: `layers-testnet-1`
- Native testnet coin: `tLAY`, 8 decimals, no value
- Validators: 5 local first, then public testnet
- Consensus preset for local testnet: `k = 5`, `alpha = 4`, `beta = 5`, provisional and to be tuned with measurements

## Security and honesty rules

- Testnet only until an external audit, a real validator set, legal review and an explicit mainnet decision.
- No private keys, mnemonics or secrets in this repository, ever. Validator keys are generated offline by their operators.
- No throughput, finality or security claim that was not measured or reviewed. Provisional choices are labelled provisional in code.
- The daily log records failures and blockers as well as wins. A day with failing tests pushes nothing.

## Funding and partnerships

We are building Layers in public for 30 days to earn the right to raise: a working testnet, measured performance, a developer SDK and a clear audit path. If you fund Layer 1 infrastructure, Move ecosystems, agent payments or African fintech rails, or you want to run a testnet validator or build on Layers, reach the team through the repository owner on GitHub.

## Licence

MIT (see `LICENSE`), as declared in the workspace `Cargo.toml`. Third-party licences are inventoried in `docs/LICENCE-INVENTORY.md` with a `deny.toml` allow-list gate.
