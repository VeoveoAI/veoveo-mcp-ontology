use super::*;
use axum::{
    Json, Router,
    extract::{Path as Params, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::json;
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use veoveo_hub_sdk::hosting::{
    Hosted,
    testing::{self, TestMesh},
};

#[test]
fn only_present_root_directories_are_declared() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path();
    std::fs::create_dir(path.join("other")).unwrap();
    assert!(directories(path).is_err());
    std::fs::create_dir(path.join("knowledge")).unwrap();
    assert_eq!(directories(path).unwrap(), [Root("knowledge")]);
    std::fs::write(path.join("skills"), "invalid").unwrap();
    assert!(directories(path).is_err());
    #[cfg(unix)]
    {
        std::fs::remove_file(path.join("skills")).unwrap();
        std::os::unix::fs::symlink(path.join("other"), path.join("skills")).unwrap();
        assert!(directories(path).is_err());
    }
}

const REPO: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const GUIDE: &str = "---\nname: navigation\ndescription: Find the course.\n---\n";
const NOTE: &str = "# Trail";
type Mode = Arc<AtomicU8>;
const ACTIVE: u8 = 0;
const REPLACED: u8 = 1;
const WITHDRAWN: u8 = 2;
const DENIED: u8 = 3;
const REVOKE_DURING_READ: u8 = 4;

async fn bindings(State(mode): State<Mode>) -> Response {
    let state = mode.load(Ordering::SeqCst);
    if state == WITHDRAWN {
        return Json(json!({"sources":[]})).into_response();
    }
    let revision = if state == REPLACED { "e" } else { "d" }.repeat(64);
    Json(json!({"sources":[{"id":REPO,"name":"Guides","server":"fleet","branch":"review","revision":revision,"deployment":"019a5b30-0000-7000-8000-000000000077","roots":["skills"]}]})).into_response()
}
async fn files(
    State(mode): State<Mode>,
    Params((repository, selector, path)): Params<(String, String, String)>,
) -> Response {
    let state = mode.load(Ordering::SeqCst);
    let revision = if state == REPLACED { "e" } else { "d" }.repeat(64);
    assert_eq!(repository, REPO);
    assert_eq!(selector, format!("@{revision}"));
    if state == DENIED {
        return StatusCode::FORBIDDEN.into_response();
    }
    let path = path.trim_end_matches('/');
    let folder = |entries| {
        Json(json!({"repository":repository,"branch":selector,"path":path,"entries":entries}))
            .into_response()
    };
    let mut response = match path {
        "skills" => folder(json!([{"name":"navigation","type":"directory","size":0}])),
        "skills/navigation" => folder(
            json!([{"name":"SKILL.md","type":"file","size":GUIDE.len()},{"name":"references","type":"directory","size":0}]),
        ),
        "skills/navigation/references" => {
            folder(json!([{"name":"route.md","type":"file","size":NOTE.len()}]))
        }
        "skills/navigation/SKILL.md" | "skills/navigation/references/route.md" => {
            if state == REVOKE_DURING_READ {
                mode.store(WITHDRAWN, Ordering::SeqCst);
            }
            (
                [(
                    header::CONTENT_LOCATION,
                    format!("/lore/repositories/{repository}/files/{selector}/{path}"),
                )],
                if path.ends_with("SKILL.md") {
                    GUIDE
                } else {
                    NOTE
                },
            )
                .into_response()
        }
        _ => panic!("unexpected read {path}"),
    };
    response
        .headers_mut()
        .insert("lore-revision", revision.parse().unwrap());
    response
}

#[tokio::test]
async fn content_mcp_rechecks_selection_and_native_access_for_each_skill_read() {
    veoveo_hub_sdk::tls::install().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    // Hub dispatches the shared skill route to this runner even though only
    // the second runner publishes a skills root.
    for root in [Root("scenarios"), Root("knowledge")] {
        std::fs::create_dir(tmp.path().join(root.0)).unwrap();
    }
    let declaration = initialize(
        ServerSlug::parse("fleet").unwrap(),
        &PublicDeployment::new("https://fleet.test").unwrap(),
        testing::deployment_id(),
        tmp.path(),
        true,
    )
    .unwrap();
    assert_eq!(declaration.endpoint.url().path(), "/fleet/mcp");
    let mode = Mode::default();
    let mut mesh = TestMesh::bind().await;
    mesh.hub_route(
        Router::new()
            .route("/lore/active-sources", get(bindings))
            .route(
                "/lore/repositories/{repository}/files/{selector}/{*path}",
                get(files),
            )
            .with_state(mode.clone()),
    );
    let calls = mesh.register_server(Provider::slug(), Content::routes().authorization());
    let domain = Content(Hub::new(mesh.base()).unwrap());
    mesh.serve(
        testing::for_domain::<Content>()
            .calls(calls)
            .handler(move || Hosted::new(domain.clone()))
            .build(),
    );
    let mesh = mesh.start();
    let declaration = mesh
        .request(
            "fleet",
            "resources/read",
            json!({"uri":"fleet://content/scenarios"}),
        )
        .await;
    assert_eq!(
        declaration["result"]["contents"][0]["uri"], "fleet://content/scenarios",
        "{declaration}"
    );
    let listed = mesh.request("fleet", "skills/list", json!({})).await;
    assert_eq!(listed["result"]["cacheScope"], "private", "{listed}");
    let address = listed["result"]["skills"][0]["uri"].as_str().unwrap();
    assert!(address.contains(&"d".repeat(64)));
    let nested = address.replace("SKILL.md", "references/route.md");
    assert_eq!(
        mesh.request("fleet", "skills/get", json!({"uri":address}))
            .await["result"]["skill"]["uri"],
        address
    );
    let read = mesh
        .request("fleet", "resources/read", json!({"uri":nested}))
        .await;
    assert_eq!(read["result"]["contents"][0]["uri"], nested, "{read}");
    for change in [REPLACED, WITHDRAWN, DENIED, REVOKE_DURING_READ] {
        mode.store(change, Ordering::SeqCst);
        let read = mesh
            .request("fleet", "resources/read", json!({"uri":nested}))
            .await;
        assert!(read["error"].is_object(), "{read}");
        assert!(
            mesh.request("fleet", "skills/get", json!({"uri":address}))
                .await["error"]
                .is_object()
        );
        let list = mesh.request("fleet", "skills/list", json!({})).await;
        if change == REPLACED {
            assert!(
                list["result"]["skills"][0]["uri"]
                    .as_str()
                    .unwrap()
                    .contains(&"e".repeat(64))
            );
        } else {
            assert_eq!(list["result"]["skills"], json!([]), "{list}");
        }
    }
    mode.store(ACTIVE, Ordering::SeqCst);
    assert_eq!(
        mesh.request("fleet", "skills/list", json!({})).await["result"]["skills"],
        listed["result"]["skills"]
    );
}

#[test]
fn factory_starter_has_one_valid_definition_and_one_scoped_skill() {
    use crate::contract::RelativePath;
    use veoveo_hub_sdk::skills::{ScopedSkill, SkillPackageId};
    let starter = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/content");
    assert_eq!(
        directories(&starter).unwrap(),
        [Root("knowledge"), Root("skills")]
    );
    let record = crate::okf::decode(
        &RelativePath::parse("delivery.md").unwrap(),
        &std::fs::read(starter.join("knowledge/delivery.md")).unwrap(),
        chrono::Utc::now(),
    )
    .unwrap()
    .unwrap();
    assert_eq!(record.title, "Delivery");
    assert_eq!(record.status, "stable");
    ScopedSkill::from_files(
        SkillPackageId::parse("example").unwrap(),
        "inspect-delivery",
        [(
            "SKILL.md".to_owned(),
            std::fs::read(starter.join("skills/inspect-delivery/SKILL.md")).unwrap(),
        )],
    )
    .unwrap();
}
