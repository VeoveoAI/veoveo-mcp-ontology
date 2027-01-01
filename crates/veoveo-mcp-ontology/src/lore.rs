//! The existing Hub Lore routes are the only source reader. Requests use the
//! verified caller's Hub client, a fixed origin and exact immutable revisions.
use crate::{
    contract::{
        ArtifactEvidence, BundleRoot, BundleSelection, RelativePath, RepositoryId, Revision,
        SourceIdentity, SourceReceipt, valid_segment,
    },
    simulation::{Citation, VerifiedSimulation},
};
use futures::{StreamExt as _, stream::FuturesUnordered};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use reqwest::{Client, Response, StatusCode, header::HeaderMap, redirect::Policy};
use rmcp::model::ErrorCode;
use serde::Deserialize;
use sha2::{Digest as _, Sha384};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};
use url::Url;
use veoveo_hub_sdk::{
    calls::TokenErrorCode,
    client::{CallError, HubClient},
};
use veoveo_mcp_artifact::contract::{ArtifactId, ArtifactResource, ArtifactState, ReadArtifact};
use veoveo_types::{ResourceAddress as _, ResourceUri, Sha384Digest};

pub(crate) const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_DIRECTORY_BYTES: usize = 1024 * 1024;
const MAX_DOMAINS: usize = 4096;
const ESCAPE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ReadError {
    #[error("the requested source is unavailable")]
    Unavailable,
    #[error("the native Lore response failed identity or content admission")]
    Invalid,
    #[error("the selected source exceeds the read bounds")]
    Bound,
    #[error("the selected domain moved during the read")]
    Changed,
    #[error("the selected class identity cannot be expressed by the SDK vocabulary profile")]
    UnsupportedIdentity,
    #[error("the proposed change is invalid")]
    Proposal,
    #[error("the selected source could not be completely observed")]
    Incomplete,
}

/// How a canonical native record read failed. Only an authoritative refusal
/// establishes unavailability. A failed verification establishes no absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PeerFailure {
    Unavailable,
    Incomplete,
    Interrupted,
}
impl From<CallError> for PeerFailure {
    fn from(error: CallError) -> Self {
        match error {
            CallError::Rejected { code, .. }
                if matches!(
                    ErrorCode(code),
                    ErrorCode::INVALID_REQUEST
                        | ErrorCode::INVALID_PARAMS
                        | ErrorCode::RESOURCE_NOT_FOUND
                ) =>
            {
                Self::Unavailable
            }
            CallError::Refused {
                error:
                    TokenErrorCode::InvalidGrant
                    | TokenErrorCode::UnauthorizedClient
                    | TokenErrorCode::InvalidScope,
                ..
            } => Self::Unavailable,
            CallError::Timeout(_) | CallError::Transport(_) => Self::Interrupted,
            _ => Self::Incomplete,
        }
    }
}
impl From<PeerFailure> for ReadError {
    fn from(error: PeerFailure) -> Self {
        match error {
            PeerFailure::Unavailable => Self::Unavailable,
            PeerFailure::Incomplete | PeerFailure::Interrupted => Self::Incomplete,
        }
    }
}

#[derive(Clone)]
pub struct Hub {
    origin: Url,
    http: Client,
}
impl Hub {
    pub fn new(issuer: &Url) -> anyhow::Result<Self> {
        anyhow::ensure!(
            matches!(issuer.scheme(), "http" | "https")
                && issuer.host().is_some()
                && issuer.username().is_empty()
                && issuer.password().is_none()
                && issuer.query().is_none()
                && issuer.fragment().is_none(),
            "invalid Hub issuer"
        );
        let mut origin = issuer.clone();
        origin.set_path("/");
        let http = Client::builder()
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(8))
            .timeout(Duration::from_secs(35))
            .build()?;
        Ok(Self { origin, http })
    }
    pub(crate) fn origin(&self) -> &Url {
        &self.origin
    }
    pub(crate) fn reader(&self, caller: HubClient) -> Reader {
        Reader {
            hub: self.clone(),
            caller,
            artifacts: Arc::new(tokio::sync::Mutex::new(PeerChecks::new(
                ARTIFACT_ALLOWANCE,
                ARTIFACT_READ_LIMIT,
            ))),
            simulation: Arc::new(tokio::sync::Mutex::new(PeerChecks::new(
                SIM_ALLOWANCE,
                SIM_READ_LIMIT,
            ))),
        }
    }
    fn route(&self, segments: impl IntoIterator<Item = impl AsRef<str>>) -> Url {
        let mut url = self.origin.clone();
        url.path_segments_mut()
            .expect("Hub origin")
            .clear()
            .extend(segments);
        url
    }
}

#[derive(Clone)]
pub(crate) struct Reader {
    hub: Hub,
    caller: HubClient,
    artifacts: Arc<tokio::sync::Mutex<PeerChecks<ArtifactId, ArtifactEvidence>>>,
    simulation: Arc<tokio::sync::Mutex<PeerChecks<ResourceUri, VerifiedSimulation>>>,
}
// Separate bounded read phases reserve time for the final caller recheck.
// Within a phase all publishers and nested selections share both elapsed
// waiting time and the deduplicated owner responses for the same ID.
const ARTIFACT_ALLOWANCE: Duration = Duration::from_secs(8);
const ARTIFACT_READ_LIMIT: Duration = Duration::from_secs(5);
const SIM_ALLOWANCE: Duration = Duration::from_secs(15);
const SIM_READ_LIMIT: Duration = Duration::from_secs(10);
// Bound each operation to the owner's two native inspection slots.
const SIM_IN_FLIGHT: usize = 2;
struct PeerChecks<Key, Proof> {
    remaining: Duration,
    read_limit: Duration,
    unavailable: bool,
    incomplete: bool,
    seen: BTreeMap<Key, Option<Proof>>,
}
impl<Key: Ord + Clone, Proof: Clone> PeerChecks<Key, Proof> {
    fn new(allowance: Duration, read_limit: Duration) -> Self {
        Self {
            remaining: allowance,
            read_limit,
            unavailable: false,
            incomplete: false,
            seen: BTreeMap::new(),
        }
    }
    async fn read<F, Fut>(&mut self, key: Key, fetch: F) -> Option<Proof>
    where
        F: FnOnce(Duration) -> Fut,
        Fut: Future<Output = Result<Option<Proof>, PeerFailure>>,
    {
        if let Some(record) = self.seen.get(&key) {
            return record.clone();
        }
        if self.remaining.is_zero() || self.unavailable {
            self.incomplete = true;
            self.seen.insert(key, None);
            return None;
        }
        // Reserve the phase allowance before awaiting, as for a group below.
        // Cancellation cannot refund an uncompleted read.
        let allowance = std::mem::take(&mut self.remaining);
        let previously_incomplete = self.incomplete;
        self.incomplete = true;
        let timeout = allowance.min(self.read_limit);
        let started = Instant::now();
        let reply = fetch(timeout).await;
        // Charge elapsed time even for a denied or successful object read.
        self.remaining = allowance.saturating_sub(started.elapsed());
        self.incomplete = previously_incomplete;
        self.remember(key, reply).0
    }

    fn remember(
        &mut self,
        key: Key,
        reply: Result<Option<Proof>, PeerFailure>,
    ) -> (Option<Proof>, bool) {
        let interrupted = matches!(&reply, Err(PeerFailure::Interrupted));
        let incomplete = matches!(
            &reply,
            Err(PeerFailure::Incomplete | PeerFailure::Interrupted)
        );
        self.unavailable |= interrupted;
        self.incomplete |= incomplete;
        let proof = reply.ok().flatten();
        self.seen.insert(key, proof.clone());
        (proof, incomplete)
    }

    /// The phase cache is locked for the entire group. No two groups can
    /// spend the same allowance or issue duplicate reads for the same key.
    async fn read_sim_group<Input, F, Fut>(
        &mut self,
        requests: Vec<(Key, Input)>,
        mut fetch: F,
    ) -> BTreeMap<Key, Option<Proof>>
    where
        F: FnMut(Input, Duration) -> Fut,
        Fut: Future<Output = Result<Option<Proof>, PeerFailure>>,
    {
        let mut keys = BTreeSet::new();
        let mut pending = VecDeque::new();
        for (key, input) in requests {
            if keys.insert(key.clone()) && !self.seen.contains_key(&key) {
                pending.push_back((key, input));
            }
        }
        if !pending.is_empty() {
            let started = Instant::now();
            // Reserve first. Dropping this future on an enclosing deadline
            // cannot leave the cancelled work's allowance available again.
            let allowance = std::mem::take(&mut self.remaining);
            let mut incomplete = self.incomplete;
            self.incomplete = true;
            let deadline = started + allowance;
            let mut running = FuturesUnordered::new();
            loop {
                while !self.unavailable && running.len() < SIM_IN_FLIGHT {
                    let now = Instant::now();
                    let timeout = deadline.saturating_duration_since(now).min(self.read_limit);
                    if timeout.is_zero() {
                        break;
                    }
                    let Some((key, input)) = pending.pop_front() else {
                        break;
                    };
                    let read = fetch(input, timeout);
                    let expires = tokio::time::Instant::from_std(now + timeout);
                    running.push(async move {
                        let reply = if tokio::time::Instant::now() >= expires {
                            Err(PeerFailure::Interrupted)
                        } else {
                            match tokio::time::timeout_at(expires, read).await {
                                Ok(reply) if tokio::time::Instant::now() < expires => reply,
                                _ => Err(PeerFailure::Interrupted),
                            }
                        };
                        (key, reply)
                    });
                }
                let Some((key, reply)) = running.next().await else {
                    break;
                };
                incomplete |= self.remember(key, reply).1;
            }
            // Charge elapsed wall waiting, not the total of overlapping
            // individual read durations. Already finished proofs stay usable.
            self.remaining = allowance.saturating_sub(started.elapsed());
            self.incomplete = incomplete || self.unavailable || !pending.is_empty();
            for (key, _) in pending {
                self.seen.insert(key, None);
            }
        }
        keys.into_iter()
            .map(|key| {
                let proof = self.seen.get(&key).cloned().flatten();
                (key, proof)
            })
            .collect()
    }
}

/// Presentation only. Hub prefixes a linked resource with the runner name.
/// Compare the full remaining route so a direct root named "okf" cannot look linked.
fn display_link(
    uri: &str,
    server: &veoveo_types::ServerSlug,
    root: &BundleRoot,
) -> Option<veoveo_hub_sdk::hub::LinkName> {
    use veoveo_hub_sdk::{hub::LinkName, publication::Publication};

    let parts = veoveo_types::ResourceUriParts::parse(uri).ok()?;
    let mut path = parts.path_segments();
    if parts.scheme() != server.as_str()
        || parts.has_query()
        || path.next().as_deref() != Some(crate::contract::Okf::AUTHORITY)
        || !path.eq(root.as_str().split_terminator('/'))
    {
        return None;
    }
    LinkName::parse(parts.authority()).ok()
}

/// The platform's binding between a selected MCP and its native source.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ActiveSource {
    pub id: RepositoryId,
    pub name: String,
    pub server: veoveo_types::ServerSlug,
    pub deployment: veoveo_types::DeploymentId,
    pub branch: String,
    pub revision: Revision,
    pub root: BundleRoot,
}
impl ActiveSource {
    pub fn selection(&self) -> BundleSelection {
        BundleSelection {
            repository: self.id.clone(),
            revision: self.revision.clone(),
            root: self.root.clone(),
        }
    }
}
#[derive(Deserialize)]
struct BranchListing {
    repository: RepositoryId,
    branches: Vec<Branch>,
}
#[derive(Deserialize)]
struct Branch {
    name: String,
    #[serde(default)]
    latest: Option<Revision>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum EntryKind {
    File,
    Directory,
    Link,
}
#[derive(Debug, Deserialize)]
pub(crate) struct Entry {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: EntryKind,
    pub size: u64,
}
#[derive(Deserialize)]
struct Folder {
    repository: RepositoryId,
    branch: String,
    path: String,
    entries: Vec<Entry>,
}
pub(crate) struct File {
    pub receipt: SourceReceipt,
    pub bytes: Vec<u8>,
}
pub(crate) enum Node {
    Folder(Vec<Entry>),
    File(File),
}

impl Reader {
    pub(crate) fn caller(&self) -> &HubClient {
        &self.caller
    }
    pub(crate) fn origin(&self) -> &Url {
        self.hub.origin()
    }

    pub(crate) fn recheck(&self) -> Self {
        self.hub.reader(self.caller.clone())
    }
    pub(crate) async fn incomplete(&self) -> bool {
        self.artifacts.lock().await.incomplete || self.simulation.lock().await.incomplete
    }
    pub(crate) async fn artifact(&self, id: ArtifactId) -> Option<ArtifactEvidence> {
        let caller = self.caller.clone();
        self.artifacts
            .lock()
            .await
            .read(id, move |timeout| async move {
                let entry = caller
                    .read(ReadArtifact { artifact: id })
                    .timeout(timeout)
                    .await?;
                let record = entry.artifact;
                if record.artifact_id != id {
                    return Err(PeerFailure::Incomplete);
                }
                if record.state != ArtifactState::Available {
                    return Ok(None);
                }
                let size = record.size.ok_or(PeerFailure::Incomplete)?;
                let resource = ArtifactResource::Artifact(id)
                    .to_uri()
                    .map_err(|_| PeerFailure::Incomplete)?;
                Ok(Some(ArtifactEvidence {
                    resource,
                    media_type: record.media_type.as_str().to_owned(),
                    bytes: size.bytes(),
                }))
            })
            .await
    }
    pub(crate) async fn simulations(
        &self,
        requests: Vec<(ResourceUri, Citation)>,
    ) -> BTreeMap<ResourceUri, Option<VerifiedSimulation>> {
        if requests.is_empty() {
            return BTreeMap::new();
        }
        let caller = &self.caller;
        self.simulation
            .lock()
            .await
            .read_sim_group(requests, |citation, timeout| {
                citation.read(caller.clone(), timeout)
            })
            .await
    }

    async fn get(&self, url: Url) -> Result<Response, ReadError> {
        let bearer = self.caller.hub_bearer().await.map_err(PeerFailure::from)?;
        let response = self
            .hub
            .http
            .get(url)
            .bearer_auth(bearer.expose())
            .send()
            .await
            .map_err(|_| ReadError::Incomplete)?;
        match response.status() {
            StatusCode::OK
                if !response
                    .headers()
                    .contains_key(reqwest::header::CONTENT_RANGE) =>
            {
                Ok(response)
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => {
                Err(ReadError::Unavailable)
            }
            _ => Err(ReadError::Incomplete),
        }
    }
    pub(crate) async fn domains(&self) -> Result<Vec<ActiveSource>, ReadError> {
        self.catalog(false).await
    }
    pub(crate) async fn catalog(
        &self,
        require_complete: bool,
    ) -> Result<Vec<ActiveSource>, ReadError> {
        let (sources, incomplete) = self.publications().await?;
        if require_complete && incomplete {
            return Err(ReadError::Incomplete);
        }
        Ok(sources)
    }

    pub(crate) async fn publications(&self) -> Result<(Vec<ActiveSource>, bool), ReadError> {
        self.publications_in(None, None).await
    }

    pub(crate) async fn publications_in(
        &self,
        repository: Option<&RepositoryId>,
        root: Option<&BundleRoot>,
    ) -> Result<(Vec<ActiveSource>, bool), ReadError> {
        let listing = self
            .caller
            .delegated_resources()
            .await
            .map_err(|_| ReadError::Incomplete)?;
        let mut incomplete = !listing.is_complete();
        let mut domains = BTreeMap::new();
        for descriptor in &listing.items {
            let (source, declaration) =
                match veoveo_hub_sdk::publication::source::<crate::contract::Okf>(descriptor) {
                    Ok(None) => continue,
                    Ok(Some(pair)) => pair,
                    Err(_) => {
                        incomplete = true;
                        continue;
                    }
                };
            let (Ok(id), Ok(revision)) = (
                RepositoryId::parse(source.repository.as_str()),
                Revision::parse(source.revision),
            ) else {
                incomplete = true;
                continue;
            };
            let root = declaration.root;
            let key = (id.clone(), root.clone());
            // Keep a tombstone so a third declaration cannot revive an ambiguous address.
            if let Some(previous) = domains.get_mut(&key) {
                *previous = None;
                continue;
            }
            if domains.len() >= MAX_DOMAINS {
                incomplete = true;
                continue;
            }
            let publisher = match display_link(&descriptor.uri, &source.server, &root) {
                Some(link) => format!("{} / {link}", source.server),
                None => source.server.to_string(),
            };
            let origin = if root.as_str().is_empty() {
                publisher
            } else {
                format!("{publisher} · {root}")
            };
            let name = descriptor
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
                .map_or_else(|| origin.clone(), |title| format!("{title} · {origin}"));
            let entry = ActiveSource {
                id,
                name,
                server: source.server,
                deployment: source.deployment,
                branch: source.branch,
                revision,
                root,
            };
            if !crate::identity::domain(self.origin(), &entry).is_ok_and(|d| d.validate().is_ok()) {
                incomplete = true;
                continue;
            }
            domains.insert(key, Some(entry));
        }
        // Only known conflicts have an address. Missing coverage, invalid
        // declarations and the catalog bound apply to every selection.
        let mut selected = Vec::new();
        for ((id, path), entry) in domains {
            if repository.is_some_and(|r| r != &id) || root.is_some_and(|r| r != &path) {
                continue;
            }
            match entry {
                Some(source) => selected.push(source),
                None => incomplete = true,
            }
        }
        Ok((selected, incomplete))
    }
    pub(crate) async fn branch_tip(
        &self,
        repository: &RepositoryId,
        branch: &str,
    ) -> Result<Option<Revision>, ReadError> {
        if branch.is_empty() || branch.len() > 1000 || branch.chars().any(char::is_control) {
            return Err(ReadError::Invalid);
        }
        let url = self
            .hub
            .route(["lore", "repositories", repository.as_str(), "branches"]);
        let reply: BranchListing = json(self.get(url).await?, MAX_DIRECTORY_BYTES).await?;
        if &reply.repository != repository {
            return Err(ReadError::Invalid);
        }
        let mut names = BTreeSet::new();
        if reply.branches.iter().any(|item| !names.insert(&item.name)) {
            return Err(ReadError::Invalid);
        }
        Ok(reply
            .branches
            .into_iter()
            .find(|item| item.name == branch)
            .ok_or(ReadError::Unavailable)?
            .latest)
    }
    /// Absence is established from an exact readable parent directory. A
    /// failed file read (including a denied contributor) is never absence.
    pub(crate) async fn path_exists(
        &self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<bool, ReadError> {
        let (parent, leaf) = path
            .as_str()
            .rsplit_once('/')
            .map_or((None, path.as_str()), |(parent, leaf)| (Some(parent), leaf));
        let parent = parent
            .map(RelativePath::parse)
            .transpose()
            .map_err(|_| ReadError::Invalid)?;
        let Node::Folder(entries) = self.node(selection, parent.as_ref(), true).await? else {
            return Err(ReadError::Unavailable);
        };
        Ok(entries.iter().any(|entry| entry.name == leaf))
    }

    fn path_url(
        &self,
        repository: &RepositoryId,
        revision: &Revision,
        path: &str,
        folder: bool,
    ) -> Url {
        let selector = format!("@{revision}");
        let mut url = self.hub.route([
            "lore",
            "repositories",
            repository.as_str(),
            "files",
            &selector,
        ]);
        {
            let mut segments = url.path_segments_mut().expect("Hub URL");
            if !path.is_empty() {
                segments.extend(path.split('/'));
            }
            if folder {
                segments.push("");
            }
        }
        url
    }

    pub(crate) fn source_url(&self, identity: &SourceIdentity) -> Url {
        self.path_url(
            &identity.repository,
            &identity.revision,
            identity.path.as_str(),
            false,
        )
    }

    pub(crate) async fn exact_file(&self, logical: &SourceIdentity) -> Result<File, ReadError> {
        let selection = BundleSelection {
            repository: logical.repository.clone(),
            revision: logical.revision.clone(),
            root: BundleRoot::parse("").expect("repository root"),
        };
        self.file(&selection, &logical.path).await
    }

    /// A directory or link lookup uses the logical pinned tree. A folder response
    /// has logical echoes and a revision header. A file response additionally
    /// names the immutable contributing source and its bytes.
    pub(crate) async fn node(
        &self,
        selection: &BundleSelection,
        relative: Option<&RelativePath>,
        folder: bool,
    ) -> Result<Node, ReadError> {
        let path = match relative {
            Some(relative) => selection
                .root
                .join(relative)
                .map_err(|_| ReadError::Bound)?
                .to_string(),
            None => selection.root.to_string(),
        };
        let url = self.path_url(&selection.repository, &selection.revision, &path, folder);
        let response = self.get(url).await?;
        require_revision(response.headers(), &selection.revision)?;
        if response
            .headers()
            .contains_key(reqwest::header::CONTENT_LOCATION)
        {
            let logical = SourceIdentity {
                repository: selection.repository.clone(),
                revision: selection.revision.clone(),
                path: RelativePath::parse(path).map_err(|_| ReadError::Invalid)?,
            };
            let file = checked_file(response, logical).await?;
            if file.receipt.logical != file.receipt.contributor {
                // The Hub's link resolver supplied the final immutable file.
                // Open that exact contributor as the same caller and require
                // its bytes and native identity to agree.
                let contributor = &file.receipt.contributor;
                let response = self
                    .get(self.path_url(
                        &contributor.repository,
                        &contributor.revision,
                        contributor.path.as_str(),
                        false,
                    ))
                    .await?;
                require_revision(response.headers(), &contributor.revision)?;
                let direct = checked_file(response, contributor.clone()).await?;
                if direct.receipt.contributor != *contributor
                    || direct.receipt.digest != file.receipt.digest
                    || direct.receipt.bytes != file.receipt.bytes
                {
                    return Err(ReadError::Invalid);
                }
            }
            Ok(Node::File(file))
        } else {
            let reply: Folder = json(response, MAX_DIRECTORY_BYTES).await?;
            if reply.repository != selection.repository
                || reply.branch != format!("@{}", selection.revision)
                || reply.path != path
            {
                return Err(ReadError::Invalid);
            }
            let mut names = BTreeSet::new();
            if reply
                .entries
                .iter()
                .any(|entry| !valid_segment(&entry.name) || !names.insert(&entry.name))
            {
                return Err(ReadError::Invalid);
            }
            Ok(Node::Folder(reply.entries))
        }
    }
    pub(crate) async fn file(
        &self,
        selection: &BundleSelection,
        path: &RelativePath,
    ) -> Result<File, ReadError> {
        match self.node(selection, Some(path), false).await? {
            Node::File(file) => Ok(file),
            Node::Folder(_) => Err(ReadError::Invalid),
        }
    }
}

async fn bytes(mut response: Response, limit: usize) -> Result<Vec<u8>, ReadError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(ReadError::Bound);
    }
    let mut result = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ReadError::Incomplete)? {
        if chunk.len() > limit - result.len() {
            return Err(ReadError::Bound);
        }
        result.extend_from_slice(&chunk);
    }
    Ok(result)
}
async fn json<T: serde::de::DeserializeOwned>(
    response: Response,
    limit: usize,
) -> Result<T, ReadError> {
    if response
        .headers()
        .contains_key(reqwest::header::CONTENT_LOCATION)
    {
        return Err(ReadError::Invalid);
    }
    serde_json::from_slice(&bytes(response, limit).await?).map_err(|_| ReadError::Invalid)
}

fn unique<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, ReadError> {
    let mut values = headers.get_all(name).iter();
    let value = values
        .next()
        .ok_or(ReadError::Invalid)?
        .to_str()
        .map_err(|_| ReadError::Invalid)?;
    if values.next().is_some() {
        return Err(ReadError::Invalid);
    }
    Ok(value)
}
fn require_revision(headers: &HeaderMap, expected: &Revision) -> Result<(), ReadError> {
    if unique(headers, "lore-revision")? != expected.as_str() {
        return Err(ReadError::Invalid);
    }
    Ok(())
}
fn contributor(location: &str) -> Result<SourceIdentity, ReadError> {
    let rest = location
        .strip_prefix("/lore/repositories/")
        .ok_or(ReadError::Invalid)?;
    if rest.contains(['?', '#', '\\']) {
        return Err(ReadError::Invalid);
    }
    let mut parts = rest.split('/');
    let repository = RepositoryId::parse(parts.next().ok_or(ReadError::Invalid)?)
        .map_err(|_| ReadError::Invalid)?;
    if parts.next() != Some("files") {
        return Err(ReadError::Invalid);
    }
    let revision = Revision::parse(
        parts
            .next()
            .and_then(|part| part.strip_prefix('@'))
            .ok_or(ReadError::Invalid)?,
    )
    .map_err(|_| ReadError::Invalid)?;
    let mut decoded = Vec::new();
    for part in parts {
        let value = percent_decode_str(part)
            .decode_utf8()
            .map_err(|_| ReadError::Invalid)?;
        if !valid_segment(&value) || utf8_percent_encode(&value, ESCAPE).to_string() != part {
            return Err(ReadError::Invalid);
        }
        decoded.push(value.into_owned());
    }
    let path = RelativePath::parse(decoded.join("/")).map_err(|_| ReadError::Invalid)?;
    Ok(SourceIdentity {
        repository,
        revision,
        path,
    })
}
async fn checked_file(response: Response, logical: SourceIdentity) -> Result<File, ReadError> {
    let actual = contributor(unique(response.headers(), "content-location")?)?;
    let bytes = bytes(response, MAX_FILE_BYTES).await?;
    let receipt = SourceReceipt {
        logical,
        contributor: actual,
        digest: Sha384Digest::from_bytes(Sha384::digest(&bytes).into()),
        bytes: bytes.len(),
    };
    Ok(File { receipt, bytes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_complete_linked_publication_route_supplies_a_display_name() {
        let server = veoveo_types::ServerSlug::parse("fleet").unwrap();
        let link = |uri, root| display_link(uri, &server, &BundleRoot::parse(root).unwrap());
        assert_eq!(link("fleet://north/okf", "").unwrap().as_str(), "north");
        assert_eq!(
            link("fleet://okf/okf/a/b%20c", "a/b c").unwrap().as_str(),
            "okf"
        );
        for uri in [
            "fleet://okf/okf/data",
            "other://north/okf/okf/data",
            "fleet://north/okf/okf%2Fdata",
            "fleet://north/okf/okf/data?x=1",
            "fleet://not_a_link/okf/okf/data",
            "fleet://north/okf/okf/other",
        ] {
            assert!(link(uri, "okf/data").is_none(), "{uri}");
        }
    }

    #[test]
    fn canonical_native_read_distinguishes_refusal_from_incomplete_verification() {
        use veoveo_hub_sdk::calls::CallContractError;

        for code in [
            ErrorCode::INVALID_REQUEST,
            ErrorCode::INVALID_PARAMS,
            ErrorCode::RESOURCE_NOT_FOUND,
        ] {
            assert_eq!(
                PeerFailure::from(CallError::Rejected {
                    code: code.0,
                    message: "fixture refusal".into(),
                }),
                PeerFailure::Unavailable
            );
        }
        for error in [
            TokenErrorCode::InvalidGrant,
            TokenErrorCode::UnauthorizedClient,
            TokenErrorCode::InvalidScope,
        ] {
            assert_eq!(
                PeerFailure::from(CallError::Refused {
                    error,
                    description: None,
                }),
                PeerFailure::Unavailable
            );
        }
        for error in [
            CallError::Rejected {
                code: ErrorCode::INTERNAL_ERROR.0,
                message: "fixture internal failure".into(),
            },
            CallError::Rejected {
                code: ErrorCode::METHOD_NOT_FOUND.0,
                message: "fixture protocol failure".into(),
            },
            CallError::Refused {
                error: TokenErrorCode::ServerError,
                description: None,
            },
            CallError::Refused {
                error: TokenErrorCode::InvalidTarget,
                description: None,
            },
            CallError::Refused {
                error: TokenErrorCode::InvalidAuthorizationDetails,
                description: None,
            },
            CallError::Decode(serde_json::from_str::<serde_json::Value>("{").unwrap_err()),
            CallError::Content {
                uri: "fixture".into(),
                reason: "missing content".into(),
            },
            CallError::Contract(CallContractError::Address("fixture".into())),
        ] {
            assert_eq!(PeerFailure::from(error), PeerFailure::Incomplete);
        }
        for error in [
            CallError::Timeout(Duration::from_secs(1)),
            CallError::Transport("fixture outage".into()),
        ] {
            assert_eq!(PeerFailure::from(error), PeerFailure::Interrupted);
        }
    }

    #[tokio::test]
    async fn incomplete_record_does_not_interrupt_other_reads_or_disappear_at_group_completion() {
        let mut peer = PeerChecks::new(Duration::from_secs(1), Duration::from_secs(1));
        let mut fetched = Vec::new();
        let proofs = peer
            .read_sim_group((0..4).map(|key| (key, key)).collect(), |key, _| {
                fetched.push(key);
                async move {
                    match key {
                        0 => Err(CallError::Rejected {
                            code: ErrorCode::INTERNAL_ERROR.0,
                            message: "fixture internal failure".into(),
                        }
                        .into()),
                        1 => Err(PeerFailure::Unavailable),
                        2 => Err(PeerFailure::Incomplete),
                        _ => Ok(Some(key)),
                    }
                }
            })
            .await;
        assert_eq!(
            proofs,
            BTreeMap::from([(0, None), (1, None), (2, None), (3, Some(3))])
        );
        assert_eq!(fetched, [0, 1, 2, 3]);
        assert!(peer.incomplete && !peer.unavailable);
        let later = peer
            .read_sim_group(vec![(0, 0), (2, 2), (4, 4)], |key, _| {
                assert_eq!(
                    key, 4,
                    "a phase cannot reuse an unverified read or retry a refusal"
                );
                async move { Ok(Some(key)) }
            })
            .await;
        assert_eq!(later, BTreeMap::from([(0, None), (2, None), (4, Some(4))]));
        assert!(peer.incomplete && !peer.unavailable);

        let mut fresh = PeerChecks::new(Duration::from_secs(1), Duration::from_secs(1));
        assert_eq!(
            fresh
                .read_sim_group(vec![(0, 0), (2, 2)], |key, _| async move { Ok(Some(key)) })
                .await,
            BTreeMap::from([(0, Some(0)), (2, Some(2))])
        );
        assert!(!fresh.incomplete);

        // The same classification applies to serial Artifact reads.
        let mut serial = PeerChecks::new(Duration::from_secs(1), Duration::from_secs(1));
        assert_eq!(
            serial
                .read(0, |_| async { Err(PeerFailure::Incomplete) })
                .await,
            None
        );
        assert_eq!(serial.read(1, |_| async { Ok(Some(1)) }).await, Some(1));
        assert!(serial.incomplete && !serial.unavailable);
    }

    #[tokio::test]
    async fn cancelling_a_serial_read_does_not_refund_the_phase() {
        let mut peer = PeerChecks::<u32, u32>::new(Duration::from_secs(5), Duration::from_secs(5));
        let entered = tokio::sync::Notify::new();
        {
            let read = peer.read(0, |_| async {
                entered.notify_one();
                std::future::pending().await
            });
            tokio::pin!(read);
            tokio::select! {
                () = entered.notified() => {}
                _ = &mut read => panic!("cancelled fixture read returned"),
            }
        }
        assert!(peer.incomplete && peer.remaining.is_zero());
        assert_eq!(
            peer.read(
                1,
                |_| -> std::future::Ready<Result<Option<u32>, PeerFailure>> {
                    panic!("the cancelled phase has no allowance")
                }
            )
            .await,
            None
        );
    }

    #[tokio::test]
    async fn sim_group_refills_while_first_read_is_held_and_deduplicates() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::sync::{Semaphore, mpsc};

        let gates = Arc::new([Semaphore::new(0), Semaphore::new(0), Semaphore::new(0)]);
        let live = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let (started, mut entered) = mpsc::unbounded_channel();
        let reads = tokio::spawn({
            let gates = gates.clone();
            let peak = peak.clone();
            async move {
                let mut peer = PeerChecks::new(Duration::from_secs(5), Duration::from_secs(5));
                let proofs = peer
                    .read_sim_group(
                        (0..5).chain([0, 4]).map(|key| (key, key)).collect(),
                        |key, _| {
                            let gates = gates.clone();
                            let live = live.clone();
                            let peak = peak.clone();
                            let started = started.clone();
                            async move {
                                let count = live.fetch_add(1, Ordering::SeqCst) + 1;
                                peak.fetch_max(count, Ordering::SeqCst);
                                started.send(key).unwrap();
                                if let Some(gate) = gates.get(key) {
                                    gate.acquire().await.unwrap().forget();
                                }
                                live.fetch_sub(1, Ordering::SeqCst);
                                Ok(Some(key))
                            }
                        },
                    )
                    .await;
                let cached = peer
                    .read_sim_group(
                        vec![(0, 0)],
                        |_, _| -> std::future::Ready<Result<Option<usize>, PeerFailure>> {
                            panic!("the phase must reuse its exact observed key")
                        },
                    )
                    .await;
                assert_eq!(cached[&0], Some(0));
                assert!(!peer.incomplete);
                proofs
            }
        });

        tokio::time::timeout(Duration::from_secs(3), async {
            let mut first = BTreeSet::new();
            for _ in 0..2 {
                first.insert(entered.recv().await.unwrap());
            }
            assert_eq!(first, BTreeSet::from([0, 1]));
            assert!(
                entered.try_recv().is_err(),
                "only two calls may be in flight"
            );
            // The second slot can refill repeatedly while the first is held.
            gates[1].add_permits(1);
            assert_eq!(entered.recv().await.unwrap(), 2);
            assert!(entered.try_recv().is_err());
            gates[2].add_permits(1);
            assert_eq!(entered.recv().await.unwrap(), 3);
            assert_eq!(entered.recv().await.unwrap(), 4);
            assert_eq!(peak.load(Ordering::SeqCst), SIM_IN_FLIGHT);
            assert!(!reads.is_finished());
            gates[0].add_permits(1);
            let proofs = reads.await.unwrap();
            assert_eq!(
                proofs,
                (0..5)
                    .map(|key| (key, Some(key)))
                    .collect::<BTreeMap<_, _>>()
            );
            assert!(
                entered.try_recv().is_err(),
                "a duplicate must not be fetched"
            );
        })
        .await
        .expect("held-first fixture has a bounded completion");
    }

    #[tokio::test]
    async fn sim_group_keeps_completed_proofs_and_denials_at_absolute_ceiling() {
        let mut peer = PeerChecks::new(Duration::from_millis(100), Duration::from_secs(10));
        let output = peer
            .read_sim_group(vec![(0, 0), (1, 1), (2, 2)], |index, _| async move {
                match index {
                    0 => Ok(Some(0)),
                    1 => Err(CallError::Rejected {
                        code: -32602,
                        message: "fixture object denied".into(),
                    }
                    .into()),
                    _ => std::future::pending().await,
                }
            })
            .await;
        assert_eq!(output, BTreeMap::from([(0, Some(0)), (1, None), (2, None)]));
        assert!(peer.incomplete && peer.unavailable);
        assert!(peer.remaining.is_zero());
        let cached = peer
            .read_sim_group(
                vec![(0, 0), (3, 3)],
                |_, _| -> std::future::Ready<Result<Option<i32>, PeerFailure>> {
                    panic!("the exhausted phase cannot start another read")
                },
            )
            .await;
        assert_eq!(cached, BTreeMap::from([(0, Some(0)), (3, None)]));

        // A separate phase can reopen all the addresses. An ordinary object
        // denial by itself neither blocks the other object nor marks a gap.
        let mut recheck = PeerChecks::new(Duration::from_secs(1), Duration::from_secs(1));
        let output = recheck
            .read_sim_group(vec![(0, 0), (1, 1)], |key, _| async move {
                if key == 0 {
                    Err(CallError::Rejected {
                        code: -32602,
                        message: "fixture denial".into(),
                    }
                    .into())
                } else {
                    Ok(Some(key))
                }
            })
            .await;
        assert_eq!(output, BTreeMap::from([(0, None), (1, Some(1))]));
        assert!(!recheck.incomplete);
    }

    #[tokio::test]
    async fn sim_group_stops_new_calls_after_transport_failure() {
        let mut peer = PeerChecks::new(Duration::from_secs(1), Duration::from_secs(1));
        let failed = Arc::new(tokio::sync::Semaphore::new(0));
        let output = peer
            .read_sim_group((0..5).map(|key| (key, key)).collect(), |key, _| {
                let failed = failed.clone();
                async move {
                    match key {
                        0 => {
                            failed.add_permits(1);
                            Err(CallError::Transport("fixture interruption".into()).into())
                        }
                        1 => {
                            failed.acquire().await.unwrap().forget();
                            Ok(Some(key))
                        }
                        _ => panic!("transport failure must stop the group's refill"),
                    }
                }
            })
            .await;
        assert_eq!(
            output,
            BTreeMap::from([(0, None), (1, Some(1)), (2, None), (3, None), (4, None)])
        );
        assert!(peer.unavailable && peer.incomplete);
    }

    #[tokio::test]
    async fn cancelling_sim_group_does_not_refund_a_phase_or_reuse_an_unverified_read() {
        let mut peer = PeerChecks::<u32, u32>::new(Duration::from_secs(5), Duration::from_secs(5));
        let entered = tokio::sync::Notify::new();
        {
            let read = peer.read_sim_group(vec![(1, 1)], |_, _| async {
                entered.notify_one();
                std::future::pending().await
            });
            tokio::pin!(read);
            tokio::select! {
                () = entered.notified() => {}
                _ = &mut read => panic!("cancelled fixture read returned"),
            }
            // Dropping the group is what an enclosing bundle deadline does.
        }
        assert!(peer.remaining.is_zero() && peer.incomplete);
        let result = peer
            .read_sim_group(
                vec![(1, 1), (2, 2)],
                |_, _| -> std::future::Ready<Result<Option<u32>, PeerFailure>> {
                    panic!("the cancelled phase has no unspent allowance")
                },
            )
            .await;
        assert_eq!(result, BTreeMap::from([(1, None), (2, None)]));
        assert!(peer.incomplete);
        let mut next = PeerChecks::new(Duration::from_secs(1), Duration::from_secs(1));
        assert_eq!(
            next.read_sim_group(vec![(1, 1)], |key, _| async move { Ok(Some(key)) })
                .await,
            BTreeMap::from([(1, Some(1))])
        );
    }

    #[test]
    fn native_locations_have_one_canonical_immutable_identity() {
        let repository = "a".repeat(32);
        let revision = "b".repeat(64);
        let root = format!("/lore/repositories/{repository}/files/@{revision}");
        let valid = contributor(&format!("{root}/knowledge/a%20b.md")).unwrap();
        assert_eq!(valid.path.as_str(), "knowledge/a b.md");
        for tail in [
            "knowledge/a%2Fb.md",
            "knowledge/%2E%2E/a.md",
            "knowledge/%xx",
            "knowledge/%61.md",
            "knowledge//a.md",
            "knowledge/a.md?query",
            "knowledge/a.md#fragment",
        ] {
            assert!(contributor(&format!("{root}/{tail}")).is_err(), "{tail}");
        }
    }
}
