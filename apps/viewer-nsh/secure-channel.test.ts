import { expect, test } from "nsh/test";
import {
  clientFinish,
  hexToBytes,
  parseSealedLine,
  sealedLine,
  setRandomSource,
  StreamSealer,
  toHex,
} from "./catalog/secure-channel";

const VEC = {
  spk: "03a107bff3ce10be1d70dd18e74bc09967e4d6309ba50d5f1ddc8664125531b8",
  sig: "b8d0ff5fadcb9f47824759df315d852be7ee5483c7f16dc9d3853604bb6134ffc545adf1fd57b517bc084589c0e62df4c8637dad9ee084b374bae31f6d365e0f",
  clientXk: "358072d6365880d1aeea329adf9121383851ed21a28e3b75e965d0d2cd166254",
  serverXk: "79a631eede1bf9c98f12032cdeadd0e7a079398fc786b88cc846ec89af85a51a",
  kC2s: "dadcc9dd549eace6797cf9f0e9a6716ed8b9d789dcc5c4cbfd058c0634aaa69c",
  kS2c: "b5fd58db06e436bb0b3070e44b52d8a733e97e615b251763216871aab95ceb41",
  c2sFrame1:
    "00000000000000018b799614f1525fccb77713ef3b7deb426d95ee162f9ea66bd70fbab35b6550577ee7fbbe2a6f786d2a8269ec94b872ed699c93dea0ca0d66",
  s2cFrame1:
    "00000000000000011a4e46222f43ad16b566b2b078c137a28264d7818f8452227040f6f1c350ab87ee63f09d49ccb8f8c6755b3d3c190d04b997",
};

function fixed(start: number): Uint8Array {
  const bytes = new Uint8Array(32);
  for (let i = 0; i < 32; i += 1) bytes[i] = start + i;
  return bytes;
}

function helloFromVector() {
  const clientSecret = fixed(32);
  const nc = fixed(160);
  const ns = fixed(192);
  const hello = {
    nc,
    ns,
    xk: hexToBytes(VEC.serverXk),
    spk: hexToBytes(VEC.spk),
    sig: hexToBytes(VEC.sig),
  };
  return { clientSecret, nc, ns, hello };
}

test("vendored bundle derives the exact session keys the Rust host derives", () => {
  setRandomSource(null);
  const { clientSecret, nc, ns, hello } = helloFromVector();
  const { keys } = clientFinish(clientSecret, { nc, xk: hexToBytes(VEC.clientXk) }, hello, null);
  expect(toHex(keys.c2s)).toBe(VEC.kC2s);
  expect(toHex(keys.s2c)).toBe(VEC.kS2c);
});

test("vendored bundle seals frame #1 byte-for-byte like the Rust host", () => {
  setRandomSource(null);
  const { clientSecret, nc, ns, hello } = helloFromVector();
  const { keys } = clientFinish(clientSecret, { nc, xk: hexToBytes(VEC.clientXk) }, hello, null);
  const sealer = new StreamSealer(keys.c2s);
  const frame = sealer.seal(
    new TextEncoder().encode('{"command":"pair","args":{},"token":"a"}'),
  );
  expect(toHex(frame)).toBe(VEC.c2sFrame1);

  const echo = new StreamSealer(keys.s2c);
  const frame2 = echo.seal(new TextEncoder().encode('{"ok":true,"result":{"token":"b"}}'));
  expect(toHex(frame2)).toBe(VEC.s2cFrame1);
});

test("vendored bundle accepts a pinned matching key and rejects a mismatching pin", () => {
  setRandomSource(null);
  const { clientSecret, nc, hello } = helloFromVector();
  const pinned = hexToBytes(VEC.spk);
  const ok = clientFinish(clientSecret, { nc, xk: hexToBytes(VEC.clientXk) }, hello, pinned);
  expect(toHex(ok.spk)).toBe(VEC.spk);
  expect(() =>
    clientFinish(
      clientSecret,
      { nc, xk: hexToBytes(VEC.clientXk) },
      hello,
      new Uint8Array(32).fill(9),
    ),
  ).toThrow("pinned key");
});

test("vendored bundle rejects a tampered ServerHello signature", () => {
  setRandomSource(null);
  const { clientSecret, nc, hello } = helloFromVector();
  const tampered = { ...hello, sig: hexToBytes(VEC.sig) };
  tampered.sig[0] ^= 1;
  expect(() =>
    clientFinish(clientSecret, { nc, xk: hexToBytes(VEC.clientXk) }, tampered, null),
  ).toThrow();
});

test("vendored bundle round-trips sealed lines and rejects malformed envelopes", () => {
  setRandomSource(null);
  const { clientSecret, nc, hello } = helloFromVector();
  const { keys } = clientFinish(clientSecret, { nc, xk: hexToBytes(VEC.clientXk) }, hello, null);
  const tx = new StreamSealer(keys.c2s);
  const rx = new StreamSealer(keys.c2s);
  const plaintext = new TextEncoder().encode('{"command":"getCatalog","args":{}}\n');
  const line = sealedLine(tx.seal(plaintext));
  const opened = rx.open(parseSealedLine(line)!);
  expect(new TextDecoder().decode(opened)).toBe('{"command":"getCatalog","args":{}}\n');
  for (const broken of ["null", "[]", "true", '{"e":"***"}', "broken"]) {
    expect(parseSealedLine(broken)).toBeNull();
  }
});
