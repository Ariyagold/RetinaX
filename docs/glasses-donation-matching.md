# Glasses Donation Matching (Privacy-Preserving)

## Problem

Donated glasses often go unused because matching donated prescriptions to people who need them usually requires exposing prescriptions.

## Safe Matching Design

Match on binned prescription ranges, not raw prescriptions.

1. **Canonicalize** each eye to sphere/cylinder/axis/add values.
2. **Bin** values into coarse tolerances (example: sphere/cylinder in 0.25D steps, axis in 10 degree buckets, add in 0.25D steps). Tolerances are selected so a match is optically plausible.
3. **Compute a one-way match key** per eye: `HMAC-SHA256(server_secret, normalized_bin_values)`. Publish only the key + tolerance metadata, never the raw prescription.
4. **Match** donations to requests by equal key (or adjacent-key search for configurable tolerance). The matcher learns "compatible bin", not the person's actual prescription.
5. **Consent & reveal**: when a match exists, notify both sides through existing contact/consent flows. Only after explicit consent do parties share shipment/fit details.

Safety properties:
- No raw prescription numbers, no patient identity, no on-chain storage.
- Keys are one-way and scoped by a secret; public lists cannot be reversed into exact prescriptions.
- Coarse bins provide k-anonymity; bins below a minimum count are suppressed.
- All data is synthetic in the prototype; production would require consent, retention limits, and audit.

## Prototype

`scripts/glasses_match_demo.py` runs an off-chain prototype on synthetic data. It prints only bin keys and match results (no raw prescriptions).

```sh
python3 scripts/glasses_match_demo.py
```
