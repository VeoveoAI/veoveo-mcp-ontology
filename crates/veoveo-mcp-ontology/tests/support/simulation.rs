//! Synthetic native-owner replies exercise typed admission and proof binding.
//! These records do not establish that physical measurements took place.
use rmcp::{
    ErrorData, RoleServer,
    model::{Implementation, ServerConfig},
    service::RequestContext,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};
use veoveo_hub_sdk::{
    docs::ServerDocs,
    hosting::{
        DomainServer, Hosted, ReadCache, ResourceBuilder, RoutePolicy, Routes, hub_identity,
        testing::{self, TestMesh},
    },
    server_contract::{McpServerContract, McpServerSetup},
};
use veoveo_mcp_sim::api::{
    SimPermission, SimProvider, SimScope,
    evidence::{
        EvidenceLimit, ObservationEvidence, ReadObservationEvidence, ReadRunEvidence, RunEvidence,
    },
};
use veoveo_types::{ResourceScheme, ServerSlug};

pub const RUN: &str = "019a5b30-0000-7000-8000-000000001001";
pub const OTHER: &str = "019a5b30-0000-7000-8000-000000001002";
pub const POINT: &str = "run-abababababababababababababababab:1";
pub const OTHER_POINT: &str = "run-abababababababababababababababab:2";
pub const EVENT: &str =
    "sim://runs/019a5b30-0000-7000-8000-000000001001/events/run-abababababababababababababababab:1";
pub const EVIDENCE: &str = "sim://runs/019a5b30-0000-7000-8000-000000001001/evidence";
pub const CLASS: &str = "https://veoveo.ai/vocab/Delivery";
const SNAPSHOT: &str = "019a5b30-0000-7000-8000-000000001003";
const RECORDING: &str = "019a5b30-0000-7000-8000-000000001004";

#[derive(Clone, Copy, Default)]
pub enum ProducerRevision {
    #[default]
    Recorded,
    Standalone,
    AbsentWithoutLimit,
    PresentWithLimit,
    ChangedAfterFirst,
}

// A separate typed reply set for the multi-citation proposal. The ordinary
// one-record controls above retain their original exact behavior.
pub const THIRD: &str = "019a5b30-0000-7000-8000-000000001005";
const EAST: &str = "run-cdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd:2";
const DETOUR_EAST: &str = "run-efefefefefefefefefefefefefefefef:2";
const WEST_REPORT: &str = "019a5b30-0000-7000-8000-000000000003";

pub struct CitationBatch {
    replies: BTreeMap<String, Value>,
    pub reads: Vec<String>,
    pub delay: Duration,
    pub denied: Option<String>,
    pub withdraw_after_first: Option<String>,
    pub change_after_first: Option<String>,
    pub displaced: Option<String>,
}

fn observation_uri(run: &str, point: &str) -> String {
    format!("sim://runs/{run}/events/{point}")
}

impl CitationBatch {
    /// The two history records and their own east events, and a separately
    /// selected west origin. Each response has its own exact native subject.
    pub fn fixture() -> (Self, [String; 5]) {
        let addresses = [
            observation_uri(RUN, POINT),
            format!("sim://runs/{THIRD}/evidence"),
            format!("sim://runs/{OTHER}/evidence"),
            observation_uri(OTHER, EAST),
            observation_uri(THIRD, DETOUR_EAST),
        ];
        let mut replies = BTreeMap::new();
        for (run, point, entity, tick, report) in [
            (RUN, POINT, "rover-west", 309, WEST_REPORT),
            (OTHER, EAST, "rover-east", 348, super::artifact::FIRST),
            (
                THIRD,
                DETOUR_EAST,
                "rover-east",
                449,
                super::artifact::SECOND,
            ),
        ] {
            let mut bound = member();
            bound["task"] = json!(run);
            bound["report"]["artifact"] = json!(report);
            let origin = json!({"originTask":run,"eventRef":format!("runs/{run}/observation/{entity}"),"point":point});
            let observation = json!({
                "origin":origin,"meaning":meaning(),"definitionSource":source(),
                "entity":entity,"tick":tick,"receipt":{"synthetic":true},"member":bound
            });
            replies.insert(observation_uri(run, point), observation);
            if run != RUN {
                let mut evidence = run_value();
                evidence["run"] = json!(run);
                evidence["report"] = bound["report"].clone();
                evidence["historyMembers"] = json!([bound]);
                evidence["history"]["historyTask"] = json!(run);
                evidence["history"]["sources"][0]["task"] = json!(run);
                evidence["history"]["sources"][0]["report"] = json!(report);
                evidence["history"]["events"] = json!([origin]);
                evidence["point"] = json!(point);
                evidence["lastTick"] = json!(tick);
                replies.insert(format!("sim://runs/{run}/evidence"), evidence);
            }
        }
        (
            Self {
                replies,
                reads: Vec::new(),
                delay: Duration::ZERO,
                denied: None,
                withdraw_after_first: None,
                change_after_first: None,
                displaced: None,
            },
            addresses,
        )
    }

    fn read(&mut self, address: &str) -> Option<(Value, Duration, bool)> {
        let mut reply = self.replies.get(address)?.clone();
        let repeated = self.reads.iter().any(|read| read == address);
        self.reads.push(address.to_owned());
        let denied = self.denied.as_deref() == Some(address)
            || (repeated && self.withdraw_after_first.as_deref() == Some(address));
        if repeated && self.change_after_first.as_deref() == Some(address) {
            // Same admitted subject and visible projection, different exact
            // native receipt. Only the private evidence stamp detects it.
            reply["receipt"]["syntheticGeneration"] = json!(1);
        }
        if self.displaced.as_deref() == Some(address) {
            if let Some(origin) = reply.get_mut("origin") {
                origin["point"] = json!(OTHER_POINT);
            } else {
                reply["run"] = json!(RUN);
            }
        }
        Some((reply, self.delay, denied))
    }
}

#[derive(Default)]
pub struct State {
    pub citations: Option<CitationBatch>,
    pub denied_event: bool,
    pub event_internal_error: bool,
    pub event_class: Option<String>,
    pub denied_run: bool,
    /// Fail after this many successful run reads, within a controlled test.
    pub run_internal_error_after: Option<usize>,
    pub displaced_event: bool,
    pub displaced_run: bool,
    pub change_after_first: bool,
    pub event_delay: Duration,
    pub reads: Vec<String>,
    pub world_records: BTreeMap<String, RunEvidence>,
    pub change_world_after_first: bool,
    pub producer_revision: ProducerRevision,
}
#[derive(Clone, Default)]
struct Owner {
    state: Arc<Mutex<State>>,
}
struct Contract;
impl McpServerContract for Contract {
    type Server = Owner;
    type Provider = SimProvider;
    type Scope = SimScope;
    fn scheme() -> ResourceScheme {
        ResourceScheme::parse("sim").unwrap()
    }
    fn scopes() -> &'static [SimScope] {
        <SimScope as veoveo_types::Vocabulary>::ALL
    }
    fn documents() -> &'static ServerDocs {
        static DOCS: LazyLock<ServerDocs> = LazyLock::new(|| {
            ServerDocs::new(ServerSlug::parse("sim").unwrap())
                .with_doc("agents", "Agents", "# Synthetic simulation evidence")
                .with_doc("design", "Design", "# Evidence binding tests only")
        });
        &DOCS
    }
    fn server_config() -> ServerConfig {
        let mut config = ServerConfig::default();
        config.server_info = Implementation::new("sim", "1");
        config
    }
}
impl DomainServer for Owner {
    type Contract = Contract;
    fn setup() -> &'static McpServerSetup<Contract> {
        static SETUP: LazyLock<McpServerSetup<Contract>> =
            LazyLock::new(|| McpServerSetup::new().unwrap());
        &SETUP
    }
    fn routes() -> &'static Routes<Self> {
        static ROUTES: LazyLock<Routes<Owner>> = LazyLock::new(|| {
            let policy = RoutePolicy::permission(SimPermission::RunsRead).unwrap();
            Routes::builder(policy.clone())
                .template::<ReadRunEvidence, _, _>(
                    ResourceBuilder::new("Synthetic run evidence")
                        .policy(policy.clone())
                        .cache(ReadCache::NoStore)
                        .reader(read_run),
                )
                .template::<ReadObservationEvidence, _, _>(
                    ResourceBuilder::new("Synthetic observation evidence")
                        .policy(policy)
                        .cache(ReadCache::NoStore)
                        .reader(read_event),
                )
                .build()
        });
        &ROUTES
    }
}

fn sha384(byte: &str) -> String {
    format!("sha384:{}", byte.repeat(48))
}
fn source() -> Value {
    let identity = json!({"repository":"ab".repeat(16),"revision":"cd".repeat(32),"path":"private-fixture/world.jsonld"});
    json!({"logical":identity,"contributor":identity,"digest":sha384("ab"),"bytes":100})
}
fn meaning() -> Value {
    json!({"eventType":CLASS,"label":"Delivery","definition":sha384("ab"),"interpretation":sha384("cd")})
}
fn member() -> Value {
    json!({"task":RUN,
        "report":{"artifact":super::artifact::FIRST,"sha256":"aa".repeat(32),"bytes":1000},
        "snapshot":{"artifact":SNAPSHOT,"sha256":"bb".repeat(32),"bytes":2000}})
}
fn event_origin(point: &str) -> Value {
    json!({"originTask":RUN,"eventRef":format!("runs/{RUN}/observation/rover-east"),"point":point})
}
fn unavailable() -> ErrorData {
    ErrorData::resource_not_found("Unavailable", None)
}
async fn read_event(
    owner: Owner,
    request: ReadObservationEvidence,
    context: RequestContext<RoleServer>,
) -> Result<ObservationEvidence, ErrorData> {
    hub_identity(&context)?;
    let selected = owner
        .state
        .lock()
        .unwrap()
        .citations
        .as_mut()
        .and_then(|batch| batch.read(&observation_uri(&request.run.to_string(), &request.point)));
    if let Some((reply, delay, denied)) = selected {
        tokio::time::sleep(delay).await;
        if denied {
            return Err(unavailable());
        }
        return Ok(serde_json::from_value(reply).unwrap());
    }
    assert_eq!(request.run.to_string(), RUN);
    assert!(matches!(request.point.as_str(), POINT | OTHER_POINT));
    let (denied, displaced, internal, generation, delay, event_class) = {
        let mut state = owner.state.lock().unwrap();
        state.reads.push(request.point.clone());
        let repeated = state
            .reads
            .iter()
            .filter(|point| point.as_str() == POINT)
            .count()
            > 1;
        (
            state.denied_event,
            state.displaced_event,
            state.event_internal_error,
            if state.change_after_first && repeated {
                1
            } else {
                0
            },
            state.event_delay,
            state.event_class.clone(),
        )
    };
    if request.point == OTHER_POINT {
        return Err(unavailable());
    }
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
    if denied {
        return Err(unavailable());
    }
    if internal {
        return Err(ErrorData::internal_error(
            "private synthetic observation failure",
            None,
        ));
    }
    let point = if displaced { OTHER_POINT } else { POINT };
    let mut meaning = meaning();
    if let Some(event_class) = event_class {
        meaning["eventType"] = json!(event_class);
    }
    Ok(serde_json::from_value(json!({
        "origin":event_origin(point),"meaning":meaning,"definitionSource":source(),
        "entity":"rover-east","tick":7,"receipt":{"privateFixtureGeneration":generation},
        "member":member()
    }))
    .unwrap())
}
async fn read_run(
    owner: Owner,
    request: ReadRunEvidence,
    context: RequestContext<RoleServer>,
) -> Result<RunEvidence, ErrorData> {
    hub_identity(&context)?;
    let id = request.run.to_string();
    let selected = owner
        .state
        .lock()
        .unwrap()
        .citations
        .as_mut()
        .and_then(|batch| batch.read(&format!("sim://runs/{id}/evidence")));
    if let Some((reply, delay, denied)) = selected {
        tokio::time::sleep(delay).await;
        if denied {
            return Err(unavailable());
        }
        return Ok(serde_json::from_value(reply).unwrap());
    }
    let (denied, displaced, internal, record, changed, producer_revision, repeated) = {
        let mut state = owner.state.lock().unwrap();
        let record = state.world_records.get(&id).cloned();
        if record.is_none() {
            assert_eq!(id, RUN);
        }
        state.reads.push("run".into());
        let count = state
            .reads
            .iter()
            .filter(|read| read.as_str() == "run")
            .count();
        let repeated = count > 1;
        (
            state.denied_run,
            state.displaced_run,
            state
                .run_internal_error_after
                .is_some_and(|after| count > after),
            record,
            state.change_world_after_first && repeated,
            state.producer_revision,
            repeated,
        )
    };
    if denied {
        return Err(unavailable());
    }
    if internal {
        return Err(ErrorData::internal_error(
            "private synthetic run failure",
            None,
        ));
    }
    let mut evidence = record.unwrap_or_else(|| serde_json::from_value(run_value()).unwrap());
    if displaced {
        evidence.run = veoveo_types::TaskId::parse(if id == RUN { OTHER } else { RUN }).unwrap();
    }
    if changed {
        evidence.inputs.script_digest = veoveo_types::Sha384Digest::from_bytes([5; 48]);
    }
    match producer_revision {
        ProducerRevision::Recorded => {}
        ProducerRevision::Standalone => {
            evidence.server_source_revision = None;
            evidence
                .limits
                .push(EvidenceLimit::MissingServerSourceRevision);
        }
        ProducerRevision::AbsentWithoutLimit => evidence.server_source_revision = None,
        ProducerRevision::PresentWithLimit => evidence
            .limits
            .push(EvidenceLimit::MissingServerSourceRevision),
        ProducerRevision::ChangedAfterFirst => {
            if repeated {
                evidence.server_source_revision = Some("56".repeat(32).try_into().unwrap());
            }
        }
    }
    Ok(evidence)
}

pub fn run_value() -> Value {
    let bound = member();
    let input = json!({"sha256":"dd".repeat(32),"source":source()});
    json!({
        "run":RUN,"report":bound["report"],
        "recording":{"artifact":RECORDING,"sha256":"cc".repeat(32),"bytes":3000},
        "snapshot":bound["snapshot"],"historyMembers":[bound],
        "history":{"meaning":meaning(),"definitionSource":source(),"historyTask":RUN,
            "sources":[{"task":RUN,"report":super::artifact::FIRST,"reportSha256":"aa".repeat(32),
                "snapshot":SNAPSHOT,"snapshotSha256":"bb".repeat(32)}],
            "events":[event_origin(POINT)]},
        "point":POINT,"lastTick":7,"fork":null,"rerunPredecessor":null,"execution":"background",
        "simPackageVersion":"0.1.0","serverSourceRevision":"12".repeat(32),"axionomyRevision":"ef".repeat(20),"continuationId":null,
        "inputs":{"scenario":input,"scriptDigest":sha384("ef"),
            "script":{"engineRevision":"fixture","profile":{"name":"fixture","imports":"disabled","phases":{},"mutuallyExclusive":[],"effects":[]},
                "interfaceDigest":sha384("12"),"sourceDigest":sha384("34")},
            "modules":{},"setup":[],"models":[{"entity":"rover-east","input":input}],
            "visuals":[],"groundSha256":null,"world":{"https://example.invalid/fixture":source()},"economy":input},
        "limits":["missingContinuationFingerprint"]
    })
}
pub fn serve(mesh: &mut TestMesh) -> Arc<Mutex<State>> {
    let owner = Owner::default();
    let state = owner.state.clone();
    mesh.register_server(
        ServerSlug::parse("sim").unwrap(),
        Owner::routes().authorization(),
    );
    mesh.serve(
        testing::for_domain::<Owner>()
            .handler(move || Hosted::new(owner.clone()))
            .build(),
    );
    state
}
