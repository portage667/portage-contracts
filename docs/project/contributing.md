# Contributing

Thanks for helping keep regulated tokens portable without breaking compliance.

1. Pick a task from [Wave issues](../wave-issues.md) or an open GitHub issue and comment that you
   are on it.
2. Branch from `main`. Use Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `chore:`, `ci:`).
3. Run the CI commands from [Setup](../developer/setup.md) for the side you changed.
4. Add or update tests for both chains when behavior is shared (message format, quarantine rules).
5. Open a pull request that says `Closes #<issue>`.

Rules: no secrets in code, tests, fixtures or logs; testnet and local networks only; failed
compliance must quarantine and never burn value; keep the [threat model](../threat-model.md) in
sync when you change trust boundaries.

The full text is in `CONTRIBUTING.md` at the repository root.
