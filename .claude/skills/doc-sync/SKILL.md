---
name: doc-sync
description: Audit AI guidance files (CLAUDE.md, copilot-instructions.md, .github/agents/, .github/prompts/) for consistency. Use after updating any AI-facing documentation.
disable-model-invocation: true
---

Compare key facts across all AI guidance files and flag mismatches.

## Files to Check

- `CLAUDE.md` (primary, source of truth)
- `.github/copilot-instructions.md`
- `.github/agents/parity-maintainer.agent.md`
- `.github/prompts/add-parity-method.prompt.md`
- `.github/prompts/release-checklist.prompt.md`
- `.claude/agents/parity-reviewer.md`
- `.claude/skills/parity-sync/SKILL.md`
- `.claude/skills/release-check/SKILL.md`

## Facts to Verify Across Files

1. **Package count** — Five packages: `hdb/`, `hdbext/`, `hdbhelper/`, `hdbhelper-py/`, `hdbhelper-rs/`. Any file that mentions fewer packages is stale.
2. **Node.js engine constraints** — hdb: `^20 || ^22 || ^24`, hdbext: `>=18.18.0`. Cross-check against `package.json`.
3. **Go / Python / Rust versions** — Must match `hdbhelper/go.mod`, `hdbhelper-py/pyproject.toml`, and `hdbhelper-rs/Cargo.toml`.
4. **Known API divergences** — `loadProcedurePromisified`, `callProcedurePromisified`, hdb-only methods (`destroyClient`, `validateClient`, `fetchSPMetadata`, `setSchema`). Ensure all files that reference these agree.
5. **Commands** — `npm test`, `npm run types`, `go test`, `go build`, `go vet`, `pytest -v`, `cargo test --all-features`, `cargo clippy`. Verify referenced commands match actual usage.
6. **CI matrix** — Node, Go, Python, and Rust versions in `.github/workflows/ci.yml` should be consistent with documented constraints.

## Output

Report a table:

| File | Status | Issues |
|------|--------|--------|
| ... | In sync / Drifted | specific mismatch |

Then list recommended fixes with exact diffs.
