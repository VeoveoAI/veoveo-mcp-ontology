//! The existing Hub Lore routes are the only source reader. Requests use the
//! verified caller's Hub client, a fixed origin and exact immutable revisions.
use crate::{
    contract::{
        ArtifactEvidence, BundleRoot, BundleSelection, RelativePath, RepositoryId, Revision,
        SourceIdentity, SourceReceipt, valid_segment,
    },
    simulation::{Citation, VerifiedSimulation},
};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use reqwest::{Client, Response, StatusCode, header::HeaderMap, redirect::Policy};
use serde::Deserialize;
use sha2::{Digest as _, Sha384};
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    sync::Arc,
    time::{Duration, Instant},
};
use url::Url;
use veoveo_hub_sdk::client::{CallError, HubClient};
use veoveo_mcp_artifact::contract::{ArtifactId, ArtifactResource, ArtifactState, ReadArtifact};
use veoveo_types::{ResourceAddress as _, ResourceUri, Sha384Digest};

pub(crate) const MAX_FILE_BYTES: usize = 256 * 1024;
const MAX_DIRECTORY_BYTES: usize = 1024 * 1024;
const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;
const MAX_DOMAINS: usize = 4096;
const KEY: &str = "veoveo.ontology";
const TEXT: &str = "true";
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
struct PeerChecks<Key, Proof> {
    remaining: Duration,
    read_limit: Duration,
    unavailable: bool,
    incomplete: bool,
    seen: BTreeMap<Key, Option<Proof>>,
}
impl<Key: Ord, Proof: Clone> PeerChecks<Key, Proof> {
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
        Fut: Future<Output = Result<Option<Proof>, CallError>>,
    {
        if let Some(record) = self.seen.get(&key) {
            return record.clone();
        }
        if self.remaining.is_zero() || self.unavailable {
            self.incomplete = true;
            self.seen.insert(key, None);
            return None;
        }
        let timeout = self.remaining.min(self.read_limit);
        let started = Instant::now();
        let reply = fetch(timeout).await;
        // Charge elapsed time even for a denied or successful object read.
        self.remaining = self.remaining.saturating_sub(started.elapsed());
        if matches!(&reply, Err(CallError::Timeout(_) | CallError::Transport(_))) {
            self.unavailable = true;
            self.incomplete = true;
        }
        let proof = reply.ok().flatten();
        self.seen.insert(key, proof.clone());
        proof
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct TextMatch {
    key: String,
    text: String,
}
impl TextMatch {
    fn admitted(&self) -> bool {
        self.key == KEY && self.text == TEXT
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DomainMetadata {
    pub id: RepositoryId,
    pub name: String,
    pub default_branch: String,
    matched_metadata: TextMatch,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DomainListing {
    repositories: Vec<DomainMetadata>,
    metadata_filter: TextMatch,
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
                if record.artifact_id != id || record.state != ArtifactState::Available {
                    return Ok(None);
                }
                Ok(record.size.and_then(|size| {
                    Some(ArtifactEvidence {
                        resource: ArtifactResource::Artifact(id).to_uri().ok()?,
                        media_type: record.media_type.as_str().to_owned(),
                        bytes: size.bytes(),
                    })
                }))
            })
            .await
    }
    pub(crate) async fn simulation(
        &self,
        address: ResourceUri,
        citation: Citation,
    ) -> Option<VerifiedSimulation> {
        let caller = self.caller.clone();
        self.simulation
            .lock()
            .await
            .read(address, move |timeout| async move {
                citation.read(caller, timeout).await
            })
            .await
    }

    async fn get(&self, url: Url) -> Result<Response, ReadError> {
        let bearer = self
            .caller
            .hub_bearer()
            .await
            .map_err(|_| ReadError::Unavailable)?;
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
    pub(crate) async fn domains(&self) -> Result<Vec<DomainMetadata>, ReadError> {
        let mut url = self.hub.route(["lore", "repositories"]);
        url.query_pairs_mut()
            .append_pair("metadataKey", KEY)
            .append_pair("metadataText", TEXT);
        let reply: DomainListing = json(self.get(url).await?, MAX_METADATA_BYTES).await?;
        if !reply.metadata_filter.admitted() {
            return Err(ReadError::Invalid);
        }
        if reply.repositories.len() > MAX_DOMAINS {
            return Err(ReadError::Bound);
        }
        let mut seen = BTreeSet::new();
        for row in &reply.repositories {
            if !row.matched_metadata.admitted()
                || !seen.insert(&row.id)
                || row.name.trim().is_empty()
                || row.name.len() > 1024
                || row.name.chars().any(char::is_control)
                || row.default_branch.is_empty()
                || row.default_branch.len() > 256
                || row.default_branch.chars().any(char::is_control)
            {
                return Err(ReadError::Invalid);
            }
        }
        Ok(reply.repositories)
    }
    pub(crate) async fn branch_tip(
        &self,
        repository: &RepositoryId,
        branch: &str,
    ) -> Result<Option<Revision>, ReadError> {
        if branch.is_empty() || branch.len() > 256 || branch.chars().any(char::is_control) {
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
    pub(crate) async fn pin(
        &self,
        domain: &DomainMetadata,
    ) -> Result<Option<BundleSelection>, ReadError> {
        Ok(self
            .branch_tip(&domain.id, &domain.default_branch)
            .await?
            .map(|revision| BundleSelection {
                repository: domain.id.clone(),
                revision,
                root: BundleRoot::parse("knowledge").expect("default bundle root"),
            }))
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
