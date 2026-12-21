//! Read-only comparison and preparation of a single OKF file at an exact base.
use super::{OntologyMcp, reading};
use crate::{
    bundle::Bundle,
    contract::*,
    identity,
    lore::{ReadError, Reader},
    okf,
};
use chrono::Utc;
use rmcp::{RoleServer, service::RequestContext};
use sha2::{Digest as _, Sha384};
use std::time::Duration;
use veoveo_hub_sdk::hosting::ToolError;
use veoveo_types::Sha384Digest;

const REVIEW_DEADLINE: Duration = Duration::from_secs(120);

async fn active_publication(
    reader: &Reader,
    repository: &RepositoryId,
) -> Result<Option<BranchTip>, ReadError> {
    let Some(domain) = reader
        .domains()
        .await?
        .into_iter()
        .find(|domain| &domain.id == repository)
    else {
        return Ok(None);
    };
    Ok(Some(BranchTip {
        branch: domain.branch,
        revision: domain.revision,
    }))
}
async fn base_tip(
    reader: &Reader,
    base: &BundleSelection,
    branch: &BaseBranch,
) -> Result<BranchTip, ReadError> {
    let tip = match branch {
        BaseBranch::PublisherCurrent => {
            if base.root.as_str() != "knowledge" {
                return Err(ReadError::Proposal);
            }
            let active = active_publication(reader, &base.repository)
                .await?
                .ok_or(ReadError::Unavailable)?;
            if reader
                .branch_tip(&base.repository, &active.branch)
                .await?
                .as_ref()
                != Some(&active.revision)
            {
                return Err(ReadError::Changed);
            }
            active
        }
        BaseBranch::WorkingBranch { branch } => BranchTip {
            branch: branch.clone(),
            revision: reader
                .branch_tip(&base.repository, branch)
                .await?
                .ok_or(ReadError::Unavailable)?,
        },
    };
    if tip.revision != base.revision {
        return Err(ReadError::Changed);
    }
    Ok(tip)
}

/// A missing source is reported as absent only from a successful exact parent
/// listing. If the entry exists but its content or dependencies are withheld,
/// the whole requested comparison/preview is withheld.
async fn read_at(
    reader: &Reader,
    selection: &BundleSelection,
    path: &RelativePath,
) -> Result<Option<(ConceptRecord, Sha384Digest)>, ReadError> {
    if !okf::candidate(path) {
        return Err(ReadError::Proposal);
    }
    if !reader.path_exists(selection, path).await? {
        return Ok(None);
    }
    let bundle = Bundle::load_item(reader, selection.clone(), path).await?;
    Ok(Some((bundle.record(path)?, bundle.stamp()?)))
}

async fn compare_exact(
    reader: &Reader,
    request: CompareConcept,
) -> Result<ConceptComparison, ReadError> {
    let proposed = BundleSelection {
        revision: request.proposed_revision,
        ..request.base.clone()
    };
    let active_publication_at_start = active_publication(reader, &request.base.repository).await?;
    let before = read_at(reader, &request.base, &request.path).await?;
    let after = read_at(reader, &proposed, &request.path)
        .await?
        .ok_or(ReadError::Unavailable)?;
    let recheck = reader.recheck();
    if read_at(&recheck, &request.base, &request.path).await? != before
        || read_at(&recheck, &proposed, &request.path).await?.as_ref() != Some(&after)
        || active_publication(reader, &request.base.repository).await?
            != active_publication_at_start
    {
        return Err(ReadError::Changed);
    }
    Ok(ConceptComparison {
        base: request.base,
        proposed,
        path: request.path,
        active_publication: active_publication_at_start,
        before: before.map(|(record, _)| record),
        after: after.0,
    })
}

pub(super) async fn compare(
    server: OntologyMcp,
    request: CompareConcept,
    context: RequestContext<RoleServer>,
) -> Result<ConceptComparison, ToolError> {
    let reader = server.reader(&context)?;
    Ok(
        tokio::time::timeout(REVIEW_DEADLINE, compare_exact(&reader, request))
            .await
            .map_err(|_| reading::error(ReadError::Incomplete))?
            .map_err(reading::error)?,
    )
}

async fn prepare_exact(
    reader: &Reader,
    request: PrepareConcept,
) -> Result<PreparedConcept, ReadError> {
    let tip = base_tip(reader, &request.base, &request.branch).await?;
    let before = read_at(reader, &request.base, &request.path).await?;
    if !matches!(
        (request.change, &before),
        (DraftChange::Create, None) | (DraftChange::Amend, Some(_))
    ) {
        return Err(ReadError::Unavailable);
    }
    let target = request
        .target
        .as_ref()
        .map(|target| {
            identity::address(OntologyResource::concept(
                &target.selection,
                target.path.clone(),
            ))
        })
        .transpose()?;
    let now = Utc::now();
    let file = okf::prepare(
        &request,
        before.as_ref().map(|(record, _)| record),
        target.as_ref().map(|uri| uri.as_str()),
        now,
    )
    .map_err(|error| {
        if error == ReadError::Invalid {
            ReadError::Proposal
        } else {
            error
        }
    })?;
    let doc = okf::decode(&request.path, file.as_bytes(), now)?.ok_or(ReadError::Invalid)?;
    let evidence = Bundle::check_preview(reader, &request.base, &request.path, &doc).await?;
    if request.kind.eq_ignore_ascii_case("finding")
        && !evidence.sources.iter().any(|source| {
            source.receipt.is_some() || source.artifact.is_some() || source.simulation.is_some()
        })
    {
        return Err(ReadError::Unavailable);
    }
    // No preview survives an intervening branch movement, changed evidence or
    // missing grant. The new file is not a native record or a verified value.
    let recheck = reader.recheck();
    if read_at(&recheck, &request.base, &request.path).await? != before
        || Bundle::check_preview(&recheck, &request.base, &request.path, &doc).await? != evidence
        || base_tip(reader, &request.base, &request.branch).await? != tip
    {
        return Err(ReadError::Changed);
    }
    let bytes = file.len();
    let digest = Sha384Digest::from_bytes(Sha384::digest(file.as_bytes()).into());
    Ok(PreparedConcept {
        base: request.base,
        base_tip: tip,
        path: request.path,
        before: before.map(|(record, _)| record),
        file,
        digest,
        bytes,
        trust: doc.trust,
        freshness: doc.freshness,
        sources: evidence.sources,
        described_resource: evidence.described_resource,
    })
}

pub(super) async fn prepare(
    server: OntologyMcp,
    request: PrepareConcept,
    context: RequestContext<RoleServer>,
) -> Result<PreparedConcept, ToolError> {
    let reader = server.reader(&context)?;
    Ok(
        tokio::time::timeout(REVIEW_DEADLINE, prepare_exact(&reader, request))
            .await
            .map_err(|_| reading::error(ReadError::Incomplete))?
            .map_err(reading::error)?,
    )
}
