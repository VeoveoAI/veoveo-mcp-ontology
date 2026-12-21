# Content MCP

A Factory repository runs the standard content server with its own MCP slug.
The selected checkout supplies an optional OKF bundle at `knowledge/` and optional
scenario projects in `scenarios/` and Agent Skills in `skills/<name>/`.
The publisher needs no database, private activation list or custom code. Factory supplies the authoritative native
source. Linked runners use their linked checkout. Serve only the exact selected
revision through the caller's current native grants.

Register an authenticated MCP resource `{scheme}://content/{root}` for each
present directory. Only the relative root is public. The project explorer reads
the active `scenarios/` tree through Hub. The standard server runs in the
same executable as the review server with `--content-server <slug>`. This
starts a separate MCP with its own registration and no review operations. Hub joins that declaration
to [its serving instance](https://github.com/VeoveoAI/veoveo-hub/blob/main/crates/veoveo-hub/DESIGN.md#selected-factory-sources).
Ontology interprets its documents. The SDK serves scoped skills through ordinary
MCP listing, manifest and file requests. Check access each time. The package
identity binds the source revision so an old address cannot read new content.
Hub dispatches the shared skill surface to the first reachable linked runner.
Every linked runner provides that surface, even if only another reachable
runner declares a skills root. Read only Hub's selected and authorized skill
roots for this slug. An ordinary provider without a skills root has no scoped
skill surface.

Never execute authored content. Invalid root directories fail before
registration. Validate skill manifests and file identities at read time.
Bound a request to 30 seconds, 512 directory entries and 16 MiB of files.
The native reader bounds individual files to 256 KiB. A changed binding,
invalid package or revoked grant cannot return a partial package.

## Factory starter

The [starter](../../../../examples/content) pins the runtime to one Git
revision and installs it under the Factory checkout. The read-only Hub policy
applies to programs in that checkout. The registration key lives in the
deployment's persistent state. Each publisher chooses a unique MCP slug in its
launch declaration. Hub's ordinary deployment selection controls activation.
