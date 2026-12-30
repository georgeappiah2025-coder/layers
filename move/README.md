# Layers Move Framework

Move smart contracts for Layers, a Layer 1 like Avalanche built in Rust.
Testnet prototype only. No mainnet, no token sale, no real funds, not audited.

## Honest status

**These modules are uncompiled.** The Move compiler is not installed in this
environment yet. Day 3 is the Move VM integration spike (aptos-move crates vs
sui-move) and the first compile. Nothing here should be described as tested
until that compile and the `#[test]` suite actually run.

## Dialect choice

Aptos-style Move is the reference dialect:
- `module layers::coin` style modules at a named address (`layers = 0x1`,
  a placeholder to confirm at genesis)
- Resources with `key`/`store`, linear types with no `copy`/`drop` for coins
- Entry functions, abort codes, `#[test]` unit tests

No external dependencies yet: modules use only the Move standard library, so
the Day 3 spike can compile them against either VM without a rewrite. The
trade-off is that framework services are not used yet:
- **Events:** payload structs are defined in `coin.move`, but emission needs
  the framework event API chosen in the spike.
- **Chain time:** `agent_account::execute` and `identity::is_valid` take
  `now_secs` as a parameter. The node must supply chain time, never the
  caller, and the spike should replace this with the framework timestamp.
- **Signers in tests:** tests use `std::unit_test::create_signer_for_testing`,
  which the spike must confirm exists in the chosen stdlib.

## Modules

| Module | What it does |
|---|---|
| `sources/coin.move` | tLAY testnet coin, 8 decimals. Mint capability held by the framework in `CoinInfo`, register/balance/transfer/burn, linear `Coin` resource that cannot be copied or dropped. |
| `sources/account.move` | Account resource with sequence number (replay protection) and 32-byte ed25519 authentication key. |
| `sources/agent_account.move` | Owner-funded vault an agent can spend from within per-transaction and per-day limits, recipient allowlist, instant owner pause and withdrawal. |
| `sources/identity.move` | Consent-based hashed identity records. Subject-only grant/replace/revoke, no admin, no raw personal data, expiry and versioning. Self-asserted is not verified, and a hash is not a ZK proof. |
| `sources/validator_set.move` | Genesis validator registry mirroring the Rust set: 5 validators, weight 20 each in the `layers-testnet-1` template, framework-managed adds, provisional round-robin proposer by height. Genesis registry only; staking design is Day 18. Real validator keys are generated offline, never in this repo. |

## How this maps to the Rust node

- The Rust node (crates/) runs consensus, networking, storage and RPC.
- Transactions call Move entry functions; the embedded Move VM executes them
  against the state tree. Resources above are the on-chain state.
- `account::sequence_number` is checked by the node before execution and
  incremented after acceptance, so replayed transactions abort.
- Gas is paid in tLAY, which is why `coin` is a framework module, not a
  user-deployed token.
- The Day 3 spike decides how the VM is embedded (aptos-move crates vs
  sui-move) and records the decision. Day 9 executes a coin transfer through
  the real VM, Day 10 tests agent limits, Day 11 tests identity consent.

## Test plan

Already written as `#[test]` in-module, to run at first compile:
- coin: register, mint, transfer balances and supply; non-framework mint aborts
- account: create, sequence increments
- identity: grant/revoke validity and versioning; expiry boundary
- validator_set: initialise, add 5 validators, total power/count,
  proposer rotation including wrap; duplicate, zero voting power and
  non-framework adds abort

To add on Days 9 to 11 once the VM runs:
- agent account: over per-tx limit aborts, over daily limit aborts, window
  reset after a day, non-allowlisted recipient aborts, paused aborts,
  owner withdrawal while paused succeeds, non-agent execute aborts
- coin: insufficient balance, unregistered recipient, double register
- identity: short commitment aborts, revoke-all, replace after revoke
- negative: nobody can grant/revoke records for another subject, nobody but
  the framework can mint, agent cannot raise its own limits

## Hard rules

- Testnet only, tLAY has no value.
- No raw personal data on chain, only salted hash commitments.
- No private keys or secrets in this repo, ever.
- No claim of compilation, audit, or throughput until measured.
