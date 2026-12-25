---
title: Pointer to the testing policy for agents
summary: Where the test-selection policy lives, which skill routes a change to its smallest check, and how an agent reports what it verified.
keywords:
  - verification
  - agent-process
---
# Testing: pointer

[`docs/testing.md`](../testing.md) is the testing authority. It owns what to test in each crate, how to fake an external dependency, the validation gates, the shipped-path evidence and the acceptance rule. Read it before you choose or write a test. This page restates none of it.

## Where the rest lives

- **Harness and 4-tier sensors:** [harness.md](harness.md) maps Unmei's Inner-Loop, Hand-Off, CI-Only, and Manual/Residual checks, including fail-closed `ael check`, Layer 2 probing, Layer 3 `sensitivity-self-test` opt-out, and Layer 4 TLA+.
- **Risk tiers and oracle immutability:** the `saira-verify` skill governs Low/Medium/High risk selection and the oracle commit-boundary protocol; it pairs with the crate-level router below.
- **Iterating and hand-off:** [`docs/testing.md` § Agent test selection](../testing.md#agent-test-selection) owns the rule: when the `quick` profile is enough while you iterate, and that the full suite runs once on the final commit before hand-off.
- **Routing a change to a check:** the `unmei-verify` skill at [`.agents/skills/unmei-verify/SKILL.md`](../../.agents/skills/unmei-verify/SKILL.md) names the smallest existing check that can prove a change, and routes it to the `quick` run or the full suite. It adds no policy, no suite and no CI step.
- **Reporting the result:** [closing-comment.md § The reply report](closing-comment.md#the-reply-report) holds the shape of the end-of-task report.

## Agent-only notes

- A claim rests on a command you ran in this session, with its result. Do not cite an earlier pass as a current observation.
- Report the checks that ran, their results and the behavior left unverified.
