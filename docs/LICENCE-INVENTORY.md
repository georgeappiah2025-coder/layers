# Layers licence inventory

Written Day 5 (2 January 2027), applying the Day 4 Tests/Security/Docs
research improvement: commit the licence inventory and the `deny.toml`
allow-list before the pinned Move VM dependencies land (Day 9).
Testnet prototype only (`layers-testnet-1`, `tLAY` no value, not audited).
This is an engineering inventory, not legal advice.

Policy: permissive licences only, enforced by `deny.toml` at the repo root
(allow: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC,
Unicode-DFS-2016, Unicode-3.0, Zlib; copyleft and unlicensed denied;
MPL-2.0 deliberately not allowed — see the comment in `deny.toml`).
The Sui Move switch (Day 4) was made for Apache-2.0 certainty; this
inventory is how that certainty stays true as dependencies arrive.

## Current state (start of Day 5, before today's code lands)

### Rust workspace — no third-party dependencies yet

`Cargo.lock` contains exactly the three workspace crates and nothing else:

| Crate | Version | Declared licence | Source |
|---|---|---|---|
| `layers-types` | 0.1.0 | MIT (inherits `license.workspace = true`) | `crates/layers-types/Cargo.toml` |
| `layers-consensus` | 0.1.0 | MIT (inherits `license.workspace = true`) | `crates/layers-consensus/Cargo.toml` |
| `layers-node` | 0.1.0 | **MIT OR Apache-2.0** (declared directly) | `crates/layers-node/Cargo.toml` |

Workspace default is MIT (`[workspace.package] license = "MIT"` in the
root `Cargo.toml`).

**Inconsistency flagged:** `layers-node` declares `MIT OR Apache-2.0`
while the workspace and both sibling crates are MIT-only. Both licences
are on the allow-list, so nothing fails, but the project should pick one
story before any public release or fundraising diligence: either move the
whole workspace to `MIT OR Apache-2.0` (the Rust ecosystem convention) or
bring `layers-node` back to MIT. Decision needed from Kwame / coordinator;
this lane does not edit crate manifests. Note there is also no `LICENSE`
file in the repo yet — add the chosen licence text(s) before publishing
anything.

### Arriving today (Day 5, Rust Core lane): ed25519-dalek

The transaction pool adds `ed25519-dalek` for domain-separated canonical
signing and `verify_strict` admission checks (see `docs/TX-POOL.md`).

- Licence: **BSD-3-Clause** (on the allow-list). Verified 2 Jan 2027 via
  lib.rs crate metadata: https://lib.rs/crates/ed25519-dalek
- Its transitive tree (curve25519-dalek, ed25519, signature, subtle,
  sha2/digest family, etc., depending on features chosen) must be
  re-checked against `Cargo.lock` once the Rust Core lane's manifest
  change lands — the coordinator should run the cargo-deny check below
  on the integrated tree, not on this lane's snapshot. BSD-3-Clause
  requires retaining the copyright notice in binary distributions; keep
  third-party notices with any shipped binary.

### Sui Move framework (Move lane)

- The Sui framework the `move/` package builds against is **Apache-2.0**
  (see `docs/SUI-SWITCH-INVESTIGATION.md`). Today it is a locally
  extracted copy of the testnet-v1.86.1 framework living outside this
  repo (`~/workspace/layers-spike-sui/framework/sui-framework`, wired in
  `move/Move.toml` as a local path because the implicit git clone hangs
  through this VM's proxy). It is not vendored into the repo and
  `Move.lock` is gitignored for that reason.
- **Exclusions if any Sui code is ever vendored:** do not copy in the
  `LICENSE-docs` documentation pocket or the Move tree-sitter tooling
  (mixed Apache/MIT/ISC declarations); audit those separately first.
  This repeats the Day 4 switch-investigation note and invariant 12's
  licence gate in `docs/INVARIANTS.md`.

### SDK / explorer

- `sdk/package.json`: `@layers/sdk` 0.1.0, licence MIT, **no runtime
  dependencies** (no `dependencies` field; Node >= 18 only). Nothing to
  inventory until that changes; any future npm dependency needs its
  licence recorded here (cargo-deny does not cover npm).
- `explorer/` is a README only; no code, no dependencies.

## cargo-deny status

`cargo-deny` is **not installed** on this VM (`~/.cargo/bin/cargo-deny`
does not exist), so `cargo deny check licenses advisories sources` could
not be run today. `deny.toml` was validated to parse as TOML instead.
Installing it is a coordinator/CI step:

```sh
cargo install cargo-deny --locked
cargo deny check licenses advisories sources
```

Until it runs in CI (or at least before every push), the allow-list is
policy on paper, not an enforced gate — say so plainly in any diligence
answer.

## What must be re-run when Day 9 pinned git dependencies land

Day 9 embeds the Move VM via a pinned git revision of `move-vm-runtime`
with Layers-owned state/gas/natives (roadmap Day 9; route recorded in
`docs/SUI-SWITCH-INVESTIGATION.md`). That is the moment the dependency
graph grows from ~a handful of crates to the Sui/Move transitive tree,
and the moment this inventory earns its keep. Checklist:

1. Record the exact pinned revision (full commit hash), repository URL
   and date pinned, here and in the daily log.
2. Add exactly one narrow `allow-git` entry in `deny.toml` naming that
   repository — the current `unknown-git = "deny"` will otherwise fail,
   by design. Never allow git sources broadly.
3. Run `cargo deny check licenses advisories sources` on the committed
   `Cargo.lock` and paste/summarise the result here: every licence in the
   transitive tree, any exceptions granted (crate, version, licence,
   reason, approver), and any advisory ignores with expiry dates.
4. Confirm no `LICENSE-docs` or tree-sitter code was vendored, and that
   no crate in the tree carries a competing-chain or source-available
   restriction (the Aptos licence problem this stack was chosen to
   avoid).
5. Re-run the same check on every later dependency change; a green run
   covers only the `Cargo.lock` it ran against, exactly like an audit
   covers only its named commit.
