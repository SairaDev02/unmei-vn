---
title: GitHub issue tracker operations and conventions
summary: How issues, sub-issues, blocking dependencies and wayfinding maps are created, linked, labeled and closed in this repository.
keywords:
  - issue-tracker
  - issue-triage
  - agent-process
---
# Issue tracker: GitHub

Issues and their acceptance criteria live as GitHub issues in this repository. Use the `gh` CLI for every operation. [CONTRIBUTING.md](../../CONTRIBUTING.md) owns which issues are accepted and who may open a pull request against one.

## Pre-flight target guard

Before the first write operation in a session, run `gh repo view --json nameWithOwner` and confirm that the target is `SairaDev02/unmei-vn`. Stop and ask if it differs. A clone or a fork can otherwise select another repository.

## Multi-line body rule (Windows PowerShell 5.1 and POSIX safe)

Never pass multi-line markdown inline or through shell heredocs. Write each body to a fresh, uniquely named temporary file under `.scratch/` using your file-writing tool, pass it via `--body-file <path>` (or `-F body=@<path>` for `gh api`), and delete that file by explicit path after the command succeeds ([temp-files.md](temp-files.md)).

## Conventions

- **Read an issue:** `gh issue view <number> --json number,title,state,labels,body,url,comments` ([github.md](github.md) holds common field sets).
- **List issues:** `gh issue list --state open --json number,title,labels,url` (add `body,comments`, `--label`, or `--state` as needed).
- **View a PR:** `gh pr view <number> --json number,title,state,headRefName,headRefOid,baseRefName,body,url,mergeStateStatus,statusCheckRollup`.
- **Check PR CI status:** `gh pr checks <number>` (or `gh pr checks <number> --watch` before hand-off; confirm remote CI on the pushed PR head SHA before stopping).
- **Create an issue:** `gh issue create --title "<title>" --label "<label>" --body-file .scratch/<file>.md`.
- **Comment on an issue or PR:** `gh issue comment <number> --body-file .scratch/<file>.md`.
- **Edit an issue body:** `gh issue edit <number> --body-file .scratch/<file>.md`.
- **Create a PR:** `gh pr create --base main --head <branch> --title "<title>" --body-file .scratch/<file>.md`.
- **Edit a PR body or existing comment** (avoid `gh pr edit`, which hits GitHub's retired `projectCards` GraphQL error):
  - `gh api -X PATCH repos/SairaDev02/unmei-vn/pulls/<number> -F body=@.scratch/<file>.md`
  - `gh api -X PATCH repos/SairaDev02/unmei-vn/issues/comments/<comment-id> -F body=@.scratch/<file>.md`
- **Mark a PR ready:** `gh pr ready <number>`.
- **Apply or remove labels:** `gh issue edit <number> --add-label "<label>"` or `--remove-label "<label>"`. [triage-labels.md](triage-labels.md) maps triage roles to exact label strings (`ready-for-agent`, `ready-for-human`, `needs-triage`, `needs-info`, `wontfix`).
- **PR linking:** link specification-doc PRs with `Part of #<spec>` so merging the spec keeps the build issue open; reserve `Closes #<spec>` (and `Closes #<repair>` for repair tickets) for implementation PRs. GitHub does not cascade `Closes #<spec>` to native sub-issues, so a multi-ticket integration PR must include `Closes #<ticket>` for every resolved sub-issue and verify `gh pr view <pr> --json closingIssuesReferences` before merge.
- **Close:** post the explanation with `gh issue comment <number> --body-file .scratch/<file>.md`, then run `gh issue close <number>`. The `--comment` option of `gh issue close` can silently drop the comment on an issue that is already closed. For completed implementation work, follow [closing-comment.md](closing-comment.md).

## Ticket decomposition

On `gh` >= `2.103.3`, link each ticket to its parent as a **native GitHub sub-issue** using `gh issue create --parent <parent> ...` or `gh issue edit <parent> --add-sub-issue <child>` (fallback on older `gh`: look up numeric `.id` via `gh api repos/<owner>/<repo>/issues/<child> --jq .id` and POST `sub_issue_id=<child-db-id>` to `repos/<owner>/<repo>/issues/<parent>/sub_issues`).

Read `gh api repos/<owner>/<repo>/issues/<parent>/sub_issues` to confirm the link. A `## Parent` line in the body is not a sub-issue link.

## Blocking dependencies

On `gh` >= `2.103.3`, use GitHub's native issue dependencies with `gh issue create --blocked-by <n>,<n> ...` or `gh issue edit <child> --add-blocked-by <blocker>` (fallback on older `gh`: POST `issue_id=<blocker-db-id>` to `repos/<owner>/<repo>/issues/<child>/dependencies/blocked_by`).

Count open blockers with `gh api repos/<owner>/<repo>/issues/<n> --jq .issue_dependencies_summary.blocked_by`. Zero means unblocked. `gh issue view <n> --json blockedBy` can include closed blockers; to count only open ones, add `--jq '[.blockedBy.nodes[] | select(.state == "OPEN")] | length'`.

## Pull requests are not a request surface

Pull requests here come only from invited collaborators and only against an accepted issue. A pull request is therefore not triaged as a feature request. A request arrives as an issue.

GitHub shares one number space across issues and pull requests, so a bare number may be either. Resolve it with `gh pr view <n> --json number,title`, and fall back to `gh issue view <n> --json number,title`.

## Wayfinding operations

A wayfinding map plans work that is not yet clear enough for one accepted issue. The **map** is a single issue, and its **child** issues are the tickets.

- **Map:** one issue labeled `wayfinder:map`, whose body holds Notes, Decisions so far and Fog. Create it with `gh issue create --label wayfinder:map --title "<title>" --body-file .scratch/<file>.md`.
- **Child ticket:** an issue linked to the map as a sub-issue (see [Ticket decomposition](#ticket-decomposition)). Label it `wayfinder:research`, `wayfinder:prototype`, `wayfinder:grilling` or `wayfinder:task`. A claimed ticket is assigned to the person driving it.
- **Blocking:** follow [Blocking dependencies](#blocking-dependencies). A ticket is unblocked when every blocker is closed.
- **Frontier:** list the map's open children, then drop each one that has an open blocker or an assignee. The first remaining child in map order is next.
- **Claim:** `gh issue edit <n> --add-assignee @me`, as the session's first write.
- **Resolve:** post the answer with `gh issue comment <n> --body-file .scratch/<file>.md`, close the ticket with `gh issue close <n>`, then add a one-line summary and a link to the map's Decisions so far.

Before you open a research ticket, check the map's Decisions so far. Cite a settled finding instead of researching it again.
