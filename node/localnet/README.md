# Layers Local Network — 5 Validators

Day 1 plan for running five Rust `layers-node` validators on one machine.
Testnet prototype only: `layers-testnet-1`, native coin `tLAY` (8 decimals,
no value). Networking and consensus are not implemented yet, so this is the
target layout for roadmap Day 8 (5-validator local network), not a claim
that five nodes can peer today.

## Topology

- Five validator processes, each with its own data directory, keys and ports.
- One shared genesis: every validator starts from the identical
  `genesis.json` (template in `chain/genesis.template.json`, or written by
  `layers-node init`). If genesis files differ, validators are on different
  networks and must not be expected to agree.
- Snowman-style sampling between validators once consensus lands; until
  then each node is a standalone stub.
- Public RPC, when it exists, should come from a non-validator node. Locally,
  RPC binds to localhost only.

## Provisional ports (localhost only)

| Validator | P2P (planned) | RPC (planned) | Metrics (planned) |
|---|---|---|---|
| validator-1 | 30333 | 8080 | 9090 |
| validator-2 | 30334 | 8081 | 9091 |
| validator-3 | 30335 | 8082 | 9092 |
| validator-4 | 30336 | 8083 | 9093 |
| validator-5 | 30337 | 8084 | 9094 |

These ports are a local convention to implement against, not yet opened by
the Day 1 binary. Never expose validator P2P or RPC ports to the public
internet on a laptop or home network.

## Directory layout (outside the repo)

Keep node data and keys out of git:

```text
~/layers-localnet/
  genesis.json            # identical copy for all five validators
  validator-1/
    data/                 # chain storage
    keys/                 # validator keys, generated offline, never committed
    node.log
  validator-2/ ... validator-5/
```

## Hardware

Local all-in-one development: 4 cores, 8 GB RAM and 20 GB free disk is a
reasonable starting point for five idle-to-light testnet processes. These
are planning figures, not measured requirements; publish real numbers only
after the Day 20 load test.

## Bootstrap order (once networking and consensus exist)

1. Build one pinned binary: `cargo build --release -p layers-node`.
   Record the git commit and `layers-node --version` for every validator.
   All five validators run the same version during a test.
2. Generate genesis once: `layers-node init --out ~/layers-localnet/genesis.json`.
   It refuses to overwrite, which protects a running network from an
   accidental reset.
3. Replace the five placeholder validator public keys in genesis with keys
   generated offline by each operator (see `node/validator/RUNBOOK.md`).
   Placeholder keys must never validate a network anyone relies on.
4. Copy the identical genesis into each validator's data directory and
   checksum it; all five checksums must match before starting.
5. Start validator-1 first, confirm it is up, then start validators 2–5 one
   at a time, checking logs after each start.
6. Health-check each RPC endpoint once RPC exists:
   `python3 node/localnet/healthcheck.py http://127.0.0.1:8080/rpc`
   (repeat for 8081–8084). Today this correctly reports UNHEALTHY because
   no RPC server exists yet.
7. Only after all five report the same network and advancing height is the
   local network considered up. Record finality/throughput only from
   measurement, never from expectation.

## Day 1 smoke test (what works today)

```bash
cargo run -p layers-node -- status
cargo run -p layers-node -- init --out /tmp/layers/genesis.json
cargo run -p layers-node -- run --dev   # boot-sequence stub, exits cleanly
```

`run --dev` prints the planned boot sequence and exits. It contacts no
peers and produces no blocks.
