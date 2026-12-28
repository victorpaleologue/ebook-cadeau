// eBook Cadeau partner protocol v2 (docs/api.md §4) for Node ≥ 18, without a dependency.
// Self-check against the published vectors: `node ebc-partner.mjs --check`.
import { createHash, createHmac, createPrivateKey, createPublicKey, randomBytes, sign, timingSafeEqual } from 'node:crypto';
import { readFileSync } from 'node:fs';

const sha256 = (data) => createHash('sha256').update(data).digest('hex');
const mac = (key, text) => createHmac('sha256', key).update(text).digest();
const deriveKey = (secret, purpose) => mac(secret, `ebc-key-v2:${purpose}`);
export const keyId = (secret) => mac(secret, 'ebc-key-id-v2').toString('hex').slice(0, 16);
const lines = (...parts) => ['ebc-sign-v2', ...parts].join('\n');
const same = (hexA, bytes) => {
  const a = Buffer.from(hexA, 'hex');
  return a.length === bytes.length && timingSafeEqual(a, bytes);
};

export class EbcPartner {
  // secrets: the signing one first, then any other accepted one. myHost: the host of your
  // own endpoints. ed25519Seed: "ebc_ed_…" once your public key is registered.
  constructor({ partnerId, secrets, myHost, coreHost, ed25519Seed }) {
    Object.assign(this, { partnerId, secrets, myHost, coreHost, ed25519Seed });
  }

  // Headers of a request to the core. `path` includes the query string.
  sign(method, path, body, now = Math.floor(Date.now() / 1000), nonce = randomBytes(16).toString('hex')) {
    const hash = sha256(body);
    const rest = [this.partnerId, this.coreHost.toLowerCase(), method.toUpperCase(), path, hash, String(now), nonce];
    let id, signature;
    if (this.ed25519Seed) {
      const der = Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), Buffer.from(this.ed25519Seed.slice(7), 'hex')]);
      const key = createPrivateKey({ key: der, format: 'der', type: 'pkcs8' });
      const raw = createPublicKey(key).export({ format: 'der', type: 'spki' }).subarray(-32);
      id = sha256(`ebc-key-id-v2:ebc_pk_${raw.toString('hex')}`).slice(0, 16);
      signature = `ed25519=${sign(null, Buffer.from(lines('partner-request', id, ...rest)), key).toString('hex')}`;
    } else {
      id = keyId(this.secrets[0]);
      signature = `hmac-sha256=${mac(deriveKey(this.secrets[0], 'partner-request'), lines('partner-request', id, ...rest)).toString('hex')}`;
    }
    return { 'X-EBC-Partner': this.partnerId, 'X-EBC-Key': id, 'X-EBC-Timestamp': String(now), 'X-EBC-Nonce': nonce, 'X-EBC-Signature': signature, 'X-EBC-Content-SHA256': hash };
  }

  // Checks a message of the core. purpose: 'link-request', 'licence-request' or 'webhook'.
  // headers: lower-case names (Node's req.headers). useOnce(nonce, until) must resolve to
  // false when the nonce was already seen (a unique key in your database or cache).
  async verify(purpose, method, path, body, headers, useOnce, now = Math.floor(Date.now() / 1000)) {
    const window = purpose === 'webhook' ? 300 : 60;
    const [partner, id, ts, nonce, signature] = ['partner', 'key', 'timestamp', 'nonce', 'signature']
      .map((name) => String(headers[`x-ebc-${name}`] ?? '').trim());
    const secret = this.secrets.find((s) => keyId(s) === id);
    if (partner !== this.partnerId || !secret || !/^(0|[1-9][0-9]{0,11})$/.test(ts)
      || Math.abs(now - Number(ts)) > window || !/^[A-Za-z0-9_-]{16,64}$/.test(nonce)
      || !/^hmac-sha256=[0-9a-fA-F]{64}$/.test(signature)) return false;
    const text = lines(purpose, id, partner, this.myHost.toLowerCase(), method, path, sha256(body), ts, nonce);
    return same(signature.slice(12), mac(deriveKey(secret, purpose), text)) && await useOnce(nonce, Number(ts) + window + 1);
  }

  // Checks the parameters of the activation page (docs/api.md §4.3).
  verifyRedirect(searchParams, now = Math.floor(Date.now() / 1000)) {
    const values = ['ebc_gift', 'ebc_order', 'ebc_ts', 'ebc_key', 'ebc_sig'].map((name) => searchParams.getAll(name));
    if (values.some((v) => v.length !== 1 || /[\x00-\x1f\x7f]/.test(v[0]))) return false;
    const [gift, order, ts, id, signature] = values.map((v) => v[0]);
    const secret = this.secrets.find((s) => keyId(s) === id);
    const age = now - Number(ts);
    if (!secret || !/^[0-9]{1,12}$/.test(ts) || age > 900 || age < -60 || !/^[0-9a-fA-F]{64}$/.test(signature)) return false;
    return same(signature, mac(deriveKey(secret, 'redirect'), lines('redirect', id, this.partnerId, this.myHost.toLowerCase(), gift, order, ts)));
  }
}

if (process.argv[2] === '--check') {
  // Published test keys: the service refuses them.
  const secrets = ['ebc_sk_8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01'];
  const ed25519Seed = 'ebc_ed_9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60';
  const common = { partnerId: 'septante', secrets, myHost: 'store.example', coreHost: 'ebk.example' };
  const args = ['POST', '/api/partner/v1/gifts', '{"order_ref":"ORD-1"}', 1800000000, '3f2a9c5e7b1d4860a1b2c3d4e5f60718'];
  const shared = new EbcPartner(common).sign(...args);
  const signed = new EbcPartner({ ...common, ed25519Seed }).sign(...args);
  const vectors = readFileSync(new URL('../tests/vectors.txt', import.meta.url), 'utf8').trim().split('\n');
  const redirect = new URL(vectors[4].slice('redirect: '.length)).searchParams;
  const store = new EbcPartner(common);
  const ok = vectors[0] === `shared key id: ${shared['X-EBC-Key']}`
    && vectors[1] === `shared signature: ${shared['X-EBC-Signature']}`
    && vectors[2] === `ed25519 key id: ${signed['X-EBC-Key']}`
    && vectors[3] === `ed25519 signature: ${signed['X-EBC-Signature']}`
    && store.verifyRedirect(redirect, 1800000900) && !store.verifyRedirect(redirect, 1800000901);
  console.log(ok ? 'ok' : 'MISMATCH');
  process.exit(ok ? 0 : 1);
}
