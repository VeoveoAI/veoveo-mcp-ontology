//! A request-local closure of admitted OKF concepts at one pinned bundle root.
//! Every file is obtained through its logical Lore path and has a checked
//! receipt. No raw bytes or derived visibility survive the request.
use crate::{
    contract::{
        ArtifactEvidence, BundleSelection, BundleView, ConceptRecord, ConceptSummary,
        MAX_PATH_DEPTH, OntologyResource, RelativePath, SimulationEvidence, SourceReceipt,
        SourceReference,
    },
    identity,
    lore::{Entry, EntryKind, File, MAX_FILE_BYTES, Node, ReadError, Reader},
    okf::{self, Document, Reference},
    simulation::{Citation, VerifiedSimulation},
};
use chrono::Utc;
use sha2::{Digest as _, Sha384};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::Duration,
};
use veoveo_hub_sdk::{
    knowledge::{KnowledgeCollection, KnowledgeHit, KnowledgeTypes, SnapshotDocument, Snippet},
    ontology::{
        Concept, ConceptSelector, NodeReference, OntologyDescription, RelatedNode, Statement,
        VocabularyIri,
    },
};
use veoveo_mcp_artifact::contract::ArtifactResource;
use veoveo_types::{ResourceAddress as _, ResourceUri, Sha384Digest};
const MAX_FILES: usize = 512;
const MAX_DIRECTORIES: usize = 128;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(60);

pub(crate) fn collection() -> KnowledgeCollection {
    KnowledgeCollection::parse("ontology.concepts").expect("concept collection")
}

pub(crate) struct Bundle {
    pub selection: BundleSelection,
    origin: url::Url,
    files: BTreeMap<RelativePath, File>,
    docs: BTreeMap<RelativePath, Document>,
    paths: BTreeSet<RelativePath>,
    sources: BTreeMap<RelativePath, BTreeSet<RelativePath>>,
    admitted: BTreeSet<RelativePath>,
    supporting: BTreeSet<RelativePath>,
    native: BTreeMap<String, NativeEvidence>,
    closure_stamp: Sha384Digest,
    incomplete: bool,
}

#[derive(Clone, serde::Serialize)]
struct NativeEvidence {
    resource: ResourceUri,
    receipt: Option<SourceReceipt>,
    artifact: Option<ArtifactEvidence>,
    simulation: Option<VerifiedSimulation>,
}
impl NativeEvidence {
    fn simulation(resource: ResourceUri, proof: VerifiedSimulation) -> Self {
        Self {
            resource,
            receipt: None,
            artifact: None,
            simulation: Some(proof),
        }
    }

    fn reference(&self, raw: &str, id: Option<String>) -> SourceReference {
        SourceReference {
            id,
            authored_resource: raw.to_owned(),
            receipt: self.receipt.clone(),
            resource: Some(self.resource.clone()),
            artifact: self.artifact.clone(),
            simulation: self
                .simulation
                .as_ref()
                .map(|proof| proof.projection.clone()),
        }
    }

    fn target(&self) -> RelatedNode {
        RelatedNode {
            id: self.resource.clone(),
            types: match self.simulation.as_ref().map(|proof| &proof.projection) {
                Some(SimulationEvidence::Observation { event_type, .. }) => {
                    let entity = identity::entity();
                    if event_type == &entity {
                        vec![entity]
                    } else {
                        vec![entity, event_type.clone()]
                    }
                }
                Some(SimulationEvidence::Run { .. }) => vec![identity::entity()],
                None if self.artifact.is_some() => vec![identity::entity()],
                None => identity::types(),
            },
            referenced_by: vec![],
        }
    }
}

#[derive(Default)]
struct Budget {
    files: usize,
    bytes: usize,
    directories: usize,
    visits: usize,
    entries: usize,
}
impl Budget {
    fn add(counter: &mut usize, amount: usize, limit: usize) -> Result<(), ReadError> {
        *counter = counter
            .checked_add(amount)
            .filter(|value| *value <= limit)
            .ok_or(ReadError::Bound)?;
        Ok(())
    }
}

struct Scan {
    paths: BTreeSet<RelativePath>,
    files: BTreeMap<RelativePath, File>,
    sizes: BTreeMap<RelativePath, u64>,
    seen: BTreeSet<RelativePath>,
    denied: BTreeSet<RelativePath>,
    queue: VecDeque<(Option<RelativePath>, EntryKind)>,
}
impl Scan {
    fn new() -> Self {
        Self {
            paths: BTreeSet::new(),
            files: BTreeMap::new(),
            sizes: BTreeMap::new(),
            seen: BTreeSet::new(),
            denied: BTreeSet::new(),
            queue: VecDeque::from([(None, EntryKind::Directory)]),
        }
    }
    fn insert_path(&mut self, path: RelativePath, budget: &mut Budget) -> Result<(), ReadError> {
        if self.paths.insert(path) {
            Budget::add(&mut budget.files, 1, MAX_FILES)?;
        }
        Ok(())
    }
    fn insert_file(
        &mut self,
        path: RelativePath,
        file: File,
        budget: &mut Budget,
    ) -> Result<(), ReadError> {
        Budget::add(&mut budget.bytes, file.bytes.len(), MAX_BYTES)?;
        if self.files.insert(path, file).is_some() {
            return Err(ReadError::Invalid);
        }
        Ok(())
    }
    fn entries(
        &mut self,
        parent: Option<&RelativePath>,
        entries: Vec<Entry>,
        budget: &mut Budget,
    ) -> Result<(), ReadError> {
        Budget::add(&mut budget.directories, 1, MAX_DIRECTORIES)?;
        for entry in entries {
            Budget::add(&mut budget.entries, 1, MAX_FILES + MAX_DIRECTORIES)?;
            let path = RelativePath::parse(match parent {
                Some(parent) => format!("{parent}/{}", entry.name),
                None => entry.name,
            })
            .map_err(|_| ReadError::Bound)?;
            if !self.seen.insert(path.clone()) {
                return Err(ReadError::Invalid);
            }
            if self.seen.len() > MAX_FILES + MAX_DIRECTORIES {
                return Err(ReadError::Bound);
            }
            if path
                .as_str()
                .split('/')
                .any(|segment| segment.starts_with('.'))
            {
                continue;
            }
            match entry.kind {
                EntryKind::File => {
                    self.sizes.insert(path.clone(), entry.size);
                    self.insert_path(path, budget)?;
                }
                EntryKind::Directory | EntryKind::Link => {
                    self.queue.push_back((Some(path), entry.kind))
                }
            }
        }
        Ok(())
    }
    async fn scan(
        reader: &Reader,
        selection: &BundleSelection,
        budget: &mut Budget,
    ) -> Result<Self, ReadError> {
        let mut scan = Self::new();
        while let Some((relative, kind)) = scan.queue.pop_front() {
            let node = match reader
                .node(selection, relative.as_ref(), kind != EntryKind::File)
                .await
            {
                Ok(node) => node,
                Err(ReadError::Unavailable) if relative.is_some() => {
                    scan.denied.insert(relative.expect("nonroot path"));
                    continue;
                }
                Err(error) => return Err(error),
            };
            match node {
                Node::Folder(entries) if kind != EntryKind::File => {
                    scan.entries(relative.as_ref(), entries, budget)?
                }
                Node::File(file) if kind != EntryKind::Directory => {
                    let path = relative.ok_or(ReadError::Invalid)?;
                    scan.insert_path(path.clone(), budget)?;
                    scan.insert_file(path, file, budget)?;
                }
                _ => return Err(ReadError::Invalid),
            }
        }
        Ok(scan)
    }
}

// Each operation reads nested selections with the same budgets and current caller.
// Only dependencies reachable from the selected concept are traversed in a
// nested bundle. A cached path is keyed by its full immutable selection.
struct Scope {
    scan: Scan,
    docs: BTreeMap<RelativePath, Document>,
    decoded: BTreeSet<RelativePath>,
    invalid: BTreeSet<RelativePath>,
    sources: BTreeMap<RelativePath, BTreeSet<RelativePath>>,
    dependencies: BTreeMap<RelativePath, BTreeSet<RelativePath>>,
}
impl Scope {
    fn candidates(&self) -> Vec<RelativePath> {
        self.scan
            .paths
            .iter()
            .filter(|path| okf::candidate(path))
            .cloned()
            .collect()
    }
}
/// Only explicit evidence and described resources are claim dependencies.
/// The flag distinguishes a derived source from a described resource.
fn claim_references(doc: &Document) -> impl Iterator<Item = (&str, bool)> {
    doc.sources
        .iter()
        .map(|source| (source.resource.as_str(), true))
        .chain(
            doc.resource
                .iter()
                .map(|resource| (resource.as_str(), false)),
        )
}

type Claim = (BundleSelection, RelativePath);
struct Resolver<'a> {
    reader: &'a Reader,
    budget: Budget,
    scopes: BTreeMap<BundleSelection, Scope>,
    admitted: BTreeMap<Claim, bool>,
    active: BTreeSet<Claim>,
    native: BTreeMap<String, Option<NativeEvidence>>,
}
impl<'a> Resolver<'a> {
    fn new(reader: &'a Reader) -> Self {
        Self {
            reader,
            budget: Budget::default(),
            scopes: BTreeMap::new(),
            admitted: BTreeMap::new(),
            active: BTreeSet::new(),
            native: BTreeMap::new(),
        }
    }
    async fn scope(&mut self, selection: &BundleSelection) -> Result<(), ReadError> {
        if !self.scopes.contains_key(selection) {
            if self.scopes.len() >= MAX_PATH_DEPTH {
                return Err(ReadError::Bound);
            }
            let scan = Scan::scan(self.reader, selection, &mut self.budget).await?;
            self.scopes.insert(
                selection.clone(),
                Scope {
                    scan,
                    docs: BTreeMap::new(),
                    decoded: BTreeSet::new(),
                    invalid: BTreeSet::new(),
                    sources: BTreeMap::new(),
                    dependencies: BTreeMap::new(),
                },
            );
        }
        Ok(())
    }
    async fn file(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<bool, ReadError> {
        self.scope(selection).await?;
        let scan = &mut self.scopes.get_mut(selection).expect("scope loaded").scan;
        if scan.denied.contains(path) || !scan.paths.contains(path) {
            return Ok(false);
        }
        if !scan.files.contains_key(path) {
            if scan.sizes.get(path).is_some_and(|size| {
                *size > MAX_FILE_BYTES as u64 || *size > (MAX_BYTES - self.budget.bytes) as u64
            }) {
                return Err(ReadError::Bound);
            }
            match self.reader.file(selection, path).await {
                Ok(file) => scan.insert_file(path.clone(), file, &mut self.budget)?,
                Err(ReadError::Unavailable) => {
                    scan.denied.insert(path.clone());
                    return Ok(false);
                }
                Err(error) => return Err(error),
            }
        }
        Ok(true)
    }
    fn decode(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<bool, ReadError> {
        let scope = self.scopes.get_mut(selection).expect("scope loaded");
        if !okf::candidate(path) {
            return Ok(false);
        }
        if scope.decoded.insert(path.clone()) {
            let Some(file) = scope.scan.files.get(path) else {
                return Ok(false);
            };
            match okf::decode(path, &file.bytes, Utc::now()) {
                Ok(Some(doc)) => {
                    scope.docs.insert(path.clone(), doc);
                }
                Ok(None) => {}
                Err(ReadError::Invalid) => {
                    scope.invalid.insert(path.clone());
                }
                Err(error) => return Err(error),
            }
        }
        Ok(scope.docs.contains_key(path))
    }
    fn claim<'b>(
        &'b mut self,
        selection: BundleSelection,
        path: RelativePath,
    ) -> std::pin::Pin<Box<dyn Future<Output = Result<bool, ReadError>> + Send + 'b>> {
        Box::pin(async move {
            let key = (selection.clone(), path.clone());
            if let Some(admitted) = self.admitted.get(&key) {
                return Ok(*admitted);
            }
            if self.active.contains(&key) {
                return Ok(false);
            }
            if self.active.len() >= MAX_PATH_DEPTH {
                return Err(ReadError::Bound);
            }
            Budget::add(&mut self.budget.visits, 1, MAX_FILES)?;
            match self.file(&selection, &path).await {
                Ok(true) => {}
                Ok(false) | Err(ReadError::Unavailable) => {
                    self.admitted.insert(key, false);
                    return Ok(false);
                }
                Err(error) => return Err(error),
            }
            if !self.decode(&selection, &path)? {
                self.admitted.insert(key, false);
                return Ok(false);
            }
            self.active.insert(key.clone());
            let scope = &self.scopes[&selection];
            let doc = &scope.docs[&path];
            let references = claim_references(doc)
                .map(|(raw, derived)| (raw.to_owned(), derived))
                .collect::<Vec<_>>();
            self.prefetch_simulation(
                &selection,
                &path,
                references.iter().map(|(raw, _)| raw.as_str()),
            )
            .await?;
            let mut sources = BTreeSet::new();
            let mut dependencies = BTreeSet::new();
            let mut visible = true;
            for (raw, derived) in references {
                match self.reference(&selection, &path, &raw, derived).await? {
                    Some(Reference::Path(target)) => {
                        if target == path && !derived {
                            continue;
                        }
                        dependencies.insert(target.clone());
                        if derived {
                            sources.insert(target);
                        }
                    }
                    Some(_) => {}
                    None => {
                        visible = false;
                        break;
                    }
                }
            }
            let scope = self.scopes.get_mut(&selection).expect("scope loaded");
            scope.sources.insert(path.clone(), sources);
            scope.dependencies.insert(path, dependencies);
            self.active.remove(&key);
            self.admitted.insert(key, visible);
            Ok(visible)
        })
    }
    async fn reference(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
        raw: &str,
        derived: bool,
    ) -> Result<Option<Reference>, ReadError> {
        let Ok(reference) = okf::reference(path, raw, &self.scopes[selection].scan.paths, false)
        else {
            return Ok(None);
        };
        let visible = match &reference {
            Reference::Path(target) => {
                if target == path {
                    !derived
                } else if !self.file(selection, target).await? {
                    false
                } else if self.decode(selection, target)? {
                    self.claim(selection.clone(), target.clone()).await?
                } else {
                    !self.scopes[selection].invalid.contains(target)
                }
            }
            Reference::Authored => true,
            Reference::Native => self.native(raw).await?,
        };
        Ok(visible.then_some(reference))
    }
    /// Exact negative results carry the read phase's completeness. A
    /// successful claim or supporting witness remains readable independently.
    async fn missing_required_proof(&self) -> ReadError {
        if self.reader.incomplete().await {
            ReadError::Incomplete
        } else {
            ReadError::Unavailable
        }
    }

    async fn preview_reference(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
        raw: &str,
        id: Option<String>,
        derived: bool,
    ) -> Result<SourceReference, ReadError> {
        let Some(reference) = self.reference(selection, path, raw, derived).await? else {
            return Err(self.missing_required_proof().await);
        };
        let (receipt, resource) = match reference {
            Reference::Path(target) => {
                let file = self.scopes[selection]
                    .scan
                    .files
                    .get(&target)
                    .ok_or(ReadError::Unavailable)?;
                (
                    Some(file.receipt.clone()),
                    Some(identity::address(OntologyResource::source(
                        selection, target,
                    ))?),
                )
            }
            Reference::Authored => (None, None),
            Reference::Native => {
                let proof = self
                    .native
                    .get(raw)
                    .and_then(Option::as_ref)
                    .ok_or(ReadError::Unavailable)?;
                return Ok(proof.reference(raw, id));
            }
        };
        Ok(SourceReference {
            id,
            authored_resource: raw.to_owned(),
            receipt,
            resource,
            artifact: None,
            simulation: None,
        })
    }
    /// Prefetch only native Sim records explicitly referenced by the current
    /// readable document. Local and recursive references still follow the same
    /// serial resolver. Charge the visits before sending any new native call.
    async fn prefetch_simulation<'b>(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
        references: impl IntoIterator<Item = &'b str>,
    ) -> Result<(), ReadError> {
        let mut distinct = BTreeSet::new();
        let mut requests = Vec::new();
        for raw in references {
            if self.native.contains_key(raw)
                || !matches!(
                    okf::reference(path, raw, &self.scopes[selection].scan.paths, false),
                    Ok(Reference::Native)
                )
            {
                continue;
            }
            if let Some((address, citation)) = Citation::parse(raw)
                && distinct.insert(address.clone())
            {
                requests.push((address, citation));
            }
        }
        Budget::add(&mut self.budget.visits, requests.len(), MAX_FILES)?;
        for (address, proof) in self.reader.simulations(requests).await {
            self.native.insert(
                address.as_str().to_owned(),
                proof.map(|proof| NativeEvidence::simulation(address, proof)),
            );
        }
        Ok(())
    }

    async fn native(&mut self, raw: &str) -> Result<bool, ReadError> {
        if let Some(found) = self.native.get(raw) {
            return Ok(found.is_some());
        }
        Budget::add(&mut self.budget.visits, 1, MAX_FILES)?;
        // Direct Sim citations were resolved by prefetch_simulation and
        // must already be present in the request-local map above.
        let result = if let Ok(ArtifactResource::Artifact(artifact)) = ArtifactResource::parse(raw)
        {
            let address = ArtifactResource::Artifact(artifact)
                .to_uri()
                .map_err(|_| ReadError::Invalid)?;
            if address.as_str() != raw {
                return Ok(false);
            }
            // Request-local wait allowance and deduplication are shared across
            // all selected publishers, including nested revisions.
            self.reader
                .artifact(artifact)
                .await
                .map(|proof| NativeEvidence {
                    resource: address,
                    receipt: None,
                    artifact: Some(proof),
                    simulation: None,
                })
        } else if let Ok(OntologyResource::Concept {
            repository,
            revision,
            root,
            path,
        }) = OntologyResource::parse(raw)
        {
            let selection = BundleSelection {
                repository,
                revision,
                root,
            };
            let address = identity::address(OntologyResource::concept(&selection, path.clone()))?;
            if address.as_str() != raw {
                return Ok(false);
            }
            if self.claim(selection.clone(), path.clone()).await? {
                Some(NativeEvidence {
                    resource: address,
                    receipt: Some(self.scopes[&selection].scan.files[&path].receipt.clone()),
                    artifact: None,
                    simulation: None,
                })
            } else {
                None
            }
        } else {
            None
        };
        let visible = result.is_some();
        self.native.insert(raw.to_owned(), result);
        Ok(visible)
    }
    /// Establish the requested receipt from the claim itself or a complete
    /// admitted claim that explicitly depends on this supporting file.
    async fn source(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<SourceReceipt, ReadError> {
        if !self.file(selection, path).await? {
            return Err(ReadError::Unavailable);
        }
        let admitted = if self.decode(selection, path)? {
            self.claim(selection.clone(), path.clone()).await?
        } else if self.scopes[selection].invalid.contains(path) {
            false
        } else {
            self.supported(selection, path).await?
        };
        if !admitted {
            return Err(self.missing_required_proof().await);
        }
        Ok(self.scopes[selection].scan.files[path].receipt.clone())
    }

    async fn supported(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<bool, ReadError> {
        let candidates = self.scopes[selection].candidates();
        for candidate in candidates {
            // Inspect the bounded local document before following its
            // dependencies. Unrelated claims need no native owner reads.
            if !self.file(selection, &candidate).await? || !self.decode(selection, &candidate)? {
                continue;
            }
            let scope = &self.scopes[selection];
            let names_source = claim_references(&scope.docs[&candidate]).any(|(raw, _)| {
                matches!(
                    okf::reference(&candidate, raw, &scope.scan.paths, false),
                    Ok(Reference::Path(target)) if &target == path
                )
            });
            if names_source
                && self.claim(selection.clone(), candidate.clone()).await?
                && self.scopes[selection].dependencies[&candidate].contains(path)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn observe(&mut self, selection: &BundleSelection) -> Result<(), ReadError> {
        self.scope(selection).await?;
        let paths = self.scopes[selection].candidates();
        for path in paths {
            self.claim(selection.clone(), path).await?;
        }
        Ok(())
    }

    async fn resolve(
        &mut self,
        selection: &BundleSelection,
        selector: &ConceptSelector,
        term_path: Option<&RelativePath>,
        current: bool,
        matches: &mut Vec<Concept>,
    ) -> Result<(), ReadError> {
        self.scope(selection).await?;
        let candidates = match selector {
            ConceptSelector::Term { .. } => vec![term_path.ok_or(ReadError::Invalid)?.clone()],
            ConceptSelector::Label { .. } => self.scopes[selection].candidates(),
        };
        for path in candidates {
            if !okf::candidate(&path)
                || !self.file(selection, &path).await?
                || !self.decode(selection, &path)?
            {
                continue;
            }
            let doc = &self.scopes[selection].docs[&path];
            if (current && !doc.stable())
                || matches!(selector, ConceptSelector::Label { label } if label != &doc.title)
            {
                continue;
            }
            // The local label/status check selects work only. A result is
            // visible once its full required closure has been admitted.
            if self.claim(selection.clone(), path.clone()).await? {
                let doc = &self.scopes[selection].docs[&path];
                let concept =
                    identity::concept(self.reader.origin(), selection, &path, &doc.title)?;
                if matches!(selector, ConceptSelector::Term { term } if term != &concept.term) {
                    continue;
                }
                matches.push(concept);
                if matches.len() > 100 {
                    return Err(ReadError::Bound);
                }
            }
        }
        if self.reader.incomplete().await {
            return Err(ReadError::Incomplete);
        }
        Ok(())
    }
    async fn observe_item(
        &mut self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<(), ReadError> {
        if !self.claim(selection.clone(), path.clone()).await? {
            return Err(self.missing_required_proof().await);
        }
        let scope = &self.scopes[selection];
        let doc = &scope.docs[path];
        let links = doc
            .links
            .iter()
            .filter_map(
                |raw| match okf::reference(path, raw, &scope.scan.paths, true).ok()? {
                    Reference::Path(target) => Some(target),
                    _ => None,
                },
            )
            .collect::<BTreeSet<_>>();
        for linked in links {
            self.claim(selection.clone(), linked).await?;
        }
        let mut previous = path.clone();
        let mut seen = BTreeSet::from([previous.clone()]);
        loop {
            let scope = &self.scopes[selection];
            let doc = &scope.docs[&previous];
            if doc.status != "deprecated" {
                break;
            }
            let Some(target) = doc.replacement.as_ref().and_then(|raw| {
                match okf::reference(&previous, raw, &scope.scan.paths, false).ok()? {
                    Reference::Path(target) => Some(target),
                    _ => None,
                }
            }) else {
                break;
            };
            if !seen.insert(target.clone())
                || seen.len() > MAX_PATH_DEPTH
                || !self.claim(selection.clone(), target.clone()).await?
            {
                break;
            }
            previous = target;
        }
        Ok(())
    }
    fn stamp(&self) -> Result<Sha384Digest, ReadError> {
        let mut hash = Sha384::new();
        for scope in self.scopes.values() {
            for file in scope.scan.files.values() {
                let bytes = serde_json::to_vec(&file.receipt).map_err(|_| ReadError::Invalid)?;
                hash.update((bytes.len() as u64).to_be_bytes());
                hash.update(bytes);
            }
        }
        let evidence = serde_json::to_vec(&self.native).map_err(|_| ReadError::Invalid)?;
        hash.update((evidence.len() as u64).to_be_bytes());
        hash.update(evidence);
        let decisions = serde_json::to_vec(&self.admitted.iter().collect::<Vec<_>>())
            .map_err(|_| ReadError::Invalid)?;
        hash.update(decisions);
        Ok(Sha384Digest::from_bytes(hash.finalize().into()))
    }
    async fn finish(mut self, selection: BundleSelection) -> Result<Bundle, ReadError> {
        let closure_stamp = self.stamp()?;
        let scope = self
            .scopes
            .remove(&selection)
            .ok_or(ReadError::Unavailable)?;
        let admitted: BTreeSet<_> = self
            .admitted
            .into_iter()
            .filter_map(|((selected, path), visible)| {
                (selected == selection && visible).then_some(path)
            })
            .collect();
        let supporting = admitted
            .iter()
            .flat_map(|path| scope.dependencies[path].iter())
            .cloned()
            .collect();
        Ok(Bundle {
            selection,
            origin: self.reader.origin().clone(),
            files: scope.scan.files,
            docs: scope.docs,
            paths: scope.scan.paths,
            sources: scope.sources,
            admitted,
            supporting,
            native: self
                .native
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key, value)))
                .collect(),
            closure_stamp,
            incomplete: self.reader.incomplete().await,
        })
    }
}

#[derive(PartialEq, Eq)]
pub(crate) struct PreviewEvidence {
    pub sources: Vec<SourceReference>,
    pub described_resource: Option<SourceReference>,
    pub stamp: Sha384Digest,
}

impl Bundle {
    pub(crate) async fn load(
        reader: &Reader,
        selection: BundleSelection,
    ) -> Result<Self, ReadError> {
        tokio::time::timeout(DEADLINE, async {
            let mut resolver = Resolver::new(reader);
            resolver.observe(&selection).await?;
            resolver.finish(selection).await
        })
        .await
        .map_err(|_| ReadError::Incomplete)?
    }
    pub(crate) async fn load_item(
        reader: &Reader,
        selection: BundleSelection,
        path: &RelativePath,
    ) -> Result<Self, ReadError> {
        tokio::time::timeout(DEADLINE, async {
            let mut resolver = Resolver::new(reader);
            resolver.observe_item(&selection, path).await?;
            resolver.finish(selection).await
        })
        .await
        .map_err(|_| ReadError::Incomplete)?
    }
    pub(crate) async fn read_source(
        reader: &Reader,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<SourceReceipt, ReadError> {
        tokio::time::timeout(DEADLINE, async {
            Resolver::new(reader).source(selection, path).await
        })
        .await
        .map_err(|_| ReadError::Incomplete)?
    }

    pub(crate) async fn resolve(
        reader: &Reader,
        selection: &BundleSelection,
        selector: &ConceptSelector,
        term_path: Option<&RelativePath>,
        current: bool,
        matches: &mut Vec<Concept>,
    ) -> Result<(), ReadError> {
        tokio::time::timeout(
            DEADLINE,
            Resolver::new(reader).resolve(selection, selector, term_path, current, matches),
        )
        .await
        .map_err(|_| ReadError::Incomplete)?
    }

    pub(crate) async fn check_preview(
        reader: &Reader,
        selection: &BundleSelection,
        path: &RelativePath,
        document: &Document,
    ) -> Result<PreviewEvidence, ReadError> {
        tokio::time::timeout(DEADLINE, async {
            let mut resolver = Resolver::new(reader);
            resolver.scope(selection).await?;
            resolver
                .prefetch_simulation(
                    selection,
                    path,
                    document
                        .sources
                        .iter()
                        .map(|source| source.resource.as_str())
                        .chain(document.resource.as_deref()),
                )
                .await?;
            let mut sources = Vec::new();
            for source in &document.sources {
                sources.push(
                    resolver
                        .preview_reference(
                            selection,
                            path,
                            &source.resource,
                            source.id.clone(),
                            true,
                        )
                        .await?,
                );
            }
            let described_resource = if let Some(raw) = &document.resource {
                Some(
                    resolver
                        .preview_reference(selection, path, raw, None, false)
                        .await?,
                )
            } else {
                None
            };
            Ok(PreviewEvidence {
                sources,
                described_resource,
                stamp: resolver.stamp()?,
            })
        })
        .await
        .map_err(|_| ReadError::Incomplete)?
    }
    pub(crate) fn source_receipt(&self, path: &RelativePath) -> Result<SourceReceipt, ReadError> {
        if !self.admitted.contains(path) && !self.supporting.contains(path) {
            return Err(ReadError::Unavailable);
        }
        Ok(self
            .files
            .get(path)
            .ok_or(ReadError::Unavailable)?
            .receipt
            .clone())
    }
    fn summary(&self, path: &RelativePath) -> Result<ConceptSummary, ReadError> {
        if !self.admitted.contains(path) {
            return Err(ReadError::Unavailable);
        }
        let doc = &self.docs[path];
        Ok(ConceptSummary {
            concept: identity::concept(&self.origin, &self.selection, path, &doc.title)?,
            path: path.clone(),
            kind: doc.kind.clone(),
            status: doc.status.clone(),
            trust: doc.trust,
            freshness: doc.freshness,
        })
    }
    pub(crate) fn incomplete(&self) -> bool {
        self.incomplete
    }
    pub(crate) fn view(&self, current: bool) -> Result<BundleView, ReadError> {
        Ok(BundleView {
            selection: self.selection.clone(),
            incomplete: self.incomplete,
            domain: identity::domain_iri(&self.origin, &self.selection.repository)?,
            scope: identity::scope_iri(
                &self.origin,
                &self.selection.repository,
                &self.selection.root,
            )?,
            concepts: self
                .admitted
                .iter()
                .filter(|path| !current || self.docs[*path].stable())
                .map(|path| self.summary(path))
                .collect::<Result<Vec<_>, _>>()?,
        })
    }
    fn local_target(&self, path: &RelativePath, raw: &str, markdown: bool) -> Option<RelativePath> {
        match okf::reference(path, raw, &self.paths, markdown).ok()? {
            Reference::Path(target) if self.admitted.contains(&target) => Some(target),
            _ => None,
        }
    }
    fn replacement(&self, path: &RelativePath) -> Option<RelativePath> {
        let next = |path: &RelativePath| {
            let doc = self.docs.get(path)?;
            if doc.status != "deprecated" {
                return None;
            }
            self.local_target(path, doc.replacement.as_deref()?, false)
        };
        let first = next(path)?;
        let mut visited = BTreeSet::from([path.clone()]);
        let mut current = first.clone();
        loop {
            if !visited.insert(current.clone()) || visited.len() > MAX_PATH_DEPTH {
                return None;
            }
            match next(&current) {
                Some(target) => current = target,
                None => return Some(first),
            }
        }
    }

    fn checked_reference(
        &self,
        path: &RelativePath,
        raw: &str,
        id: Option<String>,
    ) -> Result<SourceReference, ReadError> {
        let (receipt, resource) = match okf::reference(path, raw, &self.paths, false)? {
            Reference::Path(target) => (
                Some(self.source_receipt(&target)?),
                Some(identity::address(OntologyResource::source(
                    &self.selection,
                    target,
                ))?),
            ),
            Reference::Authored => (None, None),
            Reference::Native => {
                let proof = self.native.get(raw).ok_or(ReadError::Unavailable)?;
                return Ok(proof.reference(raw, id));
            }
        };
        Ok(SourceReference {
            id,
            authored_resource: raw.to_owned(),
            receipt,
            resource,
            artifact: None,
            simulation: None,
        })
    }
    pub(crate) fn record(&self, path: &RelativePath) -> Result<ConceptRecord, ReadError> {
        let summary = self.summary(path)?;
        let doc = &self.docs[path];
        let sources = doc
            .sources
            .iter()
            .map(|source| self.checked_reference(path, &source.resource, source.id.clone()))
            .collect::<Result<Vec<_>, _>>()?;
        let described_resource = doc
            .resource
            .as_deref()
            .map(|resource| self.checked_reference(path, resource, None))
            .transpose()?;
        let mut warnings = doc.warnings.clone();
        if doc.status == "deprecated"
            && doc.replacement.is_some()
            && self.replacement(path).is_none()
        {
            warnings.push("The replacement could not be established.".into());
        }
        Ok(ConceptRecord {
            summary,
            selection: self.selection.clone(),
            source: self.files[path].receipt.clone(),
            frontmatter: doc.frontmatter.clone(),
            body: doc.body.clone(),
            description: doc.description.clone(),
            authored_resource: doc.resource.clone(),
            tags: doc.tags.clone(),
            sources,
            described_resource,
            warnings,
        })
    }
    fn target(&self, path: &RelativePath) -> Result<RelatedNode, ReadError> {
        let (resource, types) = if self.admitted.contains(path) {
            (
                OntologyResource::concept(&self.selection, path.clone()),
                identity::types(),
            )
        } else {
            self.source_receipt(path)?;
            (
                OntologyResource::source(&self.selection, path.clone()),
                vec![identity::entity()],
            )
        };
        Ok(RelatedNode {
            id: identity::address(resource)?,
            types,
            referenced_by: vec![],
        })
    }

    pub(crate) fn edges(&self, path: &RelativePath) -> Result<Vec<Statement>, ReadError> {
        self.summary(path)?;
        let doc = &self.docs[path];
        let subject = self.target(path)?;
        let citation = NodeReference {
            id: identity::address(OntologyResource::source(&self.selection, path.clone()))?,
        };
        let mut pairs = BTreeSet::<(VocabularyIri, RelativePath)>::new();
        for raw in &doc.links {
            if let Some(target) = self.local_target(path, raw, true)
                && target != *path
            {
                pairs.insert((identity::references(), target));
            }
        }
        if let Some(Reference::Path(target)) = doc
            .resource
            .as_ref()
            .and_then(|raw| okf::reference(path, raw, &self.paths, false).ok())
            && target != *path
            && (self.admitted.contains(&target) || self.supporting.contains(&target))
        {
            pairs.insert((identity::references(), target));
        }
        for required in &self.sources[path] {
            pairs.insert((identity::derives_from(), required.clone()));
        }
        if let Some(target) = self.replacement(path) {
            pairs.insert((identity::replaced_by(), target));
        }
        let mut result = BTreeMap::new();
        for (predicate, target) in pairs {
            let target = self.target(&target)?;
            result.insert((predicate, target.id.clone()), target);
        }
        for source in &doc.sources {
            if let Some(proof) = self.native.get(&source.resource) {
                result.insert(
                    (identity::derives_from(), proof.resource.clone()),
                    proof.target(),
                );
            }
        }
        // The described native asset is an independently admitted reference.
        // A derivation needs its own explicit source entry.
        if let Some(proof) = doc.resource.as_ref().and_then(|raw| self.native.get(raw)) {
            result.insert(
                (identity::references(), proof.resource.clone()),
                proof.target(),
            );
        }
        Ok(result
            .into_iter()
            .map(|((predicate, _), object)| Statement {
                subject: subject.clone(),
                predicate,
                object,
                citations: vec![citation.clone()],
            })
            .collect())
    }
    pub(crate) fn description(
        &self,
        path: &RelativePath,
    ) -> Result<OntologyDescription, ReadError> {
        let mut direct = BTreeMap::<_, Vec<_>>::new();
        for statement in self.edges(path)? {
            direct
                .entry(statement.predicate)
                .or_default()
                .push(statement.object);
        }
        Ok(OntologyDescription {
            id: self.summary(path)?.concept.resource,
            types: identity::types(),
            direct,
            reverse: Default::default(),
        })
    }
    pub(crate) fn statements(&self) -> Result<Vec<Statement>, ReadError> {
        let mut result = Vec::new();
        for path in &self.admitted {
            result.extend(self.edges(path)?);
        }
        Ok(result)
    }
    /// Compare request-local authorized source identities and bytes across the
    /// independent read before and after a long caller-bound search.
    pub(crate) fn stamp(&self) -> Result<Sha384Digest, ReadError> {
        Ok(self.closure_stamp.clone())
    }
    pub(crate) fn search_documents(
        &self,
        current: bool,
    ) -> Result<Vec<SnapshotDocument>, ReadError> {
        self.admitted
            .iter()
            .filter(|path| !current || self.docs[*path].stable())
            .map(|path| {
                let doc = &self.docs[path];
                Ok(SnapshotDocument {
                    hit: KnowledgeHit {
                        uri: self.summary(path)?.concept.resource,
                        collection: collection(),
                        types: KnowledgeTypes::new(identity::types()).expect("concept types"),
                        title: doc.title.clone(),
                        snippet: Snippet::new(
                            doc.description.clone().unwrap_or_else(|| doc.body.clone()),
                        ),
                        modified_at: None,
                    },
                    text: format!(
                        "{}\n{}\n{}\n{}\n{}",
                        doc.title,
                        doc.kind,
                        doc.description.as_deref().unwrap_or_default(),
                        doc.tags.join(" "),
                        doc.body
                    ),
                })
            })
            .collect()
    }
}
