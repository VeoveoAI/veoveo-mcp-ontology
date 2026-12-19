//! Current publisher discovery and exact review use ordinary typed reads.
use super::OntologyMcp;
use crate::{
    bundle::Bundle,
    contract::*,
    identity,
    lore::{DomainMetadata, ReadError, Reader},
    world,
};
use rmcp::{ErrorData as McpError, RoleServer, service::RequestContext};
use std::time::Duration;
use veoveo_hub_sdk::{
    definition::{CollectionRequest, List, ReadCollection},
    hosting::{ToolError, hub_identity},
    hub::HubCallSelection,
    knowledge::{
        KnowledgeHit, KnowledgeQuery, KnowledgeResults, KnowledgeSearch, KnowledgeTypes,
        MAX_SNAPSHOT_RECORDS, MAX_SNAPSHOT_TEXT_BYTES, SearchContext, SnapshotDocument,
        rank_snapshot,
    },
    ontology::{
        Concept, ConceptQuery, ConceptResolution, ConceptSelector, DomainPage, OntologyDescription,
        OntologyDomains, OntologyRelationships, RelationshipPage,
    },
};
use veoveo_mcp_embedding::client::EmbeddingClient;
use veoveo_types::{Collection, LiveKeyset, Pager, Sha384Digest};

type Context = RequestContext<RoleServer>;
const MAX_GLOBAL_DOMAINS: usize = 32;
const SEARCH_DEADLINE: Duration = Duration::from_secs(120);

pub(super) fn error(reason: ReadError) -> McpError {
    match reason {
        ReadError::Unavailable => {
            McpError::invalid_params("The selected concept or source is unavailable.", None)
        }
        ReadError::UnsupportedIdentity => McpError::invalid_params(
            "A selected class or scope is outside the SDK vocabulary IRI profile. Read the retained world for its exact identity.",
            None,
        ),
        ReadError::Proposal => {
            McpError::invalid_params("The proposed document or selection is invalid.", None)
        }
        ReadError::Bound => McpError::invalid_params(
            "The complete selected source exceeds the read bounds.",
            None,
        ),
        ReadError::Changed => McpError::invalid_params(
            "The current source changed during the read. Refresh the selection.",
            None,
        ),
        _ => McpError::internal_error("The selected source could not be established.", None),
    }
}
fn paging(_: impl std::fmt::Display) -> McpError {
    McpError::invalid_params("Invalid or expired page selection.", None)
}
fn cursor_scope(context: &Context) -> Result<String, McpError> {
    let identity = hub_identity(context)?;
    let link = context
        .extensions
        .get::<HubCallSelection>()
        .map(|selection| selection.link.as_str());
    serde_json::to_string(&(
        &identity.authority.tenant,
        &identity.actor.id,
        &identity.profile,
        &identity.deployment,
        link,
    ))
    .map_err(|_| error(ReadError::Invalid))
}
async fn domain_page(
    domain: &OntologyMcp,
    selection: &CollectionRequest<OntologyDomains>,
    context: &Context,
) -> Result<DomainPage, McpError> {
    let pager = Pager::<OntologyDomains>::new(
        cursor_scope(context)?,
        *selection.filters(),
        selection.limit(),
        LiveKeyset,
        selection.cursor(),
    )
    .map_err(paging)?;
    let reader = domain.reader(context)?;
    let mut entries = reader
        .domains()
        .await
        .map_err(error)?
        .iter()
        .map(|row| identity::domain(reader.origin(), row))
        .collect::<Result<Vec<_>, _>>()
        .map_err(error)?;
    entries.sort_by_key(OntologyDomains::key);
    pager.select(entries).map_err(paging)
}
pub(super) async fn domains_tool(
    domain: OntologyMcp,
    read: List<ListDomains>,
    context: Context,
) -> Result<DomainPage, McpError> {
    domain_page(&domain, read.selection(), &context).await
}
pub(super) async fn domains_resource(
    domain: OntologyMcp,
    read: ReadCollection<ReadDomains>,
    context: Context,
) -> Result<DomainPage, McpError> {
    domain_page(&domain, read.selection(), &context).await
}

type Pin = (DomainMetadata, Option<BundleSelection>);

async fn confirm(reader: &Reader, pins: &[Pin], all: bool) -> Result<(), ReadError> {
    let listing = reader.domains().await?;
    if all && listing.len() != pins.len() {
        return Err(ReadError::Changed);
    }
    for (row, selection) in pins {
        let current = listing
            .iter()
            .find(|entry| entry.id == row.id)
            .ok_or(ReadError::Changed)?;
        if current != row || reader.pin(current).await? != *selection {
            return Err(ReadError::Changed);
        }
    }
    Ok(())
}
async fn read_current(reader: &Reader, repository: &RepositoryId) -> Result<Pin, ReadError> {
    let row = reader
        .domains()
        .await?
        .into_iter()
        .find(|row| &row.id == repository)
        .ok_or(ReadError::Unavailable)?;
    let selection = reader.pin(&row).await?;
    Ok((row, selection))
}
pub(super) async fn domain(
    server: OntologyMcp,
    read: ReadDomain,
    context: Context,
) -> Result<CurrentDomain, McpError> {
    let reader = server.reader(&context)?;
    let pin = read_current(&reader, &read.repository)
        .await
        .map_err(error)?;
    let bundle = match &pin.1 {
        Some(selection) => Some(
            Bundle::load(&reader, selection.clone())
                .await
                .map_err(error)?
                .view(true)
                .map_err(error)?,
        ),
        None => None,
    };
    confirm(&reader, std::slice::from_ref(&pin), false)
        .await
        .map_err(error)?;
    Ok(CurrentDomain {
        domain: identity::domain(reader.origin(), &pin.0).map_err(error)?,
        repository: pin.0.id,
        default_branch: pin.0.default_branch,
        bundle,
    })
}

pub(super) async fn bundle(
    domain: OntologyMcp,
    read: ReadBundle,
    context: Context,
) -> Result<BundleView, McpError> {
    Bundle::load(&domain.reader(&context)?, read.selection)
        .await
        .map_err(error)?
        .view(false)
        .map_err(error)
}
pub(super) async fn review_bundle(
    domain: OntologyMcp,
    read: ReviewBundle,
    context: Context,
) -> Result<BundleView, ToolError> {
    Ok(Bundle::load(&domain.reader(&context)?, read.0)
        .await
        .map_err(error)?
        .view(false)
        .map_err(error)?)
}
pub(super) async fn concept(
    domain: OntologyMcp,
    read: ReadConcept,
    context: Context,
) -> Result<ConceptRecord, McpError> {
    Bundle::load_item(&domain.reader(&context)?, read.selection, &read.path)
        .await
        .map_err(error)?
        .record(&read.path)
        .map_err(error)
}
pub(super) async fn description(
    domain: OntologyMcp,
    read: ReadDescription,
    context: Context,
) -> Result<OntologyDescription, McpError> {
    Bundle::load_item(&domain.reader(&context)?, read.selection, &read.path)
        .await
        .map_err(error)?
        .description(&read.path)
        .map_err(error)
}
pub(super) async fn retained_world(
    domain: OntologyMcp,
    read: ReadWorld,
    context: Context,
) -> Result<RetainedWorld, McpError> {
    world::read(&domain.reader(&context)?, read.run)
        .await
        .map_err(error)
}

pub(super) async fn world_description(
    domain: OntologyMcp,
    read: ReadWorldDescription,
    context: Context,
) -> Result<OntologyDescription, McpError> {
    let record = world::read(&domain.reader(&context)?, read.run)
        .await
        .map_err(error)?;
    Ok(world::description(&record))
}

pub(super) async fn source(
    domain: OntologyMcp,
    read: ReadSource,
    context: Context,
) -> Result<SourceReceipt, McpError> {
    Bundle::load(&domain.reader(&context)?, read.selection)
        .await
        .map_err(error)?
        .source_receipt(&read.path)
        .map_err(error)
}

pub(super) async fn relationships(
    domain: OntologyMcp,
    read: List<Relationships>,
    context: Context,
) -> Result<RelationshipPage, McpError> {
    let reader = domain.reader(&context)?;
    let selection = read.selection();
    let filters = selection.filters();
    let resource = OntologyResource::parse(filters.subject.as_str()).map_err(paging)?;
    let (selection_key, path, source) = match resource {
        OntologyResource::Concept {
            repository,
            revision,
            root,
            path,
        } => (
            BundleSelection {
                repository,
                revision,
                root,
            },
            path,
            false,
        ),
        OntologyResource::Source {
            repository,
            revision,
            root,
            path,
        } => (
            BundleSelection {
                repository,
                revision,
                root,
            },
            path,
            true,
        ),
        _ => return Err(error(ReadError::Unavailable)),
    };
    let bundle = Bundle::load(&reader, selection_key).await.map_err(error)?;
    if source {
        bundle.source_receipt(&path).map_err(error)?;
    } else {
        bundle.record(&path).map_err(error)?;
    }
    if bundle.incomplete() {
        return Err(error(ReadError::Incomplete));
    }
    let mut statements = bundle.statements().map_err(error)?;
    for statement in &statements {
        statement
            .validate()
            .map_err(|_| error(ReadError::Invalid))?;
    }
    statements.retain(|statement| statement.check(filters).is_ok());
    statements.sort_by_key(OntologyRelationships::key);
    let pager = Pager::<OntologyRelationships>::new(
        cursor_scope(&context)?,
        filters.clone(),
        selection.limit(),
        LiveKeyset,
        selection.cursor(),
    )
    .map_err(paging)?;
    pager.select(statements).map_err(paging)
}

#[derive(Default)]
struct Selection {
    repository: Option<RepositoryId>,
    root: Option<BundleRoot>,
}
impl Selection {
    fn add(&mut self, qualified: identity::Qualified) -> bool {
        if self
            .repository
            .as_ref()
            .is_some_and(|existing| existing != &qualified.repository)
            || self
                .root
                .as_ref()
                .zip(qualified.root.as_ref())
                .is_some_and(|(existing, new)| existing != new)
        {
            return false;
        }
        self.repository = Some(qualified.repository);
        if qualified.root.is_some() {
            self.root = qualified.root;
        }
        true
    }
}
fn constraints(reader: &Reader, query: &ConceptQuery) -> Option<Selection> {
    let mut selection = Selection::default();
    if let Some(domain) = &query.domain {
        let value = identity::qualified(reader.origin(), domain).ok()?;
        if value.root.is_some() || !selection.add(value) {
            return None;
        }
    }
    if let Some(scope) = &query.scope {
        let value = identity::qualified(reader.origin(), scope).ok()?;
        if value.root.is_none() || value.path.is_some() || !selection.add(value) {
            return None;
        }
    }
    if let ConceptSelector::Term { term } = &query.selector {
        let value = identity::qualified(reader.origin(), term).ok()?;
        if value.path.is_none() || !selection.add(value) {
            return None;
        }
    }
    Some(selection)
}
fn collect_matches(
    query: &ConceptQuery,
    bundle: &Bundle,
    current: bool,
    output: &mut Vec<Concept>,
) -> Result<(), ReadError> {
    for summary in bundle.view(current)?.concepts {
        let concept = summary.concept;
        let selected = match &query.selector {
            ConceptSelector::Term { term } => term == &concept.term,
            ConceptSelector::Label { label } => label == &concept.label,
        };
        if selected {
            output.push(concept);
            if output.len() > 100 {
                return Err(ReadError::Bound);
            }
        }
    }
    Ok(())
}
fn resolution(mut concepts: Vec<Concept>) -> ConceptResolution {
    concepts.sort_by(|left, right| left.term.cmp(&right.term));
    match concepts.len() {
        0 => ConceptResolution::Missing,
        1 => ConceptResolution::Exact {
            concept: concepts.pop().expect("one concept"),
        },
        _ => ConceptResolution::Ambiguous { choices: concepts },
    }
}
async fn resolve_read(
    reader: &Reader,
    query: &ConceptQuery,
) -> Result<ConceptResolution, ReadError> {
    if let Some(run) = query
        .domain
        .as_ref()
        .and_then(|domain| world::domain_run(reader.origin(), domain))
    {
        let Some(revision) = &query.revision else {
            return Ok(ConceptResolution::Missing);
        };
        let Some(record) = world::read_selected(reader, run, Some(revision)).await? else {
            return Ok(ConceptResolution::Missing);
        };
        return Ok(resolution(world::concepts(&record, query)?));
    }
    let Some(selection) = constraints(reader, query) else {
        return Ok(ConceptResolution::Missing);
    };
    let mut matches = Vec::new();
    let root = selection
        .root
        .unwrap_or_else(|| BundleRoot::parse("knowledge").expect("default bundle root"));
    if let Some(revision) = &query.revision {
        let repository = selection.repository.ok_or(ReadError::Invalid)?;
        let revision = Revision::parse(revision.as_str()).map_err(|_| ReadError::Invalid)?;
        let bundle = match Bundle::load(
            reader,
            BundleSelection {
                repository,
                revision,
                root,
            },
        )
        .await
        {
            Ok(bundle) => bundle,
            Err(ReadError::Unavailable) => return Ok(ConceptResolution::Missing),
            Err(error) => return Err(error),
        };
        if bundle.incomplete() {
            return Err(ReadError::Incomplete);
        }
        collect_matches(query, &bundle, false, &mut matches)?;
    } else {
        if root.as_str() != "knowledge" {
            return Ok(ConceptResolution::Missing);
        }
        let all = selection.repository.is_none();
        let domains = reader
            .domains()
            .await?
            .into_iter()
            .filter(|row| {
                selection
                    .repository
                    .as_ref()
                    .is_none_or(|repo| repo == &row.id)
            })
            .collect::<Vec<_>>();
        if domains.len() > MAX_GLOBAL_DOMAINS {
            return Err(ReadError::Bound);
        }
        let mut pins = Vec::new();
        for row in domains {
            let pin = reader.pin(&row).await?;
            if let Some(selection) = &pin {
                let bundle = Bundle::load(reader, selection.clone()).await?;
                if bundle.incomplete() {
                    return Err(ReadError::Incomplete);
                }
                collect_matches(query, &bundle, true, &mut matches)?;
            }
            pins.push((row, pin));
        }
        confirm(reader, &pins, all).await?;
    }
    Ok(resolution(matches))
}
pub(super) async fn resolve(
    domain: OntologyMcp,
    read: ResolveConcept,
    context: Context,
) -> Result<ConceptResolution, ToolError> {
    let reader = domain.reader(&context)?;
    let result = tokio::time::timeout(SEARCH_DEADLINE, resolve_read(&reader, &read.0))
        .await
        .map_err(|_| error(ReadError::Incomplete))?
        .map_err(error)?;
    result
        .check(&read.0)
        .map_err(|_| error(ReadError::Invalid))?;
    Ok(result)
}

pub(super) struct Knowledge;
fn wants_concepts(query: &KnowledgeQuery) -> bool {
    query.searches(&crate::bundle::collection())
        && query.matches_types(&KnowledgeTypes::new(identity::types()).expect("concept types"))
}
fn search_error() -> ToolError {
    ToolError::Rejected("The complete knowledge search is unavailable. Select a domain and retry the exact scoped search.".into())
}
async fn global_search(
    reader: &Reader,
    query: &KnowledgeQuery,
) -> Result<Vec<KnowledgeHit>, ToolError> {
    if !wants_concepts(query) {
        return Ok(vec![]);
    }
    let domains = reader.domains().await.map_err(|_| search_error())?;
    if domains.len() > MAX_GLOBAL_DOMAINS {
        return Err(search_error());
    }
    let mut docs: Vec<SnapshotDocument> = Vec::new();
    let mut text_bytes = 0usize;
    let mut pins = Vec::new();
    let mut stamps: Vec<Option<Sha384Digest>> = Vec::new();
    for row in domains {
        let pin = reader.pin(&row).await.map_err(|_| search_error())?;
        if let Some(selection) = &pin {
            let bundle = Bundle::load(reader, selection.clone())
                .await
                .map_err(|_| search_error())?;
            if bundle.incomplete() {
                return Err(search_error());
            }
            let selected = bundle.search_documents(true).map_err(|_| search_error())?;
            text_bytes = text_bytes
                .checked_add(selected.iter().map(|doc| doc.text.len()).sum::<usize>())
                .ok_or_else(search_error)?;
            if docs.len() + selected.len() > MAX_SNAPSHOT_RECORDS
                || text_bytes > MAX_SNAPSHOT_TEXT_BYTES
            {
                return Err(search_error());
            }
            docs.extend(selected);
            stamps.push(Some(bundle.stamp().map_err(|_| search_error())?));
        } else {
            stamps.push(None);
        }
        pins.push((row, pin));
    }
    let hits = rank_snapshot(&EmbeddingClient, reader.caller(), query, docs)
        .await
        .map_err(|_| search_error())?;
    // All selected scopes, not merely the highest ranked hits, must still
    // be the same complete admitted source set after embedding.
    confirm(reader, &pins, true)
        .await
        .map_err(|_| search_error())?;
    let recheck = reader.recheck();
    for ((_, pin), stamp) in pins.iter().zip(stamps) {
        if let Some(selection) = pin {
            let bundle = Bundle::load(&recheck, selection.clone())
                .await
                .map_err(|_| search_error())?;
            if bundle.incomplete() || Some(bundle.stamp().map_err(|_| search_error())?) != stamp {
                return Err(search_error());
            }
        }
    }
    confirm(reader, &pins, true)
        .await
        .map_err(|_| search_error())?;
    Ok(hits)
}
impl KnowledgeSearch<OntologyMcp> for Knowledge {
    async fn search(
        &self,
        ctx: SearchContext<OntologyMcp>,
        query: KnowledgeQuery,
    ) -> Result<Vec<KnowledgeHit>, ToolError> {
        let reader = ctx.domain.reader(&ctx.request)?;
        tokio::time::timeout(SEARCH_DEADLINE, global_search(&reader, &query))
            .await
            .map_err(|_| search_error())?
    }
}
async fn scoped_search(
    reader: &Reader,
    read: SearchDomain,
) -> Result<DomainSearchResults, ToolError> {
    if !wants_concepts(&read.query) {
        return Ok(DomainSearchResults {
            results: KnowledgeResults::new(vec![]).expect("empty hits"),
            incomplete: false,
        });
    }
    let pin = if read.current {
        let pin = read_current(reader, &read.selection.repository)
            .await
            .map_err(error)?;
        if pin.1.as_ref() != Some(&read.selection) {
            return Err(error(ReadError::Changed).into());
        }
        Some(pin)
    } else {
        None
    };
    let bundle = Bundle::load(reader, read.selection.clone())
        .await
        .map_err(error)?;
    let stamp = bundle.stamp().map_err(error)?;
    let hits = rank_snapshot(
        &EmbeddingClient,
        reader.caller(),
        &read.query,
        bundle.search_documents(read.current).map_err(error)?,
    )
    .await
    .map_err(|_| ToolError::Rejected("The complete selected domain could not be ranked.".into()))?;
    let recheck = reader.recheck();
    let current = Bundle::load(&recheck, read.selection)
        .await
        .map_err(error)?;
    let incomplete = bundle.incomplete() || current.incomplete();
    if current.stamp().map_err(error)? != stamp {
        if incomplete {
            return Ok(DomainSearchResults {
                results: KnowledgeResults::new(vec![]).expect("empty hits"),
                incomplete: true,
            });
        }
        return Err(error(ReadError::Changed).into());
    }
    if let Some(pin) = pin {
        confirm(reader, &[pin], false).await.map_err(error)?;
    }
    Ok(DomainSearchResults {
        results: KnowledgeResults::new(hits).map_err(paging)?,
        incomplete,
    })
}
pub(super) async fn search_domain(
    domain: OntologyMcp,
    read: SearchDomain,
    context: Context,
) -> Result<DomainSearchResults, ToolError> {
    let reader = domain.reader(&context)?;
    tokio::time::timeout(SEARCH_DEADLINE, scoped_search(&reader, read))
        .await
        .map_err(|_| error(ReadError::Incomplete))?
}
