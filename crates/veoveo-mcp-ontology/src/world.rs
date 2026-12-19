//! Reopen the exact sources of one authorized retained Sim execution and
//! interpret them using Core. No physical admission or capability use.
use crate::{
    contract::*,
    identity,
    lore::{File, MAX_FILE_BYTES, ReadError, Reader},
    simulation,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroUsize,
    time::Duration,
};
use veoveo_hub_sdk::ontology::{
    Concept, ConceptQuery, ConceptSelector, NativeRevision, OntologyDescription, RelatedNode,
    VocabularyIri,
};
use veoveo_mcp_sim::api::{
    NativeSourceReceipt,
    evidence::{EvidenceResource, RunEvidence},
};
use veoveo_ontology::{
    Composition, CompositionLimits, Participant, Reference, ResolvedPin, RevisionId, RoleKind,
    ScopeId, ScopePin, SourceBytes, SourceId, SourcePin, SourceRevision, TypeId, compose,
    decode_definition,
};
use veoveo_types::{ResourceAddress as _, ResourceUri, TaskId};

const MAX_SCOPES: usize = 16;
const MAX_SOURCE_BYTES: usize = 2 * 1024 * 1024;
const MAX_PROJECTION_BYTES: usize = 2 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(60);
const NATIVE_READ_LIMIT: Duration = Duration::from_secs(10);

fn bounds() -> CompositionLimits {
    let positive = |limit| NonZeroUsize::new(limit).expect("world bound");
    CompositionLimits {
        sources: positive(MAX_SCOPES),
        bytes: positive(MAX_SOURCE_BYTES),
        depth: positive(8),
        declarations: positive(4096),
    }
}

fn source_identity(
    native: &veoveo_mcp_sim::api::SourceIdentity,
) -> Result<SourceIdentity, ReadError> {
    Ok(SourceIdentity {
        repository: RepositoryId::parse(native.repository.as_str())
            .map_err(|_| ReadError::Invalid)?,
        revision: Revision::parse(native.revision.as_str()).map_err(|_| ReadError::Invalid)?,
        path: RelativePath::parse(&native.path).map_err(|_| ReadError::Invalid)?,
    })
}

fn source_receipt(native: &NativeSourceReceipt) -> Result<SourceReceipt, ReadError> {
    Ok(SourceReceipt {
        logical: source_identity(&native.logical)?,
        contributor: source_identity(&native.contributor)?,
        digest: native.digest.clone(),
        bytes: native.bytes,
    })
}

fn revision(reader: &Reader, identity: &SourceIdentity) -> Result<SourceRevision, ReadError> {
    Ok(SourceRevision {
        source: SourceId::new(reader.source_url(identity).as_str())
            .map_err(|_| ReadError::Invalid)?,
        revision: RevisionId::new(identity.revision.as_str()).map_err(|_| ReadError::Invalid)?,
    })
}

async fn reopen(reader: &Reader, expected: &SourceReceipt) -> Result<File, ReadError> {
    let file = reader.exact_file(&expected.logical).await?;
    if &file.receipt != expected {
        return Err(ReadError::Changed);
    }
    Ok(file)
}

struct Input {
    file: File,
    pin: ScopePin,
    contributor: SourceRevision,
}

async fn inputs(
    reader: &Reader,
    evidence: &RunEvidence,
) -> Result<BTreeMap<ScopeId, Input>, ReadError> {
    let world = &evidence.inputs.world;
    if !(1..=MAX_SCOPES).contains(&world.len()) {
        return Err(ReadError::Bound);
    }
    let mut total = 0usize;
    let mut unique = BTreeSet::new();
    let mut inputs = BTreeMap::new();
    for (scope, native) in world {
        if native.bytes == 0 || native.bytes > MAX_FILE_BYTES {
            return Err(ReadError::Bound);
        }
        total = total
            .checked_add(native.bytes)
            .filter(|total| *total <= MAX_SOURCE_BYTES)
            .ok_or(ReadError::Bound)?;
        let scope = ScopeId::new(scope).map_err(|_| ReadError::Invalid)?;
        let expected = source_receipt(native)?;
        let logical = revision(reader, &expected.logical)?;
        if !unique.insert(logical.source.clone()) {
            return Err(ReadError::Invalid);
        }
        let contributor = revision(reader, &expected.contributor)?;
        let file = reopen(reader, &expected).await?;
        let pin = ScopePin {
            scope: scope.clone(),
            source: SourcePin {
                revision: logical,
                digest: expected.digest,
            },
        };
        inputs.insert(
            scope,
            Input {
                file,
                pin,
                contributor,
            },
        );
    }
    Ok(inputs)
}

fn compose_world(
    inputs: &BTreeMap<ScopeId, Input>,
) -> Result<(Composition, Vec<WorldScope>), ReadError> {
    let pins = inputs
        .iter()
        .map(|(scope, input)| (scope.clone(), input.pin.clone()))
        .collect::<BTreeMap<_, _>>();
    let supplied = inputs
        .values()
        .map(|input| SourceBytes {
            pin: input.pin.clone(),
            bytes: &input.file.bytes,
            contributors: BTreeSet::from([input.contributor.clone()]),
        })
        .collect::<Vec<_>>();
    let mut roots = pins.keys().cloned().collect::<BTreeSet<_>>();
    let mut requirements = BTreeSet::new();
    let mut scopes = BTreeMap::new();
    // Use the same bounded decoder to establish imports and declared requirements.
    // Discard these declarations before decoding the reachable closure in Core,
    // which enforces the aggregate declaration and depth bounds.
    for (scope, input) in inputs {
        let declaration = decode_definition(&input.pin, &input.file.bytes, &pins, bounds())
            .map_err(|_| ReadError::Invalid)?;
        let imports = declaration
            .imports
            .into_iter()
            .map(|pin| pin.scope)
            .collect::<Vec<_>>();
        for import in &imports {
            roots.remove(import);
        }
        requirements.extend(declaration.requirements.iter().cloned());
        scopes.insert(
            scope.clone(),
            WorldScope {
                scope: scope.clone(),
                source: input.file.receipt.clone(),
                imports,
                requirements: declaration.requirements,
            },
        );
    }
    if roots.len() != 1 {
        return Err(ReadError::Invalid);
    }
    let root = roots.first().expect("one checked root");
    let graph = compose(
        &pins[root],
        &supplied,
        &requirements,
        bounds(),
        |pin, bytes| decode_definition(pin, bytes, &pins, bounds()),
    )
    .map_err(|_| ReadError::Invalid)?;
    if graph.closure().len() != inputs.len() {
        return Err(ReadError::Invalid);
    }
    // The declared requirements make offline structural reconstruction possible.
    // Do not describe them as currently available capabilities.
    let scopes = graph
        .closure()
        .iter()
        .map(|ResolvedPin { pin, .. }| scopes.remove(&pin.scope).ok_or(ReadError::Invalid))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((graph, scopes))
}

fn domain_iri(origin: &url::Url, run: TaskId) -> Result<VocabularyIri, ReadError> {
    let mut url = origin.clone();
    url.path_segments_mut()
        .map_err(|_| ReadError::Invalid)?
        .clear()
        .extend(["ontology", "vocab", "worlds"])
        .push(&run.to_string());
    VocabularyIri::new(url.as_str()).map_err(|_| ReadError::Invalid)
}

/// Recognize only the exact issuer-qualified domain returned by this provider.
pub(crate) fn domain_run(origin: &url::Url, domain: &VocabularyIri) -> Option<TaskId> {
    let url = url::Url::parse(domain.as_str()).ok()?;
    if url.origin() != origin.origin() {
        return None;
    }
    let mut segments = url.path_segments()?;
    if segments.next() != Some("ontology")
        || segments.next() != Some("vocab")
        || segments.next() != Some("worlds")
    {
        return None;
    }
    let run = TaskId::parse(segments.next()?).ok()?;
    if segments.next().is_some() || domain_iri(origin, run).ok().as_ref() != Some(domain) {
        return None;
    }
    Some(run)
}

fn world_projection(
    reader: &Reader,
    evidence: &RunEvidence,
    graph: Composition,
    scopes: Vec<WorldScope>,
    report: ResourceUri,
) -> Result<RetainedWorld, ReadError> {
    let meaning = &evidence.history.meaning;
    let event_type = TypeId::new(meaning.event_type.as_str()).map_err(|_| ReadError::Invalid)?;
    let event = graph
        .resolve_type(graph.root(), &Reference::Id(event_type))
        .map_err(|_| ReadError::Invalid)?;
    let declaring_scope = &graph.types()[&event].scope;
    let definition = source_receipt(&evidence.history.definition_source)?;
    if !scopes
        .iter()
        .any(|scope| &scope.scope == declaring_scope && scope.source == definition)
        || meaning.definition != definition.digest
    {
        return Err(ReadError::Invalid);
    }
    let classes = graph
        .types()
        .iter()
        .map(|(id, defined)| WorldClass {
            id: id.clone(),
            scope: defined.scope.clone(),
            label: defined.alias.clone(),
            parents: defined.definition.parents.iter().cloned().collect(),
        })
        .collect();
    let entities = graph
        .entities()
        .iter()
        .map(|(id, defined)| WorldEntity {
            id: id.clone(),
            scope: defined.scope.clone(),
            label: defined.alias.clone(),
            types: defined.definition.types.iter().cloned().collect(),
        })
        .collect();
    let instances = graph
        .instances()
        .iter()
        .map(|(id, defined)| WorldInstance {
            id: id.clone(),
            scope: defined.scope.clone(),
            label: defined.alias.clone(),
            entity: defined.definition.entity.clone(),
        })
        .collect();
    let relationships = graph
        .relationships()
        .iter()
        .map(|(id, defined)| WorldRelationship {
            id: id.clone(),
            scope: defined.scope.clone(),
            label: defined.alias.clone(),
            roles: defined
                .definition
                .roles
                .iter()
                .map(|(name, role)| WorldRole {
                    name: name.clone(),
                    kind: match role.kind {
                        RoleKind::Entity => WorldRoleKind::Entity,
                        RoleKind::Instance => WorldRoleKind::Instance,
                        RoleKind::Either => WorldRoleKind::Either,
                    },
                    target: role.target.clone(),
                    min: role.min,
                    max: role.max,
                })
                .collect(),
            keys: defined
                .definition
                .keys
                .iter()
                .map(|key| key.iter().cloned().collect())
                .collect(),
        })
        .collect();
    let facts = graph
        .facts()
        .iter()
        .map(|(id, fact)| WorldFact {
            id: id.clone(),
            scope: fact.scope.clone(),
            relationship: fact.relationship.clone(),
            assignments: fact
                .assignments
                .iter()
                .map(|(role, participants)| WorldAssignment {
                    role: role.clone(),
                    participants: participants
                        .iter()
                        .map(|participant| match participant {
                            Participant::Entity(id) => WorldParticipant::Entity { id: id.clone() },
                            Participant::Instance(id) => {
                                WorldParticipant::Instance { id: id.clone() }
                            }
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    let run = evidence.run;
    let record = RetainedWorld {
        run,
        resource: identity::address(OntologyResource::World(run))?,
        evidence: EvidenceResource::Evidence(run)
            .to_uri()
            .map_err(|_| ReadError::Invalid)?,
        report,
        domain: domain_iri(reader.origin(), run)?,
        revision: NativeRevision::new(evidence.report.artifact.to_string())
            .map_err(|_| ReadError::Invalid)?,
        root: graph.root().clone(),
        event_type: meaning.event_type.clone(),
        definition: meaning.definition.clone(),
        interpretation: meaning.interpretation.clone(),
        scopes,
        classes,
        entities,
        instances,
        relationships,
        facts,
    };
    if serde_json::to_vec(&record)
        .map_err(|_| ReadError::Invalid)?
        .len()
        > MAX_PROJECTION_BYTES
    {
        return Err(ReadError::Bound);
    }
    Ok(record)
}

pub(crate) async fn read(reader: &Reader, run: TaskId) -> Result<RetainedWorld, ReadError> {
    read_selected(reader, run, None)
        .await?
        .ok_or(ReadError::Unavailable)
}

pub(crate) async fn read_selected(
    reader: &Reader,
    run: TaskId,
    expected: Option<&NativeRevision>,
) -> Result<Option<RetainedWorld>, ReadError> {
    tokio::time::timeout(DEADLINE, async {
        let (evidence, proof) = simulation::read_run(reader.caller(), run, NATIVE_READ_LIMIT)
            .await
            .map_err(|_| ReadError::Unavailable)?
            .ok_or(ReadError::Unavailable)?;
        if expected
            .is_some_and(|revision| revision.as_str() != evidence.report.artifact.to_string())
        {
            return Ok(None);
        }
        let SimulationEvidence::Run { report, .. } = proof.projection else {
            return Err(ReadError::Invalid);
        };
        let inputs = inputs(reader, &evidence).await?;
        let (graph, scopes) = compose_world(&inputs)?;
        drop(inputs);
        let record = world_projection(reader, &evidence, graph, scopes, report)?;
        // Reopen the exact immutable file identities, then repeat native owner
        // admission after our independent source reads. The latter checks the
        // retained Task, recording and its own required input grants again.
        for scope in &record.scopes {
            reopen(reader, &scope.source).await?;
        }
        let (_, current) = simulation::read_run(reader.caller(), run, NATIVE_READ_LIMIT)
            .await
            .map_err(|_| ReadError::Unavailable)?
            .ok_or(ReadError::Unavailable)?;
        if current.stamp != proof.stamp {
            return Err(ReadError::Changed);
        }
        Ok(Some(record))
    })
    .await
    .map_err(|_| ReadError::Incomplete)?
}

pub(crate) fn description(world: &RetainedWorld) -> OntologyDescription {
    OntologyDescription {
        id: world.resource.clone(),
        types: vec![identity::entity()],
        direct: BTreeMap::from([(
            identity::derives_from(),
            vec![RelatedNode {
                id: world.evidence.clone(),
                types: vec![identity::entity()],
                referenced_by: vec![],
            }],
        )]),
        reverse: BTreeMap::new(),
    }
}

/// Lookup is deliberately confined to the selected retained composition. All
/// qualified class declarations are considered, and an unrepresentable
/// matching SDK term or scope fails the whole selected result.
pub(crate) fn concepts(
    world: &RetainedWorld,
    query: &ConceptQuery,
) -> Result<Vec<Concept>, ReadError> {
    let mut concepts = Vec::new();
    for class in &world.classes {
        if query
            .scope
            .as_ref()
            .is_some_and(|scope| scope.as_str() != class.scope.as_str())
        {
            continue;
        }
        let matched = match &query.selector {
            ConceptSelector::Term { term } => term.as_str() == class.id.as_str(),
            ConceptSelector::Label { label } => label == class.label.as_str(),
        };
        if !matched {
            continue;
        }
        concepts.push(Concept {
            domain: world.domain.clone(),
            scope: VocabularyIri::new(class.scope.as_str())
                .map_err(|_| ReadError::UnsupportedIdentity)?,
            term: VocabularyIri::new(class.id.as_str())
                .map_err(|_| ReadError::UnsupportedIdentity)?,
            label: class.label.as_str().to_owned(),
            revision: world.revision.clone(),
            resource: world.resource.clone(),
            types: vec![identity::iri("http://www.w3.org/2002/07/owl#Class")],
        });
        if concepts.len() > 100 {
            return Err(ReadError::Bound);
        }
    }
    Ok(concepts)
}
