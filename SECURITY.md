# Security Policy

## Reporting a Vulnerability

If you discover a security issue in `lacuna-engine` (for example, a citation-verification bypass, injection issue in SurrealQL serialization, or credential leak), please **do not** open a public GitHub issue.

Instead, report it privately via GitHub Security Advisories (**Security → Advisories → Report a vulnerability**) on `github.com/totihaki/lacuna-engine`.

## Scope & Guardrails
- `lacuna-engine` never transmits API keys outside the configured LLM endpoint (`SUBQ_API_KEY`).
- All offline unit tests and the interactive viewer (`make demo`) run with zero external network calls.
- Never commit `.env` files or private corpora to public forks.
