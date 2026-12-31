# Sui Move spike

Prototype built 31 December 2026 to test switching Layers from Aptos Move
to Sui Move. See `docs/SUI-SWITCH-INVESTIGATION.md` for the full findings.

- `sources/tlay.move` — tLAY coin via one-time witness and TreasuryCap (42 lines, vs 204 for the Aptos-dialect coin).
- `sources/agent_vault.move` — shared-object agent vault with per-transaction and daily limits, allowlist, owner pause/withdraw (137 lines, vs 215).
- `tests/agent_vault_tests.move` — 3 test_scenario tests.

Verified with sui 1.86.1 (testnet): `sui move build --warnings-are-errors`
clean, `sui move test` 3/3 pass. Build used a locally extracted Sui framework
because the implicit framework git clone hangs through the build VM proxy;
see Move.toml.
