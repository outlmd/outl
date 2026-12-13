---
description: Bring the roadmap issue (#376) in step with the open issues, through the roadmap-keeper agent. Only for people with write access to outlmd/outl. Pass `apply` to publish, plus any lane move ("move #612 to Now").
argument-hint: "[apply] [move #N to <lane>]"
allowed-tools: Bash(gh api:*), Bash(gh issue:*)
---

Permission check, run before this prompt reached you:

- Repository permissions: !`gh api repos/outlmd/outl --jq '.permissions | {admin, maintain, push}' 2>&1`
- Running as: !`gh api user --jq .login 2>&1`

If none of `admin`, `maintain`, `push` above is `true` (or the lines show an error), stop here.
Answer in one line that editing the roadmap needs write access to `outlmd/outl`, and name the login above.
Do not invoke the agent.

Otherwise invoke the `roadmap-keeper` agent with these instructions from the user: `$ARGUMENTS`.
Without `apply` in them, the agent proposes a diff and publishes nothing.
Relay its one-line-per-item summary and the diff.
