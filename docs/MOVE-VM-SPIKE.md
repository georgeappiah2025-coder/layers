# Move VM Spike — Day 3 Decision Record

Date: 31 December 2026 (Day 3 of 30)
Status: SUPERSEDED on Day 4 (1 Jan 2027) by the Sui Move switch — see docs/SUI-SWITCH-INVESTIGATION.md. Kept as the Day 3 record; VM not yet embedded
Scope: testnet prototype only — network `layers-testnet-1`, native testnet coin
`tLAY` (8 decimals, no value), no mainnet, no token sale, no real funds, not
audited.

## Question

How should the Rust node execute Layers' Move framework modules
(`coin`, `account`, `agent_account`, `identity`, `validator_set`) by Day 9,
without rewriting them unnecessarily and without taking on a dependency we
cannot legally or safely maintain?

## Options considered

1. **Aptos Move, git-pinned** — embed crates from the `aptos-core` monorepo
   (`third_party/move/*` for the language/VM, `aptos-move/aptos-vm` for the
   Aptos adapter) at one pinned git revision.
2. **Sui Move, git-pinned** — embed crates from the Sui monorepo
   (`external-crates/move`, `sui-execution`/`sui-move-natives`) at one pinned
   git revision, and rewrite the framework modules to Sui's object model.
3. **Wait for crates.io** — do nothing until a maintained Move VM is published
   as versioned crates.

## Evidence

Registry state was checked locally with `cargo info` on 31 Dec 2026:
`move-vm-runtime` and `aptos-vm` are not on crates.io; `move-compiler` is a
0.0.0 name reservation ("reserve crate name",
<https://crates.io/crates/move-compiler/0.0.0>); the only `move-core-types`
is the old Diem-era 0.0.3 (<https://crates.io/crates/move-core-types/0.0.3>),
far behind either living dialect. There is no crates.io path today, so
embedding either VM means a pinned git dependency with no registry versioning,
no semver, and no `cargo update` safety net.

| Criterion | Aptos Move (git-pinned) | Sui Move (git-pinned) | Wait for crates.io |
|---|---|---|---|
| Registry availability | Not on crates.io; crates are `publish = false` path dependencies inside the `aptos-core` monorepo | Not on crates.io either; e.g. `sui-move` is `publish = false` in the Sui workspace (<https://github.com/MystenLabs/sui/blob/main/crates/sui-move/Cargo.toml>) | Nothing usable exists; no announced date |
| Dialect fit | Direct fit. Existing modules already use Aptos-dialect global storage: `move_to` / `borrow_global` / `borrow_global_mut`, `&signer`, resources stored at addresses | Poor fit. Sui removes global storage; state is objects with a `UID`, moved by `transfer` / `share_object` / `freeze_object` (<https://docs.sui.io/develop/objects>) | Keeps modules uncompiled indefinitely |
| State model | Resource-per-address, matching `CoinStore`, `Account`, `AgentAccount`, `IdentityRegistry` as written | Object-per-asset; every module, test and the Rust state layout would be redesigned around object IDs, ownership and versioning | No state model at all |
| Native functions / gas / state view | Adapter (`aptos-vm`) brings gas metering and natives, but with Aptos framework assumptions; using the lower `move-vm-runtime` directly means Layers supplies its own state view, gas meter and natives (timestamp, events, signer handling). Either way this is real integration work, scoped below | Adapter is built around Sui transaction context, object inputs and its own natives (e.g. a shared `Clock` object); Layers would inherit object-model execution semantics it does not otherwise want | No execution, so Day 9–11 milestones slip |
| Licence | **Not Apache-2.0 today.** Current `aptos-core` is under an "Innovation-Enabling Source Code License": non-production, non-commercial internal use, expressly not for creating/launching another blockchain (mainnet, testnet, devnet, beta or alpha) outside personal non-commercial environments; each piece of code converts to Apache-2.0 four years after upload; a commercial licence can be requested (<https://github.com/aptos-labs/aptos-core/blob/main/LICENSE>) | Apache-2.0 (<https://github.com/MystenLabs/sui>) | No licence exposure, and no product |
| Build weight / monorepo | Large Rust monorepo; Layers would compile a subset of its crates but still track its toolchain, feature flags and internal dependency graph | Also a large Rust monorepo with the same tracking burden, plus a framework rewrite | Zero build weight, zero progress |
| Upgrade cadence risk | High if tracked loosely: no semver, internal APIs change with Aptos releases, security fixes arrive as new revisions to re-pin and re-test. Mitigated only by pinning and deliberate upgrades (see Security review) | Same structural risk | Risk avoided by not shipping |
| Precedent embedders | Initia embeds the Aptos MoveVM in a non-Aptos chain via its own fork/bindings (<https://raw.githubusercontent.com/initia-labs/movevm/main/README.md>) — proof the embedding pattern works technically. Note Initia's own MoveVM is Business Source License 1.1, not Apache-2.0 (<https://raw.githubusercontent.com/initia-labs/movevm/main/LICENSE>), so it is a technical precedent, not a licence clearance | Sui's VM is primarily embedded by Sui itself; fewer third-party-chain precedents found in this spike | None |
| Tooling now | Aptos CLI gives `aptos move compile`, `aptos move test` and `aptos move prove` today (<https://aptos-labs.github.io/move-book/cli-develop.html>); official Linux install: <https://aptos.dev/build/cli/install-cli/install-cli-linux> | Sui CLI exists, but for the object dialect our modules are not written in | Modules stay uncompiled |

## Decision

**Adopt Aptos Move as the Layers dialect and toolchain, pinned to one full
git revision, with framework address `0x1` (`layers = "0x1"` in
`move/Move.toml`) as a placeholder to confirm at genesis — subject to one
hard legal gate below.**

Rationale, in order of weight:

1. **Dialect fit decides the engineering.** The five framework modules are
   already Aptos-dialect global-storage Move. Sui would force a framework
   rewrite (objects, `UID`, transfer/share/freeze, new tests, new state
   layout) for no product benefit Layers needs in 30 days.
2. **Tooling exists now.** The Aptos CLI compiles, tests and can formally
   verify (`aptos move prove`, with its external prover dependencies) the
   modules as written, so Day 3's first compile and Day 9's execution target
   are reachable.
3. **Embedding is proven possible** by a non-Aptos chain (Initia), so the
   Day 9 integration is an engineering task, not a research question.

**Legal gate (blocking for any public deployment, not for local study):**
the current `aptos-core` licence text, read on 31 Dec 2026, does not grant
use to launch another blockchain testnet outside personal, non-production,
non-commercial environments, and converts to Apache-2.0 only four years
after each piece of code was uploaded
(<https://github.com/aptos-labs/aptos-core/blob/main/LICENSE>). Layers is
built to raise funding, so we must not assume the internal-use grant covers
a public `layers-testnet-1`. Before any public testnet, validator release or
fundraising claim that depends on embedded Aptos code, one of these must be
true and recorded here: (a) a commercial licence from the Aptos Foundation,
(b) counsel confirms a pinned revision whose code is Apache-2.0 (by age or by
the licence in force at that revision) and that our use complies, or
(c) we switch execution to the Apache-2.0 Sui stack and pay the rewrite.
This is a legal question for counsel, not a judgement this document makes.
Local compilation/testing of our own modules and reading upstream code to
design the integration proceed meanwhile; no Aptos code is copied into this
repository by this decision.

## Consequences

- Move modules stay Aptos-dialect; `move/README.md`'s "reference dialect"
  becomes the chosen dialect.
- The node takes a git dependency with no semver. Upgrades are deliberate,
  reviewed, re-pinned events — never automatic.
- Framework address `0x1` remains a placeholder. It is privileged (coin
  initialize/mint and validator-set management check `signer == @layers`),
  so genesis must decide who or what can sign for it, or whether those
  operations move behind capability resources before public testnet.
- Caller-supplied `now_secs` in `agent_account` and `identity` must be
  replaced by chain time from the node/framework timestamp native; a caller
  must never control the daily-window or expiry clock.
- Events are defined but not emitted; emission waits on the framework event
  API/native chosen during integration.
- The licence gate above sits on the critical path to public testnet
  (roadmap Day 16), alongside Kwame's approval and servers. It should be
  started early because it is not in our control.

## Day 9 integration plan (Move VM executes a coin transfer)

1. **Pin and vendor-review.** Choose one `aptos-core` revision; record full
   SHA, date, licence text at that revision, and the exact crates taken.
   Decide adapter vs runtime: try `aptos-vm` first for gas/natives; fall
   back to `move-vm-runtime` with Layers' own session handling if Aptos
   framework assumptions (account prologue/epilogue, framework modules at
   `0x1`) fight our genesis. Record which and why.
2. **State view trait.** Implement the VM's state-view/data-cache interface
   over Layers storage: read module bytecode and resources by
   (address, struct tag), stage writes in a session, commit atomically with
   the block, discard on abort. No partial writes on abort — test it.
3. **Gas metering.** Every execution runs under a gas meter paid in `tLAY`;
   define the initial schedule as provisional, cap per-transaction gas, and
   test that an infinite/expensive loop aborts out-of-gas instead of
   hanging a validator. No fee or throughput numbers are claimed until
   measured (roadmap Day 20).
4. **Natives.** Register only what the framework needs: timestamp (chain
   time, monotonic, supplied by the node — never the caller), event emission,
   signer/address helpers, and the standard-library natives the compiled
   modules actually reference. Each native is attack surface: list them,
   bound their inputs, and fuzz the ones parsing bytes.
5. **Genesis module publishing.** Framework modules are published at genesis
   at `0x1` from bytecode compiled from this repo, with the bytecode hash
   recorded in genesis/config so every validator runs identical code.
   Decide upgrade policy then (immutable for testnet, or governed upgrade);
   no silent module replacement.
6. **Transaction path.** Node verifies signature and sequence number before
   execution, constructs `&signer` only for the authenticated sender,
   executes the entry function, increments sequence on acceptance, and
   surfaces abort codes without leaking internal state.
7. **Proof for Day 9.** A coin transfer executes end to end through the real
   VM in a test: register, mint (framework), transfer, balances and total
   supply checked; abort cases (insufficient balance, unregistered
   recipient, wrong signer) leave state unchanged.

## Risks and what would reverse this decision

- **Licence refusal or silence.** If no commercial licence and no
  Apache-2.0 revision path is confirmed, embedding current Aptos code in a
  public Layers testnet is not viable; reverse to Sui (Apache-2.0) and
  rewrite, or pause public deployment. This is the single largest risk.
- **Adapter lock-in.** If `aptos-vm` forces Aptos account/framework semantics
  that conflict with Layers genesis and the lower runtime proves too much
  undocumented work, re-evaluate Sui's adapter cost honestly rather than
  sinking weeks.
- **Upstream churn.** If pinned-revision upgrades repeatedly break the build
  or a security fix cannot be taken without a large rebase, the maintenance
  cost may exceed a one-time Sui rewrite.
- **Build weight.** If compiling the pinned subset makes validator builds
  impractical on modest hardware (measured, not assumed), revisit.
- **A maintained crates.io Move VM appears** with semver and a permissive
  licence; then migrate to it and drop the git pin.

## Not yet proven

- The VM is **not embedded**. No Move code has executed in the Rust node.
- The framework modules' first compile/test result is whatever Day 3's Move
  lane reports; this document does not claim they compile.
- No gas schedule, fee level, throughput or finality number has been
  measured for Move execution on Layers.
- No native function, state view or genesis publishing path exists yet.
- Licence position is read from the public licence text only; no legal
  advice has been taken and no licence has been requested.
- Nothing here is an audit. Layers is not audited.

## Security review

### Supply-chain risk of git dependencies

A git dependency bypasses crates.io's versioning, checksum and yank
protections: whatever is at the pinned revision — including its transitive
dependencies and build scripts — compiles and runs in every validator.
Mitigations, all required before the dependency lands:

- **Pin a full 40-character revision** (`rev = "<full sha>"`), never a
  branch or tag that can move. Record the SHA and licence in this document.
- **Commit `Cargo.lock`** and build with `--locked` in CI/release so the
  whole transitive graph is fixed and reviewable; any lockfile change is a
  reviewed diff.
- **Vendor review before first use:** read the diff surface we actually
  depend on (crates taken, build scripts, native/FFI code, network/file
  access), check for unexpected `build.rs` behaviour, and confirm the
  licence of every crate taken, not just the repo root.
- **No floating updates.** Upgrades are explicit re-pins with changelog/
  commit review, full test run, and a note in the daily log; security fixes
  upstream trigger a prompt, deliberate re-pin.
- **Reproducible inputs:** toolchain version pinned, release builds from a
  clean checkout of a tagged commit, no secrets or validator keys in the
  repo or build environment.

### Move module risks to check at first compile

- **Privileged framework signer.** `coin::initialize`, `coin::mint` and
  validator-set management trust `signer == @layers` (`0x1` placeholder).
  Confirm nobody can obtain that signer in production paths; prefer
  capability resources that can be held, rotated and revoked.
- **Global-storage addressing.** Every `borrow_global`/`borrow_global_mut`
  must read the intended owner's address, with the signer checked against
  it — the classic Aptos-dialect authorization bug is borrowing from an
  address the caller does not control.
- **Caller-controlled time.** `agent_account::execute` and
  `identity::is_valid` take `now_secs`; until chain time replaces it, an
  agent could reset its daily window by lying about the time. Treat as a
  known critical-severity design gap until fixed, even on testnet.
- **Supply invariant.** `total_supply` must always equal the sum of stores
  plus vaults; mint/burn/merge/extract paths and arithmetic overflow
  (Move aborts on overflow, but abort-vs-wrap must be tested at `u64`
  boundaries) need negative tests.
- **Unbounded vectors.** Agent allowlists and identity records grow without
  bound; each entry is scanned linearly. Cap sizes or price the growth in
  gas before public testnet, or a user can make their own account (or a
  shared resource) expensive for everyone to touch.
- **Test-only code leakage.** `create_signer_for_testing` and `#[test]`
  helpers must never be reachable in production bytecode; verify the
  published genesis bytecode excludes test code.
- **Events and observability.** Until events emit, off-chain indexers
  cannot reconstruct transfers reliably; do not let the explorer guess.
- **Identity commitments.** Salted hashes only, no raw personal data;
  check minimum commitment length and that record types cannot be spoofed
  across subjects (subject-only grant/revoke).

## Sources

- Aptos licence (read 31 Dec 2026): <https://github.com/aptos-labs/aptos-core/blob/main/LICENSE>
- Sui repository / Apache-2.0: <https://github.com/MystenLabs/sui>
- Sui object model: <https://docs.sui.io/develop/objects>
- Aptos CLI Move commands: <https://aptos-labs.github.io/move-book/cli-develop.html>
- Aptos CLI Linux install: <https://aptos.dev/build/cli/install-cli/install-cli-linux>
- Initia MoveVM (Aptos MoveVM embedding precedent): <https://raw.githubusercontent.com/initia-labs/movevm/main/README.md>
- Initia MoveVM licence (BSL 1.1): <https://raw.githubusercontent.com/initia-labs/movevm/main/LICENSE>
- crates.io reservations/old types: <https://crates.io/crates/move-compiler/0.0.0>,
  <https://crates.io/crates/move-core-types/0.0.3>
