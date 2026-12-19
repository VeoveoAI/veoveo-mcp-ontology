# Ontology MCP Server

Read [DESIGN.md](DESIGN.md) and the repository instructions.

## Purpose

Find and read publisher-owned definitions at exact Lore revisions. Compare
authored meaning against explicitly verified sources. Slug and scheme
`ontology`, MCP `/ontology/mcp`, port 8812.

## Invariants

- No domain tables or persistent index. Lore owns content and grants.
- Use the current caller's SDK client for the existing Hub Lore routes.
  Check logical and contributing revision identities on every file read.
- Never execute an authored resource, script or expression.
- Admit complete bounded inputs and withhold any claim requiring a denied
  dependency. Discovery, exact read and indexing remain separate.
- Render document text inertly in the review App.
- No native mutations from the read path.

## Build and test

`cargo test -p veoveo-mcp-ontology` and
`cargo test -p veoveo-mcp-ontology --no-default-features --features contract`.
The standard Docker check stage runs the full component gate.
