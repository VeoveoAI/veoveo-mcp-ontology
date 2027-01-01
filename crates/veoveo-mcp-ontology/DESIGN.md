# Ontology

Ontology is a hosted Factory server and a domain review App. A person can
find a definition, see the revision it came from, compare it with a proposal
and check the evidence for a claim. Lore owns the source, history, authorship
and publication rights. A native record owner decides what happened. An
editor decides what it means and how narrowly to state the finding.

This service has no copy of the organization's records, no graph database
and no authority to run a computation. Use the
[Hub SDK](https://github.com/VeoveoAI/veoveo-hub-sdk/blob/main/crates/veoveo-hub-sdk/DESIGN.md)
for registration, MCP contracts, permissions, calls on the person's behalf,
document resources and the embedded App. The slug and URI scheme are
`ontology`. Its MCP endpoint is `/ontology/mcp`, port 8812.

## Skills

The server advertises the [domain review skill](skills/review-domains/SKILL.md)
at `skill://ontology/review-domains/SKILL.md`. Its guidance follows the
advertised contracts. Begin by listing the publishers the caller can
reach. A discovery result gives the client a choice of sources. The
reader still needs each source's current permission.

Help a person select a domain, distinguish current definitions from
drafts, compare a proposal and prepare a cited change. Let Lore supply
the identity and history. Leave scope, interpretation, limitations and
the decision to publish to the contributor and reviewer. Keep the
steps for preparing a file separate from a push to a chosen branch.

## Factory

The [runtime recipe](../../openshell/image/Dockerfile) supplies the
compiler. The [start script](../../openshell/run) builds the checked-out
revision against its lock file. The only service state it needs is the
SDK's native registration key directory. The service has no domain
database or persistent checkout of the publisher's files.

Allow up to 45 seconds per registration request during startup so the
Hub can commit the registration even when storage is busy after a build.
Keep the SDK's regular deadline for maintenance. A startup failure still
ends the process. Factory owns restart and the SDK owns credential reuse.
This allowance does not change discovery, App or source read deadlines.

The hosted service declares `ontology.concepts.read`. It reaches Lore
through the Hub as the reader. When a request needs Embedding, Artifact
or a measured event or run from Sim, use the corresponding typed client
and declare only the
delegated operation the server uses. Hub owns activation through the selected MCP composition.

## Finding a domain

The [OKF declaration](src/contract/publication.rs) uses the SDK's authenticated
fixed resource. The publisher explicitly gives a bundle root, including an
empty path for the repository root. The typed decoder enforces the same
revision, path and depth limits at setup and on the receiving side.
Discover OKF definitions in authorized MCP resources. Require Hub's serving
provenance for each authored root. A domain is addressed by repository and root.
Preserve multiple independent roots. Refuse ambiguous bindings, read files at
the exact serving revision and recheck the binding before returning a current
result. Keep each source's provider and deployment through the read. An
unsupported or ambiguous declaration leaves that choice unresolved and
discovery incomplete. Other readable domains remain usable. No branch
lookup or repository layout selects a domain.

Show the selected runner's link alongside the publisher and root in domain
labels. Use the existing Hub resource route for display only. Recognize the
link only when the provider scheme and the complete OKF address match the
declaration. Other addresses retain the ordinary publisher label. Never look
up repository names for discovery. Check two runners with identical root
paths in distinct repositories, a direct publisher, a misleading URI and
the same address conflict below. Neither a title nor a link selects data.

Check two linked runners on different branches claiming the same repository
and root in both arrival orders. A repeated claim cannot resolve the conflict.
Other roots and publishers remain discoverable. Once a single binding remains,
the next authorized listing can expose that address again.

An explicit repository, revision and root opens an authorized historical or proposed
bundle for review. It cannot enter current discovery, search or the active composition.
Preparing a change against the active branch also checks its actual tip to avoid
overwriting a newer submission. Working branches are explicit review targets.

List the readable domains first. Load one selected domain per request,
with bounded reads of its own files. A problem in one domain cannot hold
up the other domains. The App shows unavailable or incomplete sections
and lets a person continue in another domain. Check the requested tip at
the end of a current read. If it changed, discard the mix and refresh.
An exact historical read stays at its selected revision.

The logical identity of a concept is its publisher, bundle root and OKF
path. Its version includes the immutable Lore revision. A citation records
the contributing repository, revision, path and digest of each source.
Preserve both identities when a path crosses a Lore link. Confirm native
revision and content location on every read. Never follow an arbitrary
network URL, load code, resolve an unpinned dependency or treat a label
as an identifier. Bound depth, fan-out, bytes, file count and time before
constructing a response. The first read profile admits 128 directories,
512 files, 16 relative path components, 512 UTF-8 bytes per path,
256 KiB per file and 16 MiB of source bytes per bundle. Use a total
60-second request deadline for a bundle and fail if it cannot be
established within those bounds. Only authorized files from the pinned
logical tree can contribute. Check each listing echoes the logical
repository, revision selector and path, and check the native immutable
contributor on the individual file. Reject ambiguous paths and cyclic
derivations. The first review slice verifies bundle-local sources and
keeps external citations authored. Unsupported native evidence is
unavailable until a typed native owner adapter can establish it.

## Meaning and evidence

Use OKF's `type`, `title`, `description`, `resource`, `tags`, `sources`,
`generated`, `verified`, `status`, `stale_after` and `superseded_by` with
their upstream meanings. Preserve extension fields on review. Keep prose
and citations in Markdown. An index is a reading guide. Verify an entry
against its actual file and source grants before revealing even its title.
The formal definitions and measures remain in the publisher's Apache Ossie
model. The provider that advertises a matching metric runtime resolves the
definition and checks native evidence. Ontology never evaluates a model
expression or a program found in a bundle.

Identify concepts from the actual files in a bounded bundle. A Markdown
file with only a nonempty OKF type qualifies. Skip hidden paths, reserved
`index.md` and `log.md` files at any level, and Markdown without a type.
Treat other assets as possible evidence. Resolve a leading slash from
the bundle root and other relative paths from the containing directory.
Respect case and URI escaping, reject ambiguous or escaping paths, and
never read through a link outside the admitted bundle. Preserve unknown
types, unknown keys at every level and unedited frontmatter when preparing
a change. An empty string, empty list or null is absent. Accept singleton
values for list fields, including a single mapping for a verification or
source and a single tag containing a comma. Ignore an incomplete optional
entry with a warning. It supplies no verified evidence.

Absent status means stable in OKF. A draft, a deprecated entry or an
unknown status stays out of current-definition results. Keep such entries
available for explicit review. Show a malformed freshness date as unknown.
At or after a valid `stale_after`, mark the entry for review. Never infer
that a stale claim is false. Follow a replacement only from a deprecated
entry, preserving both revisioned identities and detecting cycles.

Accept an RFC 3339 instant or a calendar date at midnight UTC in both
quoted and YAML timestamp forms. Only a verification at or after the last
meaningful generation is current. With no generation use all valid events.
An unreadable generation time cannot establish current review. Show the
OKF trust tier as declared by the document. A current `human:` verifier
implies human review, other current actors imply machine confirmation,
and no current event leaves the concept unverified. Keep the original
verification history across edits. Stamp meaningful changes with the
new generation time and the actual producer. Never manufacture a human
review from a push, a sign-in or an agent acting for a person.

| Material | What a reader can establish |
|---|---|
| Modeled concept | A publisher defined a term at a particular scope and revision. |
| Observation | Its owner can currently establish the native record and provenance. A document that cites it remains a document. |
| Hypothesis or finding | An author made an inference with a stated scope, uncertainty and supporting or contrary evidence. |
| Feedback | A reader reported a problem or proposed a correction for a particular revision. It remains attributable to that source. |

Require a learned claim or correction to name its supporting material
using OKF sources. Resolve bundle-relative sources at the pinned root.
Resolve a native resource only through its declared owner's typed read,
as the caller. Treat ordinary external citations as authored references.
They cannot satisfy a requirement for verified native evidence. Distinguish
stale, superseded, incomplete and conflicting material. Keep independent
claims visible together with their authorized citations. Neither a vote
nor a self-asserted review proves an observation.

An OKF source may describe a population. Retain this text without using
it as a locator. Separate these statements and external references from
evidence independently read under current authority. Resolve internal
paths using the bundle's path rules. Never depend on a label, an index
excerpt or a search result to identify an underlying fact. A broken
ordinary Markdown link is allowed. It supplies no verified edge. A
missing dependency of a derived result withholds that result.

## Public vocabulary and native addresses

Qualify domain, scope and term IRIs using the trusted installation
authority, immutable repository identity and escaped path components.
Keep a concept's term stable across revisions of that path. Select
an exact version by revision. The versioned `ontology` resource URI
is the address to read. A current domain is
`ontology://domains/{repository}/{root_key}`. The record and its paired description
are `ontology://concepts/{repository}/{revision}/{root_key}/{+path}`
and `ontology://descriptions/concepts/{repository}/{revision}/{root_key}/{+path}`.
The root key is the canonical unpadded RFC 4648 base64url of the exact
UTF-8 root path, with `_` for the empty root. This preserves the boundary
between a potentially nested root and the terminal concept path.
Typed review selectors and records expose the original root and path.
Use the trusted Hub origin and the same root key to distinguish the
domain, bundle scope and term IRIs. IRIs are names and require no HTTP requests.
The optional OKF `resource` identifies the described asset. It cannot
replace the identity of the definition or grant access to the asset.
Check that asset under the reader's authority when it is a protected
reference. Only `sources` can establish derivation. Describing an asset
does not by itself say that the document was derived from that asset.

Describe the versioned concept as a [SKOS concept](https://www.w3.org/TR/skos-reference/)
and a [provenance entity](https://www.w3.org/TR/prov-o/). Its declared
SHACL shape targets `skos:Concept`. An ordinary link to a readable
concept yields `dcterms:references`. A verified derivation from an
entity uses `prov:wasDerivedFrom`. A readable replacement uses
`dcterms:isReplacedBy`. Emit only statements justified by the selected
source and current reads. Keep native evidence in the owner's vocabulary.
Use `prov:Entity` as the SHACL target of both reference and derivation
paths. A referenced concept also retains `skos:Concept`. A verified
Artifact, run evidence record or observation record can be the subject
of feedback. Its address is a `dcterms:references` target even when
the feedback lists different supporting sources. If both roles are
explicit and verified, preserve both predicates. An observation record
is a PROV Entity and retains its exact event class from Sim. The
record describes a measured occurrence and is distinct from the
simulation activity. Only a replacement must be a SKOS concept.
Use the same statements for relationship paging and JSON-LD. Text
matching, shared tags and Markdown links do not imply a hierarchy,
equivalence, causal relationship or successful computation.

Run-local definitions belong to the run's pinned composition. They
remain available there under the run's grants. They enter domain
discovery only through independent publication by the publisher.

## Reading and searching

Use standard MCP tools for domain listing, scoped concept resolution and
relationship paging. Use the SDK's `ai.veoveo/ontology` pairs for reading
each native concept and its JSON-LD description, and `ai.veoveo/knowledge`
for search. Resolve by path or qualified term exactly. A label match may
return several choices. Never pick a scope by search rank. Keep the
permitted terms, relationship direction, revision and citations together.
Give clients the exact native address of the selected resource.

Resolve a canonical qualified term through its exact publisher, root and
path. For a label, examine the local concept documents of every selected
bundle, using the same bounded logical inventory and document decoder as
review. Admit only matching claims and their complete dependency closures.
For current definitions, require the decoded stable status before admission.
Do not contact a native evidence owner for an unrelated claim. An admitted
dependency can also be a matching definition, but every returned choice
must satisfy the original selector and scope. Keep the same choice bound,
ambiguity rules, current publisher pin confirmation, and incomplete
failure if a required native read cannot be established within the budget.
Use a fresh request-local resolver on every call.

For current resolution, derive the repository and root constraints from the
qualified request before checking for duplicate domain addresses. A conflict
affects every selection containing that address, including global resolution.
An unrelated conflict cannot decide a lookup in a different scope. A missing
provider page or an undecodable declaration still prevents a complete answer.
Compare the entire selected set of serving bindings before and after the read.
Check a healthy scoped match and a disputed scope in one listing, a disputed
root alongside another root in the same repository, missing and malformed
coverage, and a conflict introduced during a read. An exact historical
revision continues to require its own native authorization.

For outgoing relationships of an exact concept, establish the subject's
required evidence and optional navigation and replacement targets using
the same exact-item reader as its description. Page only its checked
outgoing statements, using the existing statement validation and cursor.
Incoming or both-direction traversal and a supporting source as subject
still observe the complete admitted bundle. A denied optional target
supplies no edge, and a native read interruption does not establish a
complete relationship page.

The standard `search_knowledge` tool ranks the complete, permitted
`ontology.concepts` collection from current publishers within the SDK's
bounded snapshot contract. When a current snapshot is too large or cannot
be established, report that the search is incomplete and direct the
reader to select a domain. Never return the first few publishers as a
complete result. Discovery, opening a domain and exact reads are separate
operations. None waits for a collection search or requests embeddings.

The App can search one selected bundle through a native tool. Take the
repository, exact revision and root used for review, together with the
SDK's `KnowledgeQuery`. Use the same type selection, document builder,
ranking and hit format as the standard search. Read only the selected
domain and its required dependencies. Preserve the selected revision on
every hit and recheck its sources. The current-domain view requests
current definitions only and verifies that the selected pin still names the
serving revision before and after ranking. Exact review permits all
statuses. The current-domain resolver omits the explicit revision and checks
that results still belong to the displayed bundle. A draft or historical version can
appear in an explicit review without becoming a current definition.
Choosing a domain after ranking a global top twenty would lose valid
matches, so select the source before ranking.

The read policy is `ontology.concepts.read` plus the caller's current
access to all necessary sources. Enforce it before search, type filtering,
ranking, counting, building previews, resolving references or exporting.
Validate each dependency before exposing a derived statement, including
when reopening an old link or comparing two revisions. Withhold a claim
that needs an unreadable dependency, including its title, snippets, links
and counts. Omit an independent optional edge if its participant is no
longer readable. A missing or denied subject reads as unavailable. Do not
disclose the identity of a withheld source in diagnostics. Return private
answers with zero cache lifetime. Store no raw evidence or search material
in a shared cache or process log.

A source receipt is part of the same review. Expose it only for an
admitted concept or a checked supporting file of an admitted concept.
Apply this rule when a caller opens a saved receipt URI or uses it as a
relationship subject. A bare path that Lore could read does not establish
that it is evidence for a visible concept.

An exact receipt read establishes only the requested file's eligibility.
Use the same bounded logical tree scan and resolution of canonical source
locators. For a decoded concept, admit its complete dependency closure,
including native evidence. Ordinary navigation and replacement links are
optional and do not determine receipt eligibility. For a supporting file,
read and decode candidate documents to find explicit sources or described
resources that resolve to that exact path in the selected bundle. Admit
the entire claim of each such candidate until one establishes the file as
a checked dependency. A denied claim cannot authorize the file, and a
separately admitted claim may still establish the same dependency. Invalid
concepts and unreferenced files read as unavailable. Keep the existing
request-local file, byte, directory, claim and native-call bounds, cycle
checks and deadline. Do not retain admission across requests. Complete
relationship traversal that needs incoming edges or uses a supporting source
as subject still observes the admitted bundle for its edges.

### Evidence from a reviewed concept

A response to a prior claim identifies the exact concept that was
reviewed, even after the publisher has edited the path. Take a structured
selection of repository, revision, root and path. Resolve it as the
reader. Generate the canonical versioned concept URI from that selection.
When feedback describes the selected record, it can be the top-level
`resource` of the feedback. When a correction or conclusion derives from
that revision, include it in `sources` with a stable citation ID. Keep
the original subject of an amended document. Use `dcterms:references`
for the subject of feedback and `prov:wasDerivedFrom` for a checked
source, following [OKF provenance](https://github.com/open-knowledge-format/open-knowledge-format/blob/dfef2d1572aba0f9a1b7d305f6cf02836b62cce1/SPEC.md#51-provenance-sources).

For an exact native citation, require the canonical address to parse
and serialize identically in the service's typed concept route.
Resolve it in process with the original reader and installation.
Read only its required dependencies. A directory listing may be
necessary to disambiguate paths. An unrelated document in the older
revision need not be downloaded or evaluated. A file digest on its own cannot
establish the reader's continuing right to see the claim. Check its
actual contributing source and the transitive support for the selected
concept. Never call back into MCP to follow the service's own address.

Share one finite request budget across nested reads, including time,
source count, bytes and depth. Reuse completed work within a request
by the full versioned identity. Detect visits to an active identity
as cycles. A missing or denied dependency withholds the claim and
its dependents. Keep independent results available. Reopening an old
review target does not put it on the current list of definitions.

### Artifact evidence

Use [Artifact's typed record](https://github.com/VeoveoAI/veoveo-mcp-artifact/blob/main/crates/veoveo-mcp-artifact/src/contract/calls.rs)
for a source of the form `artifact://artifacts/{artifact_id}`. Parse the
canonical address through its owner. Declare the delegated read on every
route that may need it, including search, exact review, comparisons and
relationships. Without that grant an independent local definition remains
readable. The server cannot establish a claim that depends on that source.
Every dependency of a derived claim must be established transitively.

Read the record through the caller's SDK client. Check the echoed identity,
available state and size. Present the verified resource, media type and
byte length, separately from the author's note. A permitted citation to
the Artifact has type `prov:Entity`. Avoid copying names, access lists,
session details, Task inputs, private metadata or transfer addresses into
the definition. Bound and deduplicate requests within each operation.
Repeat the checks after a long computation before returning its results.
When a source is unavailable, suppress the dependent result on every
surface. One failed source must leave other independent results usable.
Bound the time spent waiting for each native provider across the request.
When that allowance runs out, keep independent local results available.
Refusal for one object says nothing about the next object's permissions.

Charge the elapsed time for every Artifact read to the operation, even
when each answer arrives before its individual timeout. Share this
allowance across publishers and nested citations. Leave time to reopen
the evidence for the final selection under current access. Do not
reuse a successful authorization across that boundary.

Check deduplication with two publishers sharing one readable record. Expect
one native read of each distinct record per phase, including the fresh
verification after ranking. Check the slow-owner refusal separately because
an incomplete first bundle can end a global query before its sibling opens.

Distinguish a definitive refusal of a canonical native read from an
indeterminate verification failure by its typed response. A missing or
denied resource, including the owner's invalid-request or invalid-params
refusal, and an explicit authority refusal omit the dependent claim.
An Artifact record in an unavailable state has the same meaning.
An internal error, other unexpected RPC result, unavailable provider
target, failed credential or contract check, malformed result or positive
response with inconsistent
identity or required receipt fields cannot establish absence. Mark the
selection incomplete without identifying or counting the affected claims.
Credential acquisition for the existing native Lore routes follows the
same classification before attempting the file read.
Treat a timeout, transport interruption, cancelled read or exhausted
allowance as incomplete as well. Stop starting new checks of that peer
after a timeout or transport interruption. An isolated indeterminate
record leaves the remaining budget available for independent objects.
Cache each result only within its existing read phase. Completion of a
group preserves any earlier or newly observed incompleteness.

Give the same generic notice for a scoped search over an incomplete
view. Return the independent admitted results whose current evidence
still agrees. Do not suggest that an empty incomplete view establishes
absence. Neither the notice nor a refusal discloses withheld claims.
An ordinary object-level refusal alone does not flag a gap. Whole-
collection SDK search and other operations requiring completeness must
decline an incomplete selection. A user can open a single domain or an
exact concept independently of that search.

An exact read has no partial-result field. If a required proof could
not be checked, return the existing generic internal error (`-32603`)
without the record, receipt or owner error. A definitive refusal with
no incomplete check keeps the existing unavailable response (`-32602`).
This distinction also applies to a dependency of a dependency, an exact
description, a source file supported by a claim and the evidence needed
for comparison or preview. A complete proof of a supporting file through
one authorized claim is sufficient. A failing optional link cannot make
an independently established fact unreadable. A relationship page needs
a complete set in the requested direction. Refuse an incomplete set
before exposing membership or a page token. Never turn an unsuccessful
proof into an assertion of absence, or a reason to reuse an old receipt.

Reading an Artifact record establishes the identity and availability of
a retained product. That read alone establishes neither the contents of
the file nor the result of a scientific measurement. To report a checked
value, a reader must reopen the native measurement, its exact definition
and its evidence with the appropriate owner's contract. Sim's consumer
attester is one example. A knowledge document can explain that result
and link to it while remaining an authored interpretation.

### Native measurements as evidence

A finding about a particular execution can depend on more than access to
a report file. Cite the record the finding needs in OKF `sources`.
For a measured event, use
[Sim's native observation](https://github.com/VeoveoAI/veoveo-mcp-sim/blob/main/crates/veoveo-mcp-sim/DESIGN.md#inspecting-the-evidence)
at `sim://runs/{run}/events/{+point}`. The run is the originating Task.
Keep the exact URI from Sim. Reserved expansion preserves the literal
colon in the native point. Reject alternate encodings and description
addresses as citations. For membership in a selected
history or a claim about the experiment's inputs, cite the execution's
`sim://runs/{run}/evidence`. To claim that an inherited measurement
appears in a particular child, cite both. Cite a specific report as an
Artifact when its content also supports the conclusion. Keep feedback
about a record distinct from derivation from it.

Admit these two forms through Sim's contract feature. The typed native
reader reopens the selected evidence under the current caller. Check
the canonical URI, Task, origin and selected point or run, the bound
report and the qualified class returned by the owner. For an execution,
require the missing-revision flag exactly when the producer revision is
absent. A standalone build can lack that identity. Keep producer details
in the verified native evidence so each run can be checked independently.
Never supply a later deployment revision to complete a citation. A read of a
different event or a response with an inconsistent subject cannot support
the claim. Keep the SDK routes explicit. Unsupported, ambiguous or
differently selected providers cannot be reached by rewriting a reference
or falling back to a different server. Never dispatch a URL or a tool
named by a document.

The reviewer sees the native resource and report identity. For an
observation also show its actual qualified class, recorded entity, point
and tick. Preserve the event type on the relationship target. A run's
evidence record is a PROV Entity, distinct from the activity it describes.
Do not copy unrestricted report text, an entire history or the raw receipt
into a preview. Use the same projection in proposal checks and the App.
Offer a way to inspect the checked resource through the Catalog. The
publisher retains responsibility for the interpretation and choice of
evidence. Sim determines which observations occurred, which belong to a
history and whether a receipt is valid. A document cannot manufacture
a native observation by labeling itself as one.

Use the same rules for withdrawal, fresh review and incomplete results
as for Artifact. A typed Sim response which fails the run or observation
proof is indeterminate, even if the call succeeded. Its dependent claims
are withheld and its contents are never projected. A retained-world read
or recheck also preserves the distinction between refused native evidence
and evidence which could not be established. Bound each peer's elapsed
waits independently inside each request phase. A batch of slow simulation
reads cannot spend the allowance for file records. Deduplicate an exact source in that phase only.
When a readable parsed document names several direct Sim citations,
collect only the canonical typed native addresses from that document and
charge each distinct new visit against the existing closure bound. Open
up to two of them concurrently using the same caller and native record
reader, matching Sim's two native inspection slots per process. This
limits each phase's demand while preserving independent concurrency.
Preserve source order for the document and exact identity for every
response, including across nested selections. Resolve local paths,
other concepts and Artifact references through the existing traversal.

The 15-second Sim allowance measures wall time spent waiting on Sim
within a phase. A group of overlapping reads spends that elapsed interval
once, including denied replies. Each call's deadline is at most ten
seconds and cannot extend beyond the group's remaining absolute phase
allowance. Stop starting new Sim reads on timeout or transport failure,
retain any independently established results already in flight within
the deadline, and record uncompleted checks as incomplete. A cancelled
group cannot return unused allowance to a later group. Neither the
Artifact allowance nor the outer operation deadlines change. A fresh
phase starts with an empty proof cache and its own allowance. A change
of evidence during admission or ranking invalidates its dependent
results. Recheck every dependency of a saved reference, proposal and
comparison. The absence of a particular grant or server
leaves independent definitions readable. Keep this integration on the
hosting side. The standalone Ontology contract has no Sim execution or
runtime dependency.

## Inspecting a retained world

A local definition must remain interpretable after execution without
joining the publisher catalog. An explicit read of
`ontology://worlds/{run}` starts with the selected Sim Task's verified
`sim://runs/{run}/evidence` under the same caller. This is a read-only
projection. Sim owns admission, observations, execution and the receipt
for each scope. Core owns declaration decoding and composition. Ontology
connects the two for a reader. It neither runs a script nor admits a
physical operation.

Use the world receipts from that exact response. Reopen each logical
path through the caller's normal Hub Lore route. Require the same logical
and contributing identities, byte count and SHA-384. Resolve the
complete closure with Core's expanded JSON-LD reader and composition
rules. The single root of the admitted import graph is the only scope
with no incoming import. Reject a missing or ambiguous root, a cycle,
an extra disconnected declaration or a different closure. Interpret
recorded capability requirements as declarations only. Reconstructing
a graph makes no assertion about which capabilities are available now.

Limit the read to 16 scopes, 256 KiB each and 2 MiB in total, depth
eight and 4,096 declarations. Bound the response and the total operation.
Recheck the evidence and the required current grants before answering.
If any check fails, withhold the result. Never substitute another Task,
a newer branch, an identically named term or a different source with the
same bytes. Do not retain private input bytes or a cross-request cache.

Return the run evidence address, report identity, root, source pins,
explicit imports, requirements and resolved classes, entities, instances,
relationships and facts. Preserve each qualified identifier, declaring
scope and role assignment. Keep source references inert. Pair the
world with `ontology://descriptions/worlds/{run}` through the SDK.
Describe the interpretation as a PROV Entity derived from the checked
Sim evidence. The description has the same authorization requirements
as the world itself. The App can open this address in the live Catalog.

Include an exact world domain IRI and native revision in the record.
Use the issuer and selected Task to name this domain and the immutable
report identity for its revision. An existing `resolve_concept` query
can select this domain and revision explicitly to look up a world
class by its exact IRI or local name. The optional scope restricts the
declaring scope. Return its declared class identity, scope, revision
and the world resource that contains it. Return ambiguity for repeated
names in different scopes. An entity or an instance is never an alias
for its class. No unscoped query, current domain listing, search or
publication operation scans retained worlds.

Preserve every Core identifier verbatim in the world record. The
SDK's vocabulary IRI profile for concept resolution is narrower. If
any matching class or declaring scope falls outside that profile,
report an unsupported resolution for the matching set. Keep the full
record readable. Do not mint aliases or silently drop a candidate.

The review App opens a checked native evidence citation or linked world class
and shows the
world separately from current domains. Let a person follow the imports,
inspect a class and its instances, and check who occupies the roles in
each relationship. Keep qualified identities visible for duplicate
names. Clear the previous result on selection, errors and loss of access.
Recheck a visible result and ignore out-of-order responses. An empty or
unavailable world cannot delay reading an ordinary knowledge bundle.

Present the declarations as navigable relationships. Show a compact
class hierarchy, the entities typed by the active class, their separate
instances and the facts that involve them. Give each role its actual
name and target. Use a group of role assignments for a fact with
several participants, preserving its arity. A qualified identifier is
available even for a repeated display name. Provide source details and
the raw record on demand. Navigating the current authorized projection
uses no new network reads. Keep large lists bounded and usable by
keyboard on narrow screens.
Publishing a local definition remains a separate, deliberate Lore change.

## Contributing and reviewing

Use ordinary Lore branches for drafts and feedback. The person or agent
chooses the meaning, scope, evidence, limitations and proposed change. The
platform supplies the publisher, revision, path, source identities, native
links and effective reads. Resolve a proposal against an exact base. Verify
the target and citations, display the source difference and retain unknown
fields. New hypotheses start as drafts. An unsupported assertion cannot
be accepted as a verified result.

The read-only App shows admitted definitions and their actual evidence.
An agent prepares a reviewable OKF file for a normal Lore workspace.
A contributor reviews and pushes the proposal with their own Lore rights. Publication
requires a selected Factory MCP serving the reviewed revision. Recheck the base and source grants before accepting the
revision. A concurrent change requires a fresh comparison. Corrections and
retirements keep their original revision and citations available under
current access. Record what Lore establishes about a push separately
from any authorship or review asserted inside the file.

A domain publishes only content its repository readers may see. An
access check here cannot protect restricted prose already copied into an
accessible repository. Publishing a broader statement requires a separate
review and release into the intended audience's repository. An independent
publication has its own authority and lifecycle.

## Ontology App

Declare `ui://ontology/review` on the typed routes using the SDK's
[MCP Apps contract](https://github.com/VeoveoAI/veoveo-hub-sdk/blob/main/crates/veoveo-hub-sdk/src/apps/DESIGN.md).
Embed the [Hub UI bridge](https://github.com/VeoveoAI/veoveo-hub-ui/blob/main/DESIGN.md)
in the App document at startup. Use its host theme, server calls, resource
reads and navigation. Keep the revision selection, evidence checks and
late-response handling in the review view. Show which domain and concept
are selected. A long revision or path must wrap on a narrow display.
Link the concept resolver to this App using its standard MCP Apps tool
metadata. This gives the live catalog an independently discoverable
destination whenever the resolver and the App are both available.
The App initializes from a paged domain resource and presents the readable
current publishers and their admitted definition hierarchy in one navigation
pane. Collapse this pane behind a labeled browse control on narrow displays
so the selected concept is immediately visible. Keep search and secondary
review filters available in an expandable section. Start a bare visit at
Sources. An explicit host selection takes precedence.
Keep navigation interactive while the selected bundle
loads. Display its admitted named concepts, counts, and incomplete state
before any definition is requested. Automatically open just the first
Concept, or the first admitted record when no Concept is present. Manual
navigation always supersedes this read. A selected definition is the focus
of a directional relationship map with incoming and outgoing branches.
Group statements by exact endpoint separately in each direction, retain
every predicate and exact statement, and expand only when the distinct
neighbor count requires it. Use directional curves and type-specific
glyphs, with keyboard and pointer focus following the same admitted nodes.
A neighbor history stays within the selected exact revision and is cleared
or rechecked with its authorization. Use the authorized adjacency page only.
Show the authored definition and
evidence alongside the map. No automatic cross-publisher or per-neighbor
fan-out. Exact paths,
addresses, source receipts and original markup remain available in disclosures.
Use inert text and only supported native reads or host navigation.

The App is read-only. Agents use the preparation and comparison tools and
Lore's ordinary editing, review and publication workflow. Remove the App UI
association from draft preparation. Do not ask a reader to type repository
IDs, revisions, paths or native resource addresses, and do not provide an
editing or preparation form. Open exact revision review from supported
host tool input or a choice of a publisher's applied revision.
Check the resulting owner selection on every route.
A linked comparison may use its exact typed host input. Resolve a linked
concept through the native operation and check the resulting readable record
and bundle before displaying it. The current directory describes only selected
publishers. Working branches stay in Lore. A private revision
is reachable from its admitted exact review context. A retained-world view can
be opened from a checked native execution or observation citation. Recheck its
explicit native world identity as before. A failed context or selection
clears its dependent material. Ignore late replies to a superseded selection,
including when initialization or an automatic read overlaps manual navigation.

Use the optional host App location bridge for exact definition bookmarks. A
flat location accepts the exact concept resource, the repository, revision
and root selection, or both when they agree. Reject malformed and mixed
locations. Read the native resource and its exact admitted bundle afresh.
Use the host's gallery history model. The first checked definition opened
from Sources pushes one preview entry. Later definitions replace its exact
address. Graph Back retraces checked neighbors within that preview. Browser
Back returns to Sources and Forward rechecks the preview. Sources closes the
named preview parameters, including on a copied link. An empty push cannot
remove parameters. Render the directory immediately and avoid a duplicate
discovery read when the host acknowledges the empty location. Loading an
initial or restored location never pushes another entry.
Bookmarks do not make an exact revision current or extend a grant. Hosts
without the location bridge retain the authorized in-view neighbor history.

### Finding sources on a first visit

Apply the [SDK composition contract](https://github.com/VeoveoAI/veoveo-hub-sdk/blob/main/crates/veoveo-hub-sdk/DESIGN.md#composing-providers)
to the Sources page and agent discovery alike. The selected MCP declares
the root. A bounded title labels that declaration. Keep the provider and
root visible. Offer review of its applied revision even when every entry
is a draft. An exact citation identifies one review target and gives no
authority to enumerate others.

Use `discover_domains` for the progressive directory. It wraps the same
typed page as `list_domains` with an incomplete flag. The strict collection
and resource refuse partial results. Show healthy sources when an independent
provider has yet to answer or supplies an invalid declaration. Withhold
ambiguous owner addresses when several deployments claim the same repository
and root. A constrained reader never follows a directory limit with a native
repository search. Opening a citation cannot enumerate siblings or history.

Show incomplete coverage alongside the page count on Sources and in the
publisher list beside an open definition. Filtering the page, including
down to zero matches, preserves the warning. A complete directory reply
clears it. Check the same readable publisher throughout these transitions.

Filter the directory locally and offer a separate explicit search of
current terms through the existing Knowledge tool. Reopen each hit at
its checked serving identity. A directory entry identifies a scope. It
cannot renew a search result because the revision and readable records
can change while the directory stays identical. After a minute, clear
the results of a completed global search and keep the query available
for an explicit repeat. Never request embeddings on a timer. Verify that
an earlier reply or timer cannot replace or clear a newer search.
Keep scoped search within the selected
bundle. Keep the directory, search, definition and
relationship requests independent. Apply a response only to its current
selection. Replace pending content immediately on navigation. Withhold
failed relationships independently of a successful record. Recheck the
directory on return and while visible. Discard obsolete private labels,
history, previews, terms and comparisons when their scope changes.
Never infer complete absence from an empty publisher page. When the
selected current publisher fails validation or refuses a read, immediately
clear the selection and cached publisher labels. Restart `discover_domains`
from the first page. Only its fresh answer may restore a card. Keep the
reader in the unavailable state until they choose an admitted source.
A failed read from an older selection cannot interrupt navigation or
discard a newer list. Check a held directory page across refusal and a
late failure after the reader has moved on.

Refresh checks the visible publisher page alongside an open definition,
an exact review, a retry or a retained world. Start both requests without
waiting for either reply. A refresh supersedes a pending directory read.
On Sources, issue just one directory request. Verify that a delayed older
page cannot restore a withdrawn choice and that a failed directory read
does not erase an independently readable exact review.

While visible, use the existing minute recheck for the admitted directory
page and the selected bundle as well as retained worlds. These are
independent reads through this App's own MCP. A directory page cannot
authorize a bundle, and a missing row on one page cannot revoke it.
Recheck a current domain at its owner URI and an exact review only at
its immutable selection. Skip overlapping background work. Check that
an unchanged answer leaves focus, filters and the open definition intact.
Apply a changed refresh page directly after checking its selection.
Verify an idle withdrawal and return, refusal of an exact read and a late
answer after navigation. A returning choice requires an explicit selection.
After a failed exact review, clear the title and content. Offer a
fresh read of that same immutable selection or a return to Sources. Neither
action can substitute the current branch or reuse an old access check.
If a definition fails after the list loads, clear the list, graph and
evidence too. Retry the definition with its original URI and immutable
selection. Recheck membership and require a current term to still be
current. An explicit reviewer may also reopen just the revision list.
Refresh and the inline retry buttons in a failed view repeat the same
checked read alongside a fresh directory request. Restore the publisher
and retry before the scheduled check. Its row can return without
waiting for the definition, and the definition can reopen even if the
directory is unavailable.

When browsing a current publisher, a definition click reads an immutable
record. Before displaying it, call `resolve_concept` with the qualified
term, domain and scope, omitting the revision. Require an exact match to
the selected concept, including its resource and revision. Check the same
membership for subsequent relationship pages and both claims in a
comparison. A first relationship page already received when checking the
definition can share that check. Never delay the definition for a graph.
Keep exact review and its evidence on their explicit revision.

Withdraw the provider after opening the current list, keeping the historical
record readable. Before the next directory refresh, click the same term
and a graph neighbor. A missing, ambiguous, changed or failed resolution
clears the old selection and restarts publisher discovery from the first
page. In a comparison, a refusal limited to the peer follows the
independent peer rule below. An earlier response cannot clear or populate
a newer selection.
Check recovery, an independently readable exact review and late graph
and comparison replies.

The App runs in a scripts-only sandbox. Search, class lookup and claim
comparison use local button activation and keyboard input. Validate the
controls locally and never rely on native form submission. Keep the
sandbox policy unchanged. When pressing a definition or a graph neighbor
returns focus to the frame, let the click choose the definition to
recheck. Verify its exact membership and current access before showing it.
A cancelled gesture rechecks the previous selection. Returning from a
hidden page rechecks immediately.

Keep the ordinary all-concepts view. A review queue filters only the
summaries already admitted in the selected bundle. Group by authored
type, or select actual draft status, stale material or Feedback. The broad
review queue includes drafts, Hypothesis, Correction, Feedback and stale
rows with their original status. Show counts of the readable rows and
identify incomplete results. These filters do not discover other
branches, establish disagreement, infer publication, or change a draft.

A reader can explicitly compare the selected claim with another visible
claim at a different path in the same exact bundle. Read both records
under current access when requested, check their exact selection, qualified
identity, summary and logical/contributing source receipt. The selected
record must still agree with its previously admitted source and text.
Render their authored text, lifecycle, trust, freshness, scope and evidence
side by side using the inert revision-comparison cards. Keep this distinct
from comparing one path across two revisions. No interpretation of which
claim is true or proposal to publish follows automatically. Filtering and
reading claims are read-only actions. Invalidate the comparison on
any change of subject, bundle, filter or other claim and on a fresh access
check. If only the second claim becomes unavailable, discard its previously
visible summary and matching results, mark the selection incomplete and
ask for refresh while keeping independently readable material. A failure
of the selected claim clears its material promptly,
even while the other read is outstanding. A failed secondary read must
not cancel the current recheck of the selected claim.

Use the same typed operations in the App and agent clients. Show the
definition, its sources, status and freshness together. Explain which
observations the reader could independently verify. Render prose and
filenames as inert text. Follow native resources only by an admitted
operation. A selected concept can open the Hub’s current relationship graph
through the standard `ui/open-link` request to
`/catalog#record=<encoded exact native record URI>`. Keep the same cited
edges readable as text in the App, including further relationship pages.
Clear selected material if a read or traversal fails, and reconcile the
displayed selection on refresh or return to the App. Never embed external content from a concept.

A contribution starts in the agent's tool workflow with a target path,
exact base and intended change. The agent may prepare one checked file for
an ordinary Lore workspace. The App never prepares, edits, stages, downloads
or publishes a contribution. Its linked review of an existing revision and
read-only comparison keep publication and authority separate.

### Reviewing a change

Use `compare_concept` to compare the same path and root at two exact,
authorized revisions of one repository. Name the serving branch
and revision only when the selected MCP establishes them. A readable
working revision can still be compared before publication.
Check both selections again before showing the result. Distinguish a new
path from a withheld file. A missing read cannot be used to claim a
deletion or to prepare a replacement. Use the source text, file receipts
and resolved citations for the comparison. Let the reader inspect what
changed in the meaning, evidence and review history independently.
Disagreement between two readable claims is a reason to show both.

The `prepare_concept` operation takes an exact base and a proposal for
one path. Select the publisher's serving branch from the
authorized domain listing or name a working branch explicitly. The
latter can be used in an unpublished repository. Use the native branch
listing to check the named branch. Never infer selection from branch names
or listing order. Check that the chosen branch
tip matches the base revision before preparation and before returning
the preview. A named working branch is no assertion of publication.

Choose creation or amendment explicitly. For creation, check the
containing tree and require a free path. For amendment, require the exact
readable base file. Validate and display the amended document through
the same OKF reader and source checks as a file read from Lore. Keep
unknown fields and prior verification events, including nested metadata.
Use stable source IDs for Markdown footnotes. Preserve attribution across
an edit that reorders the citations.

People and agents may supply a source locator without inventing a
footnote ID. Reuse the admitted file's ID for the same source or derive
a stable ID from the locator. Preserve an explicit, unambiguous ID.
Return the resulting citations in the tool preview. Preparing an amendment
keeps existing citations. A selected App record exposes its native address
for review through the admitted read-only navigation.

Distinguish initial focus in the embedded explorer from returning after
leaving it. The first pointer or keyboard selection must reach its target
even if the definition took time to load. On returning from another
window or a hidden page, re-admit the displayed current or exact bundle
and the selected record. Clear stale comparisons and material immediately.
Preserve only a still-admitted selection. Keep the same checks for a
retained world. Do not persist App state to browser storage.

For a concept already admitted by its bundle, request its definition
and the first page of adjacent statements independently. Display the
definition as soon as its own checks pass. Display statements only after
both checks pass for the same selection. Discard late or failed results,
including a page that arrives before a refused definition. A locator
supplied by the host must still pass its exact membership and source
checks. Never prefetch another concept or the pages behind a cursor.

Generate draft files for concepts, hypotheses, findings, feedback and
corrections. An authored finding must identify its evidence. Feedback
and corrections identify a selected source and revision. Make the scope,
limitations and a proposed test explicit in the prose where relevant.
Record the tool and its version when it generates the document, along
with the time of a meaningful change. This cannot confirm the new text
on behalf of a reviewer. Refresh the current base before returning a
preview. A later branch change calls for a new review. Native Lore
publication still checks for intervening changes at push time.

The review preview preserves extension values and verification history by
merging the typed change into the original YAML mapping, then parsing the
serialized result again and checking that all field values agree. Meaningful
edits may change YAML formatting or comments. The original source remains
available for the before-and-after review. An unchanged frontmatter mapping
keeps its original text. The preview is never a published revision.
