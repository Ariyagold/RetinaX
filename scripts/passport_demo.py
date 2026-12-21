#!/usr/bin/env python3
import base64
import hashlib
import hmac
import json
from datetime import datetime, timedelta, timezone


def b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode().rstrip("=")


def canonical(payload: dict) -> bytes:
    return json.dumps(payload, separators=(",", ":"), sort_keys=True).encode()


def issue_passport(prescription: dict, issuer: str, issued_at: datetime, valid_for_days: int, secret: bytes) -> dict:
    if valid_for_days < 1:
        raise ValueError("validity must be at least 1 day")
    payload = {
        "type": "RetinaXVisionPassport",
        "version": 1,
        "issuer": issuer,
        "issued_at": issued_at.isoformat().replace("+00:00", "Z"),
        "expires_at": (issued_at + timedelta(days=valid_for_days)).isoformat().replace("+00:00", "Z"),
        "prescription": prescription,
    }
    signature = b64(hmac.new(secret, canonical(payload), hashlib.sha256).digest())
    return {**payload, "verification": {"method": "hmac-sha256-demo", "signature": signature}}


def verify_passport(passport: dict, secret: bytes, now: datetime) -> tuple[bool, str]:
    required = ["type", "version", "issuer", "issued_at", "expires_at", "prescription", "verification"]
    for field in required:
        if field not in passport:
            return False, f"missing field: {field}"
    if passport["type"] != "RetinaXVisionPassport" or passport["version"] != 1:
        return False, "unsupported passport"
    payload = {k: passport[k] for k in ["type", "version", "issuer", "issued_at", "expires_at", "prescription"]}
    expected = b64(hmac.new(secret, canonical(payload), hashlib.sha256).digest())
    if not hmac.compare_digest(expected, passport["verification"].get("signature", "")):
        return False, "invalid signature"
    expires_at = datetime.fromisoformat(passport["expires_at"].replace("Z", "+00:00"))
    if now >= expires_at:
        return False, "expired"
    return True, "valid"


def main() -> None:
    secret = b"demo-issuer-key"
    issued_at = datetime(2026, 12, 20, 12, 0, 0, tzinfo=timezone.utc)
    prescription = {
        "lens_type": "glasses",
        "right_eye": {"sphere": "-1.25", "cylinder": "-0.50", "axis": "90", "add": "0.00"},
        "left_eye": {"sphere": "-1.00", "cylinder": "-0.25", "axis": "80", "add": "0.00"},
    }

    passport = issue_passport(prescription, issuer="RetinaX Clinic Demo", issued_at=issued_at, valid_for_days=7, secret=secret)
    print("=== ISSUED PASSPORT ===")
    print(json.dumps(passport, indent=2))

    ok, reason = verify_passport(passport, secret, now=issued_at + timedelta(days=2))
    print("\n=== CHECK (within validity) ===")
    print({"ok": ok, "reason": reason})

    ok, reason = verify_passport(passport, secret, now=issued_at + timedelta(days=8))
    print("\n=== CHECK (after expiry) ===")
    print({"ok": ok, "reason": reason})


if __name__ == "__main__":
    main()
