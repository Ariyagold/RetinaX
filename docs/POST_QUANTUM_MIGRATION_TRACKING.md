# Tracking Issue: Full Post-Quantum Migration for RetinaX ZK Verification

- **Status**: In Progress / Phase 1 Complete
- **Assigned Domain**: Security & Zero-Knowledge Cryptography (`contracts/zk_verifier`, `sdk/zk_prover`)
- **Related Issue**: #266
- **Architecture Reference**: [`docs/post-quantum-zk-research.md`](post-quantum-zk-research.md)

---

## 1. Problem Statement & Threat Model

The `zk_verifier` smart contract currently evaluates Zero-Knowledge Succinct Non-Interactive Arguments of Knowledge (zk-SNARKs) based on:
1. **BN254 (alt_bn128) Elliptic Curve**: A pairing-friendly elliptic curve of order $r \approx 2^{254}$.
2. **Groth16 & KZG-PLONK Protocols**: Protocols whose computational soundness rests on the Discrete Logarithm Problem (DLP) in $\mathbb{G}_1, \mathbb{G}_2$ and the Computational Bilinear Diffie-Hellman (CBDH) assumption in $\mathbb{G}_T$.

### Quantum Vulnerability (Shor's Algorithm)
Shor's algorithm solves abelian hidden subgroup problems and discrete logarithms in polynomial time:
$$\mathcal{O}((\log N)^3)$$
When a cryptanalytically relevant quantum computer (CRQC) becomes viable, an attacker can:
- Recover toxic waste parameters $(\alpha, \beta, \gamma, \delta)$ from trusted setups.
- Solve discrete logs to forge proofs of arbitrary false statements.
- Bypass access control in [`contracts/zk_verifier/src/lib.rs`](../contracts/zk_verifier/src/lib.rs) and falsify optometry data in [`contracts/vision_records`](../contracts/vision_records).

---

## 2. Post-Quantum Cryptographic Targets

| Metric | Current BN254 Groth16 | Hash-Based STARK (Target) | Lattice-Based ZK (Target) |
|---|---|---|---|
| **Underlying Primitive** | Elliptic Curve Pairings | Collision-Resistant Hashes (Blake3/Keccak) | Learning With Errors (LWE / SIS) |
| **Quantum Security** | ❌ Vulnerable (0 bits) | ✅ Post-Quantum (128+ bits) | ✅ Post-Quantum (128+ bits) |
| **Trusted Setup** | Required (Per-circuit toxic waste) | **Transparent** (No trusted setup) | Transparent or Standard Randomness |
| **Proof Footprint** | ~256 bytes | ~40 - 100 KB | ~10 - 30 KB |
| **Soroban CPU Feasibility** | Current baseline | Requires Host Precompiles / Chunking | Feasible with vectorized ops |

---

## 3. Migration Roadmap & Milestones

### Phase 1: Architectural Abstraction & Extensibility (Complete in #266)
- [x] Defined [`ProofSystemId`](../contracts/zk_verifier/src/verifier.rs) enum supporting:
  - `Groth16Bn254` (ID 1)
  - `PlonkBn254` (ID 2)
  - `StarkFri` (ID 3)
  - `LatticeZk` (ID 4)
- [x] Introduced [`ExtensibleProof`](../contracts/zk_verifier/src/verifier.rs) envelope.
- [x] Implemented strict validation and rejection of invalid proof system identifiers (`ProofValidationError::InvalidProofSystemId` -> `ContractError::InvalidProofSystem`).
- [x] Added unit and integration test suite in [`contracts/zk_verifier/tests/test_post_quantum_readiness.rs`](../contracts/zk_verifier/tests/test_post_quantum_readiness.rs).

### Later phases

The remaining phases (STARK prototype, dual verification, full cutover) are in the [roadmap](roadmap.md#post-quantum-migration).

