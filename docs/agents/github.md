---
title: GitHub issue reads and edits through the gh CLI
summary: Structured field sets for reading GitHub issues and PRs, and the REST route for editing bodies and comments safely.
keywords:
  - issue-tracker
  - agent-tooling
---
# GitHub issues through the `gh` CLI

## Structured reads with `--json`

Prefer `--json` with explicit field names when reading issues or pull requests programmatically so output stays structured and predictable. `--json` rejects unknown field names loudly instead of dropping data.

Read one issue, with its body and comments:

```sh
gh issue view <number> --json number,title,state,author,labels,assignees,milestone,body,comments
```

List issues:

```sh
gh issue list --state all --search <term> --json number,title,state,labels,comments
```

Read a pull request:

```sh
gh pr view <n> --json number,title,state,isDraft,baseRefName,headRefName,mergeable,url,body,statusCheckRollup
```

Check remote CI status on a pull request:

```sh
gh pr checks <n>
```

When you need a raw field that `gh` does not model, `gh api` reaches it directly.

## Editing after creation

For editing PR bodies or existing comments (avoid `gh pr edit`, which hits GitHub's retired `projectCards` GraphQL error):

```sh
gh api -X PATCH repos/<owner>/<repo>/pulls/<n> -F body=@<body-file>
gh api -X PATCH repos/<owner>/<repo>/issues/comments/<id> -F body=@<body-file>
```

- Use `-F body=@<file>`, not `-f body="$(cat <file>)"`. The file form keeps line breaks and non-ASCII punctuation that an inline argument can mangle. [temp-files.md](temp-files.md) says where the body file lives.
- The comment `<id>` is the numeric id in the comment URL. Read the published body first with `gh api repos/<owner>/<repo>/issues/comments/<id> --jq .body`, so the new text starts from what is actually there.
- Creating works through the plain commands: `gh pr create --body-file <file>` and `gh issue comment <n> --body-file <file>`.

## Labels

A new issue gets a triage label. [triage-labels.md](triage-labels.md) maps the triage roles to label strings, and [issue-tracker.md](issue-tracker.md) covers creating, listing and labeling issues.

## Done

`gh issue view --json <fields>` or `gh issue list --json <fields>` returns the requested fields, and REST body edits return the updated object's `html_url` through `gh api -X PATCH ... -F body=@<file>`.
