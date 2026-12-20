# Vision Health Passport

## Goal

Give a traveler a minimal, verifiable prescription bundle they can show to a foreign optician. The bundle is issued by a provider, can be checked by someone with a phone and no wallet, and expires at a time chosen by the patient.

## Minimal Bundle

The passport contains only what an optician needs to fill a replacement lens:

- `type`: `RetinaXVisionPassport`
- `version`: `1`
- `issuer`: provider display name or clinic identifier (no on-chain address)
- `issued_at`: RFC 3339 timestamp
- `expires_at`: RFC 3339 timestamp chosen by the patient
- `prescription`: lens type and per-eye sphere/cylinder/axis/add
- `verification`: signature or verification code issued off-chain by the issuer

The bundle intentionally omits patient name, patient address, provider address, record IDs, exam notes, images, hashes, and any unrelated clinical history.

## Issue / Check / Expiry

1. **Issue**: provider reads the latest prescription values and creates a passport with `expires_at` set by the patient (for example 7 days for a trip). The issuer signs the bundle payload and gives the patient a QR/JSON copy.
2. **Check**: an optician scans the QR, reads the JSON, confirms the issuer, confirms `expires_at` is in the future, and verifies the signature/code. No wallet or chain read is required.
3. **Expiry**: after `expires_at` the verifier rejects the passport. The patient can request a new passport with a new validity window.

## Demo

`scripts/passport_demo.py` shows the full flow with synthetic data:

```sh
python3 scripts/passport_demo.py
```

The script issues a passport with a patient-selected validity window, verifies it while valid, then verifies an expired passport and rejects it.
