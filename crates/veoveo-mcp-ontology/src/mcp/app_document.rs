//! A self-contained App with the shared Hub UI bridge.
use veoveo_hub_sdk::apps::AppHtml;

const DOCUMENT: &str = include_str!("../../assets/review.html");
const SCRIPT_MARK: &str = "/*APP_SCRIPT*/";
const SOURCES: &str = include_str!("../../assets/sources.js");
const STYLE: &str = include_str!("../../assets/sources.css");

pub(super) fn document() -> std::io::Result<AppHtml> {
    AppHtml::new(
        DOCUMENT
            .replacen(SCRIPT_MARK, veoveo_hub_ui::APP_SCRIPT, 1)
            .replacen("/*SOURCES_JS*/", SOURCES, 1)
            .replacen("/*SOURCES_CSS*/", STYLE, 1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn directory_filters_keep_coverage_and_cannot_renew_current_hits() {
        let (_, directory) = DOCUMENT.split_once("function renderDomains()").unwrap();
        let (render, _) = directory.split_once("function emptyState(").unwrap();
        let setup = r#"
const assert=require("node:assert/strict");
const elements=new Map(),actions={},calls=[],timers=new Map();
const node=(_,text="")=>({
  textContent:text,children:[],value:"",addEventListener(){},setAttribute(){},
  append(...nodes){this.children.push(...nodes);for(const n of nodes)this.textContent+=n.textContent;},
  replaceChildren(...nodes){this.textContent="";this.children=[];this.append(...nodes);}
});
const $=id=>{if(!elements.has(id))elements.set(id,node());return elements.get(id)};
const button=()=>node(), localAction=(id,fn)=>actions[id]=fn;
const call=(name,args)=>new Promise(resolve=>calls.push({name,args,resolve}));
const setTimeout=(fn,ms)=>{timers.set(fn,ms);return fn},clearTimeout=id=>timers.delete(id);
const domainRows=[{owner:"ontology://domains/one",label:"First"}],previous=[];
const domainOwner=()=>domainRows[0].owner;
const nativeConceptParts=()=>({selection:{revision:"candidate"}});
const initialized=true,nextCursor=null,currentMode=false;
let publisherButtons=new Map();
"#;
        let checks = r#"
(async()=>{
  coverageIncomplete=true;publisherCards();renderDomains();
  for(const q of ["fir","other",""]){
    $("source-filter").value=q;filterSources();
    assert.match($("publisher-status").textContent,/Discovery incomplete/);
    assert.equal($("source-publishers").children[0].hidden,q==="other");
  }
  assert.match($("domain-count").textContent,/Discovery incomplete/);
  coverageIncomplete=false;publisherCards();renderDomains();
  for(const id of ["publisher-status","domain-count"])
    assert.doesNotMatch($(id).textContent,/incomplete/);
  assert.equal(calls.length,0);

  $("source-filter").value="first";
  const search=actions["find-sources"];
  const answer=title=>({hits:[{title,collection:"ontology.concepts",uri:"test"}]});
  const pending=search(),latest=search();
  calls[1].resolve(answer("Latest"));await latest;
  calls[0].resolve(answer("Stale"));await pending;
  assert.match($("term-hits").textContent,/Latest/);
  const [expire,ms]=[...timers][0];assert.equal(ms,60000);
  const again=search();
  calls[2].resolve(answer("Replacement"));await again;
  expire();
  assert.match($("term-hits").textContent,/Replacement/);
  assert.equal(timers.size,1);
  publisherCards();
  [...timers.keys()][0]();
  assert.equal($("term-hits").children.length,0);
  assert.match($("term-status").textContent,/again/);
  assert.equal($("source-filter").value,"first");
  assert.equal(calls.length,3);
  assert.ok(calls.every(c=>c.name==="search_knowledge"));
})().catch(error=>{console.error(error);process.exitCode=1});
"#;
        let script = format!("{setup}\n{SOURCES}\nfunction renderDomains(){render}\n{checks}");
        let result = std::process::Command::new("node")
            .args(["-e", &script])
            .output()
            .expect("run the Sources App test with Node");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    #[test]
    fn a_refused_publisher_clears_the_directory_and_fences_late_replies() {
        // Run the App functions against a held MCP directory and a refused read.
        let function = |name: &str, until: &str| {
            let (_, rest) = DOCUMENT.split_once(name).unwrap();
            let (body, _) = rest.split_once(until).unwrap();
            format!("{name}{body}")
        };
        let page = function("let readingPage=", r#"$("prev").addEventListener"#);
        let open = function("async function openDomain(", "function showBundle(");
        let visible = function("let checkingBundle=", "window.setInterval");
        let refresh = function(r#"$("refresh").addEventListener"#, "function domainOwner(");
        let test = r#"
const assert=require("node:assert/strict");
const old={owner:"ontology://domains/prior",label:"prior",scope:"prior",domain:"prior"};
const fresh={...old,owner:"ontology://domains/new",label:"new"};
let domainRows=[old],pageEpoch=0,domainEpoch=0,selectedDomain,selectedPublisher,currentMode,
    loadingDomain=null,cursor="obsolete",previous=["earlier"],nextCursor="later",
    publisherButtons,coverageIncomplete=false,unavailableCount=0;
const updates=[],reads=[],cards=[];
const call=(name,args)=>new Promise(resolve=>updates.push({name,args,resolve}));
let bundle=null,bundleStatus="test · branch",worldMode=false,initialized=true,rechecking=false;
const document={hidden:false};
const read=()=>new Promise((resolve,reject)=>reads.push({resolve,reject}));
const clearSelection=()=>{++domainEpoch;loadingDomain=null;selectedPublisher=null;bundle=null};
const checkedCurrent=result=>result.bundle;
const showBundle=value=>{bundle=value};
const exact=[];
const openExact=selection=>exact.push(selection);
const unavailable=()=>{unavailableCount++;clearSelection()};
let refresh, retryRead=null, onSources=false;
const $=()=>({replaceChildren(){},addEventListener(_,fn){refresh=fn}});
const refreshDirectory=()=>{if(!onSources)return false;page();return true};
const checks=[];
const recheck=()=>checks.push("bundle"),recheckWorld=()=>checks.push("world");
const object=o=>o!==null&&typeof o==="object";
const resetTerms=()=>{},node=()=>{}, renderPaging=()=>{},renderDomains=()=>{},emptyState=()=>{};
const publisherCards=()=>cards.push(domainRows.map(x=>x.label));
(async()=>{
  const held=page(true);
  const current=openDomain(old); reads.shift().reject(); await current;
  assert.equal(unavailableCount,1);
  assert.deepEqual(cards.at(-1),[]);
  assert.deepEqual(previous,[]);
  assert.equal(nextCursor,null);
  assert.equal(updates.length,2);
  assert.equal(updates[1].name,"discover_domains");
  assert.ok(!("cursor" in updates[1].args));
  updates[1].resolve({incomplete:false,page:{items:[fresh]}});
  await Promise.resolve();
  updates[0].resolve({incomplete:false,page:{items:[old]}});
  await held;
  assert.deepEqual(cards.at(-1),["new"]);
  const late=openDomain(old);clearSelection();reads.shift().reject();await late;
  assert.equal(unavailableCount,1);
  assert.equal(updates.length,2);
  assert.deepEqual(domainRows,[fresh]);
  selectedPublisher=fresh;currentMode=true;
  const original=bundle={selection:{revision:"one"}};
  document.hidden=true;await recheckVisible();assert.equal(reads.length,0);
  document.hidden=false;
  const stable=recheckVisible();await recheckVisible();
  assert.equal(reads.length,1);
  assert.equal(updates.length,3);
  reads.shift().resolve({domain:fresh,provider:"test",activeBranch:"branch",bundle:structuredClone(bundle)});
  await stable;
  assert.equal(bundle,original);
  const changed=recheckVisible();
  reads.shift().resolve({domain:fresh,provider:"test",activeBranch:"branch",bundle:{selection:{revision:"two"}}});
  await changed;
  assert.equal(bundle.selection.revision,"two");
  const departed=recheckVisible();
  clearSelection();currentMode=false;bundle=original;
  reads.shift().reject();await departed;
  assert.equal(unavailableCount,1);
  await recheckVisible();
  assert.deepEqual(exact,[original.selection]);
  currentMode=true;selectedPublisher=fresh;
  const withdrawn=recheckVisible();
  reads.shift().reject();await withdrawn;
  assert.equal(unavailableCount,2);
  assert.equal(bundle,null);
  assert.equal(updates.length,4);
  updates[3].resolve({incomplete:false,page:{items:[]}});
  await Promise.resolve();
  updates[2].resolve({incomplete:false,page:{items:[fresh]}});
  await Promise.resolve();
  assert.deepEqual(domainRows,[]);
  await recheckVisible();
  updates[4].resolve({incomplete:false,page:{items:[fresh]}});
  await Promise.resolve();
  assert.deepEqual(domainRows,[fresh]);
  assert.equal(selectedPublisher,null);
  // An explicit refresh supersedes the held page, even during an exact review.
  installRefresh();
  updates.length=0;
  bundle=original;currentMode=false;
  const prior=page(true);
  refresh();
  assert.deepEqual(checks,["bundle"]);
  assert.equal(updates.length,2);
  updates.pop().resolve({incomplete:false,page:{items:[fresh]}});
  await Promise.resolve();
  updates.pop().resolve({incomplete:false,page:{items:[old]}});
  await prior;
  assert.deepEqual(domainRows,[fresh]);
  refresh();
  updates.pop().resolve(null);
  await Promise.resolve();
  assert.deepEqual(domainRows,[]);
  assert.equal(bundle,original);
  retryRead=()=>checks.push("retry");refresh();
  retryRead=null;bundle=null;worldMode=true;refresh();
  assert.equal(updates.length,2);
  updates.pop().resolve({incomplete:false,page:{items:[]}});
  await Promise.resolve();
  await recheckVisible();
  assert.equal(updates.length,2);
  worldMode=false;onSources=true;refresh();
  assert.equal(updates.length,3);
  assert.deepEqual(checks,["bundle","bundle","retry","world","world"]);
})().catch(error=>{console.error(error);process.exitCode=1});
"#;
        let result = std::process::Command::new("node")
            .args([
                "-e",
                &format!(
                    "{page}\n{open}\n{visible}\nfunction installRefresh(){{{refresh}}}\n{test}"
                ),
            ])
            .output()
            .expect("run the App directory test with Node");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    #[test]
    fn a_readable_exact_definition_cannot_replace_a_current_term() {
        let section = |start: &str, end: &str| {
            let (_, body) = DOCUMENT.split_once(start).unwrap();
            format!("{start}{}", body.split_once(end).unwrap().0)
        };
        let script = [
            section(r#"$("refresh").addEventListener"#, "function domainOwner("),
            section("async function openDomain(", "function showBundle("),
            section("async function openConcept(", "const predicates="),
            section("async function relationshipPage(", "function resetRecord("),
            section("function definitionFailure(", "async function openLinkedConcept("),
            section(r#"localAction("claim-compare-form","#, "function renderRecord("),
            r#"
const assert=require("node:assert/strict");
const concept={domain:"domain",scope:"scope",term:"term",resource:"exact",revision:"one",label:"First",types:["concept"]};
const other={...concept,term:"peer",resource:"peer",label:"Second"};
const member={path:"one.md",concept},peer={path:"two.md",concept:other};
const record={summary:member},otherRecord={summary:peer},selection={revision:"one"};
const elements=new Map(),node=()=>({replaceChildren(){},append(){},value:"peer"});
function $(id){
  if(id==="refresh")return {addEventListener(){}};
  if(!elements.has(id))elements.set(id,node());return elements.get(id);
}
const initialized=true,refreshDirectory=()=>false,reopened=[];
const openLinkedConcept=(...args)=>{reopened.push(args);return new Promise(()=>{});};
let retryButton;
const button=(label,action)=>{if(label==="Retry this definition")retryButton=action;return node();};
const emptyState=()=>{},resetRecord=()=>{},renderConcepts=()=>{},stopGraph=()=>{};
const exactRecord=()=>true,sourceReceipt=()=>true,conceptMember=()=>member,checkedClaim=()=>true;
const sameSelectedClaim=()=>true,visibleConcepts=()=>[member,peer],peerCandidates=()=>[peer];
const writeBookmark=()=>{},exactSelection=()=>true;
function localAction(_,callback){localAction.compare=callback;}
const compare=localAction.compare;
let bundle,selectedRecord,selectedUri,currentMode,domainEpoch=0,recordEpoch=0,edgeEpoch=0,
    claimEpoch=0,claimSubjectEpoch=0,returnPointer=null,neighborHistory=[],retryRead,
    cursor,previous,nextCursor,refreshes=0,rendered=0,graphs=0,comparisons=0,withheld=0;
const clearSelection=()=>{domainEpoch++;bundle=null;selectedRecord=null;currentMode=false;};
const unavailable=clearSelection,page=()=>{refreshes++;assert.equal(cursor,null);assert.deepEqual(previous,[]);};
const read=async uri=>uri==="exact"?record:otherRecord;
const calls=[];
let resolve=async term=>({status:"exact",concept:term==="term"?concept:other});
const call=(name,args)=>{
  calls.push({name,args});return resolve(args.selector.term);
};
const renderRecord=value=>{rendered++;selectedRecord=value;};
const comparisonCard=()=>{comparisons++;return node();},withholdPeer=()=>{withheld++;};
let edges=async()=>({items:[]});
const readRelationshipPage=()=>edges();
const relationshipMap=()=>({elements:[],attach(){graphs++;}});
function start(active=true){
  domainEpoch++;cursor="old";previous=["older"];currentMode=active;
  bundle={selection,concepts:[member,peer]};selectedUri="exact";selectedRecord=record;
}
const tick=()=>new Promise(r=>setImmediate(r));
(async()=>{
  assert.equal(sameConcept({...concept,types:[null]},{...concept,types:[null]}),false);
  start();
  await openConcept("exact");
  assert.deepEqual(calls[0],{name:"resolve_concept",args:{domain:"domain",scope:"scope",selector:{kind:"term",term:"term"}}});
  assert.equal(rendered,1);
  await tick();assert.equal(graphs,1);assert.equal(calls.length,1);
  for(const answer of [{status:"missing"},{status:"ambiguous"},{status:"exact",concept:{...concept,revision:"two"}},
      {status:"exact",concept:{...concept,scope:"other"}},null]){
    start();selectedUri="peer";const before=refreshes;
    resolve=async()=>{if(!answer)throw Error();return answer;};
    await openConcept("exact","neighbor");
    assert.equal(rendered,1);assert.equal(bundle,null);assert.equal(refreshes,before+1);
    retryButton();
    assert.deepEqual(reopened.pop(),["exact",undefined,true,selection,true]);
    assert.equal(refreshes,before+2,"retry must refresh the directory while the definition is pending");
  }
  start(false);
  const count=calls.length;
  await openConcept("exact");await tick();
  assert.equal(rendered,2);assert.equal(calls.length,count);
  start();let release;
  resolve=()=>new Promise(r=>release=r);
  const late=openConcept("exact");await tick();
  start(false);const next=bundle;release({status:"missing"});await late;
  assert.equal(bundle,next);assert.equal(rendered,2);
  start();const before=graphs;
  resolve=async()=>({status:"exact",concept});
  edges=()=>new Promise(r=>release=r);
  await openConcept("exact");
  assert.equal(rendered,3);
  resolve=async()=>({status:"missing"});
  release({items:[]});await tick();
  assert.equal(graphs,before);assert.equal(bundle,null);
  start();resolve=async term=>term==="term"?{status:"exact",concept}:{status:"missing"};
  await compare();assert.equal(withheld,1);assert.ok(bundle);assert.equal(comparisons,0);
  start();resolve=async()=>({status:"missing"});
  await compare();assert.equal(bundle,null);assert.equal(comparisons,0);
  start(false);await compare();assert.equal(comparisons,2);
})().catch(error=>{console.error(error);process.exitCode=1});
"#.into(),
        ].join("\n");
        let result = std::process::Command::new("node")
            .args(["-e", &script])
            .output()
            .expect("run the App current definition test with Node");
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }

    // Inspect start-tag attributes. The inline script and style bodies are
    // raw text, so a property comparison or inert string there is not markup.
    fn has_resource_markup(html: &str) -> bool {
        let html = html.to_ascii_lowercase();
        let mut rest = html.as_str();
        while let Some((_, tag)) = rest.split_once('<') {
            if let Some(comment) = tag.strip_prefix("!--") {
                rest = comment.split_once("-->").map_or("", |(_, after)| after);
                continue;
            }
            let boundary = |c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>');
            let name_end = tag.find(boundary).unwrap_or(tag.len());
            let name = &tag[..name_end];
            if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                rest = tag;
                continue;
            }
            if name == "iframe" {
                return true;
            }
            let mut attributes = &tag[name_end..];
            loop {
                attributes =
                    attributes.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
                if let Some(after) = attributes.strip_prefix('>') {
                    rest = after;
                    break;
                }
                if attributes.is_empty() {
                    return false;
                }
                let end = attributes
                    .find(|c: char| boundary(c) || c == '=')
                    .unwrap_or(attributes.len());
                if end == 0 {
                    attributes = &attributes[1..];
                    continue;
                }
                if matches!(&attributes[..end], "src" | "href") {
                    return true;
                }
                attributes = attributes[end..].trim_start();
                if let Some(value) = attributes.strip_prefix('=') {
                    let value = value.trim_start();
                    attributes = if let Some(quote) =
                        value.chars().next().filter(|c| matches!(*c, '\'' | '"'))
                    {
                        value[1..].split_once(quote).map_or("", |(_, after)| after)
                    } else {
                        value.trim_start_matches(|c: char| !c.is_ascii_whitespace() && c != '>')
                    };
                }
            }
            if matches!(name, "script" | "style") {
                let close = format!("</{name}");
                rest = rest
                    .split_once(close.as_str())
                    .map_or("", |(_, after)| after);
            }
        }
        false
    }

    #[test]
    fn markup_attributes_are_distinct_from_inert_script_and_quoted_text() {
        for markup in [
            r#"<img SRC = 'https://example.invalid/image'>"#,
            r#"<link Href="https://example.invalid/style">"#,
            r#"<script src = https://example.invalid/app></script>"#,
            "<IFRAME></IFRAME>",
        ] {
            assert!(has_resource_markup(markup), "{markup}");
        }
        assert!(!has_resource_markup(
            r#"<div data-note="href='inert'"></div>
            <script>const same = url.href===value; const tag = '<img src="inert">';</script>"#
        ));
        assert!(has_resource_markup(
            r#"<script>const same = url.href===value;</script><img src='external'>"#
        ));
    }

    #[test]
    fn sandbox_actions_do_not_depend_on_native_form_submission() {
        let html = document().unwrap();
        for id in [
            "find-sources",
            "search-form",
            "world-resolve",
            "claim-compare-form",
        ] {
            let (_, rest) = html
                .as_str()
                .split_once(&format!(r#"<form id="{id}""#))
                .unwrap();
            let (controls, _) = rest.split_once("</form>").unwrap();
            assert!(controls.contains(r#"<button type="button""#), "{id}");
            assert!(html.as_str().contains(&format!(r#"localAction("{id}","#)));
        }
    }

    #[test]
    fn the_document_uses_the_shared_bridge_and_loads_nothing_else() {
        assert_eq!(DOCUMENT.matches(SCRIPT_MARK).count(), 1);
        assert!(!DOCUMENT.contains("postMessage"));
        let html = document().unwrap();
        assert_eq!(html.as_str().matches("const veoveoApp =").count(), 1);
        assert!(!html.as_str().contains(SCRIPT_MARK));
        assert!(html.as_str().contains("View native evidence"));
        assert!(html.as_str().contains("nativeEvidenceAddress(citation)"));
        for fragment in [
            "Inspect a retained world",
            "Parent classes",
            "Directly typed entities",
            "Instances of these entities",
            "Involved facts",
            "Raw verified world record",
            "Directed relationship map",
            "veoveoApp.onToolInput",
        ] {
            assert!(html.as_str().contains(fragment), "{fragment}");
        }
        for authoring in [
            "prepare_concept",
            "draft-form",
            "id=\"historical\"",
            "id=\"resolve-value\"",
        ] {
            assert!(!DOCUMENT.contains(authoring), "{authoring}");
        }
        assert!(!has_resource_markup(html.as_str()));
        for remote in ["import ", "fetch("] {
            assert!(!html.as_str().contains(remote), "{remote}");
        }
    }
}
