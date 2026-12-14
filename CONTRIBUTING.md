# Contributing to `mimir-savant-bridge`

Thank you for helping improve `mimir-savant-bridge`!

## Development Loop (No API Keys Required)
All unit tests, embedded SurrealDB (`mem://`) Citation Firewall tests, and `wiremock` SSE tests run completely offline:

```bash
cargo test -- --nocapture
```

## Guidelines
1. Keep the **Core Engine** (`src/batcher.rs`, `src/savant.rs`, `src/firewall.rs`, `src/models.rs`) cleanly decoupled from domain prompts (`src/showcases.rs`).
2. Every Citation Firewall rule must remain **zero-trust** and **deterministic**: validate both `DOC_ID` membership and `primary_quote` grounding in memory before database writeback, and write tests covering every rejection rule in `tests/firewall_idempotency.rs`.
3. Never commit API keys (`.env`), private URLs, or unverified benchmark numbers. Any live benchmark claim added to `README.md` must come from an observed log or committed bundle verified with `scripts/audit_bundle.py`.
4. Maintain `sanitize_json_payload` and uniform `reasoning_effort` invariants across prefix-cached passes.
