// Day 5: ed25519 signed transactions + dry-run preview.
// Signing bytes must mirror the Rust canonical encoding v1 byte-for-byte;
// the known-answer vector below is hardcoded so any drift breaks loudly.
import { test } from "node:test";
import assert from "node:assert/strict";
import { generateKeyPairSync, verify as cryptoVerify } from "node:crypto";
import {
  LayersClient,
  LayersRpcError,
  MAX_U64,
  buildSigningBytes,
  validateTransactionFields,
  createEd25519Signer,
  signTransaction,
  signWithSigner,
  validateDryRunResult,
} from "../src/index.js";

const RPC_URL = "http://127.0.0.1:8080/rpc";
const SENDER = "0x" + "ab".repeat(32);
const OWNED = { kind: "owned", objectId: "0x" + "11".repeat(32), version: "5", digest: "0x" + "cd".repeat(32) };
const SHARED = { kind: "shared", objectId: "0x" + "22".repeat(32), initialSharedVersion: "2", mutable: true };

function hex(bytes) {
  return Buffer.from(bytes).toString("hex");
}

// Fixed input: default network, sender ab*32, sequence 7, gas 1000,
// payload 010203, one owned + one shared input.
const VECTOR_TX = { sender: SENDER, sequence: 7, gas: 1000, payload: "0x010203", objectInputs: [OWNED, SHARED] };
// domain | 10000000 "layers-testnet-1" | sender | seq u64LE | gas u64LE |
// 03000000 010203 | 02000000 | 00 owned... | 01 shared... mutable=01
const VECTOR_HEX =
  "4c61796572733a3a5369676e65645472616e73616374696f6e3a3a7631" +
  "10000000" + "6c61796572732d746573746e65742d31" +
  "ab".repeat(32) +
  "0700000000000000" + "e803000000000000" +
  "03000000" + "010203" +
  "02000000" +
  "00" + "11".repeat(32) + "0500000000000000" + "cd".repeat(32) +
  "01" + "22".repeat(32) + "0200000000000000" + "01";

test("buildSigningBytes matches the hardcoded known-answer vector", () => {
  const bytes = buildSigningBytes(VECTOR_TX);
  assert.equal(bytes.length, 223);
  assert.equal(hex(bytes), VECTOR_HEX);
  // Uint8Array payload and BigInt sequence/gas encode identically.
  assert.equal(
    hex(buildSigningBytes({ ...VECTOR_TX, sequence: 7n, gas: 1000n, payload: Uint8Array.of(1, 2, 3) })),
    VECTOR_HEX,
  );
  // Uppercase sender/object ids normalize before encoding.
  assert.equal(
    hex(buildSigningBytes({ ...VECTOR_TX, sender: "0x" + "AB".repeat(32) })),
    VECTOR_HEX,
  );
});

test("signing bytes are boundary-unambiguous (payload/network splits differ)", () => {
  const base = { sender: SENDER, sequence: 0, gas: 0, objectInputs: [] };
  // Shifting a byte between payload and the following count field, or
  // splitting the same byte stream differently across network/payload,
  // must not collide: length prefixes separate every variable field.
  const a = hex(buildSigningBytes({ ...base, payload: "0x0102" }));
  const b = hex(buildSigningBytes({ ...base, payload: "0x01", objectInputs: [] }));
  assert.notEqual(a, b);
  const c = hex(buildSigningBytes({ ...base, networkName: "layers-testnet-1x", payload: "0x" }));
  const d = hex(buildSigningBytes({ ...base, networkName: "layers-testnet-1", payload: "0x78" })); // "x"
  assert.notEqual(c, d);
  // Sequence/gas are fixed-width: (1, 256) vs (256, 1) differ.
  assert.notEqual(
    hex(buildSigningBytes({ ...base, sequence: 1, gas: 256, payload: "0x" })),
    hex(buildSigningBytes({ ...base, sequence: 256, gas: 1, payload: "0x" })),
  );
  // Mutable flag and input kind tags are part of the encoding.
  assert.notEqual(
    hex(buildSigningBytes({ ...VECTOR_TX, objectInputs: [OWNED, { ...SHARED, mutable: false }] })),
    VECTOR_HEX,
  );
});

test("buildSigningBytes rejects invalid fields, including duplicate objects", () => {
  const valid = { sender: SENDER, sequence: 0, gas: 0, payload: "0x", objectInputs: [] };
  for (const fields of [
    undefined,
    null,
    { ...valid, sender: "0x1234" },
    { ...valid, sender: undefined },
    { ...valid, sequence: -1 },
    { ...valid, sequence: 1.5 },
    { ...valid, sequence: "7" }, // decimal strings rejected for signing inputs
    { ...valid, sequence: Number.MAX_SAFE_INTEGER + 1 },
    { ...valid, gas: MAX_U64 + 1n },
    { ...valid, gas: -1n },
    { ...valid, payload: undefined },
    { ...valid, payload: "010203" }, // missing 0x
    { ...valid, payload: "0x010" }, // odd-length hex
    { ...valid, payload: "0xzz" },
    { ...valid, payload: [1, 2, 3] }, // plain array is not Uint8Array
    { ...valid, networkName: "" },
    { ...valid, networkName: 42 },
    { ...valid, unknownField: 1 }, // unknown fields must not go unsigned
    { ...valid, objectInputs: [OWNED, { ...SHARED, objectId: OWNED.objectId }] }, // duplicate id
    { ...valid, objectInputs: [OWNED, OWNED] },
  ]) {
    assert.throws(() => buildSigningBytes(fields), LayersRpcError);
  }
  // u64 extremes are accepted.
  assert.ok(buildSigningBytes({ ...valid, sequence: MAX_U64, gas: MAX_U64 }).length > 0);
  assert.deepEqual(validateTransactionFields(valid).objectInputs, []);
});

function generatedKeypair() {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const spki = publicKey.export({ type: "spki", format: "der" });
  return { publicKey, privateKey, publicKeyHex: "0x" + spki.subarray(spki.length - 32).toString("hex") };
}

test("signTransaction signs with node:crypto and verifies; sender derived from key", () => {
  const { publicKey, privateKey, publicKeyHex } = generatedKeypair();
  const fields = { sequence: 3, gas: 500, payload: "0xdeadbeef", objectInputs: [OWNED] };
  const signed = signTransaction(fields, privateKey);
  assert.equal(signed.sender, publicKeyHex); // provisional sender rule
  assert.equal(signed.publicKey, publicKeyHex);
  assert.equal(signed.networkName, "layers-testnet-1");
  assert.equal(signed.sequence, 3n);
  assert.equal(signed.gas, 500n);
  assert.equal(signed.payload, "0xdeadbeef");
  assert.match(signed.signature, /^0x[0-9a-f]{128}$/);
  const signingBytes = buildSigningBytes({ ...fields, sender: publicKeyHex });
  assert.equal(
    cryptoVerify(null, signingBytes, publicKey, Buffer.from(signed.signature.slice(2), "hex")),
    true,
  );
  // Tampered payload does not verify against the same signature.
  const tampered = buildSigningBytes({ ...fields, sender: publicKeyHex, payload: "0xdeadbee0" });
  assert.equal(
    cryptoVerify(null, tampered, publicKey, Buffer.from(signed.signature.slice(2), "hex")),
    false,
  );
  // Explicit matching sender also works; PKCS8 DER (bytes and hex) too.
  const der = privateKey.export({ type: "pkcs8", format: "der" });
  for (const key of [der, new Uint8Array(der), "0x" + der.toString("hex")]) {
    assert.equal(signTransaction({ ...fields, sender: publicKeyHex }, key).signature, signed.signature);
  }
});

test("signTransaction rejects sender/key mismatch and bad keys", () => {
  const { privateKey } = generatedKeypair();
  const fields = { sender: SENDER, sequence: 0, gas: 0, payload: "0x" };
  assert.throws(() => signTransaction(fields, privateKey), /Sender\/key mismatch/);
  const { privateKey: rsaKey } = generateKeyPairSync("rsa", { modulusLength: 2048 });
  assert.throws(() => signTransaction({ sequence: 0, gas: 0, payload: "0x" }, rsaKey), LayersRpcError);
  for (const badKey of [undefined, null, "not-a-key", "0x1234", new Uint8Array([1, 2, 3])]) {
    assert.throws(() => createEd25519Signer(badKey), LayersRpcError);
  }
});

test("signWithSigner supports external signers and enforces the sender rule", async () => {
  const { publicKey, privateKey, publicKeyHex } = generatedKeypair();
  const reference = createEd25519Signer(privateKey);
  assert.equal(reference.publicKey, publicKeyHex);

  // Async signer returning hex, sender derived from signer.publicKey.
  const asyncSigner = {
    publicKey: publicKeyHex,
    sign: async (bytes) => "0x" + Buffer.from(reference.sign(bytes)).toString("hex"),
  };
  const signed = await signWithSigner({ sequence: 1, gas: 10, payload: Uint8Array.of(9) }, asyncSigner);
  assert.equal(signed.sender, publicKeyHex);
  assert.equal(
    cryptoVerify(
      null,
      buildSigningBytes({ sender: publicKeyHex, sequence: 1, gas: 10, payload: "0x09" }),
      publicKey,
      Buffer.from(signed.signature.slice(2), "hex"),
    ),
    true,
  );

  // Signer without a public key: explicit sender required, publicKey null.
  const anonymous = { sign: (bytes) => reference.sign(bytes) };
  const anonSigned = await signWithSigner(
    { sender: publicKeyHex, sequence: 1, gas: 10, payload: "0x09" },
    anonymous,
  );
  assert.equal(anonSigned.publicKey, null);
  await assert.rejects(
    () => signWithSigner({ sequence: 1, gas: 10, payload: "0x09" }, anonymous),
    LayersRpcError,
  );

  // Mismatch is rejected before the signer is ever called.
  let called = false;
  await assert.rejects(
    () =>
      signWithSigner(
        { sender: SENDER, sequence: 1, gas: 10, payload: "0x09" },
        { publicKey: publicKeyHex, sign: () => { called = true; return new Uint8Array(64); } },
      ),
    /Sender\/key mismatch/,
  );
  assert.equal(called, false);

  // Bad signer shapes and bad signatures are rejected.
  await assert.rejects(() => signWithSigner({ sequence: 1, gas: 1, payload: "0x" }, null), LayersRpcError);
  await assert.rejects(
    () => signWithSigner({ sender: SENDER, sequence: 1, gas: 1, payload: "0x" }, { sign: () => new Uint8Array(32) }),
    LayersRpcError,
  );
});

// Day 5 dry-run preview. No RPC exists yet: mocked fetch only.
function mockFetch(result) {
  const calls = [];
  const fetchImpl = async (url, options) => {
    const request = JSON.parse(options.body);
    calls.push({ url, request });
    return {
      ok: true,
      status: 200,
      json: async () => ({ jsonrpc: "2.0", id: request.id, result }),
    };
  };
  return { fetchImpl, calls };
}

const DRY_RUN_OK = {
  success: true,
  gasUsed: 42,
  selectedCoinObjects: [{ objectId: "0x" + "44".repeat(32), balance: "150000000" }],
  objectInputs: [OWNED, SHARED],
  expectedEffects: {
    created: [{ objectId: "0x" + "55".repeat(32), version: "1", digest: "0x" + "66".repeat(32) }],
    mutated: [{ objectId: OWNED.objectId, version: "6", digest: "0x" + "77".repeat(32) }],
    deleted: [{ objectId: "0x" + "88".repeat(32), version: "3" }],
  },
};

test("dryRun/previewMoveCall return the validated effects preview", async () => {
  const { fetchImpl, calls } = mockFetch(DRY_RUN_OK);
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const input = {
    sender: SENDER,
    entryFunction: `${SENDER}::coin::transfer`,
    objectInputs: [OWNED, SHARED],
    maxGasUnits: 1000,
  };
  const preview = await client.dryRun(input);
  assert.equal(calls[0].request.method, "layers_dryRun");
  assert.deepEqual(calls[0].request.params.objectInputs, [OWNED, SHARED]);
  assert.equal(preview.success, true);
  assert.equal(preview.gasUsed, 42);
  assert.equal(preview.abortCode, null);
  assert.deepEqual(preview.selectedCoinObjects, [
    { objectId: "0x" + "44".repeat(32), balance: 150000000n },
  ]);
  assert.deepEqual(preview.objectInputs, [OWNED, SHARED]);
  assert.deepEqual(preview.expectedEffects.created, [
    { objectId: "0x" + "55".repeat(32), version: "1", digest: "0x" + "66".repeat(32) },
  ]);
  assert.deepEqual(preview.expectedEffects.deleted, [
    { objectId: "0x" + "88".repeat(32), version: "3", digest: null },
  ]);
  assert.deepEqual(await client.previewMoveCall(input), preview);
});

test("dryRun decodes abort codes above 2^53 as BigInt", async () => {
  const failing = {
    ...DRY_RUN_OK,
    success: false,
    abortCode: "9007199254740993", // 2^53 + 1
    expectedEffects: { created: [], mutated: [], deleted: [] },
  };
  const preview = validateDryRunResult(failing, { maxGasUnits: 1000 });
  assert.equal(typeof preview.abortCode, "bigint");
  assert.equal(preview.abortCode, 9007199254740993n);
  assert.equal(
    validateDryRunResult({ ...failing, abortCode: MAX_U64.toString() }).abortCode,
    MAX_U64,
  );
  assert.equal(validateDryRunResult({ ...failing, abortCode: null }).abortCode, null);
});

test("validateDryRunResult rejects malformed previews", () => {
  const bad = [
    null,
    "ok",
    { ...DRY_RUN_OK, success: "true" },
    { ...DRY_RUN_OK, gasUsed: -1 },
    { ...DRY_RUN_OK, abortCode: "3" }, // abortCode on success
    { ...DRY_RUN_OK, success: false }, // abortCode missing on failure
    { ...DRY_RUN_OK, success: false, abortCode: 3 }, // JSON number, must be string
    { ...DRY_RUN_OK, success: false, abortCode: "18446744073709551616" }, // above u64
    { ...DRY_RUN_OK, selectedCoinObjects: [{ objectId: "0x1234", balance: "1" }] },
    { ...DRY_RUN_OK, selectedCoinObjects: [{ objectId: OWNED.objectId, balance: 100 }] }, // number balance
    { ...DRY_RUN_OK, selectedCoinObjects: [{ objectId: OWNED.objectId, balance: "0" }] }, // zero coin
    {
      ...DRY_RUN_OK,
      selectedCoinObjects: [
        { objectId: OWNED.objectId, balance: "1" },
        { objectId: OWNED.objectId, balance: "2" },
      ],
    }, // duplicate coin
    { ...DRY_RUN_OK, objectInputs: undefined },
    { ...DRY_RUN_OK, objectInputs: [OWNED, OWNED] }, // duplicate input
    { ...DRY_RUN_OK, expectedEffects: undefined },
    { ...DRY_RUN_OK, expectedEffects: { created: [], mutated: [] } }, // missing deleted
    {
      ...DRY_RUN_OK,
      expectedEffects: {
        created: [{ objectId: OWNED.objectId, version: "1" }], // created needs digest
        mutated: [],
        deleted: [],
      },
    },
    {
      ...DRY_RUN_OK,
      expectedEffects: {
        created: [{ objectId: OWNED.objectId, version: "1", digest: OWNED.digest }],
        mutated: [],
        deleted: [{ objectId: OWNED.objectId, version: "2" }],
      },
    }, // same object in two categories
    { ...DRY_RUN_OK, unexpected: true },
  ];
  for (const result of bad) {
    assert.throws(() => validateDryRunResult(result), LayersRpcError);
  }
  // gasUsed above the caller's cap is rejected.
  assert.throws(() => validateDryRunResult(DRY_RUN_OK, { maxGasUnits: 41 }), LayersRpcError);
});

test("dryRun rejects invalid inputs before any network call", async () => {
  const { fetchImpl, calls } = mockFetch(DRY_RUN_OK);
  const client = new LayersClient({ rpcUrl: RPC_URL, fetchImpl });
  const valid = { sender: SENDER, entryFunction: `${SENDER}::coin::transfer`, maxGasUnits: 100 };
  for (const input of [
    { ...valid, sender: "0x1234" },
    { ...valid, entryFunction: `${SENDER}::coin::9bad` },
    { ...valid, maxGasUnits: 0 },
    { ...valid, objectInputs: [OWNED, OWNED] },
    undefined,
  ]) {
    await assert.rejects(() => client.dryRun(input), LayersRpcError);
  }
  assert.equal(calls.length, 0);
});
