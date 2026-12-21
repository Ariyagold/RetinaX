# ADR-0005: Architecture Decision Record (ADR) Process

- **Status**: Accepted
- **Date**: 2026-02-23

## Context

RetinaX is a multi-contract, security-sensitive system that will evolve over time. To keep architectural decisions:

- **Discoverable** for new contributors,
- **Reviewable** by domain experts (security, compliance, infrastructure),
- **Stable** enough to guide future work,

we adopt a lightweight, repository-local ADR process.

## Decision

- Store ADRs under `docs/adr/` using four-digit decimal identifiers:
  - `0000-template.md` — canonical template; it is not a decision record.
  - `0001-*.md`, `0002-*.md`, and subsequent four-digit IDs — chronological decision records.
- Require ADRs for:
  - Cross-cutting concerns (storage, access control, events, upgrades, observability).
  - New contracts or subsystems with non-trivial design trade-offs (e.g., treasury, analytics, cross-chain).
  - Security-sensitive changes (key management, authentication flows, governance rules).
- Use the template in `0000-template.md` for new ADRs:
  - Context
  - Decision
  - Rationale
  - Consequences
  - Implementation notes
- Give each decision record a status:
  - `Proposed` → `Accepted` → (optionally) `Superseded` or `Deprecated`.
- Keep the ADR status index in `docs/README.md` in sync with the status recorded in each ADR.
- Associate ADRs with changes:
  - Reference ADR IDs in PR descriptions and commit messages where relevant (e.g., `Refs ADR-0002`).

## Rationale

- ADRs provide:
  - A durable record of **why** decisions were made, not just **what** was implemented.
  - A shared vocabulary for architects, developers, and auditors.
  - A natural place to discuss alternatives and trade-offs before deep implementation.
- Keeping ADRs in the main repository:
  - Ensures they evolve alongside the code.
  - Makes them available to all contributors by default.

## Consequences

- **Positive**:
  - Easier onboarding for new contributors.
  - Clearer historical record for major design choices.
  - ADR statuses are visible from the documentation index.
- **Negative / Trade-offs**:
  - Slight overhead for authors to write and maintain ADRs.
  - Requires discipline to keep ADR statuses and the index current when decisions are revisited.

## Implementation Notes

- Existing decision records use four-digit identifiers. The complete list and current statuses are maintained in the Architecture Decision Records index in `docs/README.md`.
- When creating or changing an ADR, update both its status and the index in `docs/README.md`.
- Future work:
  - Consider tooling or CI checks to enforce ADR references for changes with relevant labels (e.g., `architecture`, `security`).
