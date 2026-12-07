## Summary of changes

<!-- Explain what problem this change solves and why you made it this way. -->

## Related issue

<!-- For example, Closes #123; write "None" if there is none. -->

## Type of change

- [ ] Feature
- [ ] Fix
- [ ] Documentation
- [ ] Dependencies or CI
- [ ] Security hardening (no public details of unfixed vulnerabilities)

## Verification

<!-- Paste the commands you actually ran and a summary of the output. See section 5.1 of AGENTS.md for requirements. -->

```bash
cargo fmt --all -- --check
# ...
```

## Compatibility and security

- [ ] No secrets, tokens, cookies, or personal data are committed
- [ ] Dependency changes document the license and advisory check results
- [ ] Database migrations follow expand / contract, and migrations are append-only
- [ ] Architecture decision records are updated in `docs/adr/`
- [ ] Security issues do not disclose details of unfixed vulnerabilities

## Branch and commits

- [ ] The target branch is `dev` and the commit history is linear (no merge commits)
- [ ] Commit titles follow `type(scope): summary`
