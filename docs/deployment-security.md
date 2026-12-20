# Deployment Security

This document describes the least-privilege deployment procedure for RetinaX
contracts. The goal is to ensure the deployer key never retains permanent admin
access after initialization completes.

## Overview

Soroban contracts are initialized with an admin address that controls
privileged operations (user management, provider verification, error log
clearing). A compromised admin key puts the entire contract at risk.

The secure deployment workflow uses a **temporary deployer key** for the
one-time deployment and initialization, then proposes a two-step handoff to a
**permanent admin key** stored in a hardware wallet or multi-signature account.
The permanent admin must accept the proposal before it controls the contract.

## Key Ceremony

### 1. Generate the permanent admin key

Create the permanent admin keypair on a secure, air-gapped machine or
hardware wallet. Record the public address only.

```bash
# Example using soroban CLI on an air-gapped machine
soroban keys generate permanent-admin
soroban keys address permanent-admin
# -> GBXXX...  (the permanent admin public address)
```

Store the secret key in a hardware wallet or encrypted vault. It should
never exist on the deployment machine.

### 2. Generate a temporary deployer key

On the deployment machine, create a disposable keypair used only for this
deployment session.

```bash
soroban keys generate deployer-tmp
soroban keys address deployer-tmp
```

Fund the deployer key with enough XLM to cover deployment fees.

### 3. Deploy and propose the handoff

Use the `--admin` flag to deploy, initialize, and propose the handoff:

```bash
./scripts/deploy.sh testnet vision_records --admin GBXXX...
```

Or use the Makefile target:

```bash
ADMIN_ADDRESS=GBXXX... make deploy-secure
```

The script supports the two-step admin handoff for `access_control`, `staking`,
`vision_records`, and `zk_verifier`. The script will:
1. Build and deploy the WASM binary using the deployer key.
2. Initialize the contract with the deployer as temporary admin.
3. Call `propose_admin` to nominate the permanent address.
4. Print an `accept_admin` command for the permanent admin to run.

For contracts without the two-step admin functions, the script skips the
handoff and reports that the deployer remains admin. The deployment descriptor
records `admin_handoff_status` as `proposed`, `already_admin`, `unsupported`, or
`not_requested`; `proposed` does not mean the new admin has accepted yet.

### 4. Accept and verify the handoff

Run the command printed by the deployment script using an identity that holds
the permanent admin key. It has this form:

```bash
soroban contract invoke \
    --id <CONTRACT_ID> \
    --source permanent-admin \
    --network testnet \
    -- \
    accept_admin --new_admin <PERMANENT_ADMIN_ADDRESS>
```

Then confirm the new admin is active:

```bash
soroban contract invoke \
    --id <CONTRACT_ID> \
    --network testnet \
    -- \
    get_admin
```

The output must show the permanent admin address, not the deployer. Until this
acceptance call succeeds, the deployer remains the active admin.

### 5. Destroy the deployer key

After verifying the transfer, remove the temporary deployer key from the
deployment machine:

```bash
soroban keys rm deployer-tmp
```

## Manual deployment (without `--admin`)

If you run `deploy.sh` without `--admin`, a single contract is deployed but
**not initialized**. For a contract supporting the two-step handoff, initialize
and nominate the permanent admin manually:

```bash
# Initialize with deployer as temp admin
soroban contract invoke \
    --id <CONTRACT_ID> \
    --source deployer-tmp \
    --network testnet \
    -- \
    initialize --admin <DEPLOYER_ADDRESS>

# Propose the permanent admin
soroban contract invoke \
    --id <CONTRACT_ID> \
    --source deployer-tmp \
    --network testnet \
    -- \
    propose_admin \
    --current_admin <DEPLOYER_ADDRESS> \
    --new_admin <PERMANENT_ADMIN_ADDRESS>

# Accept using the permanent admin identity
soroban contract invoke \
    --id <CONTRACT_ID> \
    --source permanent-admin \
    --network testnet \
    -- \
    accept_admin --new_admin <PERMANENT_ADMIN_ADDRESS>
```

## Mainnet checklist

Before deploying to mainnet:

- [ ] Permanent admin key generated on air-gapped hardware.
- [ ] Deployer key is a fresh, single-use keypair.
- [ ] Deployment uses `--admin` or the equivalent manual two-step handoff.
- [ ] `get_admin` returns the permanent admin address post-deployment.
- [ ] Deployer key deleted from all machines after successful transfer.
- [ ] Deployment record saved in `deployments/` and updated after acceptance.
