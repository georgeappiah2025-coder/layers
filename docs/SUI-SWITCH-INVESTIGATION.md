# Sui Move Switch Investigation

Date: 31 December 2026 (Day 3 of 30), at Kwame's direction to investigate
switching now rather than before public testnet.
Status: approved by Kwame on 31 December 2026. Day 4 (1 January 2027) is switch day.
Scope: testnet prototype only, `layers-testnet-1`, `tLAY` no value, no
mainnet, no token sale, not audited. This is source-based diligence, not
legal advice.

## Recommendation

**Switch to Sui Move now, before Day 4 work starts.**

Three reasons, in order:

1. **Licence certainty is worth more than dialect convenience for a product
   built to raise funding.** Sui's VM, execution and framework code are
   Apache-2.0 today, with no competing-chain prohibition. Aptos code is
   non-commercial/non-production for four years from upload, expressly
   excluding launching another Layer 1 or Layer 2, so a public Layers
   testnet on current Aptos code needs a commercial licence negotiation, a
   counsel-confirmed converted/older revision, or silence we cannot plan
   around. "Our VM stack is Apache-2.0 today" is a clean diligence answer;
   "we are waiting for pieces of Aptos code to convert" is not.
2. **The rewrite is cheaper now than it will ever be again, and parts of it
   shrink.** All five modules rewrite in an estimated 3 to 4.5 days gross,
   about 2 net roadmap days, because the coin module mostly deletes itself
   (204 to about 60 lines), the account module deletes entirely, the Clock
   object removes planned chain-time native work, and the flagship
   agent-account tests have not been written yet in either dialect. Every
   further day of Aptos-dialect work (Day 4 sequence numbers and agent
   tests alone) is work a later switch throws away.
3. **The prototype already compiles and tests.** A Sui-dialect tLAY coin
   (42 lines) and agent vault (137 lines, vs 215) were built on 31 Dec with
   sui 1.86.1: build clean with warnings as errors, 3 of 3 tests pass,
   including pause blocking the agent and the daily limit resetting. See
   `spikes/sui-move/`. The Sui versions are arguably cleaner: TreasuryCap
   and AdminCap capability objects replace the privileged framework signer,
   and `clock::borrow()` closes the caller-supplied `now_secs` hole for free.

## Licence findings

- Sui repository, `sui-move`, `sui-execution`, adapter sources and framework
  Move sources are Apache-2.0. `publish = false` on the crates is a Cargo
  publishing restriction, not a licence restriction.
  Sources: https://github.com/MystenLabs/sui ,
  https://github.com/MystenLabs/sui/blob/main/crates/sui-move/Cargo.toml ,
  https://github.com/MystenLabs/sui/blob/main/crates/sui-framework/packages/sui-framework/sources/clock.move
- Apache-2.0 permits commercial production use in another blockchain,
  with notice preservation, modified-file marking, no trademark endorsement,
  and a patent grant. Standard investor diligence, not a negotiation.
- Pockets to exclude or audit separately: `LICENSE-docs` (documentation),
  Move tree-sitter tooling (mixed Apache/MIT/ISC declarations), and the
  full transitive dependency licence inventory of the exact pinned
  `Cargo.lock`.
- Aptos comparison: Innovation-Enabling Source Code License announced
  21 Nov 2025; non-commercial/non-production for four years from each
  piece's upload, then Apache-2.0; competing Layer 1/Layer 2 use excluded
  from the production grant. Current code converts around 2029-2030.
  Sources: https://github.com/aptos-labs/aptos-core/blob/main/LICENSE ,
  https://aptosnetwork.com/currents/the-new-aptos-tech-stack-and-innovation-enabling-license
- Precedents: IOTA Rebased built a third-party Layer 1 on the Sui stack
  (Apache-2.0), though as a whole-stack adaptation, not a small embedding
  (https://blog.iota.org/iota-rebased-fast-forward/). Initia proves Aptos
  MoveVM embedding technically, but its own MoveVM is Business Source
  License 1.1, so it clears no licence for us.

## VM embedding findings

- Neither VM is on crates.io. Embedding either means a pinned full git
  revision, committed `Cargo.lock`, `--locked` validator builds, and
  deliberate reviewed re-pins for security fixes. No semver either way.
- Preferred Sui route: low-level `move-vm-runtime` from
  `external-crates/move`, with Layers-owned state view, gas meter, natives,
  transaction context and genesis publishing. This is the same integration
  work the Aptos route needed; switching does not remove it, and it is not
  proven until a coin transfer executes inside the Rust node (Day 9 target).
- Fallback route: `sui-execution`/`sui-adapter`, faster to Sui semantics
  but pulls in programmable transactions, object inputs, storage-fund gas
  economics, epochs and reference gas price. Adopt only deliberately.
- Design questions the switch forces, none of them licence problems:
  object IDs and ownership for every framework object, shared vs owned
  agent accounts and identity, storage pricing/rebates in tLAY, what
  replaces TxContext/Clock/epoch in a Snowman chain, genesis system objects.

## Module rewrite map (924 lines today)

| Module | Sui form | Estimate |
|---|---|---|
| coin (204) | One-time witness, `coin::create_currency`, TreasuryCap, `Coin<TLAY>` objects; no register step | 0.5 day, shrinks to ~60 lines |
| account (92) | Deleted; sender from TxContext, replay/auth at node level | 0.25 day |
| agent_account (215) | Shared object, `Balance<TLAY>`, VecSet allowlist, Clock time, events emit | 1-1.5 days, hardest module |
| identity (197) | VecMap records (not Table: non-iterable, would break revoke_all); owned vs shared is a product choice | 0.75-1 day |
| validator_set (216) | Shared object at genesis, AdminCap replaces framework signer | 0.5 day |
| Tests (9 today) | test_scenario harness rewrite; assertions port | 0.5-1 day |

Knock-on outside `move/`: SDK object-reference arguments and coin
selection/merging, balance as indexed sum, Rust execution types carrying
object inputs/versions, object-centric explorer. Estimate 1-2 further days
across lanes. This assumes adopting the Sui framework alongside the VM;
embedding only the bare runtime and writing our own Coin/Clock/Table would
add days and erase most of the benefit.

## What improves, what worsens

Improves: no register-before-receiving coin UX; multiple agent accounts per
owner; capability custody instead of a privileged signer; chain time via
Clock; events actually emit; identity credentials can become soulbound
objects presented selectively.

Worsens, honestly:
- **Agent account contention.** A shared vault serializes every spend,
  pause and top-up through consensus ordering; a single high-frequency
  agent is bottlenecked by design and clients need version-conflict
  retries. Per-account, not global, so it scales across users.
- **Identity privacy choice.** Shared registry allows on-chain third-party
  verification but makes record types/timing publicly linkable; owned
  registry protects privacy but verification moves off-chain. No option
  keeps both. Aptos global storage had the same leak, less visibly.
- **Coin fragmentation and object discovery.** Wallets accumulate coin
  objects; balances and lookups need an indexer/RPC earlier than planned.
- **Build friction on this VM.** The Sui CLI's implicit framework git clone
  hangs through the proxy; builds need a locally extracted framework
  (workaround proven, see `spikes/sui-move/README.md`). Recurring until the
  git path is fixed or framework vendoring is scripted.
- **Capability custody** becomes a single point of compromise: TreasuryCap
  holder can mint unbounded tLAY. Multisig/cold custody at genesis.

## Decision and next steps if approved

1. Day 4 becomes the switch day: rewrite coin + agent_account first (the
   prototype is the seed), validator_set and identity after, delete account.
2. Roadmap and README updated the same day: Sui Move dialect, Apache-2.0
   stack, Day 9 execution proof unchanged in intent.
3. Daily schedule updated so no lane writes new Aptos-dialect code.
4. VM embedding spike stays on the critical path: pinned revision, licence
   inventory, coin transfer executing in the Rust node before any public
   testnet claim.

If Kwame declines the switch, the Aptos legal gate in
`docs/MOVE-VM-SPIKE.md` remains blocking for public testnet and fundraising,
and starting a commercial licence conversation early becomes the critical
path instead.
