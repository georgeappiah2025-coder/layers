# Layers Validator Runbook

Operating rules for Layers testnet validators. Testnet prototype only:
`layers-testnet-1`, `tLAY` has no value, nothing here is audited, and no
mainnet step may be taken from this document without a separate decision,
a real validator set, legal review and Kwame's approval.

## Key inventory

| Key | Purpose | Where it lives |
|---|---|---|
| Validator signing key | Signs consensus votes/blocks (ed25519 planned, roadmap Day 4) | Validator host only, offline backup |
| Node identity key | Peer-to-peer identity | Validator host only |
| Operator admin key | Validator set / parameter changes, if any | Offline, separate from validator host |
| Faucet key | Sends testnet `tLAY` drips | Separate service, never on a validator |

Rules:
- Generate keys offline or on the validator host itself, once key
  generation is implemented. Agents never generate, see or transmit real
  validator private keys.
- Private keys and mnemonics never go in the repo, genesis, chat, tickets
  or logs. Genesis contains public keys only.
- Placeholder public keys in the Day 1 genesis template must be replaced
  before any network with real processes starts.
- One key, one job: a compromised faucet key must not be able to validate,
  and a validator key must not control funds or admin actions.

## Backups

- Back up validator keys encrypted, offline, in at least two places.
- Back up node data before every upgrade; a backup that has never been
  restored is a hope, not a backup. Test restores on a spare directory.
- Record for each backup: date, node version, git commit, network name and
  block height. Never record the key material itself in that index.

## Start and stop

- Start validators one at a time, checking logs and health after each.
- Stop gracefully (SIGTERM, wait for clean exit). Never kill -9 a validator
  except to prevent greater harm, and treat its data as suspect afterwards.
- After any restart, confirm network name, version and height before
  declaring the validator healthy:
  `python3 node/localnet/healthcheck.py http://127.0.0.1:8080/rpc`
  once RPC exists.

## Upgrades

1. Read the release notes and confirm the new binary's version and commit.
2. Back up keys and data; verify the backup opens.
3. Upgrade one validator, restart it, and watch it rejoin and keep up.
4. Only then upgrade the next. Never upgrade all five at once.
5. If the upgraded validator forks, lags or crashes, stop the rollout,
   roll that one validator back to the previous pinned binary and data
   backup, and report before trying again.
6. Keep every validator on a recorded version; mixed versions are a
   deliberate test condition, never an accident.

## Monitoring (minimum)

- Process up/down and restart count per validator.
- Block height and time since last block, per validator; alert on divergence
  between validators, not just on one node being down.
- Peer count, disk usage, memory and log errors.
- Faucet balance and drip rate, separately from validator health.

## Incidents

**Validator down.** Check process, logs, disk and clock first. Restart once
gracefully. If it crash-loops, leave it down and report; four honest
validators are better than five with one corrupting state.

**Lagging or forked node.** Compare height and latest block hash across
validators. Do not copy another validator's data directory over it as a
shortcut unless the recovery procedure for the current version explicitly
allows it; resync from peers or restore its own backup.

**Network partition.** If validators split into groups that cannot see each
other, do not force finality or edit genesis to "fix" it. Restore
connectivity, let sampling converge, and record what happened.

**Key compromise suspected.** Stop the validator, preserve logs, and treat
the key as burned. A replacement key means a validator-set change through
the agreed governance path, not quietly swapping a file. Rotate any other
key that shared the host.

**Secret committed to git.** Assume it is public forever: revoke/rotate the
key first, then clean history. Deleting the file in a later commit is not
a fix.

**Disk full.** Stop the node gracefully before the filesystem corrupts
state, free space or expand the volume, verify data integrity on restart,
and add disk alerting before resuming normal operation.

## Public testnet gate (roadmap Day 15–16)

Before any public testnet validator starts: placeholder keys replaced,
genesis checksums identical across validators, backups restore-tested,
monitoring and alerts live, upgrade and rollback rehearsed locally, RPC
served from non-validator nodes, and Kwame's approval recorded. Until then,
everything stays local.
