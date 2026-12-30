# gh-ops

Fast GitHub CLI companion for multi-repo CI assessment, PR triage, and safe PR shipping.

## Commands

- `assess`: Assess multiple GitHub repos (local `/workspace` and remote) for failed CI runs, open PRs, and dirty worktrees.
- `pr-assess`: Parallel open-PR, review-decision, and check-rollup assessment across multiple repos.
- `git-audit`: Parallel local git & remote hygiene audit across `/workspace/<owner>/<repo>/<branch>`.
- `sync`: Parallel fetch & fast-forward pull across `/workspace/<owner>/<repo>/<branch>` (with optional `--clone`).
- `pr-triage`: Bundle PR metadata, failing checks, and review comments in one call.
- `pr-ship`: Safely ship a PR: wait for checks (`--watch`) and merge with `--rebase` only, guarded by `--match-head-commit`.
- `doctor`: Check local `gh` CLI availability and `gh auth status`.
- `completions <shell>`: Generate shell completions (`bash`, `zsh`, `fish`, `nushell`, `power-shell`).
- `capabilities`: Emit machine-readable capability manifest.

## Output Formats

Global output flags:

- `--format table|json|toon` (defaults to `table` on a TTY, `json` when stdout is piped)
- `--robot` (alias for machine-readable JSON envelope)
- `--quiet` (suppress standard output)
