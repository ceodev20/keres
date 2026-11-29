# ADR-061 — Cloud Profile Key Escrow

**Status:** Accepted  
**Date:** November 2026  
**Related:** ADR-060 (managed cloud execution), PROFILE_PORTABILITY, SECURITY, session vault (Stage 29)

---

## 1. Context

A scheduled cloud run must decrypt a profile bundle when the user's desktop is
offline. There are three possible key paths:

1. The desktop holds the only key and must be online to release it.
2. Keres stores an encrypted key envelope that the runner can open unattended.
3. A threshold split between the machine and the control plane.

The first is the strongest privacy position but breaks reliable 6:00 AM runs
when a laptop sleeps. The third is complex and still not zero-knowledge against
an operator who controls both shares. The product therefore needs an explicit,
user-visible choice.

---

## 2. Decision

Keres supports two profile encryption modes per profile group.

### Mode D — Device key (default)

- The data key is generated on the desktop and stored in the OS keyring.
- The cloud bundle is encrypted with the data key; the key envelope is sealed
  to the desktop only.
- Scheduled cloud runs require the desktop to be online to release the key.
- If the desktop is unavailable, the job is marked `needs_unlock`; it does not
  run with plaintext data.

### Mode E — Cloud escrow (opt-in)

- The user explicitly enables "Run unattended in the cloud."
- The data key is wrapped with a machine-bound secret stored by the managed
  provider and a Keres-held envelope reference.
- The runner can unwrap the key at boot without the desktop.
- The UI states the tradeoff plainly: escrow allows Keres-operated
  infrastructure to decrypt the profile data if both the envelope and machine
  secret are compromised.
- The user can revoke escrow; revocation deletes the envelope and forces the
  next run to re-sync with Mode D.

Escrow is never enabled silently and is never required for BYO nodes that the
user operates.

---

## 3. Cryptography

Reuse the established construction from the session vault and backup engine:

```text
password/secret --Argon2id(m=19MiB, t=2, p=1)--> 256-bit key
                --AES-256-GCM--> ciphertext
```

- One random salt per bundle, one random nonce per file/entry.
- Ciphertext hashes cover the ciphertext, not plaintext.
- Wrong key and tampering are indistinguishable (`CLOUD_DECRYPT_FAILED`).
- Bundle manifests are plaintext for inspection; file contents are encrypted.
- No hand-rolled cipher is introduced.

Key envelopes:

```json
{
  "mode": "device" | "escrow",
  "kdf": { "algorithm": "argon2id", "mCostKib": 19456, "tCost": 2, "pCost": 1, "saltB64": "..." },
  "nonceB64": "...",
  "wrappedKeyB64": "...",
  "createdAtMs": 0,
  "revokedAtMs": null
}
```

The envelope never contains the plaintext data key.

---

## 4. Threat model

Mode D protects against:

- control-plane database compromise
- object-storage compromise
- provider operator reading bundles

Mode D does not protect when the desktop is online and compromised, or when the
desktop keyring is unlocked and the attacker has local code execution.

Mode E protects against:

- object-storage compromise
- a single control-plane database leak
- casual provider inspection

Mode E does not make a guarantee that Keres-operated infrastructure can never
decrypt data. The UI and documentation must never claim otherwise.

---

## 5. Operational rules

- The plaintext key exists only in memory and is zeroed after use.
- Keys are never logged, never placed in job records, and never returned by the
  API.
- Key envelopes are stored separately from bundle bytes.
- Revocation deletes the envelope before deleting the bundle.
- A missing or revoked envelope produces `CLOUD_NEEDS_UNLOCK`, not a silent
  fallback to plaintext.
- Telemetry records only key mode and success/failure, never key material.

---

## 6. Acceptance criteria

- Mode D cloud runs fail closed when the desktop cannot release the key.
- Mode E runs unattended after one explicit consent action.
- Revoking escrow makes the next run require re-sync.
- Bundle and envelope tampering produce the same decrypt error.
- No key material appears in logs, job records, error responses, or telemetry.
