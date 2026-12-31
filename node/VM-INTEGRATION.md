# Move VM integration — Day 3 decision, Day 9 execution

Testnet prototype only: network `layers-testnet-1`, coin `tLAY` (8 decimals,
no value). No mainnet, no real funds, no token sale, not audited.

## Decision (Day 3, provisional)

Backend: **Aptos Move** (`aptos-move`), dialect **Aptos global storage**,
framework address placeholder `0x1`. The framework modules in `move/` are
already written in that dialect; the Sui object model would force a
framework rewrite, so Sui is not the provisional choice.

Neither Aptos nor Sui publishes its Move VM crates to crates.io. Embedding
either means a **pinned git dependency** on its monorepo (Aptos:
`aptos-core`, whose Move crates are `publish = false` path crates). There
is no versioned crates.io release to depend on, so the pin is the version.

Today the node only reports this status honestly:

```bash
cargo run -p layers-node -- vm
# backend_embedded: false, execution_enabled: false
```

No Move code executes in the node yet, and `crates/layers-node/src/vm.rs`
validation refuses a configuration that enables execution before the
backend is embedded.

## How Day 9 adds it

1. Pick a specific `aptos-core` commit that builds with the workspace Rust
   toolchain, and record the commit hash and the reason for choosing it in
   the daily log. Pin by full revision, never by branch:
   `git = "https://github.com/aptos-labs/aptos-core", rev = "<full-sha>"`
   on the smallest set of Move VM / adapter crates that executes a module,
   added only to the crate that needs them.
2. Check licences of every newly pulled crate before merging (the Move
   crates are Apache-2.0 at time of writing; verify, do not assume), and
   keep `Cargo.lock` committed so every validator builds the same graph.
3. Wire the smallest execution path first: publish the framework modules
   under `0x1`, execute one coin transfer against in-memory state, and
   only then flip `backend_embedded` and `execution_enabled` in `vm.rs`,
   together, in the same change that adds the passing execution test.
4. Treat any later pin bump as a consensus-relevant change: VM behaviour
   is part of what validators must agree on, so bumps get their own
   tested increment and a daily-log entry, never a silent `cargo update`.

## Build-weight risk

This is the main cost of the decision and it is real:

- `aptos-core` is a large monorepo. A git dependency on it can pull a
  deep transitive graph, lengthen clean builds from seconds to many
  minutes, and grow the node binary substantially. Measure clean-build
  time and binary size on Day 9 and record both; do not guess.
- Path crates with `publish = false` carry no semver promise. Internal
  APIs can change between commits, so the pin protects reproducibility
  but makes upgrades manual work.
- Toolchain coupling: the pinned commit may require a newer Rust than
  the workspace currently uses, which then becomes a validator
  requirement and must be documented in the runbook.
- Mitigations if the weight bites: depend on the fewest crates possible,
  keep VM code behind one module boundary in `layers-node` so the
  backend can be swapped, and revisit vendoring or a slimmer Move fork
  only with measured build numbers in hand.

## Keys and secrets

None are involved. Adding a git dependency needs no credentials for a
public repository, the VM status report contains no key material, and
validator keys remain generated offline by their operators and never
enter this repository. If a future private dependency ever appears, it
must not be fetched with a token committed to the repo; that would need
a separate, explicit decision first.
