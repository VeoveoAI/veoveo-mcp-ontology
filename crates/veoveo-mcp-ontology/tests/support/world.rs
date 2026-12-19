//! Synthetic RunEvidence identities over independently authored JSON-LD bytes.
//! The real Core reader composes this fixture. No native execution is claimed.
use serde_json::{Value, json};
use sha2::{Digest as _, Sha384};
use std::collections::BTreeMap;
use veoveo_mcp_sim::api::evidence::RunEvidence;
use veoveo_types::Sha384Digest;

const PLATFORM: &str = include_str!("../fixtures/retained-world/base/scoped-platform.jsonld");
const PROJECT: &str = include_str!("../fixtures/retained-world/base/scoped-project.jsonld");
const EXPERIMENT: &str = include_str!("../fixtures/retained-world/base/scoped-experiment.jsonld");
const RUN: &str = include_str!("../fixtures/retained-world/base/scoped-run.jsonld");
const PHYSICAL: &str = include_str!("../fixtures/retained-world/base/physical-world.jsonld");
const WAREHOUSE: &str = include_str!("../fixtures/retained-world/base/warehouse-world.jsonld");
const ALTERNATIVE: &str =
    include_str!("../fixtures/retained-world/alternative/scoped-experiment.jsonld");
const CONFLICTING: &str = include_str!("../fixtures/retained-world/conflicting/scoped-run.jsonld");
const MIXED: &str = include_str!("../fixtures/retained-world/mixed/scoped-experiment.jsonld");

const ORPHAN: &str = r#"[{"@id":"https://example.invalid/veoveo-scopes/orphan","@type":["http://www.w3.org/2002/07/owl#Ontology"]}]"#;
pub const ORPHAN_SCOPE: &str = "https://example.invalid/veoveo-scopes/orphan";

pub const A: &str = super::simulation::RUN;
pub const B: &str = super::simulation::OTHER;
pub const CONFLICT: &str = "019a5b30-0000-7000-8000-000000001005";
pub const MIXED_RUN: &str = "019a5b30-0000-7000-8000-000000001006";
pub const ROOT: &str = "https://example.invalid/veoveo-scopes/run";
pub const PLATFORM_SCOPE: &str = "https://example.invalid/veoveo-scopes/platform";
pub const PROJECT_SCOPE: &str = "https://example.invalid/veoveo-scopes/project";
pub const EXPERIMENT_SCOPE: &str = "https://example.invalid/veoveo-scopes/experiment";
pub const GOLDEN: &str = "https://example.invalid/veoveo-scopes/run/GoldenCargo";
pub const EAST: &str = "https://example.invalid/veoveo-scopes/run/GoldenCargoEast";
pub const WEST: &str = "https://example.invalid/veoveo-scopes/run/GoldenCargoWest";
pub const ASSIGNED: &str = "https://example.invalid/veoveo-scopes/run/assignedRover";
pub const OTHER_CARGO: &str = "urn:veoveo:fixture:other-cargo";
pub const WAREHOUSE_SCOPE: &str = "https://veoveo.ai/vocab/WarehouseWorld";

fn conflicting_revision() -> String {
    "1".repeat(64)
}
fn mixed_revision() -> String {
    "2".repeat(64)
}

fn scopes(revision: &str) -> [(&'static str, &'static str, &'static str); 6] {
    [
        (PLATFORM_SCOPE, "scoped-platform.jsonld", PLATFORM),
        (PROJECT_SCOPE, "scoped-project.jsonld", PROJECT),
        (
            EXPERIMENT_SCOPE,
            "scoped-experiment.jsonld",
            if revision == super::next_revision() {
                ALTERNATIVE
            } else if revision == mixed_revision() {
                MIXED
            } else {
                EXPERIMENT
            },
        ),
        (
            ROOT,
            "scoped-run.jsonld",
            if revision == conflicting_revision() {
                CONFLICTING
            } else {
                RUN
            },
        ),
        (
            "https://veoveo.ai/vocab/PhysicalWorld",
            "physical-world.jsonld",
            PHYSICAL,
        ),
        (WAREHOUSE_SCOPE, "warehouse-world.jsonld", WAREHOUSE),
    ]
}

/// Serve only the known exact files in this synthetic source namespace.
pub fn body(revision: &str, path: &str) -> Option<&'static str> {
    if ![
        super::revision(),
        super::next_revision(),
        conflicting_revision(),
        mixed_revision(),
    ]
    .iter()
    .any(|candidate| candidate == revision)
    {
        return None;
    }
    let name = path.strip_prefix("retained-world/")?;
    if name == "orphan.jsonld" {
        return Some(ORPHAN);
    }
    scopes(revision)
        .into_iter()
        .find(|(_, file, _)| file == &name)
        .map(|(_, _, body)| body)
}

pub fn platform_body() -> &'static str {
    PLATFORM
}

fn source_receipts(revision: &str) -> BTreeMap<&'static str, Value> {
    scopes(revision).into_iter().map(|(scope,name,body)|{
        let logical=json!({"repository":super::P,"revision":revision,"path":format!("retained-world/{name}")});
        let contributor=if scope==PLATFORM_SCOPE{
            json!({"repository":super::C,"revision":super::contributor_revision(),"path":"retained-world/platform.jsonld"})
        }else{logical.clone()};
        (scope,json!({
            "logical":logical,"contributor":contributor,
            "bytes":body.len(),"digest":Sha384Digest::from_bytes(Sha384::digest(body.as_bytes()).into())
        }))
    }).collect()
}

pub fn orphan() -> veoveo_mcp_sim::api::NativeSourceReceipt {
    let identity = json!({"repository":super::P,"revision":super::revision(),"path":"retained-world/orphan.jsonld"});
    serde_json::from_value(json!({"logical":identity,"contributor":identity,
        "bytes":ORPHAN.len(),"digest":Sha384Digest::from_bytes(Sha384::digest(ORPHAN.as_bytes()).into())
    })).unwrap()
}

pub fn records() -> BTreeMap<String, RunEvidence> {
    [
        (A, super::revision(), super::artifact::FIRST),
        (B, super::next_revision(), super::artifact::SECOND),
        (
            CONFLICT,
            conflicting_revision(),
            "019a5b30-0000-7000-8000-000000001007",
        ),
        (
            MIXED_RUN,
            mixed_revision(),
            "019a5b30-0000-7000-8000-000000001008",
        ),
    ]
    .into_iter()
    .map(|(run, revision, report)| {
        let mut evidence = super::simulation::run_value();
        // Different synthetic native reporting builds can produce A and B.
        // These are independent of the retained world source revisions.
        if run == B {
            evidence["serverSourceRevision"] = json!("34".repeat(32));
        }
        let world = source_receipts(&revision);
        evidence["run"] = json!(run);
        evidence["report"]["artifact"] = json!(report);
        evidence["historyMembers"][0]["task"] = json!(run);
        evidence["historyMembers"][0]["report"]["artifact"] = json!(report);
        evidence["history"]["historyTask"] = json!(run);
        evidence["history"]["sources"][0]["task"] = json!(run);
        evidence["history"]["sources"][0]["report"] = json!(report);
        evidence["history"]["events"][0]["originTask"] = json!(run);
        evidence["history"]["events"][0]["eventRef"] =
            json!(format!("runs/{run}/observation/rover-east"));
        evidence["history"]["definitionSource"] = world[WAREHOUSE_SCOPE].clone();
        evidence["history"]["meaning"]["definition"] = world[WAREHOUSE_SCOPE]["digest"].clone();
        // A synthetic owner's evolving interpretation identifies the tested
        // receipt set. Only the Core decode/compose is exercised as real logic.
        let stamp =
            Sha384Digest::from_bytes(Sha384::digest(serde_json::to_vec(&world).unwrap()).into());
        evidence["history"]["meaning"]["interpretation"] = json!(stamp);
        evidence["inputs"]["world"] = json!(world);
        (run.to_owned(), serde_json::from_value(evidence).unwrap())
    })
    .collect()
}
