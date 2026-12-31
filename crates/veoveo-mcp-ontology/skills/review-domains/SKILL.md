---
name: review-domains
description: Find and review publisher-owned knowledge at exact Lore revisions and prepare cited changes.
---

# Review domains

Discover the real tools and their schemas from the MCP catalog. Begin with
`ontology__list_domains` and open the selected domain's returned owner resource.
For proposed or historical work, use `ontology__browse_review` to list
readable repositories, then the chosen repository's revisions. Choose a
push explicitly. List folders at that exact revision, starting at the
empty root. An index title is a hint. A folder need not have an index.
Neither browsing nor reviewing activates a publisher.
An explicit repository, revision and bundle root can be opened with
`ontology__review_bundle` even when it has not entered current discovery. Only
stable definitions at a selected MCP's serving revision appear in
ordinary current results. Use `ontology__resolve_concept` within the selected
domain and scope. Include its exact revision for explicit review. Use
`ontology__search_domain` with the exact bundle selection, the shared knowledge
query and `current: true` only for current definitions. The broader
`ontology__search_knowledge` searches selected publishers. Both use the
caller's Embedding grant. Listing, resolution and record reads require no
embedding or computation. Report ambiguous terms or incomplete searches. If a native provider is temporarily unavailable, the domain can still show independent local definitions. An incomplete view does not establish absence.

Follow the actual returned concept URI and use its paired description or
`ontology__relationships` for directed statements. Inspect the logical and
contributing repository, revision, path, byte count and digest. These receipts
come from Lore. A readable Artifact source establishes the identity, media
type, size and availability of that product under current grants. Verify a
measurement with its owning runtime and independent evidence contract.
For Sim, follow the actual admitted native observation record at
`sim://runs/{run}/events/{+point}`. The run is the originating Task.
Cite the exact record URI with the point's literal colon for the event
and its qualified class. Use the paired description to explore links.
Cite `sim://runs/{run}/evidence` for a claim
about a particular history or its inputs. To claim that an inherited event
appears in a child history, cite both. Include a report Artifact as a source
if its content also supports the interpretation. Use the exact returned
native URI and task, point and report identities. The App and checked
proposal expose the observation identity and a link to the native evidence
through the Catalog. Sim supplies current native evidence and determines
which measurement occurred. The publisher supplies the inference and its
limitations. A withheld dependency means the claim is unavailable. Reread
required material before relying on an earlier answer.

## Inspect a retained world

Use the exact authorized Sim run evidence address to open
`ontology://worlds/{run}`. The native provider checks the retained Task and
its evidence, and the Ontology provider reopens all required pinned world
sources and composes them with Core. Read its root, scopes, imports,
requirements and qualified class, entity, instance and role assignments.
Capability requirements here are recorded declarations. The record includes
the native event meaning and interpretation digest. Its paired description
links the interpretation to the Sim evidence. Follow the authorized native
owner for measurements, physical effects and receipts.

For class lookup, use `ontology__resolve_concept` with the returned world
domain and report revision. Select the exact class term or local name, and
optionally its declaring scope. Report repeated names as ambiguous. Use the
world record directly if a Core identifier is outside the SDK vocabulary
IRI profile. The review App's **Inspect a retained world** form accepts the
exact Sim evidence URI and displays the class hierarchy, entities, instances
and role assignments. Current publisher listing and search remain
independent of these retained interpretations. Promote a local definition
only through a separate authorized Lore publication.

## Contribute

Use `ontology__compare_concept` with the exact base selection, proposed revision
and same path. Inspect both OKF records, sources and their declared review
histories. Compare the serving revision separately when present.

Use `ontology__prepare_concept` to prepare one draft against the exact tip of
`publisher_current` or a named `working_branch`. Choose `create` for a path
whose checked directory has no entry, or `amend` for a readable existing
file. Supply the kind, title, summary, Markdown body and source IDs with their
locators. Include scope, limitations, counterevidence and a proposed test in
the body. An authored finding requires checked source material. Each source ID
can be used as a Markdown footnote. Existing IDs stay associated with the same
source. Existing frontmatter fields, nested extensions and past verification
events remain. The new generation records the actual preparation tool and
version when material changes.

For feedback or correction select the exact earlier concept (repository,
revision, root and path) as the target. The server derives its native address,
verifies its dependencies and uses a reference for feedback or a source
citation for correction. Do not insert a human confirmation on a person's
behalf. The prepared file remains a draft. A checked source receipt confirms
access and bytes at its pin, while a reviewer supplies the interpretation and
acceptance.

Copy the prepared file to the returned path under its base bundle root using
an ordinary owner-authorized Lore workspace. Check the branch and diff there,
then use native Lore review, commit and push with the intended authority.
Refresh the actual repository revision and compare again if the base moves.
A preview leaves the repository untouched. Explicitly publish the reviewed
revision through the publisher's normal Factory workflow. Check the selected
MCP, its serving branch and its applied revision in Hub. Reopen the exact
revision and current domain to verify publication. A push or repository tag
alone cannot activate a definition.
