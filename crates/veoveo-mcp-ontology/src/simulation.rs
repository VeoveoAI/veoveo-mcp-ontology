//! Two explicit Sim evidence reads. Verify the native subject binding and
//! retain a small current proof. The simulation owner decides receipt validity.
use crate::{contract::SimulationEvidence, lore::PeerFailure};
use sha2::{Digest as _, Sha384};
use std::{collections::BTreeSet, time::Duration};
use veoveo_hub_sdk::client::HubClient;
use veoveo_mcp_artifact::contract::ArtifactResource;
use veoveo_mcp_sim::api::evidence::{
    EvidenceLimit, EvidenceResource, HistoryMember, ObservationEvidence, PointCodec,
    ReadObservationEvidence, ReadRunEvidence, RunEvidence,
};
use veoveo_types::{
    ResourceAddress as _, ResourceFieldCodec as _, ResourceUri, Sha384Digest, TaskId,
};

#[derive(Clone, serde::Serialize)]
pub(crate) struct VerifiedSimulation {
    pub projection: SimulationEvidence,
    /// Private phase-local equality stamp includes the actual native proof.
    pub stamp: Sha384Digest,
}

pub(crate) enum Citation {
    Run(ReadRunEvidence),
    Observation(ReadObservationEvidence),
}
impl Citation {
    pub(crate) fn parse(raw: &str) -> Option<(ResourceUri, Self)> {
        let native = EvidenceResource::parse(raw).ok()?;
        let address = native.to_uri().ok()?;
        if address.as_str() != raw {
            return None;
        }
        let citation = match native {
            EvidenceResource::Evidence(run) => Self::Run(ReadRunEvidence { run }),
            EvidenceResource::Event { run, point } => {
                Self::Observation(ReadObservationEvidence { run, point })
            }
            _ => return None,
        };
        Some((address, citation))
    }
    pub(crate) async fn read(
        self,
        caller: HubClient,
        timeout: Duration,
    ) -> Result<Option<VerifiedSimulation>, PeerFailure> {
        match self {
            Self::Run(request) => {
                let (_, proof) = read_run(&caller, request.run, timeout).await?;
                Ok(Some(proof))
            }
            Self::Observation(request) => {
                let run = request.run;
                let point = request.point.clone();
                let evidence = caller.read(request).timeout(timeout).await?;
                observation_proof(run, &point, &evidence)
                    .map(Some)
                    .ok_or(PeerFailure::Incomplete)
            }
        }
    }
}
/// Reuse one typed native read and subject check for citations and retained worlds.
pub(crate) async fn read_run(
    caller: &HubClient,
    run: TaskId,
    timeout: Duration,
) -> Result<(RunEvidence, VerifiedSimulation), PeerFailure> {
    let evidence = caller
        .read(ReadRunEvidence { run })
        .timeout(timeout)
        .await?;
    let proof = run_proof(run, &evidence).ok_or(PeerFailure::Incomplete)?;
    Ok((evidence, proof))
}
fn report(member: &HistoryMember, run: TaskId) -> Option<ResourceUri> {
    if member.task != run
        || member.report.bytes == 0
        || member.snapshot.bytes == 0
        || member.report.artifact == member.snapshot.artifact
    {
        return None;
    }
    ArtifactResource::Artifact(member.report.artifact)
        .to_uri()
        .ok()
}
fn sealed<T: serde::Serialize>(
    projection: SimulationEvidence,
    native: &T,
) -> Option<VerifiedSimulation> {
    let bytes = serde_json::to_vec(native).ok()?;
    Some(VerifiedSimulation {
        projection,
        stamp: Sha384Digest::from_bytes(Sha384::digest(bytes).into()),
    })
}
fn run_proof(run: TaskId, evidence: &RunEvidence) -> Option<VerifiedSimulation> {
    let member = evidence.history_members.first()?;
    let history = &evidence.history;
    if evidence.run != run
        || history.history_task != run
        || member.report != evidence.report
        || member.snapshot != evidence.snapshot
        || history.sources.len() != evidence.history_members.len()
        || evidence.recording.bytes == 0
        || evidence.recording.artifact == member.report.artifact
        || evidence.recording.artifact == member.snapshot.artifact
        || history.definition_source.bytes == 0
        || history.definition_source.digest != history.meaning.definition
        || evidence
            .limits
            .contains(&EvidenceLimit::MissingServerSourceRevision)
            != evidence.server_source_revision.is_none()
        || PointCodec::parse(&evidence.point).is_err()
    {
        return None;
    }
    // Check the native history's stated member identities and references.
    // Sim has already verified membership and receipt semantics.
    let mut tasks = BTreeSet::new();
    for (member, source) in evidence.history_members.iter().rev().zip(&history.sources) {
        if report(member, source.task).is_none()
            || source.report != member.report.artifact
            || source.report_sha256 != member.report.sha256
            || source.snapshot != member.snapshot.artifact
            || source.snapshot_sha256 != member.snapshot.sha256
            || !tasks.insert(member.task)
        {
            return None;
        }
    }
    let mut points = BTreeSet::new();
    for event in &history.events {
        if !tasks.contains(&event.origin_task)
            || PointCodec::parse(&event.point).is_err()
            || !points.insert(&event.point)
            || !event
                .event_ref
                .starts_with(&format!("runs/{}/observation/", event.origin_task))
        {
            return None;
        }
    }
    let projection = SimulationEvidence::Run {
        run,
        report: report(member, run)?,
    };
    sealed(projection, evidence)
}
fn observation_proof(
    run: TaskId,
    point: &str,
    evidence: &ObservationEvidence,
) -> Option<VerifiedSimulation> {
    if evidence.origin.origin_task != run
        || evidence.origin.point != point
        || !evidence.receipt.is_object()
        || evidence.entity.is_empty()
        || evidence.entity.len() > 64
        || evidence.entity.chars().any(char::is_control)
        || evidence.origin.event_ref != format!("runs/{run}/observation/{}", evidence.entity)
        || evidence.definition_source.bytes == 0
        || evidence.definition_source.digest != evidence.meaning.definition
    {
        return None;
    }
    let projection = SimulationEvidence::Observation {
        origin: run,
        report: report(&evidence.member, run)?,
        event_type: evidence.meaning.event_type.clone(),
        entity: evidence.entity.clone(),
        point: point.to_owned(),
        tick: evidence.tick,
    };
    sealed(projection, evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_canonical_native_evidence_routes_are_citable() {
        let run = TaskId::new();
        let point = format!("run-{}:1", "ab".repeat(16));
        let event = EvidenceResource::Event { run, point }.to_uri().unwrap();
        assert!(matches!(
            Citation::parse(event.as_str()),
            Some((_, Citation::Observation(_)))
        ));
        let evidence = EvidenceResource::Evidence(run).to_uri().unwrap();
        assert!(matches!(
            Citation::parse(evidence.as_str()),
            Some((_, Citation::Run(_)))
        ));
        for raw in [
            format!("{evidence}/description"),
            format!("{event}/description"),
            format!("{event}?point=2"),
            format!("{event}#receipt"),
            event.as_str().replace(":1", ":01"),
            evidence.as_str().replacen("sim://", "sim+linked://", 1),
            evidence.as_str().replacen("/evidence", "/status", 1),
        ] {
            assert!(Citation::parse(&raw).is_none(), "{raw}");
        }
    }
}
