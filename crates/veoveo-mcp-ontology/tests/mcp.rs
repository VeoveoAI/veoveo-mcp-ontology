//! Synthetic native Lore responses and synthetic constant vectors exercise
//! caller-bound file reads, the real hosted SDK roles and explicit revision review.
#[path = "support/artifact.rs"]
mod artifact;
#[path = "support/embedding.rs"]
mod embedding;
#[path = "support/simulation.rs"]
mod simulation;
#[path = "support/world.rs"]
mod world;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use veoveo_hub_sdk::hosting::{
    Hosted,
    testing::{self, TestMesh},
};
use veoveo_mcp_ontology::{
    contract::OntologyPermission,
    lore::Hub,
    mcp::{AUTHORIZATION, OntologyMcp},
};
use veoveo_types::PermissionName;

const P: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const Q: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const C: &str = "cccccccccccccccccccccccccccccccc";
fn revision() -> String {
    "d".repeat(64)
}
fn next_revision() -> String {
    "e".repeat(64)
}
fn contributor_revision() -> String {
    "f".repeat(64)
}
const ROOT: &str = "knowledge";

struct NativeState {
    simulation: bool,
    source_receipts: bool,
    query_reader: bool,
    denied_source_path: Option<&'static str>,
    withdraw_world_contributor_after_read: bool,
    active: bool,
    extra_domain: bool,
    root_granted: bool,
    contributor_granted: bool,
    wrong_contributor_bytes: bool,
    wrong_revision: bool,
    wrong_listing: bool,
    move_after_read: bool,
    moved: bool,
    pushed: bool,
    reads: Vec<(String, String, String)>,
}
impl Default for NativeState {
    fn default() -> Self {
        Self {
            simulation: false,
            source_receipts: false,
            query_reader: false,
            denied_source_path: None,
            withdraw_world_contributor_after_read: false,
            active: true,
            extra_domain: false,
            root_granted: true,
            contributor_granted: true,
            wrong_contributor_bytes: false,
            wrong_revision: false,
            wrong_listing: false,
            move_after_read: false,
            moved: false,
            pushed: false,
            reads: vec![],
        }
    }
}
type Shared = Arc<Mutex<NativeState>>;
fn row(id: &str, root: &str, moved: bool) -> rmcp::model::Resource {
    let (server, deployment) = if id == P {
        ("fleet", "019a5b30-0000-7000-8000-000000000001")
    } else {
        ("editorial", "019a5b30-0000-7000-8000-000000000002")
    };
    let applied = if moved { next_revision() } else { revision() };
    serde_json::from_value(json!({"uri":format!("{server}://okf/{root}"),"name":root,"_meta":{
        "ai.veoveo/ontology":{"revision":1,"profile":"okf","root":root},
        "ai.veoveo/source":{"repository":id,"server":server,"deployment":deployment,"branch":"published","revision":applied}
    }})).unwrap()
}
fn domains(mesh: &mut TestMesh, native: &Shared) {
    let native = native.clone();
    mesh.resource_catalog(move |_| {
        let state = native.lock().unwrap();
        let mut entries = vec![row(Q, ROOT, false)];
        if state.active && state.root_granted {
            entries.push(row(P, ROOT, state.moved));
            if state.extra_domain {
                entries.push(row(P, "warehouse/definitions", state.moved));
            }
        }
        entries
    });
}
async fn branches(State(state): State<Shared>, Path(repository): Path<String>) -> Response {
    let state = state.lock().unwrap();
    if repository == P && !state.root_granted {
        return StatusCode::NOT_FOUND.into_response();
    }
    let tip = if repository == P && (state.pushed || state.moved) {
        next_revision()
    } else {
        revision()
    };
    Json(json!({"repository":repository,"branches":[{"name":"published","latest":tip}]}))
        .into_response()
}
fn corpus(
    repository: &str,
    selector: &str,
    simulation: bool,
    source_receipts: bool,
    query_reader: bool,
) -> BTreeMap<&'static str, &'static str> {
    if repository == Q {
        let mut entries = BTreeMap::from([
            (
                "other.md",
                "---\ntype: Concept\ntitle: Delivery\n---\nIndependent meaning.",
            ),
            (
                "other-asset.md",
                "---\ntype: Reference\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000002'}\n---\nShared owner and independent scope.",
            ),
        ]);
        if query_reader {
            entries.insert("shared.md", "---\ntype: Concept\ntitle: Shared label\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'}\n---\nIndependent definition with the same native source.");
        }
        return entries;
    }
    let mut entries = BTreeMap::from([
        (
            "term.md",
            "---\ntype: Concept\ntitle: Delivery\n---\nA publisher definition. [Fork](fork.md) [Derived](derived.md)",
        ),
        (
            "fork.md",
            "---\ntype: Concept\ntitle: Fork\n---\nAlternative history.",
        ),
        (
            "derived.md",
            "---\ntype: Finding\ntitle: Derived claim\nsources: [{id: proof, resource: /evidence/proof.txt}, {id: term, resource: /term.md}]\n---\nA derived claim with a pinned source.",
        ),
        (
            "transitive.md",
            "---\ntype: Finding\ntitle: Transitive claim\nsources: {resource: /derived.md}\n---\nDepends on the derived result.",
        ),
        (
            "asset-description.md",
            "---\ntype: Reference\ntitle: Described asset\nresource: /term.md\n---\nDescribes an asset without deriving a fact.",
        ),
        (
            "draft.md",
            "---\ntype: Custom Type\nstatus: draft\nx-review: {nested: {unknown: [1, 2], scalar: [true, \"01\", 2.5, null]}}\ngenerated: {by: tool/1, at: '2020-01-01', x-original: retain}\nverified: {by: 'human:fixture', at: '2020-01-02', x-review: {comment: retain}}\nsources: [{id: term, resource: /term.md, x-origin: {keep: true}}, {id: fork, resource: /fork.md}]\n---\nAn explicit draft proposal.",
        ),
        (
            "retired.md",
            "---\ntype: Term\nstatus: deprecated\nsuperseded_by: /term.md\n---\nRetired wording.",
        ),
        (
            "cycle-a.md",
            "---\ntype: Finding\nsources: {resource: /cycle-b.md}\n---\nCycle.",
        ),
        (
            "cycle-b.md",
            "---\ntype: Finding\nsources: {resource: /cycle-a.md}\n---\nCycle.",
        ),
        (
            "missing.md",
            "---\ntype: Finding\ntitle: Missing material\nsources: {resource: /missing-source.md}\n---\nUnavailable evidence.",
        ),
        (
            "index.md",
            "---\ntype: Invented listing\ntitle: Fake index entry\n---\nNot a concept.",
        ),
        (
            "log.md",
            "---\ntype: Invented listing\ntitle: Fake log entry\n---\nNot a concept.",
        ),
        (
            "artifact.md",
            "---\ntype: Finding\ntitle: Artifact-backed claim\nsources: {id: file, resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'}\n---\nAn authored interpretation.",
        ),
        (
            "artifact-child.md",
            "---\ntype: Finding\nsources: {resource: /artifact.md}\n---\nTransitive artifact citation.",
        ),
        (
            "independent-artifact.md",
            "---\ntype: Reference\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000002'}\n---\nIndependent material.",
        ),
    ]);
    if simulation {
        entries.extend([
            ("measured.md", "---\ntype: Finding\ntitle: Measured finding\nsources: [{id: event, resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1'}, {id: history, resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/evidence'}, {id: report, resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'}]\n---\nAuthored interpretation of the selected history."),
            ("measurement-only.md", "---\ntype: Finding\ntitle: Observation finding\nsources: {resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1'}\n---\nDepends only on the native observation."),
            ("run-only.md", "---\ntype: Finding\ntitle: Execution finding\nsources: {resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/evidence'}\n---\nDepends only on the selected execution."),
            ("measured-child.md", "---\ntype: Finding\nsources: {resource: /measured.md}\n---\nTransitive native source."),
            ("feedback-event.md", "---\ntype: Feedback\nresource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1'\n---\nFeedback about an observation."),
            ("feedback-both.md", "---\ntype: Feedback\nresource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1'\nsources: {resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1'}\n---\nBoth explicit evidence roles."),
            ("feedback-run.md", "---\ntype: Feedback\nresource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/evidence'\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'}\n---\nFeedback about execution evidence with the report as source."),
            ("feedback-artifact.md", "---\ntype: Feedback\nresource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'\n---\nFeedback about an Artifact."),
            ("other-event.md", "---\ntype: Finding\nsources: {resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:2'}\n---\nA refused observation."),
            ("malformed-sim.md", "---\ntype: Finding\nsources: {resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/evidence/description'}\n---\nA description is not native evidence."),
        ]);
        let independent = entries.remove("independent-artifact.md").unwrap();
        entries.insert("z-independent-artifact.md", independent);
    }
    if source_receipts {
        entries.extend([
            ("a-dependent-support.md", "---\ntype: Finding\nsources: [{resource: /multiple-support.txt}, {resource: /native-only-support.txt}, {resource: 'sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1'}]\n---\nRequires a native observation."),
            ("b-local-support.md", "---\ntype: Reference\nresource: /multiple-support.txt\n---\nIndependent supporting witness."),
            ("described-support.md", "---\ntype: Reference\nresource: /described-only.txt\n---\nAn explicitly described file."),
            ("plain-support.md", "---\ntype: Reference\nsources: {resource: /ordinary-markdown.md}\n---\nUses ordinary Markdown as evidence."),
            ("support-cycle.md", "---\ntype: Finding\nsources: [{resource: /cycle-only.txt}, {resource: /cycle-a.md}]\n---\nA cyclic claim is not evidence."),
            ("navigation.md", "---\ntype: Concept\n---\n[An ordinary link](/navigation-only.txt)."),
            ("replacement.md", "---\ntype: Concept\nstatus: deprecated\nsuperseded_by: /replacement-only.txt\n---\nA replacement hint."),
            ("malformed-witness.md", "---\ntype: Finding\nsources: {resource: /malformed-only.txt}\ninvalid: [\n---\nInvalid YAML."),
            ("invalid-reference.md", "---\ntype: Reference\nsources: {resource: /malformed-witness.md}\n---\nReferences an invalid concept."),
            ("ambiguous-support.md", "---\ntype: Reference\nsources: {resource: /ambiguous-%61.txt}\n---\nAmbiguous percent spelling."),
            ("encoded-support.md", "---\ntype: Reference\nsources: {resource: /encoded-%61.txt}\n---\nUnique percent spelling."),
            ("ambiguous-a.txt", "Decoded path."),
            ("ambiguous-%61.txt", "Literal percent path."),
            ("encoded-a.txt", "Uniquely decoded path."),
            ("multiple-support.txt", "Independent and native-dependent witnesses."),
            ("native-only-support.txt", "Evidence requiring the native witness."),
            ("described-only.txt", "Described supporting file."),
            ("ordinary-markdown.md", "Ordinary Markdown without concept frontmatter."),
            ("cycle-only.txt", "A cyclic dependent file."),
            ("navigation-only.txt", "Ordinary link target."),
            ("replacement-only.txt", "Replacement hint target."),
            ("malformed-only.txt", "Malformed witness target."),
            ("orphan.txt", "No admitted witness."),
        ]);
    }
    if query_reader {
        entries.extend([
            ("shared-a.md", "---\ntype: Concept\ntitle: Shared label\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'}\n---\nA matching claim."),
            ("shared-b.md", "---\ntype: Concept\ntitle: Shared label\nsources: {resource: /shared-a.md}\n---\nAnother match with a transitive dependency."),
            ("shared-hidden.md", "---\ntype: Concept\ntitle: Shared label\nsources: {resource: /unavailable.txt}\n---\nAn unavailable matching claim."),
            ("shared-draft.md", "---\ntype: Concept\ntitle: Shared label\nstatus: draft\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000002'}\n---\nExact historical review only."),
            ("query-subject.md", "---\ntype: Concept\nsources: {resource: /evidence/proof.txt}\n---\n[Optional observation finding](measurement-only.md) and [local definition](fork.md)."),
            ("query-incoming.md", "---\ntype: Finding\nsources: [{resource: /query-subject.md}, {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000001'}]\n---\nA separately admitted incoming claim."),
            ("query-replacement.md", "---\ntype: Concept\nstatus: deprecated\nsuperseded_by: /measurement-only.md\n---\nAn optional replacement."),
        ]);
    }
    if selector[1..] == next_revision() {
        entries.insert(
            "new.md",
            "---\ntype: Hypothesis\nstatus: draft\n---\nNew proposal.",
        );
        entries.insert(
            "term.md",
            "---\ntype: Concept\ntitle: Delivery\n---\nRevised wording.",
        );
        entries.insert("revision-cycle.md","---\ntype: Finding\nsources: {resource: 'ontology://concepts/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd/a25vd2xlZGdl/revision-cycle.md'}\n---\nCyclic prior claim.");
        entries.insert("feedback.md","---\ntype: Feedback\nresource: 'ontology://concepts/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd/a25vd2xlZGdl/artifact.md'\n---\nFeedback on a prior interpretation.");
    } else {
        entries.insert("revision-cycle.md","---\ntype: Finding\nsources: {resource: 'ontology://concepts/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee/a25vd2xlZGdl/revision-cycle.md'}\n---\nCyclic revised claim.");
        entries.insert(
            "unrelated.md",
            "---\ntype: Concept\n---\nUnrelated earlier revision.",
        );
    }
    entries
}
fn directory(
    repository: &str,
    selector: &str,
    path: &str,
    mut entries: Vec<Value>,
    state: &NativeState,
) -> Response {
    entries.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let echoed = if state.wrong_listing {
        "wrong"
    } else {
        repository
    };
    let mut response =
        Json(json!({"repository":echoed,"branch":selector,"path":path,"entries":entries}))
            .into_response();
    response
        .headers_mut()
        .insert("lore-revision", selector[1..].parse().unwrap());
    response
}
fn bytes(
    repository: &str,
    selector: &str,
    path: &str,
    body: &'static str,
    location: String,
    state: &NativeState,
) -> Response {
    let mut response = (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/octet-stream")],
        body,
    )
        .into_response();
    let revision = if state.wrong_revision && repository == P {
        next_revision()
    } else {
        selector[1..].to_owned()
    };
    response
        .headers_mut()
        .insert("lore-revision", revision.parse().unwrap());
    response
        .headers_mut()
        .insert(header::CONTENT_LOCATION, location.parse().unwrap());
    assert!(!path.is_empty());
    response
}
async fn file(
    State(state): State<Shared>,
    Path((repository, selector, path)): Path<(String, String, String)>,
) -> Response {
    let mut state = state.lock().unwrap();
    let path = path.trim_end_matches('/');
    if !selector.starts_with('@') || selector.len() != 65 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    state
        .reads
        .push((repository.clone(), selector.clone(), path.to_owned()));
    if repository == C
        && path == "retained-world/platform.jsonld"
        && selector[1..] == contributor_revision()
    {
        if !state.contributor_granted {
            return StatusCode::NOT_FOUND.into_response();
        }
        let body = if state.wrong_contributor_bytes {
            "changed synthetic world source"
        } else {
            world::platform_body()
        };
        let response = bytes(
            &repository,
            &selector,
            path,
            body,
            format!("/lore/repositories/{repository}/files/{selector}/{path}"),
            &state,
        );
        if state.withdraw_world_contributor_after_read {
            state.contributor_granted = false;
        }
        return response;
    }
    if repository == P && path.starts_with("retained-world/") {
        if !state.root_granted {
            return StatusCode::NOT_FOUND.into_response();
        }
        let Some(body) = world::body(&selector[1..], path) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let location = if path == "retained-world/scoped-platform.jsonld" {
            format!(
                "/lore/repositories/{C}/files/@{}/retained-world/platform.jsonld",
                contributor_revision()
            )
        } else {
            format!("/lore/repositories/{repository}/files/{selector}/{path}")
        };
        return bytes(&repository, &selector, path, body, location, &state);
    }
    if repository == C {
        if !state.contributor_granted
            || selector[1..] != contributor_revision()
            || path != "source/proof.txt"
        {
            return StatusCode::NOT_FOUND.into_response();
        }
        let body = if state.wrong_contributor_bytes {
            "different bytes"
        } else {
            "synthetic proof bytes"
        };
        return bytes(
            &repository,
            &selector,
            path,
            body,
            format!(
                "/lore/repositories/{C}/files/@{}/source/proof.txt",
                contributor_revision()
            ),
            &state,
        );
    }
    if !matches!(repository.as_str(), P | Q) || repository == P && !state.root_granted {
        return StatusCode::NOT_FOUND.into_response();
    }
    if selector[1..] != revision() && selector[1..] != next_revision() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if path == ROOT {
        let mut entries = corpus(
            &repository,
            &selector,
            state.simulation,
            state.source_receipts,
            state.query_reader,
        )
        .iter()
        .map(|(name, bytes)| json!({"name":name,"type":"file","size":bytes.len()}))
        .collect::<Vec<_>>();
        if repository == P {
            entries.push(json!({"name":"evidence","type":"link","size":0}));
        }
        return directory(&repository, &selector, path, entries, &state);
    }
    if repository == P && state.denied_source_path == Some(path) {
        return StatusCode::NOT_FOUND.into_response();
    }
    if repository == P && path == "knowledge/evidence" {
        if !state.contributor_granted {
            return StatusCode::NOT_FOUND.into_response();
        }
        return directory(
            &repository,
            &selector,
            path,
            vec![json!({"name":"proof.txt","type":"file","size":21})],
            &state,
        );
    }
    if repository == P && path == "knowledge/evidence/proof.txt" {
        if !state.contributor_granted {
            return StatusCode::NOT_FOUND.into_response();
        }
        return bytes(
            &repository,
            &selector,
            path,
            "synthetic proof bytes",
            format!(
                "/lore/repositories/{C}/files/@{}/source/proof.txt",
                contributor_revision()
            ),
            &state,
        );
    }
    let Some(name) = path.strip_prefix("knowledge/") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let content = corpus(
        &repository,
        &selector,
        state.simulation,
        state.source_receipts,
        state.query_reader,
    );
    let Some(body) = content.get(name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if state.move_after_read && repository == P {
        state.moved = true;
    }
    bytes(
        &repository,
        &selector,
        path,
        body,
        format!("/lore/repositories/{repository}/files/{selector}/{path}"),
        &state,
    )
}

async fn read(mesh: &testing::RunningMesh, uri: &str) -> Value {
    mesh.request("ontology", "resources/read", json!({"uri":uri}))
        .await
}

#[tokio::test]
async fn linked_runners_disagree_only_at_the_shared_domain_address() {
    veoveo_hub_sdk::tls::install().unwrap();
    let mut mesh = TestMesh::bind().await;
    let catalog = Arc::new(Mutex::new(Vec::new()));
    let current = catalog.clone();
    mesh.resource_catalog(move |_| current.lock().unwrap().clone());
    let calls = mesh.register(AUTHORIZATION.clone());
    let domain = OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
    mesh.serve(
        testing::for_domain::<OntologyMcp>()
            .calls(calls)
            .handler(move || Hosted::new(domain.clone()))
            .build(),
    );
    let mesh = mesh
        .granting([OntologyPermission::ConceptsRead.name()])
        .start();
    let linked = |id: &str, link: &str, moved: bool| {
        let mut resource = row(id, ROOT, moved);
        resource.uri = format!("fleet://{link}/okf/{ROOT}");
        resource
            .meta
            .as_mut()
            .unwrap()
            .0
            .get_mut("ai.veoveo/source")
            .unwrap()["server"] = json!("fleet");
        resource
    };
    let first = linked(P, "north", false);
    let mut second = linked(P, "south", true);
    let source = second
        .meta
        .as_mut()
        .unwrap()
        .0
        .get_mut("ai.veoveo/source")
        .unwrap();
    source["deployment"] = json!("019a5b30-0000-7000-8000-000000000003");
    source["branch"] = json!("experiment");
    let mut future = first.clone();
    future
        .meta
        .as_mut()
        .unwrap()
        .0
        .get_mut("ai.veoveo/ontology")
        .unwrap()["revision"] = json!(2);
    let disputed = format!("ontology://domains/{P}/a25vd2xlZGdl");
    let strict = "ontology://domains?limit=50";
    for (mut entries, incomplete) in [
        (vec![first.clone(), second.clone()], true),
        (vec![second.clone(), first.clone()], true),
        (vec![first.clone(), second.clone(), first], true),
        (vec![future], true),
        (vec![second], false),
    ] {
        entries.extend([row(P, "other/root", false), linked(Q, "east", false)]);
        *catalog.lock().unwrap() = entries;
        let reply = mesh
            .call(
                "ontology",
                "discover_domains",
                json!({"filters":{}, "limit":50}),
            )
            .await;
        let result = &reply["result"]["structuredContent"];
        assert_eq!(result["incomplete"], incomplete, "{reply}");
        let items = result["page"]["items"].as_array().unwrap();
        assert_eq!(items.len(), if incomplete { 2 } else { 3 });
        assert!(
            items
                .iter()
                .any(|item| item["label"] == "fleet / east · knowledge")
        );
        assert!(
            items
                .iter()
                .any(|item| item["label"] == "fleet · other/root")
        );
        if !incomplete {
            assert!(
                items.iter().any(|item| item["owner"] == disputed
                    && item["label"] == "fleet / south · knowledge")
            );
        }
        assert!(
            items
                .iter()
                .any(|item| item["owner"] == format!("ontology://domains/{Q}/a25vd2xlZGdl"))
        );
        assert!(
            items
                .iter()
                .any(|item| item["owner"] == format!("ontology://domains/{P}/b3RoZXIvcm9vdA"))
        );
        assert_eq!(
            items.iter().any(|item| item["owner"] == disputed),
            !incomplete
        );
        let page = read(&mesh, strict).await;
        if incomplete {
            assert!(
                page["error"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("discover_domains")
            );
        } else {
            assert_eq!(contents(&page, strict)["items"], result["page"]["items"]);
        }
    }
}

#[tokio::test]
async fn current_resolution_checks_the_whole_selected_scope_and_only_its_conflicts() {
    veoveo_hub_sdk::tls::install().unwrap();
    let mut mesh = TestMesh::bind().await;
    let native: Shared = Arc::default();
    let catalog = Arc::new(Mutex::new(vec![row(Q, ROOT, false)]));
    let current = catalog.clone();
    let during_read = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let change = during_read.clone();
    let observed = native.clone();
    mesh.resource_catalog(move |_| {
        let mut entries = current.lock().unwrap().clone();
        if change.load(std::sync::atomic::Ordering::Relaxed)
            && !observed.lock().unwrap().reads.is_empty()
        {
            entries.push(row(Q, ROOT, true));
        }
        entries
    });
    mesh.hub_route(
        Router::new()
            .route(
                "/lore/repositories/{repository}/files/{selector}/{*path}",
                get(file),
            )
            .with_state(native.clone()),
    );
    let calls = mesh.register(AUTHORIZATION.clone());
    let domain = OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
    mesh.serve(
        testing::for_domain::<OntologyMcp>()
            .calls(calls)
            .handler(move || Hosted::new(domain.clone()))
            .build(),
    );
    let mesh = mesh
        .granting([OntologyPermission::ConceptsRead.name()])
        .start();
    let address = "ontology://domains?limit=50";
    let item = &contents(&read(&mesh, address).await, address)["items"][0];
    let global = json!({"selector":{"kind":"label","label":"Delivery"}});
    let mut domain = global.clone();
    domain["domain"] = item["domain"].clone();
    let mut scoped = domain.clone();
    scoped["scope"] = item["scope"].clone();
    let expected = resolved(&mesh, scoped.clone()).await;
    assert_eq!(expected["status"], "exact");
    let term = json!({"selector":{"kind":"term","term":expected["concept"]["term"]}});
    for (repo, root) in [(P, ROOT), (Q, "other/root")] {
        *catalog.lock().unwrap() = vec![
            row(repo, root, false),
            row(Q, ROOT, false),
            row(repo, root, true),
        ];
        assert_eq!(resolved(&mesh, scoped.clone()).await, expected);
        assert_eq!(resolved(&mesh, term.clone()).await, expected);
        assert!(denied(
            &mesh
                .call("ontology", "resolve_concept", global.clone())
                .await
        ));
        let reply = mesh
            .call("ontology", "resolve_concept", domain.clone())
            .await;
        assert_eq!(denied(&reply), repo == Q, "{reply}");
    }
    let mut malformed = row(P, ROOT, false);
    malformed
        .meta
        .as_mut()
        .unwrap()
        .0
        .remove("ai.veoveo/source");
    for other in [row(Q, ROOT, true), malformed] {
        *catalog.lock().unwrap() = vec![row(Q, ROOT, false), other];
        assert!(denied(
            &mesh
                .call("ontology", "resolve_concept", scoped.clone())
                .await
        ));
    }
    *catalog.lock().unwrap() = vec![row(Q, ROOT, false)];
    native.lock().unwrap().reads.clear();
    during_read.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(denied(
        &mesh
            .call("ontology", "resolve_concept", scoped.clone())
            .await
    ));
    assert!(!native.lock().unwrap().reads.is_empty());
    during_read.store(false, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(resolved(&mesh, scoped).await, expected);
}

#[tokio::test]
async fn readable_unpublished_revision_never_enters_the_directory() {
    veoveo_hub_sdk::tls::install().unwrap();
    let native: Shared = Arc::default();
    let mut mesh = TestMesh::bind().await;
    mesh.resource_catalog(|_| vec![]);
    mesh.hub_route(
        Router::new()
            .route(
                "/lore/repositories/{repository}/files/{selector}/{*path}",
                get(file),
            )
            .with_state(native.clone()),
    );
    let calls = mesh.register(AUTHORIZATION.clone());
    let domain = OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
    mesh.serve(
        testing::for_domain::<OntologyMcp>()
            .calls(calls)
            .handler(move || Hosted::new(domain.clone()))
            .build(),
    );
    let mesh = mesh
        .granting([OntologyPermission::ConceptsRead.name()])
        .start();
    let list = mesh.request("ontology", "tools/list", json!({})).await;
    assert!(!list.to_string().contains("browse_review"));
    let result = mesh
        .call(
            "ontology",
            "discover_domains",
            json!({"filters":{}, "limit":50}),
        )
        .await;
    assert_eq!(
        result["result"]["structuredContent"]["page"]["items"],
        json!([]),
        "{result}"
    );
    assert_eq!(result["result"]["structuredContent"]["incomplete"], false);
    assert!(native.lock().unwrap().reads.is_empty());
    let exact = mesh.call("ontology", "review_bundle", selection()).await;
    assert_eq!(
        exact["result"]["structuredContent"]["selection"],
        selection(),
        "{exact}"
    );
    let uri = "ontology://domains?limit=50";
    assert_eq!(contents(&read(&mesh, uri).await, uri)["items"], json!([]));
}
fn contents(answer: &Value, uri: &str) -> Value {
    let result = &answer["result"];
    assert_eq!(result["contents"][0]["uri"], uri, "{answer}");
    assert_eq!(result["ttlMs"], 0);
    assert_eq!(result["cacheScope"], "private");
    serde_json::from_str(result["contents"][0]["text"].as_str().unwrap()).unwrap()
}
fn check_shape(marker: &Value, graph: &Value, subject: &str) {
    let marker: veoveo_hub_sdk::ontology::OntologyMarker =
        serde_json::from_value(marker.clone()).unwrap();
    let graph: veoveo_hub_sdk::ontology::OntologyDescription =
        serde_json::from_value(graph.clone()).unwrap();
    let subject = veoveo_types::ResourceUri::new(subject).unwrap();
    marker.check_description(&graph, &subject).unwrap();
}
fn item<'a>(view: &'a Value, path: &str) -> &'a Value {
    view["concepts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|concept| concept["path"] == path)
        .unwrap_or_else(|| panic!("missing {path}: {view}"))
}
fn has(view: &Value, path: &str) -> bool {
    view["concepts"]
        .as_array()
        .unwrap()
        .iter()
        .any(|concept| concept["path"] == path)
}

#[tokio::test]
async fn typed_discovery_review_relations_search_and_revocation_use_native_exact_sources() {
    tokio::time::timeout(Duration::from_secs(120),async{
        veoveo_hub_sdk::tls::install().unwrap();
        let native:Shared=Arc::default();
        let mut mesh=TestMesh::bind().await;
        let texts=embedding::serve(&mut mesh);
        let artifact=artifact::serve(&mut mesh);
        domains(&mut mesh,&native);
        mesh.hub_route(Router::new()
            .route("/lore/repositories/{repository}/branches",get(branches))
            .route("/lore/repositories/{repository}/files/{selector}/{*path}",get(file))
            .with_state(native.clone()));
        let calls=mesh.register(AUTHORIZATION.clone());
        let domain=OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
        mesh.serve(testing::for_domain::<OntologyMcp>().calls(calls).handler(move||Hosted::new(domain.clone())).build());
        let mesh=mesh.granting([OntologyPermission::ConceptsRead.name(),PermissionName::parse("embedding.embeddings.create").unwrap(),veoveo_mcp_artifact::contract::ArtifactPermission::ArtifactsRead.name()]).start();

        let listed=mesh.request("ontology","tools/list",json!({})).await;
        let resolver=listed["result"]["tools"].as_array().unwrap().iter().find(|tool|tool["name"]=="resolve_concept").unwrap();
        assert_eq!(resolver["_meta"]["ui"]["resourceUri"],"ui://ontology/review");
        assert_eq!(resolver["_meta"]["ai.veoveo/ontology"]["domainTool"],"list_domains");
        let prepare=listed["result"]["tools"].as_array().unwrap().iter().find(|tool|tool["name"]=="prepare_concept").unwrap();
        assert!(prepare["_meta"].get("ui").is_none(),"native preparation remains an agent tool");
        let templates=mesh.request("ontology","resources/templates/list",json!({})).await;
        let record_template=templates["result"]["resourceTemplates"].as_array().unwrap().iter()
            .find(|entry|entry["uriTemplate"]=="ontology://concepts/{repository}/{revision}/{root_key}/{+path}").unwrap();
        assert_eq!(record_template["_meta"]["ai.veoveo/knowledge"]["collection"],"ontology.concepts");
        let marker=&record_template["_meta"]["ai.veoveo/ontology"];

        let app=read(&mesh,"ui://ontology/review").await;
        assert_eq!(app["result"]["contents"][0]["uri"],"ui://ontology/review");
        assert_eq!(app["result"]["contents"][0]["mimeType"],"text/html;profile=mcp-app");
        let html=app["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(html.contains("veoveoApp.connect(\"Ontology\")"));
        let domains_uri="ontology://domains?limit=50";
        let domain_page=contents(&read(&mesh,domains_uri).await,domains_uri);
        assert_eq!(domain_page["items"].as_array().unwrap().len(),2);
        assert!(texts.lock().unwrap().is_empty());
        assert!(native.lock().unwrap().reads.is_empty(),"discovery reads no files");
        native.lock().unwrap().extra_domain=true;
        let multiple=contents(&read(&mesh,domains_uri).await,domains_uri);
        let owners=multiple["items"].as_array().unwrap().iter()
            .filter(|item|item["owner"].as_str().unwrap().contains(P)).collect::<Vec<_>>();
        assert_eq!(owners.len(),2);
        assert_ne!(owners[0]["scope"],owners[1]["scope"]);
        assert_ne!(owners[0]["owner"],owners[1]["owner"]);
        assert_eq!(owners[0]["domain"],owners[1]["domain"]);
        assert!(native.lock().unwrap().reads.is_empty());
        native.lock().unwrap().extra_domain=false;
        let current_uri=format!("ontology://domains/{P}/a25vd2xlZGdl");
        let current=contents(&read(&mesh,&current_uri).await,&current_uri);
        assert_eq!(current["activeBranch"],"published");
        let current=&current["bundle"];
        assert_eq!(current["selection"]["revision"],revision());
        for excluded in ["draft.md","retired.md","cycle-a.md","cycle-b.md","missing.md","index.md","log.md","revision-cycle.md"]{
            assert!(!has(current,excluded),"{excluded}");
        }
        assert!(has(current,"derived.md"));assert!(has(current,"transitive.md"));
        assert_eq!(artifact.lock().unwrap().reads.iter().filter(|id|id.as_str()==artifact::FIRST).count(),1,"one native read for both direct and transitive claim");
        let term=item(current,"term.md");
        let uri=term["concept"]["resource"].as_str().unwrap();
        let exact=contents(&read(&mesh,uri).await,uri);
        assert_eq!(exact["source"]["contributor"]["repository"],P);
        assert_eq!(exact["source"]["contributor"]["revision"],revision());
        let derived_uri=item(current,"derived.md")["concept"]["resource"].as_str().unwrap();
        let derived=contents(&read(&mesh,derived_uri).await,derived_uri);
        assert_eq!(derived["sources"][0]["receipt"]["logical"]["repository"],P);
        assert_eq!(derived["sources"][0]["receipt"]["contributor"]["repository"],C);
        assert_eq!(derived["sources"][0]["receipt"]["contributor"]["revision"],contributor_revision());
        assert_eq!(derived["sources"][0]["receipt"]["contributor"]["path"],"source/proof.txt");
        assert_eq!(derived["sources"][0]["receipt"]["bytes"],"synthetic proof bytes".len());
        let proof=derived["sources"][0]["resource"].as_str().unwrap();
        assert_eq!(contents(&read(&mesh,proof).await,proof),derived["sources"][0]["receipt"]);

        let description_uri=derived_uri.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let response=read(&mesh,&description_uri).await;
        assert_eq!(response["result"]["_meta"]["ai.veoveo/ontology"],json!({"revision":1}));
        assert_eq!(response["result"]["contents"][0]["mimeType"],"application/ld+json");
        let description=contents(&response,&description_uri);
        assert_eq!(description["@id"],derived_uri);
        check_shape(marker,&description,derived_uri);
        assert_eq!(description["http://www.w3.org/ns/prov#wasDerivedFrom"].as_array().unwrap().len(),2);
        let described=item(current,"asset-description.md")["concept"]["resource"].as_str().unwrap();
        let described_graph=described.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let described_graph=contents(&read(&mesh,&described_graph).await,&described_graph);
        assert!(described_graph.get("http://www.w3.org/ns/prov#wasDerivedFrom").is_none(),"the top-level resource names the subject's asset, it does not derive a claim");
        assert_eq!(described_graph["http://purl.org/dc/terms/references"][0]["@id"],uri);
        check_shape(marker,&described_graph,described);
        let edges=mesh.call("ontology","relationships",json!({"filters":{"subject":derived_uri,"direction":"outgoing"},"limit":100})).await;
        assert_eq!(edges["result"]["structuredContent"]["items"].as_array().unwrap().len(),2,"{edges}");
        let app_edges=mesh.call("ontology","relationships",json!({"filters":{"subject":derived_uri,"direction":"both"},"limit":1})).await;
        let page=&app_edges["result"]["structuredContent"];
        assert_eq!(page["items"].as_array().unwrap().len(),1);
        // The cursor is bound to its explicit selection, including the page size.
        // Read the next page with the same arguments used to obtain the cursor.
        let next=mesh.call("ontology","relationships",json!({"filters":{"subject":derived_uri,"direction":"both"},"limit":1,"cursor":page["nextCursor"]})).await;
        assert_eq!(next["result"]["structuredContent"]["items"].as_array().unwrap().len(),1);
        assert_ne!(page["items"],next["result"]["structuredContent"]["items"]);
        let incoming=mesh.call("ontology","relationships",json!({"filters":{"subject":derived_uri,"direction":"incoming"},"limit":100})).await;
        assert_eq!(incoming["result"]["structuredContent"]["items"].as_array().unwrap().len(),2,"{incoming}");
        let label=mesh.call("ontology","resolve_concept",json!({"selector":{"kind":"label","label":"Delivery"}})).await;
        assert_eq!(label["result"]["structuredContent"]["status"],"ambiguous","{label}");
        let exact_term=mesh.call("ontology","resolve_concept",json!({"selector":{"kind":"term","term":term["concept"]["term"]}})).await;
        assert_eq!(exact_term["result"]["structuredContent"]["concept"]["resource"],uri,"{exact_term}");
        assert!(texts.lock().unwrap().is_empty(),"ordinary review requests embed nothing");

        let selection=json!({"repository":P,"revision":revision(),"root":ROOT});
        let review=mesh.call("ontology","review_bundle",selection.clone()).await;
        let review=&review["result"]["structuredContent"];
        assert!(has(review,"draft.md"));assert!(has(review,"retired.md"));
        let retired_uri=item(review,"retired.md")["concept"]["resource"].as_str().unwrap();
        let retired_desc=retired_uri.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let retired_graph=contents(&read(&mesh,&retired_desc).await,&retired_desc);
        check_shape(marker,&retired_graph,retired_uri);
        assert_eq!(retired_graph["http://purl.org/dc/terms/isReplacedBy"][0]["@id"],uri);
        assert!(retired_graph["http://purl.org/dc/terms/isReplacedBy"][0]["@type"].as_array().unwrap().iter().any(|value|value=="http://www.w3.org/2004/02/skos/core#Concept"));
        let draft_uri=item(review,"draft.md")["concept"]["resource"].as_str().unwrap();
        let draft=contents(&read(&mesh,draft_uri).await,draft_uri);
        assert!(draft["frontmatter"].as_str().unwrap().contains("unknown: [1, 2]"));
        let current_draft=mesh.call("ontology","resolve_concept",json!({"selector":{"kind":"label","label":"draft"},"domain":review["domain"],"scope":review["scope"]})).await;
        assert_eq!(current_draft["result"]["structuredContent"]["status"],"missing");
        let disjoint=mesh.call("ontology","search_domain",json!({"selection":selection,"query":{"parts":[{"type":"text","text":"draft"}],"types":["https://schema.org/Person"]}})).await;
        assert_eq!(disjoint["result"]["structuredContent"]["hits"],json!([]));assert!(texts.lock().unwrap().is_empty());
        let found=mesh.call("ontology","search_domain",json!({"selection":selection,"query":{"parts":[{"type":"text","text":"draft proposal"}],"limit":1}})).await;
        assert_eq!(found["result"]["structuredContent"]["hits"][0]["uri"],draft_uri,"{found}");

        let current_hits=mesh.call("ontology","search_domain",json!({"selection":selection,"current":true,"query":{"parts":[{"type":"text","text":"draft proposal"}],"limit":20}})).await;
        assert!(current_hits["result"]["structuredContent"]["hits"].as_array().unwrap().iter().all(|hit|hit["uri"]!=draft_uri));
        // Both exact readable revisions are compared without publication, including
        // a new path whose free base directory was established.
        let comparison=mesh.call("ontology","compare_concept",json!({"base":selection,"proposedRevision":next_revision(),"path":"term.md"})).await;
        let compared=&comparison["result"]["structuredContent"];
        assert_eq!(compared["before"]["body"],exact["body"],"{comparison}");
        assert_eq!(compared["after"]["body"],"Revised wording.");
        assert_eq!(compared["activePublication"]["revision"],revision());
        let new=mesh.call("ontology","compare_concept",json!({"base":selection,"proposedRevision":next_revision(),"path":"new.md"})).await;
        assert!(new["result"]["structuredContent"]["before"].is_null());assert_eq!(new["result"]["structuredContent"]["after"]["body"],"New proposal.");

        let proposal=json!({"base":selection,"branch":{"kind":"publisher_current"},"path":"draft.md","change":"amend","kind":"Custom Type","title":"Edited draft","description":"Bounded proposal.","body":"New hypothesis. [^term] [^fork]\n\n[^term]: Source.\n[^fork]: Other source.","sources":[{"id":"fork","resource":"/fork.md"},{"id":"term","resource":"/term.md"}],"target":null});
        let preview=mesh.call("ontology","prepare_concept",proposal.clone()).await;
        let prepared=&preview["result"]["structuredContent"];
        let file=prepared["file"].as_str().unwrap_or_else(||panic!("{preview}"));
        let yaml=file.strip_prefix("---\n").unwrap().split_once("---\n").unwrap().0;
        let mapping:yaml_serde::Value=yaml_serde::from_str(yaml).unwrap();
        assert_eq!(mapping["x-review"]["nested"]["unknown"][1].as_u64(),Some(2));
        assert_eq!(mapping["x-review"]["nested"]["scalar"][0].as_bool(),Some(true));
        assert_eq!(mapping["x-review"]["nested"]["scalar"][1].as_str(),Some("01"));
        assert_eq!(mapping["x-review"]["nested"]["scalar"][2].as_f64(),Some(2.5));
        assert!(mapping["x-review"]["nested"]["scalar"][3].is_null());
        assert_eq!(mapping["sources"][0]["id"].as_str(),Some("fork"));
        assert_eq!(mapping["sources"][1]["x-origin"]["keep"].as_bool(),Some(true));
        assert_eq!(mapping["generated"]["x-original"].as_str(),Some("retain"));
        assert_eq!(mapping["verified"]["x-review"]["comment"].as_str(),Some("retain"));
        assert_eq!(mapping["verified"]["by"].as_str(),Some("human:fixture"));
        assert_eq!(prepared["trust"],"unverified");assert_eq!(mapping["status"].as_str(),Some("draft"));
        assert_eq!(contents(&read(&mesh,draft_uri).await,draft_uri),draft,"preview writes nothing");
        let mut optional_id=proposal.clone();optional_id["sources"]=json!([{"resource":"/term.md"},{"resource":"/fork.md"},{"resource":"https://example.invalid/independent"}]);
        let first_preview=mesh.call("ontology","prepare_concept",optional_id.clone()).await;
        let second_preview=mesh.call("ontology","prepare_concept",optional_id).await;
        let first=&first_preview["result"]["structuredContent"]["sources"];let second=&second_preview["result"]["structuredContent"]["sources"];
        assert_eq!(first[0]["id"],"term");assert_eq!(first[1]["id"],"fork");assert!(first[2]["id"].as_str().is_some_and(|id|id.starts_with("source-")));assert_eq!(first,second);
        let feedback=json!({"base":selection,"branch":{"kind":"working_branch","branch":"published"},"path":"feedback-new.md","change":"create","kind":"Feedback","title":"Review prior claim","body":"Check the retained product.","sources":[],"target":{"selection":selection,"path":"artifact.md"}});
        let prepared=mesh.call("ontology","prepare_concept",feedback.clone()).await;
        assert!(prepared["result"]["structuredContent"]["describedResource"]["receipt"].is_object(),"{prepared}");
        let mut correction=feedback.clone();correction["kind"]=json!("Correction");
        let prepared=mesh.call("ontology","prepare_concept",correction).await;
        assert!(prepared["result"]["structuredContent"]["sources"][0]["receipt"].is_object(),"{prepared}");
        let mut conflict=proposal.clone();conflict["sources"][0]["resource"]=json!("/term.md");
        let conflict=mesh.call("ontology","prepare_concept",conflict).await;assert!(conflict["error"].is_object()||conflict["result"]["isError"]==true,"{conflict}");
        native.lock().unwrap().pushed=true;
        let serving=contents(&read(&mesh,&current_uri).await,&current_uri);
        assert_eq!(serving["bundle"]["selection"]["revision"],revision(),"an unserved push cannot activate definitions");
        let stale=mesh.call("ontology","prepare_concept",proposal.clone()).await;
        assert!(stale["error"].is_object()||stale["result"]["isError"]==true,"{stale}");
        native.lock().unwrap().pushed=false;
        native.lock().unwrap().moved=true;
        let changed=mesh.call("ontology","prepare_concept",proposal).await;
        assert!(changed["error"].is_object()||changed["result"]["isError"]==true,"{changed}");
        native.lock().unwrap().moved=false;

        let artifact_uri=item(current,"artifact.md")["concept"]["resource"].as_str().unwrap();
        let found=contents(&read(&mesh,artifact_uri).await,artifact_uri);
        let artifact_proof=&found["sources"][0]["artifact"];
        assert_eq!(artifact_proof["bytes"],12);assert_eq!(artifact_proof["mediaType"],"text/plain");assert_eq!(artifact_proof["resource"],format!("artifact://artifacts/{}",artifact::FIRST));
        assert!(!found.to_string().contains("private synthetic title"));
        let description_uri=artifact_uri.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let description=contents(&read(&mesh,&description_uri).await,&description_uri);
        check_shape(marker,&description,artifact_uri);
        assert_eq!(description["http://www.w3.org/ns/prov#wasDerivedFrom"][0]["@id"],artifact_proof["resource"]);
        let feedback_uri=artifact_uri.replace(&revision(),&next_revision()).replace("artifact.md","feedback.md");
        native.lock().unwrap().reads.clear();
        let feedback_record=contents(&read(&mesh,&feedback_uri).await,&feedback_uri);
        assert_eq!(feedback_record["describedResource"]["resource"],artifact_uri);
        assert!(read(&mesh,&feedback_uri.replace("feedback.md","revision-cycle.md")).await["error"].is_object());
        assert!(!native.lock().unwrap().reads.iter().any(|(_,_,path)|path.ends_with("unrelated.md")),"historical dependencies do not open unrelated files");
        let feedback_desc=feedback_uri.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let description=contents(&read(&mesh,&feedback_desc).await,&feedback_desc);
        check_shape(marker,&description,&feedback_uri);
        assert_eq!(description["http://purl.org/dc/terms/references"][0]["@id"],artifact_uri);
        assert!(description.get("http://www.w3.org/ns/prov#wasDerivedFrom").is_none());
        artifact.lock().unwrap().denied=true;
        assert!(read(&mesh,artifact_uri).await["error"].is_object());assert!(read(&mesh,&feedback_uri).await["error"].is_object());
        assert!(read(&mesh,&description_uri).await["error"].is_object());
        let hidden=contents(&read(&mesh,&current_uri).await,&current_uri);
        assert_eq!(hidden["bundle"]["incomplete"],Value::Null,"object refusal does not flag a disclosure gap");
        assert!(!has(&hidden["bundle"],"artifact.md"));assert!(!has(&hidden["bundle"],"artifact-child.md"));assert!(has(&hidden["bundle"],"independent-artifact.md"));
        let denied_preview=mesh.call("ontology","prepare_concept",feedback).await;assert!(denied_preview["error"].is_object()||denied_preview["result"]["isError"]==true);
        artifact.lock().unwrap().denied=false;artifact.lock().unwrap().displaced=true;
        assert!(read(&mesh,artifact_uri).await["error"].is_object());
        artifact.lock().unwrap().displaced=false;
        assert_eq!(contents(&read(&mesh,artifact_uri).await,artifact_uri),found);

        let source_for_withheld=derived_uri.replacen("ontology://concepts/","ontology://sources/",1);
        assert_eq!(contents(&read(&mesh,&source_for_withheld).await,&source_for_withheld),derived["source"]);
        native.lock().unwrap().contributor_granted=false;
        assert!(read(&mesh,derived_uri).await["error"].is_object());
        assert!(read(&mesh,proof).await["error"].is_object());
        assert!(read(&mesh,&source_for_withheld).await["error"].is_object());
        for subject in [proof,source_for_withheld.as_str()]{
            let denied=mesh.call("ontology","relationships",json!({"filters":{"subject":subject,"direction":"both"},"limit":100})).await;
            assert!(denied["error"].is_object()||denied["result"]["isError"]==true,"{denied}");
        }
        let arbitrary=source_for_withheld.replace("derived.md","index.md");
        assert!(read(&mesh,&arbitrary).await["error"].is_object());
        let current_after=contents(&read(&mesh,&current_uri).await,&current_uri);
        let current_after=&current_after["bundle"];
        assert!(!has(current_after,"derived.md"));assert!(!has(current_after,"transitive.md"));
        assert!(has(current_after,"term.md"));assert!(has(current_after,"asset-description.md"));
        let search=mesh.call("ontology","search_knowledge",json!({"parts":[{"type":"text","text":"Derived claim"}],"limit":20})).await;
        let hits=search["result"]["structuredContent"]["hits"].as_array().unwrap_or_else(||panic!("{search}"));
        assert!(hits.iter().all(|hit|hit["uri"]!=derived_uri&&hit["uri"]!=draft_uri));

        native.lock().unwrap().contributor_granted=true;
        native.lock().unwrap().wrong_contributor_bytes=true;
        assert!(read(&mesh,derived_uri).await["error"].is_object());
        native.lock().unwrap().wrong_contributor_bytes=false;
        native.lock().unwrap().wrong_revision=true;
        assert!(read(&mesh,uri).await["error"].is_object());
        native.lock().unwrap().wrong_revision=false;
        native.lock().unwrap().wrong_listing=true;
        assert!(read(&mesh,uri).await["error"].is_object());
        native.lock().unwrap().wrong_listing=false;

        native.lock().unwrap().active=false;
        assert!(read(&mesh,&current_uri).await["error"].is_object());
        assert_eq!(contents(&read(&mesh,uri).await,uri)["summary"]["concept"]["resource"],uri);
        let unpublished=mesh.call("ontology","prepare_concept",json!({"base":selection,"branch":{"kind":"working_branch","branch":"published"},"path":"unpublished-draft.md","change":"create","kind":"Hypothesis","title":"Unpublished draft","body":"Proposed test.","sources":[]})).await;
        assert_eq!(unpublished["result"]["structuredContent"]["baseTip"]["branch"],"published","{unpublished}");
        let compared=mesh.call("ontology","compare_concept",json!({"base":selection,"proposedRevision":next_revision(),"path":"term.md"})).await;
        assert!(compared["result"]["structuredContent"]["activePublication"].is_null());assert!(compared["result"]["structuredContent"]["after"].is_object());
        native.lock().unwrap().active=true;
        native.lock().unwrap().move_after_read=true;
        assert!(read(&mesh,&current_uri).await["error"].is_object(),"tip changes fence current delivery");
        assert_eq!(contents(&read(&mesh,uri).await,uri)["summary"]["concept"]["resource"],uri);
        native.lock().unwrap().root_granted=false;
        assert!(read(&mesh,uri).await["error"].is_object());
        assert!(read(&mesh,draft_uri).await["error"].is_object());
    }).await.expect("bounded ontology fixture");
}

#[tokio::test]
async fn native_wait_allowance_preserves_browse_and_refuses_incomplete_global_rank() {
    tokio::time::timeout(Duration::from_secs(45),async{
        veoveo_hub_sdk::tls::install().unwrap();
        let native:Shared=Arc::default();let mut mesh=TestMesh::bind().await;
        let texts=embedding::serve(&mut mesh);let owner=artifact::serve(&mut mesh);
        owner.lock().unwrap().delay=Duration::from_millis(4500);
        domains(&mut mesh,&native);
        mesh.hub_route(Router::new()
            .route("/lore/repositories/{repository}/branches",get(branches))
            .route("/lore/repositories/{repository}/files/{selector}/{*path}",get(file)).with_state(native));
        let calls=mesh.register(AUTHORIZATION.clone());
        let domain=OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
        mesh.serve(testing::for_domain::<OntologyMcp>().calls(calls).handler(move||Hosted::new(domain.clone())).build());
        let mesh=mesh.granting([OntologyPermission::ConceptsRead.name(),PermissionName::parse("embedding.embeddings.create").unwrap(),veoveo_mcp_artifact::contract::ArtifactPermission::ArtifactsRead.name()]).start();
        let clock=std::time::Instant::now();let uri=format!("ontology://domains/{P}/a25vd2xlZGdl");
        let opened=contents(&read(&mesh,&uri).await,&uri);let bundle=&opened["bundle"];
        println!("artifact allowance browse elapsedMs={}",clock.elapsed().as_millis());
        assert!(has(bundle,"term.md"));assert!(has(bundle,"artifact.md"));assert!(!has(bundle,"independent-artifact.md"));assert_eq!(bundle["incomplete"],true);
        assert_eq!(owner.lock().unwrap().reads.as_slice(),[artifact::FIRST,artifact::SECOND]);
        owner.lock().unwrap().reads.clear();
        let clock=std::time::Instant::now();
        let answer=mesh.call("ontology","search_knowledge",json!({"parts":[{"type":"text","text":"Delivery"}],"limit":3})).await;
        println!("artifact allowance global elapsedMs={}",clock.elapsed().as_millis());
        assert!(answer["error"].is_object()||answer["result"]["isError"]==true,"{answer}");
        assert!(texts.lock().unwrap().is_empty(),"no rank over an incomplete global selection");
        // Either publisher can spend the shared allowance first. Refuse
        // ranking even if the first bundle is the only one we opened.
        let mut attempts = owner.lock().unwrap().reads.clone();
        attempts.sort_unstable();
        assert_eq!(attempts,[artifact::FIRST,artifact::SECOND]);
        // A scoped caller may rank the available selection but is told that
        // its view is incomplete. The second phase reopens the same evidence.
        owner.lock().unwrap().reads.clear();
        let scoped=mesh.call("ontology","search_domain",json!({"selection":{"repository":P,"revision":revision(),"root":ROOT},"query":{"parts":[{"type":"text","text":"Delivery"}],"limit":3}})).await;
        assert_eq!(scoped["result"]["structuredContent"]["incomplete"],true,"{scoped}");
        assert_eq!(owner.lock().unwrap().reads.as_slice(),[artifact::FIRST,artifact::SECOND,artifact::FIRST,artifact::SECOND]);

        // A successful global query reaches both P and Q. SECOND is shared.
        // Reopen both records after ranking, once each in either phase.
        {
            let mut state = owner.lock().unwrap();
            state.delay = Duration::ZERO;
            state.reads.clear();
        }
        let complete=mesh.call("ontology","search_knowledge",json!({"parts":[{"type":"text","text":"Delivery"}],"limit":3})).await;
        assert!(!complete["result"]["structuredContent"]["hits"].as_array().unwrap().is_empty(),"{complete}");
        let reads = owner.lock().unwrap().reads.clone();
        assert_eq!(reads.len(), 4);
        for phase in reads.as_chunks::<2>().0 {
            let mut distinct = phase.to_vec();
            distinct.sort_unstable();
            assert_eq!(distinct,[artifact::FIRST,artifact::SECOND]);
        }
    }).await.expect("bounded synthetic slow provider fixture");
}

#[tokio::test]
async fn no_artifact_delegation_does_not_withhold_independent_definitions() {
    veoveo_hub_sdk::tls::install().unwrap();
    let native: Shared = Arc::default();
    let mut mesh = TestMesh::bind().await;
    let _texts = embedding::serve(&mut mesh);
    let owner = artifact::serve(&mut mesh);
    domains(&mut mesh, &native);
    mesh.hub_route(
        Router::new()
            .route("/lore/repositories/{repository}/branches", get(branches))
            .route(
                "/lore/repositories/{repository}/files/{selector}/{*path}",
                get(file),
            )
            .with_state(native),
    );
    let calls = mesh.register(AUTHORIZATION.clone());
    let domain = OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
    mesh.serve(
        testing::for_domain::<OntologyMcp>()
            .calls(calls)
            .handler(move || Hosted::new(domain.clone()))
            .build(),
    );
    let mesh = mesh
        .granting([OntologyPermission::ConceptsRead.name()])
        .start();
    let uri = format!("ontology://domains/{P}/a25vd2xlZGdl");
    let result = contents(&read(&mesh, &uri).await, &uri);
    let bundle = &result["bundle"];
    assert!(has(bundle, "term.md"));
    assert!(!has(bundle, "artifact.md"));
    assert!(!has(bundle, "artifact-child.md"));
    // Discovery succeeds independently of the record grant. An authoritative
    // denial omits the private claim. It does not indicate a transport outage.
    assert!(bundle.get("incomplete").is_none());
    assert!(!has(bundle, "independent-artifact.md"));
    let artifact_uri = format!(
        "ontology://concepts/{P}/{}/a25vd2xlZGdl/artifact.md",
        revision()
    );
    assert!(read(&mesh, &artifact_uri).await["error"].is_object());
    assert!(
        owner.lock().unwrap().reads.is_empty(),
        "the ungranted caller never reaches the provider record handler"
    );
}

struct SimulationFixture {
    mesh: testing::RunningMesh,
    native: Shared,
    owner: Arc<Mutex<simulation::State>>,
    artifact: Arc<Mutex<artifact::State>>,
    texts: Arc<Mutex<Vec<String>>>,
    pause: embedding::PauseControl,
}
impl SimulationFixture {
    async fn start(grant_sim: bool) -> Self {
        veoveo_hub_sdk::tls::install().unwrap();
        let native = Arc::new(Mutex::new(NativeState {
            simulation: true,
            ..NativeState::default()
        }));
        let mut mesh = TestMesh::bind().await;
        let (texts, pause) = embedding::serve_controlled(&mut mesh);
        let artifact = artifact::serve(&mut mesh);
        let owner = simulation::serve(&mut mesh);
        domains(&mut mesh, &native);
        mesh.hub_route(
            Router::new()
                .route("/lore/repositories/{repository}/branches", get(branches))
                .route(
                    "/lore/repositories/{repository}/files/{selector}/{*path}",
                    get(file),
                )
                .with_state(native.clone()),
        );
        let calls = mesh.register(AUTHORIZATION.clone());
        let domain = OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
        mesh.serve(
            testing::for_domain::<OntologyMcp>()
                .calls(calls)
                .handler(move || Hosted::new(domain.clone()))
                .build(),
        );
        let mut permissions = vec![
            OntologyPermission::ConceptsRead.name(),
            PermissionName::parse("embedding.embeddings.create").unwrap(),
            veoveo_mcp_artifact::contract::ArtifactPermission::ArtifactsRead.name(),
        ];
        if grant_sim {
            permissions.push(veoveo_mcp_sim::api::SimPermission::RunsRead.name());
        }
        let mesh = mesh.granting(permissions).start();
        Self {
            mesh,
            native,
            owner,
            artifact,
            texts,
            pause,
        }
    }
}
fn denied(answer: &Value) -> bool {
    answer["error"].is_object() || answer["result"]["isError"] == true
}
fn selection() -> Value {
    json!({"repository":P,"revision":revision(),"root":ROOT})
}
fn concept_uri(path: &str) -> String {
    format!("ontology://concepts/{P}/{}/a25vd2xlZGdl/{path}", revision())
}
async fn simulation_bundle(fixture: &SimulationFixture) -> Value {
    let uri = format!("ontology://domains/{P}/a25vd2xlZGdl");
    contents(&read(&fixture.mesh, &uri).await, &uri)["bundle"].clone()
}

fn source_uri(path: &str) -> String {
    concept_uri(path).replacen("ontology://concepts/", "ontology://sources/", 1)
}

fn clear_query_reads(fixture: &SimulationFixture) {
    fixture.native.lock().unwrap().reads.clear();
    fixture.owner.lock().unwrap().reads.clear();
    fixture.artifact.lock().unwrap().reads.clear();
}

async fn resolved(mesh: &testing::RunningMesh, query: Value) -> Value {
    let reply = mesh.call("ontology", "resolve_concept", query).await;
    let value = &reply["result"]["structuredContent"];
    assert!(value.is_object() && !denied(&reply), "{reply}");
    value.clone()
}

#[tokio::test]
async fn concept_resolution_admits_matching_claims_only() {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = SimulationFixture::start(true).await;
        fixture.native.lock().unwrap().query_reader = true;
        let mesh = &fixture.mesh;

        let uri = concept_uri("term.md");
        let term = contents(&read(mesh, &uri).await, &uri)["summary"]["concept"].clone();
        let other_uri = format!(
            "ontology://concepts/{Q}/{}/a25vd2xlZGdl/other.md",
            revision()
        );
        let other =
            contents(&read(mesh, &other_uri).await, &other_uri)["summary"]["concept"].clone();
        let label = json!({"selector":{"kind":"label","label":"Delivery"}});
        let exact = json!({"selector":{"kind":"term","term":term["term"]}});
        let expected = json!({"status":"exact","concept":term});

        clear_query_reads(&fixture);
        assert_eq!(resolved(mesh, exact.clone()).await, expected);
        {
            let state = fixture.native.lock().unwrap();
            assert!(
                state
                    .reads
                    .iter()
                    .any(|(_, _, path)| path == "knowledge/term.md")
            );
            assert!(!state.reads.iter().any(|(_, _, path)| matches!(
                path.as_str(),
                "knowledge/unrelated.md"
                    | "knowledge/fork.md"
                    | "knowledge/derived.md"
                    | "knowledge/shared-a.md"
            )));
        }
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        clear_query_reads(&fixture);
        assert_eq!(
            resolved(mesh, label.clone()).await,
            json!({"status":"ambiguous","choices":[term,other]})
        );
        assert!(
            fixture
                .native
                .lock()
                .unwrap()
                .reads
                .iter()
                .any(|(repo, _, path)| repo == Q && path == "knowledge/other.md")
        );
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        let scoped = json!({
            "selector":label["selector"], "scope":term["scope"], "domain":term["domain"]
        });
        assert_eq!(resolved(mesh, scoped).await, expected);
        let mismatched = json!({
            "selector":label["selector"], "domain":other["domain"], "scope":term["scope"]
        });
        assert_eq!(
            resolved(mesh, mismatched).await,
            json!({"status":"missing"})
        );

        // Local status and label selection is not disclosure. All matched
        // claims must still establish their complete, current dependencies.
        let mut choices = Vec::new();
        for uri in [
            concept_uri("shared-a.md"),
            concept_uri("shared-b.md"),
            format!(
                "ontology://concepts/{Q}/{}/a25vd2xlZGdl/shared.md",
                revision()
            ),
        ] {
            choices.push(contents(&read(mesh, &uri).await, &uri)["summary"]["concept"].clone());
        }
        choices.sort_by(|a, b| a["term"].as_str().cmp(&b["term"].as_str()));
        let shared = json!({"selector":{"kind":"label","label":"Shared label"}});
        let ambiguous = json!({"status":"ambiguous","choices":choices});
        for granted in [true, false, true] {
            fixture.artifact.lock().unwrap().denied = !granted;
            clear_query_reads(&fixture);
            let answer = resolved(mesh, shared.clone()).await;
            assert_eq!(
                answer,
                if granted {
                    ambiguous.clone()
                } else {
                    json!({"status":"missing"})
                }
            );
            assert_eq!(fixture.artifact.lock().unwrap().reads, [artifact::FIRST]);
            assert!(fixture.owner.lock().unwrap().reads.is_empty());
        }

        let draft_uri = concept_uri("shared-draft.md");
        let draft =
            contents(&read(mesh, &draft_uri).await, &draft_uri)["summary"]["concept"].clone();
        clear_query_reads(&fixture);
        assert_eq!(
            resolved(
                mesh,
                json!({"selector":{"kind":"term","term":draft["term"]}})
            )
            .await,
            json!({"status":"missing"})
        );
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        let historical = json!({
            "selector":shared["selector"], "domain":term["domain"], "scope":term["scope"],
            "revision":revision()
        });
        let mut historical_choices = choices
            .iter()
            .filter(|choice| choice["scope"] == term["scope"])
            .cloned()
            .collect::<Vec<_>>();
        historical_choices.push(draft);
        historical_choices.sort_by(|a, b| a["term"].as_str().cmp(&b["term"].as_str()));
        assert_eq!(
            resolved(mesh, historical).await,
            json!({"status":"ambiguous","choices":historical_choices})
        );
        assert_eq!(
            fixture.artifact.lock().unwrap().reads,
            [artifact::FIRST, artifact::SECOND]
        );
        assert!(fixture.owner.lock().unwrap().reads.is_empty());

        // A current term read still confirms the serving revision. Exact
        // historical resolution of the same term stays pinned after movement.
        fixture.native.lock().unwrap().move_after_read = true;
        let moved = mesh
            .call("ontology", "resolve_concept", exact.clone())
            .await;
        assert_eq!(moved["error"]["code"], -32602, "{moved}");
        assert_eq!(
            resolved(
                mesh,
                json!({"selector":exact["selector"],"revision":revision()})
            )
            .await,
            expected
        );
        assert!(fixture.texts.lock().unwrap().is_empty());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn resolver_incomplete_only_for_required_owner_reads() {
    tokio::time::timeout(Duration::from_secs(30), async {
        let fixture = SimulationFixture::start(true).await;
        fixture.native.lock().unwrap().query_reader = true;
        fixture.artifact.lock().unwrap().delay = Duration::from_secs(6);
        let mesh = &fixture.mesh;
        let independent = json!({"selector":{"kind":"label","label":"Delivery"}});
        assert_eq!(resolved(mesh, independent).await["status"], "ambiguous");
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        let missing = json!({"selector":{"kind":"label","label":"No such definition"}});
        assert_eq!(resolved(mesh, missing).await, json!({"status":"missing"}));
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        let required = json!({"selector":{"kind":"label","label":"Shared label"}});
        let incomplete = mesh
            .call("ontology", "resolve_concept", required.clone())
            .await;
        assert_eq!(incomplete["error"]["code"], -32603, "{incomplete}");
        assert!(incomplete["result"]["structuredContent"].is_null());
        assert_eq!(fixture.artifact.lock().unwrap().reads, [artifact::FIRST]);
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        fixture.artifact.lock().unwrap().delay = Duration::ZERO;
        clear_query_reads(&fixture);
        assert_eq!(
            resolved(mesh, required).await["choices"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(fixture.artifact.lock().unwrap().reads, [artifact::FIRST]);
    })
    .await
    .unwrap();
}

async fn relationship_page(mesh: &testing::RunningMesh, request: Value) -> Value {
    let reply = mesh.call("ontology", "relationships", request).await;
    let value = &reply["result"]["structuredContent"];
    assert!(value.is_object() && !denied(&reply), "{reply}");
    value.clone()
}

#[tokio::test]
async fn outgoing_concept_pages_use_exact_subject_and_optional_targets() {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = SimulationFixture::start(true).await;
        fixture.native.lock().unwrap().query_reader = true;
        let mesh = &fixture.mesh;
        let subject = concept_uri("query-subject.md");
        let outgoing = json!({"subject":subject,"direction":"outgoing"});
        let page = relationship_page(mesh, json!({"filters":outgoing,"limit":100})).await;
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), 3);
        assert!(items.iter().all(|row| row["subject"]["@id"] == subject));
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        assert_eq!(fixture.owner.lock().unwrap().reads,[simulation::POINT]);

        // The paired description has exactly these checked directed edges.
        let description = subject.replacen("ontology://concepts/", "ontology://descriptions/concepts/", 1);
        let graph = contents(&read(mesh, &description).await, &description);
        for edge in items {
            let predicate = edge["predicate"].as_str().unwrap();
            assert!(graph[predicate].as_array().unwrap().contains(&edge["object"]));
        }

        clear_query_reads(&fixture);
        let mut cursor = Value::Null;
        let mut collected = Vec::new();
        for index in 0..items.len() {
            let mut request = json!({"filters":outgoing,"limit":1});
            if !cursor.is_null() {
                request["cursor"] = cursor;
            }
            let page = relationship_page(mesh, request).await;
            assert_eq!(page["items"].as_array().unwrap().len(), 1);
            collected.extend(page["items"].as_array().unwrap().iter().cloned());
            cursor = page["nextCursor"].clone();
            assert_eq!(cursor.is_null(), index + 1 == items.len());
        }
        assert_eq!(&collected, items);
        assert_eq!(fixture.owner.lock().unwrap().reads, [simulation::POINT; 3]);
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        let predicate = "http://purl.org/dc/terms/references";
        let references = relationship_page(mesh, json!({
            "filters":{"subject":subject,"direction":"outgoing","predicate":predicate},"limit":100
        })).await;
        assert_eq!(references["items"],json!(items.iter().filter(|edge| edge["predicate"] == predicate).collect::<Vec<_>>()));

        fixture.owner.lock().unwrap().denied_event = true;
        clear_query_reads(&fixture);
        let optional = concept_uri("measurement-only.md");
        let fewer = relationship_page(mesh, json!({"filters":outgoing,"limit":100})).await;
        assert_eq!(fewer["items"], json!(items.iter().filter(|edge| edge["object"]["@id"] != optional).collect::<Vec<_>>()));
        assert_eq!(fixture.owner.lock().unwrap().reads, [simulation::POINT]);
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        let replacement = concept_uri("query-replacement.md");
        let replacement_query = json!({"filters":{"subject":replacement,"direction":"outgoing"},"limit":100});
        assert_eq!(relationship_page(mesh, replacement_query.clone()).await["items"], json!([]));
        fixture.owner.lock().unwrap().denied_event = false;
        clear_query_reads(&fixture);
        let replaced = relationship_page(mesh, replacement_query).await;
        assert_eq!(replaced["items"].as_array().unwrap().len(), 1);
        assert_eq!(replaced["items"][0]["predicate"], "http://purl.org/dc/terms/isReplacedBy");
        assert_eq!(replaced["items"][0]["object"]["@id"], optional);
        assert_eq!(fixture.owner.lock().unwrap().reads, [simulation::POINT]);
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        assert_eq!(relationship_page(mesh, json!({"filters":outgoing,"limit":100})).await["items"], page["items"]);

        // Incoming, both directions and a supporting-source subject still
        // require the complete graph. The separate incoming claim is checked.
        clear_query_reads(&fixture);
        let incoming_query = json!({"filters":{"subject":subject,"direction":"incoming"},"limit":100});
        let incoming = relationship_page(mesh, incoming_query.clone()).await;
        let incoming_items = incoming["items"].as_array().unwrap();
        assert_eq!(incoming_items.len(), 1);
        assert_eq!(incoming_items[0]["subject"]["@id"], concept_uri("query-incoming.md"));
        assert!(fixture.artifact.lock().unwrap().reads.iter().any(|id| id == artifact::FIRST));
        let both = relationship_page(mesh, json!({"filters":{"subject":subject,"direction":"both"},"limit":100})).await;
        let both = both["items"].as_array().unwrap();
        assert_eq!(both.len(), 4);
        assert!(items.iter().chain(incoming_items).all(|edge| both.contains(edge)));
        let support = relationship_page(mesh, json!({
            "filters":{"subject":source_uri("evidence/proof.txt"),"direction":"incoming"},"limit":100
        })).await;
        assert!(support["items"].as_array().unwrap().iter().any(|edge| edge["subject"]["@id"] == subject));
        fixture.artifact.lock().unwrap().denied = true;
        assert_eq!(relationship_page(mesh, incoming_query).await["items"], json!([]));
        assert_eq!(relationship_page(mesh, json!({"filters":outgoing,"limit":100})).await["items"], page["items"]);
        assert!(fixture.texts.lock().unwrap().is_empty());
    }).await.unwrap();
}

#[tokio::test]
async fn source_receipts_do_not_observe_unrelated_native_claims() {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = SimulationFixture::start(true).await;
        let mesh = &fixture.mesh;
        // The same source URIs are readable with unrelated native observations
        // and artifacts refused. Neither owner should receive a call.
        fixture.owner.lock().unwrap().denied_event = true;
        fixture.artifact.lock().unwrap().denied = true;

        let uri = source_uri("term.md");
        let receipt = contents(&read(mesh, &uri).await, &uri);
        assert_eq!(receipt["logical"]["path"], "knowledge/term.md");
        assert_eq!(receipt["logical"]["revision"], revision());
        assert_eq!(receipt["logical"], receipt["contributor"]);
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
        assert!(
            fixture
                .native
                .lock()
                .unwrap()
                .reads
                .iter()
                .all(|(_, _, path)| {
                    path != "knowledge/derived.md" && path != "knowledge/fork.md"
                }),
            "optional navigation links are not receipt dependencies"
        );

        let proof = source_uri("evidence/proof.txt");
        let supporting = contents(&read(mesh, &proof).await, &proof);
        assert_eq!(supporting["logical"]["repository"], P);
        assert_eq!(supporting["logical"]["revision"], revision());
        assert_eq!(supporting["contributor"]["repository"], C);
        assert_eq!(
            supporting["contributor"]["revision"],
            contributor_revision()
        );
        assert_eq!(supporting["contributor"]["path"], "source/proof.txt");
        assert_eq!(supporting["bytes"], "synthetic proof bytes".len());
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        // An earlier receipt grants no subsequent access to its contributor.
        fixture.native.lock().unwrap().contributor_granted = false;
        assert_eq!(read(mesh, &proof).await["error"]["code"], -32602);
        assert_eq!(contents(&read(mesh, &uri).await, &uri), receipt);
        fixture.native.lock().unwrap().contributor_granted = true;
        fixture.native.lock().unwrap().wrong_contributor_bytes = true;
        assert!(read(mesh, &proof).await["error"].is_object());
        fixture.native.lock().unwrap().wrong_contributor_bytes = false;
        assert_eq!(contents(&read(mesh, &proof).await, &proof), supporting);
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn supporting_receipts_require_an_admitted_explicit_witness() {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = SimulationFixture::start(true).await;
        let mesh = &fixture.mesh;
        fixture.native.lock().unwrap().source_receipts = true;
        fixture.owner.lock().unwrap().denied_event = true;

        for path in [
            "described-only.txt",
            "ordinary-markdown.md",
            "encoded-a.txt",
        ] {
            let uri = source_uri(path);
            let receipt = contents(&read(mesh, &uri).await, &uri);
            assert_eq!(receipt["logical"]["path"], format!("knowledge/{path}"));
        }
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        // Only the first matching witness needs a native observation.
        // Refusing that claim does not hide an independently described file.
        let multiple = source_uri("multiple-support.txt");
        let original = contents(&read(mesh, &multiple).await, &multiple);
        {
            let state = fixture.owner.lock().unwrap();
            assert_eq!(state.reads, [simulation::POINT]);
        }
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        let required = source_uri("native-only-support.txt");
        assert_eq!(read(mesh, &required).await["error"]["code"], -32602);
        fixture.native.lock().unwrap().denied_source_path = Some("knowledge/b-local-support.md");
        assert_eq!(read(mesh, &multiple).await["error"]["code"], -32602);
        fixture.native.lock().unwrap().denied_source_path = None;
        assert_eq!(contents(&read(mesh, &multiple).await, &multiple), original);

        // The earlier failed matching witness does not authorize a cached
        // receipt. The current event grant is checked even after restoration.
        fixture.owner.lock().unwrap().denied_event = false;
        let native = contents(&read(mesh, &required).await, &required);
        fixture.owner.lock().unwrap().denied_event = true;
        assert_eq!(read(mesh, &required).await["error"]["code"], -32602);
        fixture.owner.lock().unwrap().denied_event = false;
        assert_eq!(contents(&read(mesh, &required).await, &required), native);

        fixture.owner.lock().unwrap().reads.clear();
        for path in [
            "cycle-only.txt",
            "navigation-only.txt",
            "replacement-only.txt",
            "malformed-only.txt",
            "malformed-witness.md",
            "ambiguous-a.txt",
            "orphan.txt",
            "revision-cycle.md",
        ] {
            let uri = source_uri(path);
            let answer = read(mesh, &uri).await;
            assert_eq!(answer["error"]["code"], -32602, "{path}");
            assert!(answer["result"].is_null());
        }
        assert!(fixture.owner.lock().unwrap().reads.is_empty());

        // A described native observation is a real dependency even without
        // an explicit sources field. Only that owner is reached.
        let described = source_uri("feedback-event.md");
        let feedback = contents(&read(mesh, &described).await, &described);
        assert_eq!(fixture.owner.lock().unwrap().reads, [simulation::POINT]);
        fixture.owner.lock().unwrap().denied_event = true;
        assert_eq!(read(mesh, &described).await["error"]["code"], -32602);
        fixture.owner.lock().unwrap().denied_event = false;
        assert_eq!(
            contents(&read(mesh, &described).await, &described),
            feedback
        );
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());

        // The next exact revision describes a prior concept with an Artifact
        // source. Reopen that actual prior closure, without scanning its peers.
        fixture.owner.lock().unwrap().reads.clear();
        let prior = source_uri("feedback.md").replace(&revision(), &next_revision());
        let next = contents(&read(mesh, &prior).await, &prior);
        assert_eq!(next["logical"]["revision"], next_revision());
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert_eq!(fixture.artifact.lock().unwrap().reads, [artifact::FIRST]);
        fixture.artifact.lock().unwrap().denied = true;
        assert_eq!(read(mesh, &prior).await["error"]["code"], -32602);
        fixture.artifact.lock().unwrap().denied = false;
        assert_eq!(contents(&read(mesh, &prior).await, &prior), next);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn native_sim_citations_bind_event_identity_and_current_task_access() {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = SimulationFixture::start(true).await;
        let mesh = &fixture.mesh;
        let owner = &fixture.owner;
        // A client expanding the advertised template must preserve the point's literal colon.
        let listed = mesh.request("sim", "resources/templates/list", json!({})).await;
        let templates = listed["result"]["resourceTemplates"].as_array().unwrap();
        assert!(templates.iter().any(|row| row["uriTemplate"] == "sim://runs/{run}/events/{+point}"), "{templates:?}");
        let bundle = simulation_bundle(&fixture).await;
        for path in ["measured.md", "measured-child.md", "measurement-only.md", "run-only.md", "feedback-event.md", "feedback-both.md", "feedback-run.md", "feedback-artifact.md", "artifact.md"] {
            assert!(has(&bundle,path), "{path}");
        }
        assert!(!has(&bundle,"other-event.md"));
        assert!(!has(&bundle,"malformed-sim.md"));
        assert_eq!(bundle["incomplete"],Value::Null);
        {
            let state = owner.lock().unwrap();
            assert_eq!(state.reads.iter().filter(|read| read.as_str() == simulation::POINT).count(), 1);
            assert_eq!(state.reads.iter().filter(|read| read.as_str() == "run").count(), 1);
            assert!(state.reads.iter().any(|read| read == simulation::OTHER_POINT));
        }
        let uri = concept_uri("measured.md");
        let measured = contents(&read(mesh, &uri).await,&uri);
        let expected_event = json!({"kind":"observation","origin":simulation::RUN,
            "report":format!("artifact://artifacts/{}",artifact::FIRST),"eventType":simulation::CLASS,
            "entity":"rover-east","point":simulation::POINT,"tick":7});
        let expected_run = json!({"kind":"run","run":simulation::RUN,
            "report":format!("artifact://artifacts/{}",artifact::FIRST)});
        assert_eq!(measured["sources"][0]["resource"],simulation::EVENT);
        assert_eq!(measured["sources"][0]["simulation"],expected_event);
        assert_eq!(measured["sources"][1]["resource"],simulation::EVIDENCE);
        assert_eq!(measured["sources"][1]["simulation"],expected_run);
        assert!(measured["sources"][2]["artifact"].is_object());
        assert!(!measured.to_string().contains("privateFixtureGeneration"));
        assert!(!measured.to_string().contains("private-fixture/world.jsonld"));

        let listed=mesh.request("ontology","resources/templates/list",json!({})).await;
        let marker=&listed["result"]["resourceTemplates"].as_array().unwrap().iter()
            .find(|row|row["uriTemplate"]=="ontology://concepts/{repository}/{revision}/{root_key}/{+path}").unwrap()["_meta"]["ai.veoveo/ontology"];
        let description = uri.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let graph = contents(&read(mesh,&description).await,&description);
        check_shape(marker,&graph,&uri);
        let sources = graph["http://www.w3.org/ns/prov#wasDerivedFrom"].as_array().unwrap();
        assert_eq!(sources.len(),3);
        let entity="http://www.w3.org/ns/prov#Entity";
        let derives="http://www.w3.org/ns/prov#wasDerivedFrom";
        let references="http://purl.org/dc/terms/references";
        let event_types=json!([entity,simulation::CLASS]);
        assert!(sources.iter().any(|row| row["@id"]==simulation::EVENT && row["@type"]==event_types));
        assert!(sources.iter().any(|row| row["@id"]==simulation::EVIDENCE && row["@type"]==json!([entity])));
        let artifact_resource=format!("artifact://artifacts/{}",artifact::FIRST);
        for (path,subject,types,derived) in [
            ("feedback-event.md",simulation::EVENT,event_types.clone(),None),
            ("feedback-both.md",simulation::EVENT,event_types.clone(),Some(simulation::EVENT)),
            ("feedback-run.md",simulation::EVIDENCE,json!([entity]),Some(artifact_resource.as_str())),
            ("feedback-artifact.md",artifact_resource.as_str(),json!([entity]),None),
        ]{
            let feedback=concept_uri(path);
            let feedback_desc=feedback.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
            let feedback_graph=contents(&read(mesh,&feedback_desc).await,&feedback_desc);
            check_shape(marker,&feedback_graph,&feedback);
            assert_eq!(feedback_graph[references].as_array().unwrap().len(),1);
            assert_eq!(feedback_graph[references][0]["@id"],subject);
            assert_eq!(feedback_graph[references][0]["@type"],types);
            let feedback_edges=mesh.call("ontology","relationships",
                json!({"filters":{"subject":feedback,"direction":"outgoing"},"limit":100})).await;
            let items=feedback_edges["result"]["structuredContent"]["items"].as_array().unwrap();
            assert_eq!(items.len(),if derived.is_some(){2}else{1});
            assert!(items.iter().any(|edge|edge["predicate"]==references&&edge["object"]["@id"]==subject&&edge["object"]["@type"]==types));
            if let Some(source)=derived{
                assert_eq!(feedback_graph[derives].as_array().unwrap().len(),1);
                assert_eq!(feedback_graph[derives][0]["@id"],source);
                assert!(items.iter().any(|edge|edge["predicate"]==derives&&edge["object"]["@id"]==source));
            }else{
                assert!(feedback_graph.get(derives).is_none());
            }
        }
        let edges = mesh.call("ontology","relationships",
            json!({"filters":{"subject":uri,"direction":"outgoing"},"limit":100})).await;
        let items=edges["result"]["structuredContent"]["items"].as_array().unwrap();
        assert_eq!(items.len(),3);
        assert!(items.iter().any(|edge|edge["predicate"]==derives&&edge["object"]["@id"]==simulation::EVENT&&edge["object"]["@type"]==event_types));
        // The native class can already be PROV Entity. Preserve a single
        // explicit type in that case while satisfying the same declared shape.
        owner.lock().unwrap().event_class=Some(entity.into());
        let only=concept_uri("measurement-only.md");
        let only_desc=only.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let only_graph=contents(&read(mesh,&only_desc).await,&only_desc);
        check_shape(marker,&only_graph,&only);
        assert_eq!(only_graph[derives][0]["@type"],json!([entity]));
        owner.lock().unwrap().event_class=None;

        let proposal = json!({"base":selection(),"branch":{"kind":"publisher_current"},
            "path":"new-measurement.md","change":"create","kind":"Finding","title":"Measured proposal",
            "body":"Interpretation requiring this native observation.","sources":[{"resource":simulation::EVENT}]});
        let preview = mesh.call("ontology","prepare_concept",proposal.clone()).await;
        assert!(!denied(&preview),"{preview}");
        assert_eq!(preview["result"]["structuredContent"]["sources"][0]["simulation"],expected_event);
        for address in [
            simulation::EVENT.replace(simulation::POINT, &simulation::POINT.replace(':', "%3A")),
            simulation::EVENT.replacen("sim://runs/", "sim://descriptions/runs/", 1),
        ] {
            let mut invalid = proposal.clone();
            invalid["sources"][0]["resource"] = json!(address);
            assert!(denied(&mesh.call("ontology", "prepare_concept", invalid).await), "{address}");
        }
        let comparison = json!({"base":selection(),"proposedRevision":next_revision(),"path":"measured.md"});
        let compared = mesh.call("ontology","compare_concept",comparison.clone()).await;
        assert_eq!(compared["result"]["structuredContent"]["after"]["sources"][0]["simulation"],expected_event);

        owner.lock().unwrap().denied_event = true;
        let hidden = simulation_bundle(&fixture).await;
        for path in ["measured.md","measured-child.md","measurement-only.md","feedback-event.md","feedback-both.md"] {
            assert!(!has(&hidden,path),"{path}");
            let description=concept_uri(path).replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
            assert!(read(mesh,&description).await["error"].is_object());
        }
        assert!(has(&hidden,"run-only.md"));
        assert!(has(&hidden,"feedback-run.md"));
        assert!(has(&hidden,"feedback-artifact.md"));
        assert!(has(&hidden,"artifact.md"),"separate Artifact access persists");
        assert_eq!(hidden["incomplete"],Value::Null);
        for withheld in [&uri, &description, &concept_uri("measured.md").replacen("ontology://concepts/","ontology://sources/",1)] {
            assert!(read(mesh,withheld).await["error"].is_object());
        }
        assert!(denied(&mesh.call("ontology","relationships",
            json!({"filters":{"subject":uri,"direction":"both"},"limit":100})).await));
        assert!(denied(&mesh.call("ontology","prepare_concept",proposal.clone()).await));
        assert!(denied(&mesh.call("ontology","compare_concept",comparison.clone()).await));
        fixture.texts.lock().unwrap().clear();
        let query = json!({"parts":[{"type":"text","text":"Measured finding"}],"limit":20});
        let scoped = mesh.call("ontology","search_domain",json!({"selection":selection(),"query":query})).await;
        let hits = scoped["result"]["structuredContent"]["hits"].as_array().unwrap();
        assert!(hits.iter().all(|hit|hit["uri"]!=uri));
        let global = mesh.call("ontology","search_knowledge",query).await;
        assert!(global["result"]["structuredContent"]["hits"].as_array().unwrap().iter().all(|hit|hit["uri"]!=uri));
        assert!(!fixture.texts.lock().unwrap().iter().any(|text|text.contains("Authored interpretation of the selected history.")));

        {
            let mut state = owner.lock().unwrap();
            state.denied_event = false;
            state.denied_run = true;
        }
        let hidden = simulation_bundle(&fixture).await;
        assert!(has(&hidden,"measurement-only.md"));
        assert!(has(&hidden,"artifact.md"));
        assert!(!has(&hidden,"measured.md") && !has(&hidden,"run-only.md") && !has(&hidden,"feedback-run.md"));
        assert!(has(&hidden,"feedback-artifact.md"));
        assert!(read(mesh,&concept_uri("feedback-run.md").replacen("ontology://concepts/","ontology://descriptions/concepts/",1)).await["error"].is_object());
        {
            let mut state = owner.lock().unwrap();
            state.denied_run = false;
            state.displaced_event = true;
        }
        assert!(read(mesh,&uri).await["error"].is_object());
        {
            let mut state = owner.lock().unwrap();
            state.displaced_event = false;
            state.displaced_run = true;
        }
        assert!(read(mesh,&uri).await["error"].is_object());
        {
            let mut state = owner.lock().unwrap();
            state.displaced_run = false;
            state.reads.clear();
            state.change_after_first = true;
        }
        assert!(denied(&mesh.call("ontology","prepare_concept",proposal).await),"changed native receipt must fence preview");
        owner.lock().unwrap().reads.clear();
        assert!(denied(&mesh.call("ontology","compare_concept",comparison).await),"changed native receipt must fence comparison");
        owner.lock().unwrap().reads.clear();
        assert!(denied(&mesh.call("ontology","search_domain",json!({"selection":selection(),"query":{"parts":[{"type":"text","text":"Measured finding"}],"limit":20}})).await),"changed native receipt must fence ranking");
        owner.lock().unwrap().change_after_first = false;
        assert_eq!(contents(&read(mesh,&uri).await,&uri),measured);
        fixture.artifact.lock().unwrap().denied=true;
        let artifact_feedback=concept_uri("feedback-artifact.md");
        assert!(read(mesh,&artifact_feedback).await["error"].is_object());
        assert!(read(mesh,&artifact_feedback.replacen("ontology://concepts/","ontology://descriptions/concepts/",1)).await["error"].is_object());
        assert!(denied(&mesh.call("ontology","relationships",json!({"filters":{"subject":artifact_feedback,"direction":"outgoing"},"limit":100})).await));
        assert!(has(&simulation_bundle(&fixture).await,"term.md"));
    }).await.expect("bounded synthetic native evidence fixture");
}

#[tokio::test]
async fn seven_citation_feedback_admits_complete_fresh_native_proofs() {
    tokio::time::timeout(Duration::from_secs(90), async {
        let fixture = SimulationFixture::start(true).await;
        fixture.native.lock().unwrap().moved = true;
        let mesh = &fixture.mesh;
        let (mut batch, sim) = simulation::CitationBatch::fixture();
        // Serially opening these five valid proofs would exceed the 15-second
        // phase allowance. Two overlapping reads suffice in three waves.
        batch.delay = Duration::from_millis(3200);
        fixture.owner.lock().unwrap().citations = Some(batch);

        let sources = [
            sim[0].clone(),
            sim[1].clone(),
            format!("artifact://artifacts/{}", artifact::SECOND),
            sim[2].clone(),
            format!("artifact://artifacts/{}", artifact::FIRST),
            sim[3].clone(),
            sim[4].clone(),
        ];
        let mut base = selection();
        base["revision"] = json!(next_revision());
        let proposal = json!({
            "base":base,"branch":{"kind":"working_branch","branch":"published"},
            "path":"multi-source-feedback.md","change":"create","kind":"Feedback",
            "title":"Measured comparison review","body":"A synthetic fixture's authored interpretation.",
            "sources":sources.iter().map(|resource|json!({"resource":resource})).collect::<Vec<_>>(),
            "target":{"selection":selection(),"path":"fork.md"}
        });
        let preview = mesh.call("ontology", "prepare_concept", proposal.clone()).await;
        assert!(!denied(&preview), "{preview}");
        let original = &preview["result"]["structuredContent"];
        let checked = original["sources"].as_array().unwrap();
        assert_eq!(checked.len(), sources.len());
        for (source, expected) in checked.iter().zip(&sources) {
            assert_eq!(source["resource"], expected.as_str());
            if expected.starts_with("sim://") {
                assert!(source["simulation"].is_object());
            } else {
                assert!(source["artifact"].is_object());
            }
        }
        assert_eq!(original["describedResource"]["resource"], concept_uri("fork.md"));
        {
            let mut state = fixture.owner.lock().unwrap();
            let batch = state.citations.as_mut().unwrap();
            assert_eq!(batch.reads.len(), 10);
            for address in &sim {
                assert_eq!(batch.reads.iter().filter(|read| *read == address).count(), 2);
            }
            batch.delay = Duration::ZERO;
            batch.reads.clear();
            batch.withdraw_after_first = Some(sim[4].clone());
        }
        let withdrawn = mesh.call("ontology", "prepare_concept", proposal.clone()).await;
        assert!(denied(&withdrawn), "fresh phase must reauthorize every cited event");
        assert!(withdrawn["result"]["structuredContent"].is_null());
        assert!(!withdrawn.to_string().contains("synthetic fixture's authored interpretation"));
        {
            let mut state = fixture.owner.lock().unwrap();
            let batch = state.citations.as_mut().unwrap();
            assert_eq!(batch.reads.iter().filter(|read| *read == &sim[4]).count(), 2);
            batch.withdraw_after_first = None;
            batch.denied = Some(sim[4].clone());
            batch.reads.clear();
        }
        let blocked = mesh.call("ontology", "prepare_concept", proposal.clone()).await;
        assert!(denied(&blocked));
        assert!(blocked["result"]["structuredContent"].is_null());
        // Refusing this one event cannot withhold an independent exact concept
        // or an ordinary authorized Artifact-backed source.
        let independent = format!(
            "ontology://concepts/{P}/{}/a25vd2xlZGdl/term.md", next_revision()
        );
        assert!(read(mesh,&independent).await["error"].is_null());
        let artifact = format!(
            "ontology://concepts/{P}/{}/a25vd2xlZGdl/artifact.md", next_revision()
        );
        assert!(read(mesh,&artifact).await["error"].is_null());
        {
            let mut state = fixture.owner.lock().unwrap();
            let batch = state.citations.as_mut().unwrap();
            batch.denied = None;
            batch.displaced = Some(sim[4].clone());
        }
        assert!(denied(&mesh.call("ontology","prepare_concept",proposal.clone()).await));
        {
            let mut state = fixture.owner.lock().unwrap();
            let batch = state.citations.as_mut().unwrap();
            batch.displaced = None;
            batch.reads.clear();
            batch.change_after_first = Some(sim[4].clone());
        }
        let changed = mesh.call("ontology","prepare_concept",proposal.clone()).await;
        assert!(denied(&changed), "changed exact receipt must fence the unchanged projection");
        assert!(changed["result"]["structuredContent"].is_null());
        fixture.owner.lock().unwrap().citations.as_mut().unwrap().change_after_first = None;
        let restored = mesh.call("ontology","prepare_concept",proposal).await;
        assert!(!denied(&restored), "{restored}");
        assert_eq!(restored["result"]["structuredContent"]["sources"], original["sources"]);
        assert_eq!(restored["result"]["structuredContent"]["describedResource"], original["describedResource"]);
    }).await.expect("bounded seven-citation native review fixture");
}

const MEASURED_BODY: &str = "Authored interpretation of the selected history.";
const MEASURED_CHILD_BODY: &str = "Transitive native source.";

fn rank_hit<'a>(answer: &'a Value, uri: &str) -> &'a Value {
    assert!(!denied(answer), "{answer}");
    answer["result"]["structuredContent"]["hits"]
        .as_array()
        .unwrap_or_else(|| panic!("missing complete ranking: {answer}"))
        .iter()
        .find(|hit| hit["uri"] == uri)
        .unwrap_or_else(|| panic!("missing admitted hit {uri}: {answer}"))
}

fn assert_measured_claims_absent(answer: &Value) {
    let text = answer.to_string();
    for withheld in [
        "measured.md",
        "measured-child.md",
        "Measured finding",
        MEASURED_BODY,
        MEASURED_CHILD_BODY,
    ] {
        assert!(!text.contains(withheld), "withheld material in {answer}");
    }
}

#[tokio::test]
async fn withdrawing_one_native_source_during_embedding_fences_global_and_exact_rankings() {
    tokio::time::timeout(Duration::from_secs(180), async {
        let fixture = SimulationFixture::start(true).await;
        let mesh = &fixture.mesh;
        let claim = concept_uri("measured.md");
        let dependent = concept_uri("measured-child.md");
        let independent = format!("ontology://concepts/{Q}/{}/a25vd2xlZGdl/other-asset.md", revision());
        let query = json!({"parts":[{"type":"text","text":"selected execution native observation independent history"}],"limit":20});
        let global = mesh.call("ontology", "search_knowledge", query.clone()).await;
        let saved_hit = rank_hit(&global, &claim);
        assert_eq!(saved_hit["title"], "Measured finding");
        assert!(saved_hit["snippet"].as_str().unwrap().contains(MEASURED_BODY));
        rank_hit(&global, &dependent);
        rank_hit(&global, &independent);
        // Keep the URI received by the caller and the source/graph/page it
        // opened while all three independent dependencies were authorized.
        let quoted = saved_hit["uri"].as_str().unwrap();
        let description = quoted.replacen("ontology://concepts/", "ontology://descriptions/concepts/", 1);
        let source = quoted.replacen("ontology://concepts/", "ontology://sources/", 1);
        let original = contents(&read(mesh, quoted).await, quoted);
        assert_eq!(original["body"], MEASURED_BODY);
        assert_eq!(original["sources"].as_array().unwrap().len(), 3);
        assert_eq!(original["sources"][0]["resource"], simulation::EVENT);
        assert_eq!(original["sources"][1]["resource"], simulation::EVIDENCE);
        let artifact_uri = format!("artifact://artifacts/{}", artifact::FIRST);
        assert_eq!(original["sources"][2]["resource"], artifact_uri);
        let original_graph = contents(&read(mesh, &description).await, &description);
        assert_eq!(original_graph["@id"], quoted);
        assert_eq!(original_graph["http://www.w3.org/ns/prov#wasDerivedFrom"].as_array().unwrap().len(), 3);
        assert_eq!(contents(&read(mesh, &source).await, &source), original["source"]);
        let first_page = mesh.call("ontology", "relationships", json!({
            "filters":{"subject":quoted,"direction":"outgoing"},"limit":1
        })).await;
        let page = &first_page["result"]["structuredContent"];
        assert_eq!(page["items"].as_array().unwrap().len(), 1);
        let cursor = page["nextCursor"].as_str().unwrap();

        // The global call loses only the native event; the exact scoped call
        // loses only the separate Artifact. This is one authenticated test
        // caller and mutable synthetic owner admission, not live principals.
        for (tool, request, withdraw_event) in [
            ("search_knowledge", query.clone(), true),
            ("search_domain", json!({"selection":selection(),"query":query.clone()}), false),
        ] {
            let before = mesh.call("ontology", tool, request.clone()).await;
            assert_eq!(rank_hit(&before, quoted), saved_hit);
            rank_hit(&before, &dependent);
            fixture.texts.lock().unwrap().clear();
            fixture.owner.lock().unwrap().reads.clear();
            fixture.artifact.lock().unwrap().reads.clear();
            let (entered, resume) = fixture.pause.once_on(MEASURED_BODY);
            let pending = mesh.call("ontology", tool, request.clone());
            tokio::pin!(pending);
            tokio::select! {
                signal = entered => signal.expect("the actual embedding handler saw the document"),
                answer = &mut pending => panic!("rank settled before its document reached embedding: {answer}"),
            }
            assert!(fixture.texts.lock().unwrap().iter().any(|text| text.contains(MEASURED_BODY)));
            assert!(fixture.owner.lock().unwrap().reads.iter().any(|read| read == simulation::POINT));
            assert!(fixture.owner.lock().unwrap().reads.iter().any(|read| read == "run"));
            assert!(fixture.artifact.lock().unwrap().reads.iter().any(|id| id == artifact::FIRST));
            if withdraw_event {
                fixture.owner.lock().unwrap().denied_event = true;
            } else {
                fixture.artifact.lock().unwrap().denied = true;
            }
            // Reopen the previously quoted exact addresses while that same
            // rank is still held in Embedding. No cached proof or cursor can
            // outlive this one withdrawn dependency.
            for uri in [quoted, description.as_str(), source.as_str(), dependent.as_str()] {
                let answer = read(mesh, uri).await;
                assert_eq!(answer["error"]["code"], -32602, "{answer}");
                assert_eq!(answer["error"]["message"], "The selected concept or source is unavailable.");
                assert_measured_claims_absent(&answer);
            }
            for arguments in [
                json!({"filters":{"subject":quoted,"direction":"outgoing"},"limit":100}),
                json!({"filters":{"subject":quoted,"direction":"outgoing"},"limit":1,"cursor":cursor}),
            ] {
                let answer = mesh.call("ontology", "relationships", arguments).await;
                assert_eq!(answer["error"]["code"], -32602, "{answer}");
                assert_measured_claims_absent(&answer);
            }
            let run = mesh.request("sim", "resources/read", json!({"uri":simulation::EVIDENCE})).await;
            assert_eq!(contents(&run, simulation::EVIDENCE)["run"], simulation::RUN);
            let event = mesh.request("sim", "resources/read", json!({"uri":simulation::EVENT})).await;
            let artifact = mesh.request("artifact", "resources/read", json!({"uri":artifact_uri})).await;
            if withdraw_event {
                assert_eq!(event["error"]["code"], -32602, "{event}");
                assert_eq!(event["error"]["message"], "Unavailable");
                assert_eq!(contents(&artifact, &artifact_uri)["artifact"]["artifactId"], artifact::FIRST);
            } else {
                assert_eq!(artifact["error"]["code"], -32602, "{artifact}");
                assert_eq!(artifact["error"]["message"], "Unavailable");
                assert_eq!(contents(&event, simulation::EVENT)["entity"], "rover-east");
            }
            resume.send(()).expect("release the admitted input batch");
            let refused = pending.await;
            if withdraw_event {
                assert_eq!(refused["result"]["isError"], true, "{refused}");
                assert_eq!(refused["result"]["content"][0]["text"],
                    "The complete knowledge search is unavailable. Select a domain and retry the exact scoped search.");
            } else {
                assert_eq!(refused["error"]["code"], -32602, "{refused}");
                assert_eq!(refused["error"]["message"], "The current source changed during the read. Refresh the selection.");
            }
            assert!(refused["result"]["structuredContent"].is_null(), "{refused}");
            assert_measured_claims_absent(&refused);

            fixture.texts.lock().unwrap().clear();
            let retry = mesh.call("ontology", tool, request.clone()).await;
            assert_measured_claims_absent(&retry);
            let still_admitted = if withdraw_event { "artifact.md" } else { "measurement-only.md" };
            rank_hit(&retry, &concept_uri(still_admitted));
            rank_hit(&retry, &concept_uri("run-only.md"));
            assert_ne!(retry["result"]["structuredContent"]["incomplete"], true);
            {
                let recorded = fixture.texts.lock().unwrap();
                assert!(recorded.iter().any(|text| text.contains("Depends only on the selected execution.")));
                assert!(recorded.iter().all(|text| !text.contains(MEASURED_BODY)
                    && !text.contains(MEASURED_CHILD_BODY) && !text.contains("Measured finding")));
            }
            if withdraw_event {
                rank_hit(&retry, &independent);
            } else {
                let other = mesh.call("ontology", "search_domain", json!({
                    "selection":{"repository":Q,"revision":revision(),"root":ROOT},"query":query.clone(),"current":true
                })).await;
                rank_hit(&other, &independent);
                assert_measured_claims_absent(&other);
            }
            let other = contents(&read(mesh, &independent).await, &independent);
            assert_eq!(other["source"]["contributor"]["repository"], Q);
            assert_eq!(other["sources"][0]["artifact"]["resource"], format!("artifact://artifacts/{}", artifact::SECOND));

            fixture.owner.lock().unwrap().denied_event = false;
            fixture.artifact.lock().unwrap().denied = false;
            let restored = mesh.call("ontology", tool, request).await;
            assert_eq!(rank_hit(&restored, quoted), saved_hit);
            rank_hit(&restored, &dependent);
            assert_eq!(contents(&read(mesh, quoted).await, quoted), original);
            assert_eq!(contents(&read(mesh, &description).await, &description), original_graph);
            assert_eq!(contents(&read(mesh, &source).await, &source), original["source"]);
            let restored_edges = mesh.call("ontology", "relationships", json!({
                "filters":{"subject":quoted,"direction":"outgoing"},"limit":100
            })).await;
            let items = restored_edges["result"]["structuredContent"]["items"].as_array().unwrap();
            assert_eq!(items.len(), 3);
            for resource in [simulation::EVENT, simulation::EVIDENCE, artifact_uri.as_str()] {
                assert!(items.iter().any(|edge| edge["object"]["@id"] == resource));
            }
        }
    }).await.expect("bounded two-authority snapshot withdrawal fixture");
}

fn assert_exact_selection_error(answer: &Value, incomplete: bool) {
    let (code, message) = if incomplete {
        (-32603, "The selected source could not be established.")
    } else {
        (-32602, "The selected concept or source is unavailable.")
    };
    assert_eq!(answer["error"]["code"], code, "{answer}");
    assert_eq!(answer["error"]["message"], message);
    assert!(answer["error"]["data"].is_null());
    assert!(answer["result"].is_null());
    let encoded = answer.to_string();
    assert!(!encoded.contains("private synthetic observation failure"));
    assert!(!encoded.contains(simulation::EVENT));
    assert!(!encoded.contains("Authored interpretation of the selected history."));
}

#[tokio::test]
async fn exact_required_proofs_distinguish_denial_from_indeterminate_failure() {
    let fixture = SimulationFixture::start(true).await;
    let mesh = &fixture.mesh;
    fixture.native.lock().unwrap().source_receipts = true;
    let direct = concept_uri("measurement-only.md");
    let child = concept_uri("measured-child.md");
    let description = concept_uri("feedback-event.md").replacen(
        "ontology://concepts/",
        "ontology://descriptions/concepts/",
        1,
    );
    let source = source_uri("feedback-event.md");
    let support = source_uri("native-only-support.txt");
    let alternate = source_uri("multiple-support.txt");
    let required = [&direct, &child, &description, &source, &support];
    let mut baseline = Vec::new();
    for uri in required {
        baseline.push(contents(&read(mesh, uri).await, uri));
    }
    let independent = contents(&read(mesh, &alternate).await, &alternate);
    let proposal = json!({
        "base":selection(),"branch":{"kind":"publisher_current"},
        "path":"new-measurement.md","change":"create","kind":"Finding",
        "title":"Measured proposal","body":"Interpretation requiring this native observation.",
        "sources":[{"resource":simulation::EVENT}]
    });
    let comparison = json!({
        "base":selection(),"proposedRevision":next_revision(),"path":"measured.md"
    });
    for (denied_event, event_internal_error, displaced_event) in [
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let incomplete = event_internal_error || displaced_event;
        {
            let mut state = fixture.owner.lock().unwrap();
            state.denied_event = denied_event;
            state.event_internal_error = event_internal_error;
            state.displaced_event = displaced_event;
        }
        for uri in required {
            assert_exact_selection_error(&read(mesh, uri).await, incomplete);
        }
        // Another complete witness of this particular supporting file is
        // sufficient even if the first witness had an indeterminate proof.
        assert_eq!(
            contents(&read(mesh, &alternate).await, &alternate),
            independent
        );
        for (tool, arguments) in [
            ("prepare_concept", proposal.clone()),
            ("compare_concept", comparison.clone()),
            (
                "relationships",
                json!({"filters":{"subject":direct,"direction":"outgoing"},"limit":100}),
            ),
            (
                "relationships",
                json!({"filters":{"subject":direct,"direction":"both"},"limit":100}),
            ),
            (
                "relationships",
                json!({"filters":{"subject":support,"direction":"both"},"limit":100}),
            ),
        ] {
            assert_exact_selection_error(&mesh.call("ontology", tool, arguments).await, incomplete);
        }
        // An ordinary source receipt still does not require unrelated owner reads.
        let term = source_uri("term.md");
        clear_query_reads(&fixture);
        let receipt = contents(&read(mesh, &term).await, &term);
        assert_eq!(receipt["logical"]["path"], "knowledge/term.md");
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        assert!(fixture.artifact.lock().unwrap().reads.is_empty());
    }
    {
        let mut state = fixture.owner.lock().unwrap();
        state.denied_event = false;
        state.event_internal_error = false;
        state.displaced_event = false;
    }
    for (uri, original) in required.into_iter().zip(baseline) {
        assert_eq!(contents(&read(mesh, uri).await, uri), original);
    }
    assert!(!denied(
        &mesh.call("ontology", "prepare_concept", proposal).await
    ));
    assert!(!denied(
        &mesh.call("ontology", "compare_concept", comparison).await
    ));
}

#[tokio::test]
async fn complete_relationship_selection_fences_membership_without_withholding_optional_fact() {
    let fixture = SimulationFixture::start(true).await;
    fixture.native.lock().unwrap().query_reader = true;
    let mesh = &fixture.mesh;
    let subject = concept_uri("query-subject.md");
    let description = subject.replacen(
        "ontology://concepts/",
        "ontology://descriptions/concepts/",
        1,
    );
    let exact = contents(&read(mesh, &subject).await, &subject);
    let outgoing = json!({"filters":{"subject":subject,"direction":"outgoing"},"limit":100});
    let both = json!({"filters":{"subject":subject,"direction":"both"},"limit":100});
    let baseline = relationship_page(mesh, outgoing.clone()).await;
    fixture.owner.lock().unwrap().event_internal_error = true;
    // The optional navigation target is not required evidence of this subject.
    assert_eq!(contents(&read(mesh, &subject).await, &subject), exact);
    let graph = contents(&read(mesh, &description).await, &description);
    assert!(
        !graph
            .to_string()
            .contains(&concept_uri("measurement-only.md"))
    );
    for request in [outgoing.clone(), both] {
        assert_exact_selection_error(&mesh.call("ontology", "relationships", request).await, true);
    }

    // The same full selection is incomplete if an unrelated owner fails.
    // A subject definitively denied on its own must not expose that fact
    // through the membership check on the incomplete relationship page.
    {
        let mut state = fixture.owner.lock().unwrap();
        state.event_internal_error = false;
        state.denied_event = true;
    }
    fixture.artifact.lock().unwrap().failure = Some(artifact::Failure::Internal);
    let withheld = concept_uri("measurement-only.md");
    assert_exact_selection_error(&read(mesh, &withheld).await, false);
    assert_exact_selection_error(
        &mesh
            .call(
                "ontology",
                "relationships",
                json!({"filters":{"subject":withheld,"direction":"incoming"},"limit":100}),
            )
            .await,
        true,
    );
    // The Artifact's own exact item has genuinely indeterminate evidence.
    assert_exact_selection_error(&read(mesh, &concept_uri("artifact.md")).await, true);
    fixture.artifact.lock().unwrap().failure = Some(artifact::Failure::Unavailable);
    assert_exact_selection_error(&read(mesh, &concept_uri("artifact.md")).await, false);
    fixture.artifact.lock().unwrap().failure = None;
    fixture.owner.lock().unwrap().denied_event = false;
    assert_eq!(relationship_page(mesh, outgoing).await, baseline);
}

#[tokio::test]
async fn native_failure_and_denial_withhold_shared_claims_with_distinct_completeness() {
    let fixture = SimulationFixture::start(true).await;
    let mesh = &fixture.mesh;
    let bundle_uri = format!(
        "ontology://domains/{P}/revisions/{}/a25vd2xlZGdl",
        revision()
    );
    let baseline = contents(&read(mesh, &bundle_uri).await, &bundle_uri);
    assert!(baseline["incomplete"].is_null());
    for path in [
        "measured.md",
        "measured-child.md",
        "feedback-event.md",
        "feedback-both.md",
    ] {
        assert!(has(&baseline, path));
    }

    for (denied_event, internal, displaced, incomplete) in [
        (true, false, false, false),
        (false, true, false, true),
        (false, false, true, true),
    ] {
        {
            let mut state = fixture.owner.lock().unwrap();
            state.denied_event = denied_event;
            state.event_internal_error = internal;
            state.displaced_event = displaced;
            state.reads.clear();
        }
        let tool = mesh.call("ontology", "review_bundle", selection()).await;
        assert!(!denied(&tool), "independent concepts remain available");
        let view = &tool["result"]["structuredContent"];
        assert_eq!(
            view["incomplete"],
            if incomplete { json!(true) } else { Value::Null }
        );
        // One failed observation is shared across a finding, its descendant
        // and both direct feedback references. Independent proofs still run.
        for path in [
            "measured.md",
            "measured-child.md",
            "measurement-only.md",
            "feedback-event.md",
            "feedback-both.md",
        ] {
            assert!(!has(view, path), "{path}");
        }
        for path in [
            "term.md",
            "run-only.md",
            "feedback-run.md",
            "artifact.md",
            "z-independent-artifact.md",
        ] {
            assert!(has(view, path), "{path}");
        }
        assert!(
            !view
                .to_string()
                .contains("private synthetic observation failure")
        );
        {
            let mut state = fixture.owner.lock().unwrap();
            let mut reads = std::mem::take(&mut state.reads);
            reads.sort();
            assert_eq!(
                reads,
                ["run", simulation::POINT, simulation::OTHER_POINT],
                "shared and independent native reads occur once each"
            );
        }
        let resource = contents(&read(mesh, &bundle_uri).await, &bundle_uri);
        assert_eq!(
            &resource, view,
            "the exact tool and resource use the same failure classification"
        );
        {
            let mut state = fixture.owner.lock().unwrap();
            let mut reads = std::mem::take(&mut state.reads);
            reads.sort();
            assert_eq!(reads, ["run", simulation::POINT, simulation::OTHER_POINT]);
        }
        assert!(read(mesh, &concept_uri("measured.md")).await["error"].is_object());
        assert!(read(mesh, &source_uri("feedback-event.md")).await["error"].is_object());
        if incomplete {
            fixture.texts.lock().unwrap().clear();
            let query = json!({"parts":[{"type":"text","text":"Measured finding"}],"limit":20});
            let global = mesh
                .call("ontology", "search_knowledge", query.clone())
                .await;
            assert!(
                denied(&global),
                "a partial view cannot become a complete global ranking"
            );
            assert!(fixture.texts.lock().unwrap().is_empty());
            assert_measured_claims_absent(&global);
            let scoped = mesh
                .call(
                    "ontology",
                    "search_domain",
                    json!({"selection":selection(),"query":query}),
                )
                .await;
            assert_eq!(scoped["result"]["structuredContent"]["incomplete"], true);
            rank_hit(&scoped, &concept_uri("run-only.md"));
            assert_measured_claims_absent(&scoped);
        }
    }
    {
        let mut state = fixture.owner.lock().unwrap();
        state.denied_event = false;
        state.event_internal_error = false;
        state.displaced_event = false;
    }
    assert_eq!(
        contents(&read(mesh, &bundle_uri).await, &bundle_uri),
        baseline
    );
}

#[tokio::test]
async fn artifact_unavailable_state_and_indeterminate_proofs_have_distinct_completeness() {
    let fixture = SimulationFixture::start(true).await;
    let uri = format!(
        "ontology://domains/{P}/revisions/{}/a25vd2xlZGdl",
        revision()
    );
    let baseline = contents(&read(&fixture.mesh, &uri).await, &uri);
    assert!(baseline["incomplete"].is_null());
    for (failure, displaced, incomplete) in [
        (Some(artifact::Failure::Unavailable), false, false),
        (Some(artifact::Failure::Internal), false, true),
        (Some(artifact::Failure::MissingSize), false, true),
        (None, true, true),
    ] {
        {
            let mut artifact = fixture.artifact.lock().unwrap();
            artifact.failure = failure;
            artifact.displaced = displaced;
            artifact.reads.clear();
        }
        let view = contents(&read(&fixture.mesh, &uri).await, &uri);
        assert_eq!(
            view["incomplete"],
            if incomplete { json!(true) } else { Value::Null }
        );
        for path in [
            "artifact.md",
            "measured.md",
            "measured-child.md",
            "feedback-run.md",
            "feedback-artifact.md",
        ] {
            assert!(!has(&view, path), "{path}");
        }
        for path in [
            "z-independent-artifact.md",
            "measurement-only.md",
            "run-only.md",
            "term.md",
        ] {
            assert!(has(&view, path), "{path}");
        }
        assert!(
            !view
                .to_string()
                .contains("private synthetic Artifact failure")
        );
        let mut reads = fixture.artifact.lock().unwrap().reads.clone();
        reads.sort();
        assert_eq!(reads, [artifact::FIRST, artifact::SECOND]);
    }
    {
        let mut artifact = fixture.artifact.lock().unwrap();
        artifact.failure = None;
        artifact.displaced = false;
    }
    assert_eq!(contents(&read(&fixture.mesh, &uri).await, &uri), baseline);
}

#[tokio::test]
async fn retained_world_native_proof_and_recheck_preserve_indeterminate_errors() {
    let fixture = SimulationFixture::start(true).await;
    let mesh = &fixture.mesh;
    let uri = world_uri(world::A);
    fixture.owner.lock().unwrap().world_records = world::records();
    let baseline = contents(&read(mesh, &uri).await, &uri);
    for (denial, displaced, internal_after, code) in [
        (true, false, None, -32602),
        (false, true, None, -32603),
        (false, false, Some(0), -32603),
        (false, false, Some(1), -32603),
    ] {
        {
            let mut owner = fixture.owner.lock().unwrap();
            owner.denied_run = denial;
            owner.displaced_run = displaced;
            owner.run_internal_error_after = internal_after;
            owner.reads.clear();
        }
        let result = read(mesh, &uri).await;
        assert_eq!(result["error"]["code"], code);
        assert!(result["result"].is_null());
        assert!(!result.to_string().contains("private synthetic run failure"));
        let reads = &fixture.owner.lock().unwrap().reads;
        assert_eq!(reads.len(), if internal_after == Some(1) { 2 } else { 1 });
    }
    {
        let mut owner = fixture.owner.lock().unwrap();
        owner.denied_run = false;
        owner.displaced_run = false;
        owner.run_internal_error_after = None;
    }
    assert_eq!(contents(&read(mesh, &uri).await, &uri), baseline);
}

#[tokio::test]
async fn native_citation_requires_truthful_producer_revision_limit() {
    let fixture = SimulationFixture::start(true).await;
    let mesh = &fixture.mesh;
    let uri = concept_uri("run-only.md");
    let recorded = contents(&read(mesh, &uri).await, &uri);
    assert_eq!(recorded["sources"][0]["resource"], simulation::EVIDENCE);

    fixture.owner.lock().unwrap().producer_revision = simulation::ProducerRevision::Standalone;
    let standalone = contents(&read(mesh, &uri).await, &uri);
    assert_eq!(
        standalone, recorded,
        "producer details remain native to Sim"
    );

    for variant in [
        simulation::ProducerRevision::AbsentWithoutLimit,
        simulation::ProducerRevision::PresentWithLimit,
    ] {
        fixture.owner.lock().unwrap().producer_revision = variant;
        let bundle = simulation_bundle(&fixture).await;
        assert!(!has(&bundle, "run-only.md"));
        assert!(has(&bundle, "measurement-only.md"));
        assert!(has(&bundle, "artifact.md"));
        assert!(read(mesh, &uri).await["error"].is_object());
        assert!(
            read(
                mesh,
                &uri.replacen(
                    "ontology://concepts/",
                    "ontology://descriptions/concepts/",
                    1
                )
            )
            .await["error"]
                .is_object()
        );
    }
    fixture.owner.lock().unwrap().producer_revision = simulation::ProducerRevision::Recorded;
    assert_eq!(contents(&read(mesh, &uri).await, &uri), recorded);
}

#[tokio::test]
async fn missing_sim_delegation_leaves_independent_artifact_and_lore_sources() {
    let fixture = SimulationFixture::start(false).await;
    let bundle = simulation_bundle(&fixture).await;
    assert!(has(&bundle, "term.md"));
    assert!(has(&bundle, "artifact.md"));
    assert!(has(&bundle, "z-independent-artifact.md"));
    for path in [
        "measured.md",
        "measurement-only.md",
        "measured-child.md",
        "run-only.md",
        "feedback-event.md",
        "feedback-both.md",
        "feedback-run.md",
    ] {
        assert!(!has(&bundle, path), "{path}");
    }
    fixture.owner.lock().unwrap().world_records = world::records();
    assert!(read(&fixture.mesh, &world_uri(world::A)).await["error"].is_object());
    assert!(fixture.owner.lock().unwrap().reads.is_empty());
    assert!(read(&fixture.mesh, &concept_uri("measured.md")).await["error"].is_object());
}

#[tokio::test]
async fn a_stalled_sim_owner_cannot_spend_the_artifact_read_allowance() {
    tokio::time::timeout(Duration::from_secs(25), async {
        let fixture = SimulationFixture::start(true).await;
        fixture.owner.lock().unwrap().event_delay = Duration::from_millis(10500);
        let clock = std::time::Instant::now();
        let bundle = simulation_bundle(&fixture).await;
        assert_eq!(bundle["incomplete"], true);
        assert!(has(&bundle, "term.md") && has(&bundle, "artifact.md"));
        assert!(has(&bundle, "z-independent-artifact.md"));
        assert!(!has(&bundle, "measured.md") && !has(&bundle, "measurement-only.md"));
        assert_eq!(
            fixture.artifact.lock().unwrap().reads.as_slice(),
            [artifact::FIRST, artifact::SECOND]
        );
        assert_eq!(
            fixture.owner.lock().unwrap().reads.as_slice(),
            [simulation::POINT]
        );
        println!(
            "synthetic independent provider allowance elapsedMs={}",
            clock.elapsed().as_millis()
        );
    })
    .await
    .expect("bounded synthetic stalled Sim fixture");
}

fn world_uri(run: &str) -> String {
    format!("ontology://worlds/{run}")
}
fn world_query(record: &Value, selector: Value, scope: Option<&str>) -> Value {
    let mut request =
        json!({"domain":record["domain"],"revision":record["revision"],"selector":selector});
    if let Some(scope) = scope {
        request["scope"] = json!(scope);
    }
    request
}
fn row_id<'a>(record: &'a Value, kind: &str, id: &str) -> &'a Value {
    record[kind]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == id)
        .unwrap()
}

#[tokio::test]
async fn retained_world_reopens_six_scopes_and_resolves_only_explicit_revision() {
    tokio::time::timeout(Duration::from_secs(120), async {
        let fixture=SimulationFixture::start(true).await;
        let mesh=&fixture.mesh;
        fixture.owner.lock().unwrap().world_records=world::records();
        let uri=world_uri(world::A);
        let answer=read(mesh,&uri).await;
        let a=contents(&answer,&uri);
        assert_eq!(a["run"],world::A);
        assert_eq!(a["resource"],uri);
        assert_eq!(a["evidence"],simulation::EVIDENCE);
        assert_eq!(a["revision"],artifact::FIRST);
        assert_eq!(a["root"],world::ROOT);
        assert_eq!(a["eventType"],simulation::CLASS);
        assert_eq!(a["scopes"].as_array().unwrap().len(),6);
        assert_eq!(a["scopes"].as_array().unwrap().last().unwrap()["scope"],world::ROOT);
        let platform=a["scopes"].as_array().unwrap().iter().find(|scope|scope["scope"]==world::PLATFORM_SCOPE).unwrap();
        assert_eq!(platform["source"]["logical"]["repository"],P);
        assert_eq!(platform["source"]["contributor"]["repository"],C);
        assert_eq!(platform["source"]["contributor"]["revision"],contributor_revision());
        let golden=row_id(&a,"classes",world::GOLDEN);
        assert_eq!(golden["scope"],world::ROOT);
        assert_eq!(golden["parents"],json!([format!("{}/TrialCargo",world::EXPERIMENT_SCOPE)]));
        let manifest=format!("{}/manifest",world::ROOT);
        assert_eq!(row_id(&a,"entities",&manifest)["types"],json!([world::GOLDEN]));
        assert_eq!(a["instances"].as_array().unwrap().len(),2);
        for instance in [world::EAST,world::WEST]{
            assert_eq!(row_id(&a,"instances",instance)["entity"],manifest);
        }
        let relation=row_id(&a,"relationships",world::ASSIGNED);
        assert_eq!(relation["keys"],json!([["subject"]]));
        assert_eq!(relation["roles"].as_array().unwrap().len(),2);
        let facts=a["facts"].as_array().unwrap();
        assert_eq!(facts.len(),2);
        for (instance,rover) in [(world::EAST,"rover-east"),(world::WEST,"rover-west")]{
            let expected=[
                json!({"role":"object","participants":[{"kind":"entity","id":format!("{}/{rover}",world::WAREHOUSE_SCOPE)}]}),
                json!({"role":"subject","participants":[{"kind":"instance","id":instance}]})
            ];
            let fact=facts.iter().find(|fact|fact["assignments"]==json!(expected)).unwrap();
            assert_eq!(fact["scope"],world::ROOT);
            assert_eq!(fact["relationship"],world::ASSIGNED);
            let bytes=serde_json::to_vec(&[world::ROOT,instance,world::ASSIGNED,&format!("{}/{rover}",world::WAREHOUSE_SCOPE)]).unwrap();
            use sha2::{Digest as _,Sha384};
            assert_eq!(fact["id"],veoveo_types::Sha384Digest::from_bytes(Sha384::digest(bytes).into()).to_string());
        }
        assert_ne!(facts[0]["id"],facts[1]["id"]);
        assert_eq!(fixture.native.lock().unwrap().reads.iter().filter(|(_,_,path)|path.starts_with("retained-world/")).count(),14,"two complete six-file phases and direct contributor checks");
        assert_eq!(fixture.owner.lock().unwrap().reads.as_slice(),["run","run"]);
        // Native source and response identities are checked against current grants.
        let description=format!("ontology://descriptions/worlds/{}",world::A);
        let response=read(mesh,&description).await;
        assert_eq!(response["result"]["_meta"]["ai.veoveo/ontology"],json!({"revision":1}));
        let graph=contents(&response,&description);
        assert_eq!(graph["@id"],uri);
        assert_eq!(graph["@type"],json!(["http://www.w3.org/ns/prov#Entity"]));
        assert_eq!(graph["http://www.w3.org/ns/prov#wasDerivedFrom"][0]["@id"],simulation::EVIDENCE);
        let listed=mesh.request("ontology","resources/templates/list",json!({})).await;
        let template=listed["result"]["resourceTemplates"].as_array().unwrap().iter().find(|row|row["uriTemplate"]=="ontology://worlds/{run}").unwrap();
        assert!(template["_meta"]["ai.veoveo/ontology"].is_object());
        check_shape(&template["_meta"]["ai.veoveo/ontology"],&graph,&uri);
        let exact=mesh.call("ontology","resolve_concept",world_query(&a,json!({"kind":"term","term":world::GOLDEN}),Some(world::ROOT))).await;
        let concept=&exact["result"]["structuredContent"]["concept"];
        assert_eq!(concept["term"],world::GOLDEN);
        assert_eq!(concept["resource"],uri);
        assert_eq!(concept["scope"],world::ROOT);
        assert_eq!(concept["revision"],artifact::FIRST);
        let ambiguity=mesh.call("ontology","resolve_concept",world_query(&a,json!({"kind":"label","label":"Cargo"}),None)).await;
        assert_eq!(ambiguity["result"]["structuredContent"]["status"],"ambiguous");
        assert_eq!(ambiguity["result"]["structuredContent"]["choices"].as_array().unwrap().len(),2);
        let project=mesh.call("ontology","resolve_concept",world_query(&a,json!({"kind":"label","label":"Cargo"}),Some(world::PROJECT_SCOPE))).await;
        assert_eq!(project["result"]["structuredContent"]["concept"]["term"],format!("{}/ProjectCargo",world::PROJECT_SCOPE));
        let entity=mesh.call("ontology","resolve_concept",world_query(&a,json!({"kind":"label","label":"GoldenCargoManifest"}),None)).await;
        assert_eq!(entity["result"]["structuredContent"]["status"],"missing");

        fixture.native.lock().unwrap().reads.clear();
        fixture.owner.lock().unwrap().reads.clear();
        let absent_revision=mesh.call("ontology","resolve_concept",json!({"domain":a["domain"],"selector":{"kind":"label","label":"GoldenCargo"}})).await;
        assert_eq!(absent_revision["result"]["structuredContent"]["status"],"missing");
        assert!(fixture.owner.lock().unwrap().reads.is_empty());
        let ordinary=mesh.call("ontology","resolve_concept",json!({"selector":{"kind":"label","label":"GoldenCargo"}})).await;
        assert_eq!(ordinary["result"]["structuredContent"]["status"],"missing");
        assert!(!fixture.native.lock().unwrap().reads.iter().any(|(_,_,path)|path.starts_with("retained-world/")));
        let page=contents(&read(mesh,"ontology://domains?limit=50").await,"ontology://domains?limit=50");
        assert!(page["items"].as_array().unwrap().iter().all(|row|row["domain"]!=a["domain"]));

        let b_uri=world_uri(world::B);
        let b=contents(&read(mesh,&b_uri).await,&b_uri);
        assert_ne!(a["domain"],b["domain"]);
        assert_ne!(a["revision"],b["revision"]);
        assert_eq!(a["definition"],b["definition"]);
        assert_ne!(a["interpretation"],b["interpretation"]);
        assert_eq!(a["facts"],b["facts"]);
        let trial=format!("{}/TrialCargo",world::EXPERIMENT_SCOPE);
        assert_eq!(row_id(&a,"classes",&trial)["parents"],json!([format!("{}/ProjectCargo",world::PROJECT_SCOPE)]));
        assert_eq!(row_id(&b,"classes",&trial)["parents"],json!([format!("{}/Payload",world::PLATFORM_SCOPE)]));
        let mut wrong_revision=world_query(&a,json!({"kind":"label","label":"GoldenCargo"}),None);
        wrong_revision["revision"]=b["revision"].clone();
        fixture.native.lock().unwrap().reads.clear();
        let wrong=mesh.call("ontology","resolve_concept",wrong_revision).await;
        assert_eq!(wrong["result"]["structuredContent"]["status"],"missing");
        assert!(!fixture.native.lock().unwrap().reads.iter().any(|(_,_,path)|path.starts_with("retained-world/")));
        let foreign=mesh.call("ontology","resolve_concept",json!({
            "domain":format!("https://other.invalid/ontology/vocab/worlds/{}",world::A),
            "revision":a["revision"],"selector":{"kind":"label","label":"GoldenCargo"}
        })).await;
        assert_eq!(foreign["result"]["structuredContent"]["status"],"missing");
        assert_eq!(contents(&read(mesh,&uri).await,&uri),a);

        assert!(read(mesh,&world_uri(world::CONFLICT)).await["error"].is_object(),"conflicting functional role key");
        let mixed_uri=world_uri(world::MIXED_RUN);
        let mixed=contents(&read(mesh,&mixed_uri).await,&mixed_uri);
        assert_eq!(row_id(&mixed,"classes",world::OTHER_CARGO)["label"],"Cargo");
        let mixed_label=mesh.call("ontology","resolve_concept",world_query(&mixed,json!({"kind":"label","label":"Cargo"}),None)).await;
        assert!(denied(&mixed_label),"a matching non-SDK IRI cannot disappear from ambiguity");
        assert!(mixed_label.to_string().contains("outside the SDK vocabulary IRI profile"),"{mixed_label}");
        let representable=mesh.call("ontology","resolve_concept",world_query(&mixed,json!({"kind":"label","label":"Cargo"}),Some(world::PROJECT_SCOPE))).await;
        assert_eq!(representable["result"]["structuredContent"]["status"],"exact");

        fixture.native.lock().unwrap().contributor_granted=false;
        assert!(read(mesh,&uri).await["error"].is_object());
        assert!(read(mesh,&description).await["error"].is_object());
        assert!(denied(&mesh.call("ontology","resolve_concept",world_query(&a,json!({"kind":"term","term":world::GOLDEN}),None)).await));
        assert!(read(mesh,&concept_uri("term.md")).await["result"].is_object(),"ordinary definition stays usable");
        {
            let mut native=fixture.native.lock().unwrap();
            native.contributor_granted=true;
            native.withdraw_world_contributor_after_read=true;
        }
        assert!(read(mesh,&uri).await["error"].is_object(),"withdrawal between the two reads must fence result");
        {
            let mut native=fixture.native.lock().unwrap();
            native.withdraw_world_contributor_after_read=false;
            native.contributor_granted=true;
            native.wrong_contributor_bytes=true;
        }
        assert!(read(mesh,&uri).await["error"].is_object(),"contributor bytes must agree");
        fixture.native.lock().unwrap().wrong_contributor_bytes=false;
        {
            let mut owner=fixture.owner.lock().unwrap();
            owner.reads.clear();
            owner.change_world_after_first=true;
        }
        assert!(read(mesh,&uri).await["error"].is_object(),"changed native proof must fence the world");
        {
            let mut owner=fixture.owner.lock().unwrap();
            owner.change_world_after_first=false;
            owner.reads.clear();
            owner.producer_revision=simulation::ProducerRevision::ChangedAfterFirst;
        }
        assert!(read(mesh,&uri).await["error"].is_object(),"changed producer revision must fence the world");
        fixture.owner.lock().unwrap().producer_revision=simulation::ProducerRevision::Recorded;
        {
            let mut owner=fixture.owner.lock().unwrap();
            owner.change_world_after_first=false;
            owner.denied_run=true;
        }
        fixture.native.lock().unwrap().reads.clear();
        assert!(read(mesh,&uri).await["error"].is_object());
        assert!(!fixture.native.lock().unwrap().reads.iter().any(|(_,_,path)|path.starts_with("retained-world/")));
        {
            let mut owner=fixture.owner.lock().unwrap();
            owner.denied_run=false;
            owner.displaced_run=true;
        }
        assert!(read(mesh,&uri).await["error"].is_object());
        {
            let mut owner=fixture.owner.lock().unwrap();
            owner.displaced_run=false;
            owner.world_records.get_mut(world::A).unwrap().inputs.world.remove(world::PLATFORM_SCOPE);
        }
        assert!(read(mesh,&uri).await["error"].is_object(),"missing imported pin");
        {
            let mut owner=fixture.owner.lock().unwrap();
            owner.world_records=world::records();
            owner.world_records.get_mut(world::A).unwrap().inputs.world.insert(world::ORPHAN_SCOPE.into(),world::orphan());
        }
        assert!(read(mesh,&uri).await["error"].is_object(),"extra disconnected scope");
        fixture.owner.lock().unwrap().world_records=world::records();
        assert_eq!(contents(&read(mesh,&uri).await,&uri),a);
    }).await.expect("bounded synthetic retained world fixture");
}
