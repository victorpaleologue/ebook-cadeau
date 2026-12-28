<?php
// eBook Cadeau partner protocol v2 (docs/api.md §4) in plain PHP ≥ 8.1, without a
// dependency. Self-check against the published vectors: `php ebc-partner.php --check`.
declare(strict_types=1);

final class EbcPartner
{
    /** @param string[] $secrets the signing secret first, then any other accepted one */
    public function __construct(
        private string $partnerId,
        private array $secrets,
        private string $myHost,             // host of your own endpoints: "store.example"
        private string $coreHost = '',      // host of the core: "ebk.example"
        private ?string $ed25519Seed = null // "ebc_ed_…" once your public key is registered
    ) {}

    private static function key(string $secret, string $purpose): string
    {
        return hash_hmac('sha256', "ebc-key-v2:$purpose", $secret, true);
    }

    public static function keyId(string $secret): string
    {
        return substr(hash_hmac('sha256', 'ebc-key-id-v2', $secret), 0, 16);
    }

    private static function lines(string $purpose, string $keyId, string ...$rest): string
    {
        return implode("\n", ['ebc-sign-v2', $purpose, $keyId, ...$rest]);
    }

    /** Headers of a request to the core. $path includes the query string. */
    public function sign(string $method, string $path, string $body, ?int $now = null, ?string $nonce = null): array
    {
        $ts = (string) ($now ?? time());
        $nonce ??= bin2hex(random_bytes(16));
        $hash = hash('sha256', $body);
        $rest = [$this->partnerId, strtolower($this->coreHost), strtoupper($method), $path, $hash, $ts, $nonce];
        if ($this->ed25519Seed !== null) {
            $pair = sodium_crypto_sign_seed_keypair(hex2bin(substr($this->ed25519Seed, 7)));
            $public = 'ebc_pk_' . bin2hex(sodium_crypto_sign_publickey($pair));
            $keyId = substr(hash('sha256', "ebc-key-id-v2:$public"), 0, 16);
            $text = self::lines('partner-request', $keyId, ...$rest);
            $signature = 'ed25519=' . bin2hex(sodium_crypto_sign_detached($text, sodium_crypto_sign_secretkey($pair)));
        } else {
            $keyId = self::keyId($this->secrets[0]);
            $text = self::lines('partner-request', $keyId, ...$rest);
            $signature = 'hmac-sha256=' . hash_hmac('sha256', $text, self::key($this->secrets[0], 'partner-request'));
        }
        return ['X-EBC-Partner' => $this->partnerId, 'X-EBC-Key' => $keyId, 'X-EBC-Timestamp' => $ts,
            'X-EBC-Nonce' => $nonce, 'X-EBC-Signature' => $signature, 'X-EBC-Content-SHA256' => $hash];
    }

    private function secretFor(string $keyId): ?string
    {
        foreach ($this->secrets as $secret) {
            if (hash_equals(self::keyId($secret), $keyId)) { return $secret; }
        }
        return null;
    }

    /**
     * Checks a message of the core. $purpose is 'link-request', 'licence-request' or
     * 'webhook'. $headers has lower-case names. $useOnce(string $nonce, int $until): bool
     * must return false when the nonce was already seen (a unique key in your database, or
     * an "add" in your cache).
     */
    public function verify(string $purpose, string $method, string $path, string $body, array $headers, callable $useOnce, ?int $now = null): bool
    {
        $now ??= time();
        $window = $purpose === 'webhook' ? 300 : 60;
        [$partner, $keyId, $ts, $nonce, $signature] = array_map(
            fn ($name) => trim((string) ($headers["x-ebc-$name"] ?? '')),
            ['partner', 'key', 'timestamp', 'nonce', 'signature']
        );
        $secret = $this->secretFor($keyId);
        if ($partner !== $this->partnerId || $secret === null
            || !preg_match('/^(0|[1-9][0-9]{0,11})$/D', $ts) || abs($now - (int) $ts) > $window
            || !preg_match('/^[A-Za-z0-9_-]{16,64}$/D', $nonce)) {
            return false;
        }
        $text = self::lines($purpose, $keyId, $partner, strtolower($this->myHost), $method, $path, hash('sha256', $body), $ts, $nonce);
        $expected = 'hmac-sha256=' . hash_hmac('sha256', $text, self::key($secret, $purpose));
        return hash_equals($expected, strtolower($signature)) && $useOnce($nonce, (int) $ts + $window + 1);
    }

    /** Checks the parameters of the activation page (docs/api.md §4.3). */
    public function verifyRedirect(array $query, ?int $now = null): bool
    {
        $now ??= time();
        foreach (['ebc_gift', 'ebc_order', 'ebc_ts', 'ebc_key', 'ebc_sig'] as $name) {
            if (!is_string($query[$name] ?? null) || preg_match('/[\x00-\x1f\x7f]/', $query[$name])) { return false; }
        }
        $secret = $this->secretFor($query['ebc_key']);
        $age = $now - (int) $query['ebc_ts'];
        if ($secret === null || !ctype_digit($query['ebc_ts']) || $age > 900 || $age < -60) { return false; }
        $text = self::lines('redirect', $query['ebc_key'], $this->partnerId, strtolower($this->myHost),
            $query['ebc_gift'], $query['ebc_order'], $query['ebc_ts']);
        return hash_equals(hash_hmac('sha256', $text, self::key($secret, 'redirect')), strtolower($query['ebc_sig']));
    }
}

if (($argv[1] ?? '') === '--check') {
    // Published test keys: the service refuses them.
    $secret = 'ebc_sk_8f0c1f5c9a7be2d4463f0f7f1c5de0a9b1c2d3e4f5061728394a5b6c7d8e9f01';
    $seed = 'ebc_ed_9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60';
    $args = ['POST', '/api/partner/v1/gifts', '{"order_ref":"ORD-1"}', 1800000000, '3f2a9c5e7b1d4860a1b2c3d4e5f60718'];
    $shared = (new EbcPartner('septante', [$secret], 'store.example', 'ebk.example'))->sign(...$args);
    $signed = (new EbcPartner('septante', [$secret], 'store.example', 'ebk.example', $seed))->sign(...$args);
    $vectors = file(__DIR__ . '/../tests/vectors.txt', FILE_IGNORE_NEW_LINES);
    $redirect = explode(': ', $vectors[4], 2)[1];
    parse_str(parse_url($redirect, PHP_URL_QUERY), $query);
    $store = new EbcPartner('septante', [$secret], 'store.example');
    $ok = $vectors[0] === "shared key id: {$shared['X-EBC-Key']}"
        && $vectors[1] === "shared signature: {$shared['X-EBC-Signature']}"
        && $vectors[2] === "ed25519 key id: {$signed['X-EBC-Key']}"
        && $vectors[3] === "ed25519 signature: {$signed['X-EBC-Signature']}"
        && $store->verifyRedirect($query, 1800000900) && !$store->verifyRedirect($query, 1800000901);
    echo $ok ? "ok\n" : "MISMATCH\n";
    exit($ok ? 0 : 1);
}
