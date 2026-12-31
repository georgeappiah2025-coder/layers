# Layers Move Framework

Move smart contracts for Layers, a Layer 1 like Avalanche built in Rust.
Testnet prototype only. No mainnet, no token sale, no real funds, not audited.

## Honest status

**Compiled and unit-tested, Day 3 (31 Dec 2026).** With Aptos CLI 9.7.0
(pre-compiled Ubuntu 24.04 x86_64 release, SHA-256 verified against the
published release digest, installed at `~/.local/bin/aptos`):

- `aptos move compile` succeeds for all five modules
  (`account`, `coin`, `agent_account`, `identity`, `validator_set`),
  including with `--fail-on-warning`.
- `aptos move test` passes **9/9 tests, 0 failed**: account 1, coin 2,
  identity 2, validator_set 4. `agent_account` has **no tests yet**;
  its limit/allowlist/pause tests are Day 10 work.
- The toolchain does not bundle the standard library, so `Move.toml`
  now pins `MoveStdlib` to the `aptos-cli-v9.7.0` tag of aptos-core.
  The first compile fetches that git dependency (a large repository;
  expect it to take a while), after which
  `--skip-fetch-latest-git-deps` reuses the local cache.
- Licence warning: aptos-core is under the Aptos Foundation
  "Innovation-Enabling Source Code License", not Apache-2.0. It
  restricts using the code to create or deploy a blockchain outside
  personal, non-production, non-commercial environments. The pinned
  dependency is for compiling and testing this testnet prototype;
  shipping a VM or stdlib derived from aptos-core needs a licence
  decision and legal review before any public testnet.

What this does **not** prove: the Move VM is not embedded in the Rust
node yet (that is Day 9), so no module has executed inside Layers,
against Layers state, gas, or chain time. This is not an audit.

## Dialect choice

Aptos-style Move is the reference dialect:
- `module layers::coin` style modules at a named address (`layers = 0x1`,
  a placeholder to confirm at genesis)
- Resources with `key`/`store`, linear types with no `copy`/`drop` for coins
- Entry functions, abort codes, `#[test]` unit tests

Modules use only the Move standard library (`std::signer`, `std::vector`,
and signer injection in tests), pinned in `Move.toml` as above, so the
Day 3 spike can still evaluate either VM. Framework services are not
used yet:
- **Events:** payload structs are defined in `coin.move`, but emission needs
  the framework event API chosen in the spike.
- **Chain time:** `agent_account::execute` and `identity::is_valid` take
  `now_secs` as a parameter. The node must supply chain time, never the
  caller, and the spike should replace this with the framework timestamp.
- **Signers in tests:** `std::unit_test::create_signer_for_testing` does
  not exist in this stdlib (only `create_signers_for_testing(n)`, with
  unspecified addresses). Tests use Move 2 signer injection instead,
  e.g. `#[test(alice = @0xA11CE)] fun test(alice: signer)`, verified
  Day 3. Note `layers = 0x1` is also `std`'s address; confirm the
  framework address at genesis.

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

Written as `#[test]` in-module and passing 9/9 at first compile
(Day 3, Aptos CLI 9.7.0):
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
- No claim of audit or throughput until measured. Compilation and
  unit-test claims must name the CLI version and exact test count.
