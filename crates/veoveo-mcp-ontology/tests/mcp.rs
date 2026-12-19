//! Synthetic native Lore responses and synthetic constant vectors exercise
//! caller-bound file reads, the real hosted SDK roles and explicit revision review.
#[path = "support/artifact.rs"]
mod artifact;
#[path = "support/embedding.rs"]
mod embedding;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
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
    opted: bool,
    root_granted: bool,
    contributor_granted: bool,
    wrong_contributor_bytes: bool,
    wrong_revision: bool,
    wrong_listing: bool,
    move_after_read: bool,
    moved: bool,
    reads: Vec<(String, String, String)>,
}
impl Default for NativeState {
    fn default() -> Self {
        Self {
            opted: true,
            root_granted: true,
            contributor_granted: true,
            wrong_contributor_bytes: false,
            wrong_revision: false,
            wrong_listing: false,
            move_after_read: false,
            moved: false,
            reads: vec![],
        }
    }
}
type Shared = Arc<Mutex<NativeState>>;
fn row(id: &str, label: &str) -> Value {
    json!({"id":id,"name":label,"access":"read","defaultBranch":"published",
        "matchedMetadata":{"key":"veoveo.ontology","text":"true"}})
}
async fn domains(
    State(state): State<Shared>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    if query.get("metadataKey").map(String::as_str) != Some("veoveo.ontology")
        || query.get("metadataText").map(String::as_str) != Some("true")
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let state = state.lock().unwrap();
    let mut entries = vec![row(Q, "Independent definitions")];
    if state.opted && state.root_granted {
        entries.push(row(P, "Publisher definitions"));
    }
    Json(json!({"repositories":entries,"metadataFilter":{"key":"veoveo.ontology","text":"true"}}))
        .into_response()
}
async fn branches(State(state): State<Shared>, Path(repository): Path<String>) -> Response {
    let state = state.lock().unwrap();
    if repository == P && !state.root_granted {
        return StatusCode::NOT_FOUND.into_response();
    }
    let tip = if repository == P && state.moved {
        next_revision()
    } else {
        revision()
    };
    Json(json!({"repository":repository,"branches":[{"name":"published","latest":tip}]}))
        .into_response()
}
fn corpus(repository: &str, selector: &str) -> BTreeMap<&'static str, &'static str> {
    if repository == Q {
        return BTreeMap::from([
            (
                "other.md",
                "---\ntype: Concept\ntitle: Delivery\n---\nIndependent meaning.",
            ),
            (
                "other-asset.md",
                "---\ntype: Reference\nsources: {resource: 'artifact://artifacts/019a5b30-0000-7000-8000-000000000002'}\n---\nShared owner and independent scope.",
            ),
        ]);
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
        let mut entries = corpus(&repository, &selector)
            .iter()
            .map(|(name, bytes)| json!({"name":name,"type":"file","size":bytes.len()}))
            .collect::<Vec<_>>();
        if repository == P {
            entries.push(json!({"name":"evidence","type":"link","size":0}));
        }
        return directory(&repository, &selector, path, entries, &state);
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
    let content = corpus(&repository, &selector);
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
fn contents(answer: &Value, uri: &str) -> Value {
    let result = &answer["result"];
    assert_eq!(result["contents"][0]["uri"], uri, "{answer}");
    assert_eq!(result["ttlMs"], 0);
    assert_eq!(result["cacheScope"], "private");
    serde_json::from_str(result["contents"][0]["text"].as_str().unwrap()).unwrap()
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
        mesh.hub_route(Router::new().route("/lore/repositories",get(domains))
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
        let templates=mesh.request("ontology","resources/templates/list",json!({})).await;
        let record_template=templates["result"]["resourceTemplates"].as_array().unwrap().iter()
            .find(|entry|entry["uriTemplate"]=="ontology://concepts/{repository}/{revision}/{root_key}/{+path}").unwrap();
        assert_eq!(record_template["_meta"]["ai.veoveo/knowledge"]["collection"],"ontology.concepts");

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
        let current_uri=format!("ontology://domains/{P}");
        let current=contents(&read(&mesh,&current_uri).await,&current_uri);
        assert_eq!(current["defaultBranch"],"published");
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
        assert_eq!(description["http://www.w3.org/ns/prov#wasDerivedFrom"].as_array().unwrap().len(),2);
        let described=item(current,"asset-description.md")["concept"]["resource"].as_str().unwrap();
        let described_graph=described.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let described_graph=contents(&read(&mesh,&described_graph).await,&described_graph);
        assert!(described_graph.get("http://www.w3.org/ns/prov#wasDerivedFrom").is_none(),"the top-level resource names the subject's asset, it does not derive a claim");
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
        assert_eq!(compared["currentDefault"]["revision"],revision());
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
        assert_eq!(description["http://www.w3.org/ns/prov#wasDerivedFrom"][0]["@id"],artifact_proof["resource"]);
        let feedback_uri=artifact_uri.replace(&revision(),&next_revision()).replace("artifact.md","feedback.md");
        native.lock().unwrap().reads.clear();
        let feedback_record=contents(&read(&mesh,&feedback_uri).await,&feedback_uri);
        assert_eq!(feedback_record["describedResource"]["resource"],artifact_uri);
        assert!(read(&mesh,&feedback_uri.replace("feedback.md","revision-cycle.md")).await["error"].is_object());
        assert!(!native.lock().unwrap().reads.iter().any(|(_,_,path)|path.ends_with("unrelated.md")),"historical dependencies do not open unrelated files");
        let feedback_desc=feedback_uri.replacen("ontology://concepts/","ontology://descriptions/concepts/",1);
        let description=contents(&read(&mesh,&feedback_desc).await,&feedback_desc);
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

        native.lock().unwrap().opted=false;
        assert!(read(&mesh,&current_uri).await["error"].is_object());
        assert_eq!(contents(&read(&mesh,uri).await,uri)["summary"]["concept"]["resource"],uri);
        let unpublished=mesh.call("ontology","prepare_concept",json!({"base":selection,"branch":{"kind":"working_branch","branch":"published"},"path":"unpublished-draft.md","change":"create","kind":"Hypothesis","title":"Unpublished draft","body":"Proposed test.","sources":[]})).await;
        assert_eq!(unpublished["result"]["structuredContent"]["baseTip"]["branch"],"published","{unpublished}");
        let compared=mesh.call("ontology","compare_concept",json!({"base":selection,"proposedRevision":next_revision(),"path":"term.md"})).await;
        assert!(compared["result"]["structuredContent"]["currentDefault"].is_null());assert!(compared["result"]["structuredContent"]["after"].is_object());
        native.lock().unwrap().opted=true;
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
        mesh.hub_route(Router::new().route("/lore/repositories",get(domains))
            .route("/lore/repositories/{repository}/branches",get(branches))
            .route("/lore/repositories/{repository}/files/{selector}/{*path}",get(file)).with_state(native));
        let calls=mesh.register(AUTHORIZATION.clone());
        let domain=OntologyMcp::new(Hub::new(mesh.base()).unwrap()).unwrap();
        mesh.serve(testing::for_domain::<OntologyMcp>().calls(calls).handler(move||Hosted::new(domain.clone())).build());
        let mesh=mesh.granting([OntologyPermission::ConceptsRead.name(),PermissionName::parse("embedding.embeddings.create").unwrap(),veoveo_mcp_artifact::contract::ArtifactPermission::ArtifactsRead.name()]).start();
        let clock=std::time::Instant::now();let uri=format!("ontology://domains/{P}");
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
        // Q comes first and shares SECOND with P. One request serves both
        // publishers. The cumulative allowance bounds FIRST's later read.
        assert_eq!(owner.lock().unwrap().reads.as_slice(),[artifact::SECOND,artifact::FIRST]);
        // A scoped caller may rank the available selection but is told that
        // its view is incomplete. The second phase reopens the same evidence.
        owner.lock().unwrap().reads.clear();
        let scoped=mesh.call("ontology","search_domain",json!({"selection":{"repository":P,"revision":revision(),"root":ROOT},"query":{"parts":[{"type":"text","text":"Delivery"}],"limit":3}})).await;
        assert_eq!(scoped["result"]["structuredContent"]["incomplete"],true,"{scoped}");
        assert_eq!(owner.lock().unwrap().reads.as_slice(),[artifact::FIRST,artifact::SECOND,artifact::FIRST,artifact::SECOND]);
    }).await.expect("bounded synthetic slow provider fixture");
}

#[tokio::test]
async fn no_artifact_delegation_does_not_withhold_independent_definitions() {
    veoveo_hub_sdk::tls::install().unwrap();
    let native: Shared = Arc::default();
    let mut mesh = TestMesh::bind().await;
    let _texts = embedding::serve(&mut mesh);
    let owner = artifact::serve(&mut mesh);
    mesh.hub_route(
        Router::new()
            .route("/lore/repositories", get(domains))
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
    let uri = format!("ontology://domains/{P}");
    let result = contents(&read(&mesh, &uri).await, &uri);
    let bundle = &result["bundle"];
    assert!(has(bundle, "term.md"));
    assert!(!has(bundle, "artifact.md"));
    assert!(!has(bundle, "artifact-child.md"));
    // The SDK test mesh reports this provider-level unsuccessful call as
    // CallError::Transport. An incomplete view carries no per-object denial or
    // inferred source count. The caller's independent local definitions stay.
    assert_eq!(bundle["incomplete"], true);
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
