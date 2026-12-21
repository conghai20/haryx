# CI secrets

Status: built in the CLI, the macOS app and the Windows app (unreleased, 2026-12-22).

The first piece of the "DevSecOps / SRE / Cloud" area on the roadmap. It starts where HaryX already
is: Claude accounts and their quota.

## Problem

Teams run Claude in GitHub Actions (`anthropics/claude-code-action`) with a setup-token in the
`CLAUDE_CODE_OAUTH_TOKEN` secret, or an API key in `ANTHROPIC_API_KEY`. One token per repository
runs out of its 5-hour window mid-day and the workflow fails; switching is a manual copy into the
GitHub settings page. HaryX already knows every token account and how much quota each has left.

## What it does

`haryx ai ci` keeps a GitHub Actions secret filled with a token account, and moves it to the
account with the most quota left when the one it carries runs low.

```sh
haryx ai ci add acme/app                        # CLAUDE_CODE_OAUTH_TOKEN, most quota left
haryx ai ci add acme/app --group ci             # only accounts in group "ci"
haryx ai ci add acme/site --env prod --account 3  # pinned; an API key goes to ANTHROPIC_API_KEY
haryx ai ci status [--json]
haryx ai ci sync [TARGET] [--force] [--dry-run] [--json]
haryx ai ci remove TARGET [--delete-secret]
```

A **target** is `owner/name[@environment]:SECRET`, stored in `<store>/ci.json` (schema 1, locked
with `ci.lock`). It never holds a token: only which account it carried last (by email, the stable
identity), when, and a SHA-256 fingerprint prefix of the token, so a re-added token is pushed
again.

## Decisions

- **Push through `gh`, not the GitHub API.** `gh secret set` does the libsodium sealed-box
  encryption GitHub requires and uses the user's own GitHub sign-in, so HaryX holds no GitHub
  credential and adds no crypto dependency. The token goes on stdin, never on a command line
  (visible in `ps`). `GH_PROMPT_DISABLED=1` makes a missing sign-in fail at once.
- **Choice reuses HaryX's usage.** Headroom is read from the usage store the rest of HaryX keeps
  (`usage_by_account`), the same reading auto-switch decides on. No extra requests.
- **Hysteresis.** The carried account keeps the secret while it is under its auto-switch
  threshold (90% used by default, per account with `haryx ai threshold`), even when another
  account has more left, so a secret does not flap between two accounts that are both fine. Past
  it, the best ranked account takes over: under-threshold accounts by most headroom, then unread
  ones, then used-up ones; a tie goes to the earlier account.
- **Only setup-tokens rotate.** "Most quota left" chooses among enabled setup-token accounts.
  API keys have no quota window, so they are pinned (`--account`); a key pushes to
  `ANTHROPIC_API_KEY` by default. Browser logins are refused: their tokens rotate on refresh and
  would break the workflow within hours.
- **Disabled accounts are skipped**, as auto-switch skips them. Groups (`haryx ai group`) narrow
  the choice.
- **No change, no push.** A sync that would push the same token as last time does nothing and does
  not run `gh`, so the apps can sync often. `--force` pushes anyway.
- **Remove keeps the secret** on GitHub unless `--delete-secret`, so removing HaryX's record never
  breaks a running workflow by surprise.

## Where it runs

- **CLI:** `haryx ai ci sync` from cron or a scheduled task on a machine that stays on.
- **macOS and Windows apps:** an **Automate › CI secrets** pane (list, add, sync, remove), and the
  app runs `ci sync` at most every 5 minutes while it has targets. When a secret moves to another
  account, the app posts a notification.

## Contracts

`packages/contracts/haryx/ci-status.json` and `ci-sync.json`.

## Later

- Other secret stores (GitLab CI variables, Bitbucket) when someone asks for them.
- A server-side sync for teams (shared token accounts already reach members end to end; a team
  secret would need the server to hold a token, which HaryX avoids today).
