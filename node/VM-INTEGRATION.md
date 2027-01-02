# Move VM integration — Sui Move, Day 4 switch, Day 9 execution proof

Testnet prototype only: network `layers-testnet-1`, coin `tLAY` (8 decimals,
no value). No mainnet, no real funds, no token sale, not audited.

## Decision (Day 4, 1 January 2027)

Backend: **Sui Move** via the low-level **`move-vm-runtime`** crate
(`external-crates/move` in the Sui monorepo), dialect **Sui Move (object
model)**. This replaces the Day 3 provisional Aptos decision; the switch
was approved on 31 December 2026 for licence certainty. Full findings:
`docs/SUI-SWITCH-INVESTIGATION.md`.

**Honest status: not embedded.** No Move code executes in this node today.
`crates/layers-node/src/vm.rs` reports `backend_embedded: false` and
`execution_enabled: false`, and its validation refuses any configuration
that enables execution before the backend is embedded. The switch is only
proven when a coin transfer executes inside the Rust node (Day 9, below).
Compiling Move modules with the Sui CLI is not execution in Layers.

```bash
cargo run -p layers-node -- vm        # or: vm smoke
# backend: sui-move (move-vm-runtime), execution_enabled: false
```

There is no fixed framework address. Sui Move packages are published under
an address assigned at genesis/publish time, so `framework_address` is the
`0x0` placeholder until genesis assigns the real package address. Do not
hard-code an address from another chain's framework.

## Embedding route: pinned git revision

Neither Sui nor Aptos publishes its Move VM crates to crates.io, so
embedding means a **pinned git dependency** on the Sui monorepo. The pin
is the version; there is no semver promise behind it.

Preferred route: `move-vm-runtime` only, with Layers owning everything
around it (next section). The fallback, `sui-execution`/`sui-adapter`,
would import Sui's programmable transactions, object-input model,
storage-fund gas economics, epochs and reference gas price wholesale.
Adopt that only deliberately, never as a shortcut to make Day 9 pass.

Pinning process (Day 9):

1. Pick a specific Sui commit that builds with the workspace Rust
   toolchain. Pin by full revision, never by branch or tag alone:
   `git = "https://github.com/MystenLabs/sui", rev = "<full-sha>"`, on the
   smallest set of crates that executes a module, added only to the crate
   that needs them.
2. Record in the daily log: the full revision, why it was chosen, the
   Sui CLI version it matches (1.86.1 at switch time), clean-build time
   and binary-size delta. Measure; do not guess.
3. Commit `Cargo.lock`; validators build with `--locked` so every node
   builds the identical graph. VM behaviour is consensus-relevant: every
   later re-pin is its own tested increment with a daily-log entry, never
   a silent `cargo update`. Security fixes are reviewed re-pins, not
   floating updates.
4. Flip `backend_embedded` and `execution_enabled` in `vm.rs` together,
   in the same change that adds the passing Day 9 execution test.

## Licence inventory

Sui's VM, execution and framework code are **Apache-2.0**, with no
competing-chain prohibition; `publish = false` on the crates is a Cargo
publishing restriction, not a licence restriction. Apache-2.0 permits
commercial production use in another blockchain, subject to notice
preservation, marking modified files, no trademark endorsement, and its
patent grant. This is diligence, not a negotiation — and it is why the
switch happened now.

At pin time (Day 9), record a licence inventory of the exact pinned
revision: every crate pulled into `Cargo.lock` by the embedding, with its
licence. Exclude or audit separately:

- `LICENSE-docs` — documentation licence, not code we ship.
- Move tree-sitter tooling — mixed Apache/MIT/ISC declarations; tooling
  only, must not enter the node dependency graph.
- Any transitive dependency whose licence is not permissive: stop and
  record it before merging, do not discover it at fundraising diligence.

Until that inventory exists, `vm.rs` says exactly that:
`Apache-2.0 (pinned revision inventory pending Day 9)`.

## What Layers owns around the runtime

`move-vm-runtime` executes bytecode against interfaces the host provides.
Layers must supply, and therefore design and test, all of:

- **State view** — object store keyed by object ID, with versioning.
  Every framework value is an object; there is no global storage to fall
  back on. Reads during execution and writes after it go through this
  view, and its contents are what validators must agree on.
- **Gas meter** — instruction/object gas accounting in `tLAY` terms,
  including a storage-pricing decision (charge, rebate, or neither).
  Sui's storage fund is not inherited by using the runtime; if Layers
  wants storage pricing it builds it.
- **Natives** — the native functions the framework expects (crypto,
  hashing, BCS, object ID derivation, event emission, and the rest of the
  Sui framework native surface the published modules actually call).
  Each native is consensus code: deterministic, versioned with the pin.
- **TxContext replacement** — sender, transaction digest, epoch-like
  counters and fresh-ID generation, supplied by the node per transaction.
  Sender authentication and replay protection live at node level; there
  is no account module.
- **Clock replacement** — chain time as a genesis `Clock` object advanced
  by consensus, read via `clock::borrow()`. Callers never supply "now";
  that closes the caller-supplied timestamp hole by construction.
- **Genesis publishing** — publishing the Layers framework package at
  genesis, assigning its package address (replacing the `0x0`
  placeholder), and creating the system objects below in the same
  genesis state every validator starts from.

## Genesis system objects

Created once at genesis, recorded in `chain/genesis.template.json`:

- **`TreasuryCap` for `tLAY`** — mint authority for the 8-decimal testnet
  coin. Whoever holds it can mint without bound, so custody is a genesis
  decision (multisig/cold custody before any public testnet), not a
  default.
- **`AdminCap`** — capability for validator-set administration, replacing
  any privileged framework signer.
- **Shared `ValidatorSet` object** — created at genesis; validator
  changes go through it under `AdminCap`.
- **`Clock` object** — created at genesis, advanced by consensus (see
  above).
- **Identity registry is not a genesis object.** It is an **owned**
  registry object per owner, with verification done off-chain. That is
  the Day 4 default: a shared registry would make record types and timing
  publicly linkable, and no design keeps both on-chain third-party
  verification and that privacy. Revisit only with a recorded reason.

## Shared objects and Snowman sequencing

Owned objects (coins, identity registries) touch one owner and can in
principle execute without global ordering. **Shared objects cannot**:
the shared `ValidatorSet`, each shared agent vault, and the `Clock` are
read and written by many senders, so every transaction touching one must
be sequenced against every other transaction touching it, with version
checks and client retries on conflict.

For Layers that sequencing comes from Snowman block ordering: transactions
are executed in the order consensus finalises them, and a shared-object
transaction executes against the object version left by its predecessor
in that order. Consequences to design for, honestly:

- A single hot shared object (one high-frequency agent vault) serialises
  through consensus ordering and is bottlenecked by design. Contention is
  per object, so it scales across users, not within one vault.
- Clients need version-conflict retry logic for shared-object calls.
- No fast path may execute a shared-object transaction ahead of its
  consensus position; doing so would fork state between validators.
- No throughput or finality numbers are claimed here. None have been
  measured.

## Framework vendoring workaround (build VM)

The Sui CLI normally resolves the Sui framework by an implicit git clone.
On this build VM that clone hangs through the proxy, so Move builds use a
locally extracted framework instead (`Move.toml` points at it):

```toml
[dependencies]
Sui = { local = "../framework/sui-framework" }
```

`node/scripts/vendor-sui-framework.sh` scripts that extraction so it is
repeatable and checkable rather than a one-off manual step:

```bash
# From a local, already-downloaded Sui source tarball:
node/scripts/vendor-sui-framework.sh \
  --tarball ~/workspace/layers-spike-sui/sui-src.tar.gz \
  --sha256 <expected-sha256> \
  --target ~/workspace/layers-spike-sui/framework

# Or copy from an already-extracted Sui tree:
node/scripts/vendor-sui-framework.sh --from-dir /path/to/sui-checkout
```

Rules the script enforces: it never downloads unverified code (a `--url`
download requires `--sha256` and is verified before extraction), it
refuses to overwrite an existing vendored framework without `--force`,
and it verifies the extracted layout (`sui-framework/Move.toml`,
`sources/clock.move`, `sources/coin.move`, plus the sibling
`move-stdlib` the framework depends on) before printing the `Move.toml`
dependency line. The vendored framework must match the pinned revision
once Day 9 chooses one; until then it matches the Sui CLI in use
(1.86.1). On a normal network the local dependency can be removed and the
CLI resolves the framework itself — but the pinned-revision rule above
still governs what the node embeds.

## Day 9 proof criteria

The embedding is proven, and only then may `execution_enabled` flip, when
all of these hold in one tested increment:

1. `move-vm-runtime` is linked into `layers-node` at a recorded full git
   revision, with `Cargo.lock` committed and the licence inventory of
   that revision recorded (exclusions above honoured).
2. The Layers framework package is published into node state at genesis
   (real package address, genesis objects created), through Layers-owned
   state view, gas meter, natives, TxContext and Clock — not through the
   Sui CLI and not against a Sui network.
3. A test executes a `tLAY` coin transfer inside the Rust node and asserts
   the resulting object state (sender coin reduced/split, recipient coin
   created or increased, gas charged), deterministically, in
   `cargo test`.
4. Clean-build time and binary size with the embedding are measured and
   recorded in the daily log.
5. `vm.rs`, this file and the genesis template are updated in the same
   change; nothing claims execution before the test in (3) passes.

Anything short of that — modules compiling under the Sui CLI, a spike
binary outside the node, execution against Sui testnet — is progress, not
proof, and must not be reported as Move execution in Layers. Public
testnet deployment additionally needs Kwame's approval and servers he
controls; it is not part of Day 9.

## Keys and secrets

None are involved. A git dependency on a public repository needs no
credentials, the VM status report contains no key material, and validator
keys are generated offline by their operators and never enter this
repository. Capability custody (`TreasuryCap`, `AdminCap`) is decided at
genesis as above; the capabilities themselves are objects in state, not
secrets in code. If a future private dependency ever appears, it must not
be fetched with a token committed to the repo; that needs a separate,
explicit decision first.
