# Layers Move Framework

Move smart contracts for Layers, a Layer 1 like Avalanche built in Rust.
Network `layers-testnet-1`, native testnet coin `tLAY` (8 decimals).
Testnet prototype only: no mainnet, no token sale, no real funds, not
audited.

## Dialect: Sui Move (switched Day 4, 1 January 2027)

This package is written in **Sui Move** (Move 2024 edition, package
`layers`, address `layers = "0x0"` assigned at publish). It replaced the
previous Aptos-dialect modules on Day 4 because the Sui VM, execution
and framework code are Apache-2.0 with no competing-chain prohibition;
see `docs/SUI-SWITCH-INVESTIGATION.md` at the repo root. The old `coin`
module became `tlay` (one-time witness + `TreasuryCap`), the old
`account` module was deleted (sender comes from `TxContext`; replay and
auth are node-level), and `agent_account`, `validator_set` and
`identity` were rewritten around Sui objects, preserving their rules
and, where a rule survives, their abort-code numbering.

## Modules

| Module | Object model | What it does |
|---|---|---|
| `sources/tlay.move` | `TreasuryCap<TLAY>` owned by publisher, frozen `CoinMetadata` | tLAY coin: mint/burn by cap holder only, 8 decimals, mint/burn events |
| `sources/agent_account.move` | `AgentVault` **shared** object holding `Balance<TLAY>` | Owner funds a vault; agent spends within per-tx + daily limits to allowlisted recipients; owner pause/withdraw/set_limits/set_agent/disallow; events on every mutation |
| `sources/validator_set.move` | `ValidatorSet` **shared** object + `AdminCap` to publisher | Genesis validator registry: add with zero-address/zero-power/duplicate/overflow checks, `is_validator`, `count`, `total_voting_power`, `voting_power_of`, round-robin `proposer_for_height` |
| `sources/identity.move` | `IdentityRegistry` **owned** object, `VecMap` records | Consent-based hashed identity records: grant/replace/revoke/revoke_all, versioning, clock-based expiry in milliseconds, no raw personal data |

## Object-model choices

- **Agent vault is shared.** Both owner and agent must reference it, so
  it cannot be owned by either. Cost: every spend, pause and top-up on
  the same vault serializes through consensus ordering, a single
  high-frequency agent is bottlenecked by design, and clients need
  version-conflict retries. Contention is per-vault, not global.
- **Identity registry is owned, deliberately not shared.** A shared
  registry would allow on-chain third-party verification but make
  record types and grant/revoke timing publicly linkable to the
  subject. Owned protects privacy; verification therefore happens
  **off-chain**: the subject presents the registry (or a proof derived
  from it) to a verifier, who checks the commitment against data the
  subject reveals directly. The registry has `key` but not `store`, so
  it cannot be transferred away from the subject, and the module emits
  no events (an event naming a record type would leak what the owned
  model protects). Records are a `VecMap`, not a `Table`, because
  `revoke_all` must iterate.
- **Capability custody is the admin model.** There is no privileged
  framework signer. `TreasuryCap` possession is the whole mint
  authority and `AdminCap` possession is the whole validator-admin
  authority, so both are single points of compromise: at genesis they
  go to multisig/cold custody, never a hot wallet. `AdminCap` has
  `store` so custody can be transferred after genesis.
- **Chain time** comes from `sui::clock::borrow()` (the shared Clock),
  never from a caller-supplied timestamp. Identity expiry is stored as
  `expires_at_ms` (Unix milliseconds, 0 = no expiry; valid while
  clock time is strictly before expiry).

## Build and test here

Toolchain: `sui 1.86.1` (testnet) at `~/.local/bin/sui`.

```sh
cd move
~/.local/bin/sui move build --warnings-are-errors
~/.local/bin/sui move test
```

**Local-framework workaround:** on the Layers build VM the Sui CLI's
implicit Sui framework git clone hangs through the proxy, so the
committed `Move.toml` depends on a locally extracted framework outside
the repo:

```toml
[dependencies]
Sui = { local = "../../layers-spike-sui/framework/sui-framework" }
```

That path resolves from `move/` to
`~/workspace/layers-spike-sui/framework/sui-framework` (extracted from
the testnet-v1.86.1 release). On a normal network, delete the
`[dependencies]` entry and let the Sui CLI resolve its implicit
framework dependency; no source changes are needed. A fresh clone
without that sibling directory will not build until the entry is
removed or the framework is vendored. For the same reason `Move.lock`
is gitignored in this directory (it would pin a local path) along with
`build/`.

## Honest status

**Compiles and tests pass, Day 5 (2 January 2027).** With sui 1.86.1:
`sui move build --warnings-are-errors` is clean and `sui move test`
passes **31/31 tests** (tlay 1, agent_account 18, validator_set 6,
identity 6) covering mint/burn/supply, agent spend/pause/daily-reset/
limit and allowlist aborts, owner withdraw while paused,
set_limits/set_agent/disallow, genesis 5x20 validators with proposer
wrap and duplicate/zero/overflow aborts, and identity
grant/replace/revoke/revoke_all/version/expiry/short-commitment aborts.
Day 5 added the sender-authentication negative paths (invariant 2):
the agent, as non-owner, aborts on withdraw, set_agent, set_limits,
allow_recipient and disallow_recipient (joining the existing
set_paused abort, so every owner-only entry point is covered), and the
old agent aborts on spend after owner rotation. Identity grant/revoke
and validator add have no equivalent abort test because they are
structural: the owned registry and the `AdminCap` cannot be supplied
by a non-subject/non-holder at all, so there is no sender check to
exercise in the harness.

What this does **not** prove: the Move VM is not embedded in the Rust
node yet (that is Day 9), so no module has executed inside Layers,
against Layers state, gas, object versioning or chain time. The tests
run in Sui's test harness, not in a Layers node. This is not an audit,
and nothing here is a mainnet or token-sale claim.
