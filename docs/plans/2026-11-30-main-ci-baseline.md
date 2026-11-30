---
plan_format_version: 2
plan_id: PLAN-20261130-main-ci-baseline
title: Repair planner main branch CI
status: implemented
created_at: 2026-11-30
updated_at: 2026-11-30
owner: tftio
agent_generated: true
agent_model: codex
agent_date: 2026-11-30
source:
  type: manual
  url: null
  external_id: null
  imported_at: null
bug:
  summary: Main branch CI fails and blocks dependency pull requests.
  severity: high
  affected_area: CI baseline
  user_impact: Dependency updates cannot pass required checks.
execution:
  requires_operator_approval_before_implementation: false
  requires_plan_updates_during_execution: true
  task_graph_status: complete
project: null
---

# ADR: Repair planner main branch CI

## Problem Statement

The main branch CI gate fails before pending dependency updates can be assessed against a passing baseline.

## Source Material

### Ticket

No ticket was provided.

### Discussion Summary

The operator requested an audit of repositories under /Users/jfb/Projects, then directed that main branches be fixed first. No ticket discussion exists.

## Context

The November 30 audit found a failing GitHub Actions main branch run. This worktree starts from freshly fetched origin/main rather than a dependency update branch. Resolve Clippy findings and cover the remaining validation paths without reducing the coverage floor.

## Constraints

Preserve repository invariants, existing tests, coverage floors, signing requirements, and unrelated work. Read affected files before editing. Keep all generated files on LF endings.

## Non-Goals

Do not merge dependency update PRs, change release versions, deploy, or weaken quality gates. Do not publish or push without explicit approval.

## Decision

Resolve Clippy findings and cover the remaining validation paths without reducing the coverage floor. Run the repository CI gate locally, inspect the diff, and report any remaining failure. Stop for operator guidance if a correction requires an unapproved behavior or policy decision.

## Alternatives Considered

Rerunning existing failures would leave deterministic defects unchanged. Disabling checks or lowering coverage would not satisfy the repository invariants. Both alternatives are rejected.

## Consequences

The local changes can establish a passing baseline. GitHub main remains unchanged until the operator approves publication and integration. Platform-specific verification may still require hosted CI.

## Operator Guidance Log

Append-only. Record guidance changes here without deleting earlier entries.

### 2026-11-30 — codex

Validator behavior decision pending: the written v2 specification rejects unmodeled level-two headings, but completeness_diagnostics accepts them inside Execution Protocol. A new regression test expecting rejection fails. The operator was asked whether to enforce the specification or preserve and document the accepted input. Do not change validation behavior without that decision.

## Decision Log

### 2026-11-30 — codex verification blocker

The heading restriction is implemented and all 119 Rust tests pass, including public-API rejection checks and v1 compatibility. The full gate still fails at the aggregate 100% line-coverage threshold, reporting 99.84% and seven missed lines. The per-source-line LCOV DA rows contain no zero-hit line, and the text report names no uncovered source line. Rebuilding through cargo llvm-cov clean --workspace did not change the discrepancy. LLVM per-instantiation accounting is a hypothesis supported by upstream issue 119299, not a confirmed cause for this build. The operator was asked whether to enforce zero uncovered source lines instead or retain the aggregate gate and investigate instantiations. The gate has not been changed. Partial files touched: src/inspect.rs, src/main.rs, src/model.rs, src/strict.rs, tests/cli.rs, tests/format_v2.rs, and this plan.

Append-only. Record decisions affecting behavior or scope here.

### 2026-11-30 — operator

The operator directed enforcement of the written heading restrictions. Reject every level-two heading inside Execution Protocol and preserve v1 behavior.

### 2026-11-30 — operator coverage decision

The operator authorized changing the coverage gate to zero uncovered source lines. Use cargo llvm-cov's --fail-uncovered-lines 0 instead of --fail-under-lines 100, and document the measurement in RS-007. The aggregate percentage remains informational; the gate must reject any uncovered source line.

### 2026-11-30 — operator publication approval

The operator authorized committing, pushing, and opening a pull request for this baseline repair. Create a signed commit on fix/main-ci-baseline, push it to the existing tftio/planner SSH remote, and open a pull request against main. Merging is not authorized.

# Task Graph



<!-- TASK_GRAPH:BEGIN -->
```yaml
tasks:
  - id: T001
    title: Repair and verify the baseline gate
    status: done
    depends_on: []
    owner: codex
    description: Resolve Clippy findings and cover the remaining validation paths without reducing the coverage floor.
    work_items:
      - Inspect the affected source and CI configuration.
      - Apply the smallest baseline corrections and regression coverage.
      - Run the existing CI gate and inspect the resulting diff.
    invariants:
      - Preserve behavior except for confirmed baseline defects.
      - Preserve all quality checks and coverage floors.
      - Do not publish changes without explicit operator approval.
    acceptance_checks:
      - mise run ci passes or each remaining blocker is recorded.
      - git diff --check passes and the diff contains only baseline repairs.
    completion_evidence: "Local mise run ci passed with all 119 Rust tests passing and no skipped tests. Coverage now uses --fail-uncovered-lines 0; LLVM's informational aggregate remains 99.84%. Formatting, Clippy, documentation, dependency checks, packaging, secret scanning, and lock checks passed. git diff --check passed. Files touched: mise.toml, REPO_INVARIANTS.md, src/inspect.rs, src/main.rs, src/model.rs, src/strict.rs, tests/cli.rs, tests/format_v2.rs, docs/plans/2026-11-30-main-ci-baseline.md. The heading restriction is covered through the public API, and v1 compatibility is tested. No commits, pushes, PRs, or merges were performed; hosted CI remains unverified."
```
<!-- TASK_GRAPH:END -->

# Task Details

## T001 — Repair and verify the baseline gate

Status: `done`

Depends on: none

### Description

Resolve Clippy findings and cover the remaining validation paths without reducing the coverage floor.

### Work Items

- Inspect the affected source and CI configuration.
- Apply the smallest baseline corrections and regression coverage.
- Run the existing CI gate and inspect the resulting diff.

### Invariants

- Preserve behavior except for confirmed baseline defects.
- Preserve all quality checks and coverage floors.
- Do not publish changes without explicit operator approval.

### Acceptance Checks

- mise run ci passes or each remaining blocker is recorded.
- git diff --check passes and the diff contains only baseline repairs.

### Completion Evidence

Local mise run ci passed with all 119 Rust tests passing and no skipped tests. Coverage now uses --fail-uncovered-lines 0; LLVM's informational aggregate remains 99.84%. Formatting, Clippy, documentation, dependency checks, packaging, secret scanning, and lock checks passed. git diff --check passed. Files touched: mise.toml, REPO_INVARIANTS.md, src/inspect.rs, src/main.rs, src/model.rs, src/strict.rs, tests/cli.rs, tests/format_v2.rs, docs/plans/2026-11-30-main-ci-baseline.md. The heading restriction is covered through the public API, and v1 compatibility is tested. No commits, pushes, PRs, or merges were performed; hosted CI remains unverified.

# Execution Protocol

Read the full plan and verify dependencies are done before starting. Set a task to in_progress and update updated_at when starting. Update the plan when context, approach, or graph changes. When guidance is needed, append an Operator Guidance Log entry, mark the task blocked, and do not guess about behavior, security, or scope. On completion, verify invariants, run acceptance checks, append completion evidence naming the files touched, mark the task done, and update updated_at and any affected ADR sections. Logs and completion evidence are append-only; supersede rather than delete.
