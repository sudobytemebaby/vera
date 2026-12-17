# Contributing

Vera uses a Rust workspace and GitHub Actions. Keep changes small and describe
the behavior a reviewer can verify.

```bash
make setup
make check
make build
```

Task users can run `task setup`, `task check`, and `task build` instead.
The setup command enables `.githooks/commit-msg` for this checkout.

Use Conventional Commits, following the same style as Efir:

```text
feat(observer): resolve container names
fix(ebpf): correct destination port decoding
test(common): reject malformed event bytes
ci: update Rust checks
docs: describe project observation
```

Allowed types: `feat`, `fix`, `infra`, `refactor`, `test`, `docs`, `ci`,
`style`, `chore`. Scope is optional; the description is 1-100 characters.
Use English commit subjects. Branch examples: `feat/container-mapping`,
`fix/event-decoding`. Open pull requests against `main` and report validation.

Formatting, Clippy, tests, and both release builds run in CI. Kernel attachment
and traffic observation require a separate privileged Linux runtime check.
Report these results separately from successful compilation.

Do not commit `target/`, `.tools/`, credentials, machine-specific paths, or
unverified claims about enforcement, performance, or container support.
