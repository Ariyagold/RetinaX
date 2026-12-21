#!/usr/bin/env bash
#
# health_check.sh
#
# A basic health check script for a deployed Soroban contract and RPC.
# This script can be run manually or triggered by a cronjob/external monitor
# to ping the network and verify a contract is reachable and initialized.

set -euo pipefail

RPC_URL="${RPC_URL:-https://rpc-futurenet.stellar.org}"
NETWORK_PASSPHRASE="${NETWORK_PASSPHRASE:-Test SDF Future Network ; October 2022}"
CONTRACT_ID="${CONTRACT_ID:-}"

echo "Starting Health Check..."
echo "RPC URL: $RPC_URL"
echo "Target Contract: ${CONTRACT_ID:-<unset>}"

if [[ -z "$CONTRACT_ID" ]]; then
    echo "ERROR: CONTRACT_ID is required."
    exit 1
fi

CLI=""
if command -v stellar >/dev/null 2>&1; then
    CLI="stellar"
elif command -v soroban >/dev/null 2>&1; then
    CLI="soroban"
else
    echo "ERROR: stellar or soroban CLI is required to check contract state."
    exit 1
fi

# 1. Check if the RPC is reachable and responsive
echo "Checking RPC endpoint..."
response=$(curl -s --fail --max-time 10 -X POST -H 'Content-Type: application/json' \
    -d '{"jsonrpc": "2.0", "id": 1, "method": "getHealth"}' \
    "$RPC_URL") || {
    echo "ERROR: RPC endpoint is unreachable."
    exit 1
}

if echo "$response" | grep -q '"status":"healthy"'; then
    echo "RPC is healthy."
elif echo "$response" | grep -q '"jsonrpc":"2.0"'; then
    echo "RPC responded, assuming healthy for now."
else
    echo "ERROR: Unrecognized RPC health response: $response"
    exit 1
fi

# 2. Check contract state via a read-only contract call.
echo "Checking contract state via Stellar CLI..."
if ! invoke_output=$("$CLI" contract invoke \
    --id "$CONTRACT_ID" \
    --rpc-url "$RPC_URL" \
    --network-passphrase "$NETWORK_PASSPHRASE" \
    -- \
    is_initialized 2>&1); then
    echo "ERROR: Contract check failed for $CONTRACT_ID"
    echo "$invoke_output"
    exit 1
fi

echo "$invoke_output"
if echo "$invoke_output" | grep -Eq '(^|[^a-zA-Z0-9_])true([^a-zA-Z0-9_]|$)'; then
    echo "Health check completed successfully."
    exit 0
fi

echo "ERROR: Contract is not initialized."
exit 1
