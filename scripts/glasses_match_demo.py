#!/usr/bin/env python3
import hashlib
import hmac


TOL = {"sphere": 0.25, "cylinder": 0.25, "axis": 10, "add": 0.25}
SECRET = b"demo-matching-secret"


def quantize(value: float, step: float) -> int:
    return int(round(value / step))


def axis_bin(axis: int, step: int = 10) -> int:
    # Axis wraps at 180 degrees; normalize into coarse bins.
    a = int(axis) % 180
    return int(round(a / step)) % (180 // step)


def eye_key(eye: dict) -> str:
    normalized = {
        "sphere": quantize(float(eye["sphere"]), TOL["sphere"]),
        "cylinder": quantize(float(eye["cylinder"]), TOL["cylinder"]),
        "axis": axis_bin(int(eye["axis"]), TOL["axis"]),
        "add": quantize(float(eye.get("add", 0.0)), TOL["add"]),
    }
    msg = "|".join(f"{k}={normalized[k]}" for k in ["sphere", "cylinder", "axis", "add"]).encode()
    return hmac.new(SECRET, msg, hashlib.sha256).hexdigest()[:16]


def rx_key(rx: dict) -> tuple[str, str]:
    return eye_key(rx["right_eye"]), eye_key(rx["left_eye"])


def match(donations: list[dict], requests: list[dict]) -> list[dict]:
    index = {}
    for d in donations:
        index.setdefault(rx_key(d["rx"]), []).append(d["id"])
    out = []
    for r in requests:
        for d_id in index.get(rx_key(r["rx"]), []):
            out.append({"request": r["id"], "donation": d_id, "match_key": rx_key(r["rx"])})
    return out


def main() -> None:
    # Synthetic data only. Raw prescriptions stay local; only keys are shown.
    donations = [
        {"id": "donation-A", "rx": {"right_eye": {"sphere": -1.25, "cylinder": -0.50, "axis": 90, "add": 0.0},
                                     "left_eye":  {"sphere": -1.00, "cylinder": -0.25, "axis": 80, "add": 0.0}}},
        {"id": "donation-B", "rx": {"right_eye": {"sphere": +2.00, "cylinder": -0.75, "axis": 10, "add": 1.5},
                                     "left_eye":  {"sphere": +2.25, "cylinder": -0.50, "axis": 170, "add": 1.5}}},
        {"id": "donation-C", "rx": {"right_eye": {"sphere": -3.00, "cylinder": 0.00, "axis": 0, "add": 0.0},
                                     "left_eye":  {"sphere": -2.75, "cylinder": 0.00, "axis": 0, "add": 0.0}}},
    ]
    requests = [
        {"id": "request-1", "rx": {"right_eye": {"sphere": -1.20, "cylinder": -0.50, "axis": 92, "add": 0.0},   # matches A (within tolerance)
                                   "left_eye":  {"sphere": -1.10, "cylinder": -0.25, "axis": 84, "add": 0.0}}},
        {"id": "request-2", "rx": {"right_eye": {"sphere": +2.00, "cylinder": -0.75, "axis": 12, "add": 1.5},  # matches B
                                   "left_eye":  {"sphere": +2.25, "cylinder": -0.50, "axis": 168, "add": 1.5}}},
        {"id": "request-3", "rx": {"right_eye": {"sphere": -4.00, "cylinder": -1.00, "axis": 45, "add": 0.0},  # no match
                                   "left_eye":  {"sphere": -4.00, "cylinder": -1.00, "axis": 45, "add": 0.0}}},
    ]

    print("=== DONATION KEYS (no raw prescriptions published) ===")
    for d in donations:
        print({"donation": d["id"], "right_eye_key": rx_key(d["rx"])[0], "left_eye_key": rx_key(d["rx"])[1]})

    print("\n=== MATCHES ===")
    matches = match(donations, requests)
    for m in matches:
        print(m)
    if not any(m["request"] == "request-3" for m in matches):
        print({"request": "request-3", "donation": None, "reason": "no compatible donation within tolerance"})


if __name__ == "__main__":
    main()
