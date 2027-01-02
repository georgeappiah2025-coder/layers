# Layers transaction pool — admission design (Day 5)

Written Day 5 (2 January 2027). Testnet prototype only
(`layers-testnet-1`, `tLAY` no value, not audited). This documents the
pool as implemented today: transaction pool with ed25519 domain-separated
canonical signing, `verify_strict`, sequence + object-version conflict
checks, admission counters and invariant negative tests (roadmap Day 5;
invariants 1, 2 and 11 in `docs/INVARIANTS.md`). It applies the Day 3
Rust Core improvement (canonical domain-separated signing bytes,
`verify_strict` at admission), the Day 4 Rust Core improvement (ordered
admission pipeline with reservation indexes and a counter per rejection
reason) and the Day 3/4 Node/DevOps improvement (admission counters from
day one).

Design principle, from Day 4 research: pool admission is a validity gate,
not storage. Consensus orders already-admissible transactions; it never
votes on transactions already known invalid. Admission and execution are
separate gates — a transaction can be admissible to the pool and still
abort in the Move VM.

## Admission pipeline (in order)

Checks run cheapest-and-most-decisive first, and every rejection
increments exactly one counter (see Counters). A transaction that fails
any step is not stored and reserves nothing.

| Step | Check | Rejects when | Why here |
|---|---|---|---|
| 1 | Signature: rebuild canonical signing bytes v1 (below) from the submitted fields and `verify_strict` against the sender public key | Signature invalid, weak/small-order key, malleable encoding | Nothing else in the transaction can be trusted until the sender is authenticated (invariant 2). `verify_strict`, not plain `verify`: validators must agree exactly on which signatures are valid, so lenient edge cases are a consensus-divergence risk |
| 2 | Sequence / replay: sender sequence against the account's committed sequence and sequences already reserved in the pool | Sequence already executed or already reserved by a different transaction (stale/replay); sequence gaps beyond the pool's lookahead, if configured | Replay must be impossible (invariant 1). Admission may accept a future sequence, but only the exact next sequence is releasable to consensus/execution, which increments it — that increment is what makes replay impossible |
| 3 | Duplicate / equivocation: same sender + sequence already in the pool | Byte-identical resubmission is a duplicate (rejected, no double-reservation); same sender + sequence with different contents is equivocation (rejected) | One (sender, sequence) slot holds at most one transaction, so the pool never has to choose between two signed versions at execution time |
| 4 | Owned-object reservation: each owned object input `(object_id, object_version)` against versions already reserved by pooled transactions | Another pooled transaction already reserves that object at that version (conflict), or the version is stale against committed state | Two transactions spending the same owned object version cannot both execute; reserving at admission turns a certain execution failure into a cheap admission rejection (invariant 11). Shared objects are not reserved this way — see below |
| 5 | Capacity + counters: pool size / per-sender limits, then record admission | Pool full or per-sender cap reached | Bounds memory under flood; counters make congestion and flooding visible from day one |

On admission the pool stores the transaction and its reservations
(sender-sequence slot, owned-object versions). Reservations are released
when the transaction executes, is evicted, or is superseded by committed
state advancing past it (e.g. its sequence or an object version is no
longer current). Release must be total: a leaked reservation permanently
blocks that sequence/object, which is a liveness bug, so negative tests
cover release paths as well as rejection paths.

### Shared objects

Shared-object inputs are tagged as shared in the signing bytes and are
**not** exclusively reserved by the pool: by definition many transactions
may reference one shared object, and ordering them is consensus's job
(Day 8, 5-validator Snowman between real processes). The pool only checks
shared inputs are well-formed and unique within the transaction
(invariant 11). Move code must still authorise every shared-object call
by sender/capability — anyone can reference a shared object.

## Canonical signing bytes v1

The signature covers exactly these bytes, in this order. Fixed widths and
length prefixes everywhere: no field boundary is ever ambiguous, so no
two different transactions can produce the same signing bytes.

| # | Field | Encoding |
|---|---|---|
| 1 | Domain separator | Literal ASCII `Layers::SignedTransaction::v1` (no length prefix; it is a constant) |
| 2 | Network name | u32 little-endian byte length, then UTF-8 bytes (e.g. `layers-testnet-1`) |
| 3 | Sender | 32-byte ed25519 public key (see provisional sender rule) |
| 4 | Sequence | u64 little-endian |
| 5 | Gas budget (`max gas units`) | u64 little-endian |
| 6 | Payload | u32 little-endian byte length, then payload bytes (entry/call encoding; opaque to the pool) |
| 7 | Object inputs | u32 little-endian count, then per input: 1-byte tag (`0` = owned, `1` = shared), 32-byte object ID, u64 little-endian object version |

Rules:

- The domain separator versions the format: any change to this layout is
  `v2` with a new domain string, never a silent reinterpretation of v1.
- Network name inside the signed bytes means a signature made for one
  network is invalid on another, even with the same keys (see Threat
  notes).
- Object inputs are signed, so nobody can swap which object versions a
  signed transaction spends after the fact.
- Decoding must reject trailing bytes, unknown tags, duplicate object
  inputs and lengths that overrun the buffer — no panics on arbitrary
  bytes (fuzz target 1 in `docs/INVARIANTS.md`).

## Provisional sender rule

For now, **sender = the 32-byte ed25519 public key itself**. There is no
separate address derivation, account registry lookup or key rotation yet:
the key that verifies the signature is the sender identity the sequence
is tracked under, and the identity Move `TxContext` will see. This is a
deliberate prototype simplification, recorded here so nobody mistakes it
for the final account model. When addresses are introduced (hash of
public key, multisig, rotation), the signing-bytes version must bump,
because field 3's meaning changes.

## Counters

Admission counters exist from day one (Day 3/4 Node/DevOps improvement),
in the same spirit as the node `vm` status output: pool size (pending
gauge), admitted total, and rejected total broken down by bounded reason
labels — one per pipeline step (bad signature, stale/replayed sequence,
duplicate, equivocation, object-version conflict, capacity). Reason
labels are a fixed enum, never free text from the transaction, so counter
cardinality stays bounded. Pool growth and the rejection mix are the
earliest congestion and flood signals; expiry/eviction counters join when
expiry exists.

## What the pool does NOT do yet

Stated plainly so nobody builds on an assumption the code does not meet:

- **No persistence.** The pool is in-memory; a restart drops pooled
  transactions and reservations. Storage is Day 6; until then a restart
  means clients resubmit (safe: sequence checks make resubmission
  idempotent-or-duplicate, never double-execution).
- **No networking or gossip.** Transactions enter through the local node
  only. Peer discovery/gossip design is Day 7; a transaction admitted by
  one validator is not yet disseminated to others.
- **No balance or gas-payment check.** Admission does not verify the
  sender can pay the gas budget — there is no execution or fee market
  yet (VM embedding is Day 9). A signed-but-unpayable transaction can
  occupy a pool slot today; balance-covering-max-gas becomes an admission
  check when balances are readable by the node.
- **No expiry by time.** Pooled transactions do not age out on a clock;
  they leave by execution, eviction under capacity pressure, or committed
  state moving past them. Time-based expiry (and its counter) is future
  work — until then, capacity bounds are the only flood backstop besides
  per-sender limits.
- **No shared-object ordering.** As above: consensus, Day 8.
- **No execution.** The pool admits and orders candidates; nothing here
  runs Move code or moves tLAY.

## Threat notes

- **Flood / resource exhaustion.** Bounded by total capacity and
  per-sender caps, with signature verification first so unauthenticated
  garbage costs one verify and no storage. Counters distinguish a flood
  (capacity rejections, one sender dominating) from honest congestion.
  Residual risk: validly signed spam from many fresh keys is only
  bounded by total capacity until gas-payment checks exist — another
  reason the balance check must land with execution.
- **Equivocation.** Same sender + sequence, different contents: the pool
  keeps the first admitted and rejects the second. Open question for the
  coordinator: is the rejected equivocating transaction retained as
  evidence (for future slashing/accountability design), or dropped after
  counting? Today: count it; retaining signed equivocation evidence is
  cheap and cannot be reconstructed later, so this lane recommends
  retaining it in a bounded evidence buffer when persistence lands
  (Day 6) — decision needed before then.
- **Replay across networks.** Prevented by construction: the domain
  separator fixes the message type and version, and the length-prefixed
  network name is inside the signed bytes, so a `layers-testnet-1`
  signature does not verify under any other network name. Replay within
  the network is prevented by sequence increment at execution plus
  pool-side sequence reservation (invariant 1).
- **Signature malleability / weak keys.** `verify_strict` rejects
  small-order public keys and non-canonical encodings that plain verify
  would accept; every validator applying the same strict rule is what
  keeps admission decisions identical across the set.
- **Object-version races.** Owned-object reservation means the second
  spender of one object version is rejected at admission instead of
  aborting at execution; the loser resubmits against the new version.
  Shared objects remain a contention boundary by design (the agent vault
  is shared; identity registries are owned for exactly this reason).
