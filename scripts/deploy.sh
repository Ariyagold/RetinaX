#!/bin/bash

# Stellar RetinaX - Contract Deployment Script
# Usage: ./scripts/deploy.sh <network> [contract|stack] [--admin <address>] [--vision-records <id>]
#
# Networks: local, testnet, futurenet, mainnet
#
# Options:
#   --admin <address>   Permanent admin address. When provided for a single
#                       contract, the script initializes the contract with the
#                       deployer as a temporary admin, proposes a two-step
#                       handoff, and prints the command for this address to accept.
#
# `stack` deploys the local core in dependency order:
#   audit -> key_manager -> identity -> access_control -> zk_verifier -> vision_records -> clinical_records
# and initializes each contract with the contract IDs deployed earlier in
# the run.
#
# Without --admin a single contract is deployed but NOT initialized. The
# caller must initialize and hand off admin separately. `stack` always
# initializes, using the deployer key as the on-chain admin.
#
# Environment:
#   RETINAX_CLI      CLI to use: `stellar` or `soroban` (default: whichever is
#                    installed, preferring `stellar`).
#   RETINAX_SOURCE   Identity that signs deployments (default: `default`).
#
# For a local network with demo data in one command, see scripts/sandbox.sh.

set -euo pipefail

NETWORK=${1:-local}
CONTRACT=${2:-vision_records}
ADMIN_ADDRESS=""
VISION_RECORDS_ID=""

# Parse optional flags
shift 2 2>/dev/null || true
while [ "$#" -gt 0 ]; do
    case "$1" in
        --admin)
            ADMIN_ADDRESS="${2:-}"
            if [ -z "$ADMIN_ADDRESS" ]; then
                echo "ERROR: --admin requires an address."
                exit 1
            fi
            shift 2
            ;;
        --vision-records)
            VISION_RECORDS_ID="${2:-}"
            if [ -z "$VISION_RECORDS_ID" ]; then
                echo "ERROR: --vision-records requires a contract ID."
                exit 1
            fi
            shift 2
            ;;
        *)
            echo "Unknown option: $1"
            exit 1
            ;;
    esac
done

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

if [ -n "${RETINAX_CLI:-}" ]; then
    CLI="$RETINAX_CLI"
elif command -v stellar >/dev/null 2>&1; then
    CLI="stellar"
elif command -v soroban >/dev/null 2>&1; then
    CLI="soroban"
else
    echo "ERROR: neither the stellar nor the soroban CLI is installed. See docs/onboarding/dev-environment.md." >&2
    exit 1
fi
SOURCE="${RETINAX_SOURCE:-default}"

DEPLOY_DIR="$ROOT_DIR/deployments"
mkdir -p "$DEPLOY_DIR"

backup_testnet_descriptor() {
    local contract_name="$1"
    local current_file="$DEPLOY_DIR/testnet_${contract_name}.json"
    local previous_file="$DEPLOY_DIR/testnet_${contract_name}_previous.json"
    if [ "$NETWORK" = "testnet" ] && [ -f "$current_file" ]; then
        cp "$current_file" "$previous_file"
        echo "Backed up testnet descriptor to: $previous_file" >&2
    fi
}

restore_testnet_descriptor() {
    local contract_name="$1"
    local current_file="$DEPLOY_DIR/testnet_${contract_name}.json"
    local previous_file="$DEPLOY_DIR/testnet_${contract_name}_previous.json"
    if [ "$NETWORK" = "testnet" ] && [ -f "$previous_file" ]; then
        cp "$previous_file" "$current_file"
        echo "Restored previous testnet descriptor: $current_file" >&2
    fi
}

verify_testnet_deployment() {
    local contract_name="$1"
    local contract_id="$2"
    if [ "$NETWORK" != "testnet" ]; then
        return 0
    fi

    if [ "$contract_name" = "vision_records" ]; then
        if ! "$CLI" contract invoke \
            --id "$contract_id" \
            --source "$SOURCE" \
            --network testnet \
            -- \
            version >/dev/null 2>&1; then
            restore_testnet_descriptor "$contract_name"
            echo "ERROR: Testnet deployment verification failed for $contract_name ($contract_id)." >&2
            return 1
        fi
    fi
    echo "Testnet deployment verified: $contract_id" >&2
}

# Core local/testnet stack. Order is fixed: each later contract is initialized
# with contract IDs captured from earlier deploys in this same run.
STACK_CONTRACTS=(audit key_manager identity access_control zk_verifier vision_records clinical_records)

resolve_deployer() {
    local deployer
    deployer=$("$CLI" keys address "$SOURCE" 2>/dev/null || true)
    if [ -z "$deployer" ]; then
        echo "ERROR: Could not resolve deployer address for identity '$SOURCE'." >&2
        exit 1
    fi
    printf '%s' "$deployer"
}

invoke_contract() {
    local contract_id="$1"
    shift
    "$CLI" contract invoke \
        --id "$contract_id" \
        --source "$SOURCE" \
        --network "$NETWORK" \
        -- \
        "$@" >&2
}

# Like invoke_contract, but prints the call's return value on stdout.
invoke_contract_output() {
    local contract_id="$1"
    shift
    "$CLI" contract invoke \
        --id "$contract_id" \
        --source "$SOURCE" \
        --network "$NETWORK" \
        -- \
        "$@"
}

supports_admin_handoff() {
    case "$1" in
        access_control|staking|vision_records|zk_verifier) return 0 ;;
        *) return 1 ;;
    esac
}

print_accept_admin_command() {
    local contract_id="$1"

    echo "The new admin must run this command to accept the handoff:"
    echo "  $CLI contract invoke --id \"$contract_id\" --source NEW_ADMIN_IDENTITY --network \"$NETWORK\" -- accept_admin --new_admin \"$ADMIN_ADDRESS\""
    echo "Replace NEW_ADMIN_IDENTITY with the Soroban identity holding the new admin key."
}

propose_admin_handoff() {
    local contract_name="$1"
    local contract_id="$2"
    local deployer="$3"

    if ! supports_admin_handoff "$contract_name"; then
        echo "Skipping admin handoff for $contract_name: this contract does not support propose_admin / accept_admin."
        ADMIN_HANDOFF_STATUS="unsupported"
        return
    fi

    if [ "$ADMIN_ADDRESS" = "$deployer" ]; then
        echo "The requested admin is already the deployer for $contract_name; no handoff is needed."
        ADMIN_HANDOFF_STATUS="already_admin"
        return
    fi

    echo "Proposing admin handoff for $contract_name to $ADMIN_ADDRESS..."
    invoke_contract "$contract_id" propose_admin \
        --current_admin "$deployer" \
        --new_admin "$ADMIN_ADDRESS"
    echo "Admin handoff proposed for $contract_name."
    print_accept_admin_command "$contract_id"
    ADMIN_HANDOFF_STATUS="proposed"
}

write_descriptor() {
    local contract_name="$1"
    local contract_id="$2"
    local wasm_path="$3"
    local linked_ids="${4:-}"
    local admin_handoff_status="${5:-not_requested}"
    local deploy_file="$DEPLOY_DIR/${NETWORK}_${contract_name}.json"

    cat > "$deploy_file" << EOF
{
    "network": "$NETWORK",
    "contract": "$contract_name",
    "contract_id": "$contract_id",
    "admin": "$ADMIN_ADDRESS",
    "deployed_at": "$(date -u +"%Y-%m-%dT%H:%M:%SZ")",
    "wasm_hash": "$(sha256sum "$wasm_path" | cut -d' ' -f1)",
    "admin_handoff_status": "$admin_handoff_status",
    "linked_contracts": {${linked_ids}}
}
EOF
    echo "Deployment info saved to: $deploy_file"
}

deploy_wasm() {
    local contract_name="$1"
    local wasm_path="target/wasm32-unknown-unknown/release/${contract_name}.wasm"

    if [ ! -f "$wasm_path" ]; then
        echo "WASM file not found: $wasm_path"
        exit 1
    fi

    echo "Deploying $contract_name to $NETWORK..." >&2
    local contract_id
    contract_id=$("$CLI" contract deploy \
        --wasm "$wasm_path" \
        --source "$SOURCE" \
        --network "$NETWORK")
    printf '%s' "$contract_id"
}

# Initialize one stack contract, passing IDs from contracts already deployed.
initialize_stack_contract() {
    local contract_name="$1"
    local contract_id="$2"
    local deployer="$3"
    local key_manager_id="$4"
    local identity_id="$5"
    local zk_verifier_id="$6"
    local vision_records_id="$7"
    local clinical_records_id="$8"
    local access_control_id="$9"
    local linked=""

    case "$contract_name" in
        audit)
            echo "Initializing audit..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer"
            ;;
        key_manager)
            if [ -z "$identity_id" ]; then
                echo "ERROR: key_manager initialization requires the identity contract ID." >&2
                exit 1
            fi
            echo "Initializing key_manager with identity $identity_id..." >&2
            invoke_contract "$contract_id" initialize \
                --admin "$deployer" \
                --identity_contract "$identity_id"
            linked="\"identity\": \"$identity_id\""
            ;;
        identity)
            echo "Initializing identity..." >&2
            invoke_contract "$contract_id" initialize --owner "$deployer"
            if [ -n "$zk_verifier_id" ]; then
                echo "Linking identity to zk_verifier $zk_verifier_id..." >&2
                invoke_contract "$contract_id" set_zk_verifier \
                    --caller "$deployer" \
                    --verifier_id "$zk_verifier_id"
                linked="\"zk_verifier\": \"$zk_verifier_id\""
            fi
            ;;
        access_control)
            echo "Initializing access_control..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer"
            ;;
        zk_verifier)
            echo "Initializing zk_verifier..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer"
            ;;
        vision_records)
            echo "Initializing vision_records..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer"
            if [ -n "$key_manager_id" ]; then
                # vision_records derives a per-record key from this root on
                # every write, so it must be a real key in key_manager.
                local root_key_id
                echo "Creating vision_records root key in key_manager $key_manager_id..." >&2
                root_key_id=$(invoke_contract_output "$key_manager_id" create_master_key \
                    --caller "$deployer" \
                    --key_type 2 \
                    --policy '{"max_uses":0,"not_before":0,"not_after":0,"allowed_ops":[]}' \
                    --rotation_interval 0 \
                    --key_bytes "$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')" | tr -d '"')
                echo "Linking vision_records to key_manager $key_manager_id..." >&2
                invoke_contract "$contract_id" set_key_manager \
                    --caller "$deployer" \
                    --manager "$key_manager_id" \
                    --root_key_id "$root_key_id"
                linked="\"key_manager\": \"$key_manager_id\""
            fi
            if [ -n "$access_control_id" ]; then
                echo "Linking vision_records to access_control $access_control_id..." >&2
                invoke_contract "$contract_id" set_access_control \
                    --admin "$deployer" \
                    --access_control "$access_control_id"
                if [ -n "$linked" ]; then
                    linked="${linked}, \"access_control\": \"$access_control_id\""
                else
                    linked="\"access_control\": \"$access_control_id\""
                fi
            fi
            if [ -n "$clinical_records_id" ]; then
                echo "Linking vision_records to clinical_records $clinical_records_id..." >&2
                invoke_contract "$contract_id" set_clinical_records_contract \
                    --admin "$deployer" \
                    --clinical_records "$clinical_records_id"
                if [ -n "$linked" ]; then
                    linked="${linked}, \"clinical_records\": \"$clinical_records_id\""
                else
                    linked="\"clinical_records\": \"$clinical_records_id\""
                fi
            fi
            ;;
        clinical_records)
            if [ -z "$vision_records_id" ]; then
                echo "ERROR: clinical_records initialization requires the vision_records contract ID." >&2
                exit 1
            fi
            echo "Initializing clinical_records with vision_records $vision_records_id..." >&2
            invoke_contract "$contract_id" initialize \
                --admin "$deployer" \
                --vision_records "$vision_records_id"
            linked="\"vision_records\": \"$vision_records_id\""
            ;;
        *)
            echo "ERROR: $contract_name is not part of the deployment stack."
            exit 1
            ;;
    esac

    printf '%s' "$linked"
}

initialize_single_contract() {
    local contract_name="$1"
    local contract_id="$2"
    local deployer="$3"

    case "$contract_name" in
        access_control)
            echo "Initializing access_control..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer"
            ;;
        clinical_records)
            if [ -z "$VISION_RECORDS_ID" ]; then
                echo "ERROR: clinical_records requires --vision-records <contract-id> when using --admin." >&2
                exit 1
            fi
            echo "Initializing clinical_records with vision_records $VISION_RECORDS_ID..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer" --vision_records "$VISION_RECORDS_ID"
            ;;
        *)
            echo "Initializing $contract_name with deployer as temporary admin..." >&2
            invoke_contract "$contract_id" initialize --admin "$deployer"
            ;;
    esac
}

deploy_single() {
    local contract_name="$1"

    backup_testnet_descriptor "$contract_name"
    echo "Deploying $contract_name to $NETWORK..."
    echo "Building contract..."
    cargo build --target wasm32-unknown-unknown --release

    local wasm_path="target/wasm32-unknown-unknown/release/${contract_name}.wasm"
    local contract_id
    contract_id=$(deploy_wasm "$contract_name")
    echo "Contract deployed: $contract_id"
    echo "DEPLOYMENT_CONTRACT_ID=$contract_id"
    verify_testnet_deployment "$contract_name" "$contract_id"

    if [ -n "$ADMIN_ADDRESS" ]; then
        local deployer
        deployer=$(resolve_deployer)

        initialize_single_contract "$contract_name" "$contract_id" "$deployer"

        propose_admin_handoff "$contract_name" "$contract_id" "$deployer"
        local admin_handoff_status="$ADMIN_HANDOFF_STATUS"
    else
        echo "NOTE: No --admin flag provided. Contract deployed but NOT initialized."
        echo "Run initialization and the two-step admin handoff separately."
        echo "See docs/deployment-security.md for the secure deployment procedure."
        local admin_handoff_status="not_requested"
    fi

    write_descriptor "$contract_name" "$contract_id" "$wasm_path" "" "$admin_handoff_status"
}

deploy_stack() {
    for name in "${STACK_CONTRACTS[@]}"; do
        backup_testnet_descriptor "$name"
    done
    echo "Deploying core stack to $NETWORK..."
    echo "Order: ${STACK_CONTRACTS[*]}"
    echo "Building contracts..."
    local build_args=()
    for name in "${STACK_CONTRACTS[@]}"; do
        build_args+=(-p "$name")
    done
    cargo build --target wasm32-unknown-unknown --release "${build_args[@]}"

    local deployer
    deployer=$(resolve_deployer)
    echo "Deployer (initializing admin): $deployer"
    if [ -n "$ADMIN_ADDRESS" ] && [ "$ADMIN_ADDRESS" != "$deployer" ]; then
        echo "NOTE: --admin is recorded as the intended permanent admin."
        echo "Stack contracts are initialized as $deployer because initialization requires that key's signature."
        echo "The script will propose handoffs where supported and print each acceptance command."
    fi

    declare -A IDS=()
    local name contract_id
    for name in "${STACK_CONTRACTS[@]}"; do
        contract_id=$(deploy_wasm "$name")
        IDS["$name"]="$contract_id"
        echo "Contract deployed: $contract_id"
        echo "DEPLOYMENT_CONTRACT_ID=$contract_id"
    done

    # Initialize only after every ID exists so later contracts receive the
    # addresses of contracts deployed earlier in STACK_CONTRACTS.
    local linked wasm_path
    for name in "${STACK_CONTRACTS[@]}"; do
        wasm_path="target/wasm32-unknown-unknown/release/${name}.wasm"
        linked=$(initialize_stack_contract \
            "$name" \
            "${IDS[$name]}" \
            "$deployer" \
            "${IDS[key_manager]:-}" \
            "${IDS[identity]:-}" \
            "${IDS[zk_verifier]:-}" \
            "${IDS[vision_records]:-}" \
            "${IDS[clinical_records]:-}" \
            "${IDS[access_control]:-}")
        local admin_handoff_status="not_requested"
        if [ -n "$ADMIN_ADDRESS" ]; then
            propose_admin_handoff "$name" "${IDS[$name]}" "$deployer"
            admin_handoff_status="$ADMIN_HANDOFF_STATUS"
        fi
        write_descriptor "$name" "${IDS[$name]}" "$wasm_path" "$linked" "$admin_handoff_status"
    done

    local summary="$DEPLOY_DIR/${NETWORK}_stack.json"
    cat > "$summary" << EOF
{
    "network": "$NETWORK",
    "admin": "$ADMIN_ADDRESS",
    "deployer": "$deployer",
    "deployed_at": "$(date -u +"%Y-%m-%dT%H:%M:%SZ")",
    "contracts": {
        "audit": "${IDS[audit]}",
        "key_manager": "${IDS[key_manager]}",
        "identity": "${IDS[identity]}",
        "access_control": "${IDS[access_control]}",
        "zk_verifier": "${IDS[zk_verifier]}",
        "vision_records": "${IDS[vision_records]}",
        "clinical_records": "${IDS[clinical_records]}"
    }
}
EOF
    echo "Stack summary saved to: $summary"
    echo "Core stack deployment complete."
}

if [ "$CONTRACT" = "stack" ]; then
    deploy_stack
else
    deploy_single "$CONTRACT"
fi
