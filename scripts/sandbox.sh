#!/bin/bash
# RetinaX local sandbox (#644)
#
# One command from a clean checkout to a readable record:
#
#   ./scripts/sandbox.sh
#
# 1. Starts a local Stellar network (stellar/quickstart in Docker) unless one
#    is already answering on $RETINAX_RPC_URL.
# 2. Creates and funds a sandbox deployer identity.
# 3. Builds and deploys the core stack with scripts/deploy.sh (`local stack`).
# 4. Registers fictional demo providers and patients in vision_records and
#    writes demo records for them.
# 5. Reads one record back as its patient and prints it.
#
# All demo people are obviously fictional ("Demo Patient Alpha", ...); their
# record hashes are SHA-256 digests of placeholder text, not clinical data.
#
# Options:
#   --stop       Stop the local network container and exit.
#   --no-network Do not start a network; use the one at $RETINAX_RPC_URL.
#
# Environment:
#   RETINAX_CLI      `stellar` (default) or `soroban`
#   RETINAX_RPC_URL  RPC of the local network (default http://localhost:8000/rpc)
#
# Requires: Docker, the stellar CLI, Rust with the wasm32-unknown-unknown
# target, curl. See docs/onboarding/dev-environment.md.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

CLI="${RETINAX_CLI:-stellar}"
RPC_URL="${RETINAX_RPC_URL:-http://localhost:8000/rpc}"
NETWORK="local"
DEPLOYER="retinax-sandbox"
START_NETWORK=1

for arg in "$@"; do
    case "$arg" in
        --stop)
            "$CLI" container stop "$NETWORK"
            exit 0
            ;;
        --no-network) START_NETWORK=0 ;;
        -h|--help)
            sed -n '2,29p' "$0" | sed 's/^# \{0,1\}//'
            exit 0
            ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1
            ;;
    esac
done

step() { printf '\n==> %s\n' "$*"; }
die() { echo "ERROR: $*" >&2; exit 1; }

require() {
    command -v "$1" >/dev/null 2>&1 || die "$1 is required. $2"
}

rpc_healthy() {
    curl -fsS -X POST "$RPC_URL" -H 'Content-Type: application/json' \
        -d '{"jsonrpc":"2.0","id":1,"method":"getHealth"}' 2>/dev/null | grep -q '"healthy"'
}

invoke() {
    local source="$1" contract="$2"
    shift 2
    "$CLI" contract invoke --id "$contract" --source "$source" --network "$NETWORK" -- "$@"
}

demo_identity() {
    local name="$1"
    "$CLI" keys generate "$name" --network "$NETWORK" --fund --overwrite >/dev/null 2>&1 \
        || "$CLI" keys fund "$name" --network "$NETWORK" >/dev/null
    "$CLI" keys address "$name"
}

placeholder_hash() {
    printf 'retinax-sandbox:%s' "$1" | sha256sum | cut -d' ' -f1
}

# ── Prerequisites ────────────────────────────────────────────────────────────

step "Checking prerequisites"
require "$CLI" "Install it with: cargo install --locked stellar-cli"
require cargo "Install Rust from https://rustup.rs"
require curl "Install curl with your package manager."
if ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
    die "the wasm32-unknown-unknown target is missing. Run: rustup target add wasm32-unknown-unknown"
fi

# ── Local network ────────────────────────────────────────────────────────────

if rpc_healthy; then
    step "Using the local network already running at $RPC_URL"
elif [ "$START_NETWORK" -eq 1 ]; then
    require docker "The local network runs in Docker: https://docs.docker.com/get-docker/"
    step "Starting a local Stellar network (stellar/quickstart)"
    "$CLI" container start "$NETWORK"
    printf 'Waiting for RPC at %s ' "$RPC_URL"
    for _ in $(seq 1 90); do
        if rpc_healthy; then break; fi
        printf '.'
        sleep 2
    done
    echo
    rpc_healthy || die "the local network did not become healthy. Check: $CLI container logs $NETWORK"
else
    die "no network is answering at $RPC_URL (started with --no-network)"
fi

# ── Deployer and stack ───────────────────────────────────────────────────────

step "Creating and funding the sandbox deployer '$DEPLOYER'"
ADMIN=$(demo_identity "$DEPLOYER")
echo "Deployer: $ADMIN"

step "Deploying the core stack"
RETINAX_CLI="$CLI" RETINAX_SOURCE="$DEPLOYER" ./scripts/deploy.sh "$NETWORK" stack

STACK_FILE="deployments/${NETWORK}_stack.json"
[ -f "$STACK_FILE" ] || die "$STACK_FILE was not written by deploy.sh"
VISION_RECORDS=$(sed -n 's/.*"vision_records": *"\([^"]*\)".*/\1/p' "$STACK_FILE" | head -n1)
[ -n "$VISION_RECORDS" ] || die "no vision_records ID in $STACK_FILE"
echo "vision_records: $VISION_RECORDS"

# ── Demo data (fictional) ────────────────────────────────────────────────────

step "Creating fictional demo providers and patients"
# vision_records Role codes: Patient = 1, Optometrist = 3, Ophthalmologist = 4.
declare -A PEOPLE=(
    [demo-optometrist]="3|Dr. Demo Optometrist (fictional)"
    [demo-ophthalmologist]="4|Dr. Demo Ophthalmologist (fictional)"
    [demo-patient-alpha]="1|Demo Patient Alpha (fictional)"
    [demo-patient-beta]="1|Demo Patient Beta (fictional)"
)
declare -A ADDR=()
for name in demo-optometrist demo-ophthalmologist demo-patient-alpha demo-patient-beta; do
    ADDR[$name]=$(demo_identity "$name")
    IFS='|' read -r role label <<< "${PEOPLE[$name]}"
    invoke "$DEPLOYER" "$VISION_RECORDS" register_user \
        --caller "$ADMIN" --user "${ADDR[$name]}" --role "$role" --name "$label" >/dev/null
    printf '  %-22s %s  %s\n' "$name" "${ADDR[$name]}" "$label"
done

step "Writing demo records"
add_record() {
    local provider="$1" patient="$2" type="$3" note="$4"
    invoke "$provider" "$VISION_RECORDS" add_record \
        --caller "${ADDR[$provider]}" \
        --patient "${ADDR[$patient]}" \
        --provider "${ADDR[$provider]}" \
        --record_type "$type" \
        --data_hash "$(placeholder_hash "$note")" | tr -d '"'
}
RECORD_ID=$(add_record demo-optometrist demo-patient-alpha Examination "alpha-routine-eye-exam")
add_record demo-optometrist demo-patient-alpha Prescription "alpha-demo-lens-prescription" >/dev/null
add_record demo-ophthalmologist demo-patient-beta Diagnosis "beta-demo-diagnosis" >/dev/null
echo "Wrote 3 records. First record ID: $RECORD_ID"

# ── Read it back ─────────────────────────────────────────────────────────────

step "Reading record $RECORD_ID as Demo Patient Alpha"
invoke demo-patient-alpha "$VISION_RECORDS" get_record \
    --caller "${ADDR[demo-patient-alpha]}" --record_id "$RECORD_ID"

cat <<EOF

Sandbox ready.
  Network:         $NETWORK ($RPC_URL)
  Contract IDs:    $STACK_FILE
  Signing keys:    $DEPLOYER, demo-optometrist, demo-ophthalmologist,
                   demo-patient-alpha, demo-patient-beta

Try:
  $CLI contract invoke --id $VISION_RECORDS --source demo-patient-alpha --network $NETWORK -- \\
    get_patient_records --patient ${ADDR[demo-patient-alpha]}

Stop the network with: ./scripts/sandbox.sh --stop
EOF
