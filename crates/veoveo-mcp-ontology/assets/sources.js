const recheckMs=60000;
let termEpoch=0,termExpiry=null,coverageIncomplete=false;
function tile(title,description,kind,activate){
  const b=button("",activate);b.className="source-tile "+kind;
  const icon=node("span",undefined,"source-icon");icon.setAttribute("aria-hidden","true");
  const body=node("span",undefined,"tile-text");
  body.append(node("strong",title),node("span",description,"muted"));
  b.append(icon,body);return b;
}
function resetTerms(){
  clearTimeout(termExpiry);termExpiry=null;
  termEpoch++;$("term-section").hidden=true;$("term-hits").replaceChildren();$("term-status").textContent="";
}
function displayDirectory(active){
  $("directory").hidden=!active;$("workspace").hidden=active;
  $("sources-home").hidden=active&&!$("source-list").hidden;$("browse-toggle").hidden=active;
}
function leaveDirectory(){
  resetTerms();displayDirectory(false);
}
function showDirectory(){
  clearSelection();setDrawer(false);$("source-list").hidden=false;displayDirectory(true);
  $("source-filter").value="";$("find-terms").disabled=true;
  cursor=null;previous=[];
  page();
}
function refreshDirectory(){
  if($("directory").hidden)return false;
  resetTerms();page();return true;
}
function directoryHome(){
  const reset=canBookmark()&&(Object.keys(locationArgs).length||locationPending);
  const generation=++locationEpoch;locationArgs={};
  if(reset){
    closingPreview=true;
    const keys={concept:"",repository:"",revision:"",root:""};
    locationPending=veoveoApp.changeLocation("close",keys).catch(()=>{
      if(generation===locationEpoch){
        closingPreview=false;$("status").textContent="The browser address could not be updated.";
      }
    }).finally(()=>{if(generation===locationEpoch)locationPending=null;});
  }
  showDirectory();$("source-filter").focus();
}
$("sources-home").addEventListener("click",directoryHome);
$("review-applied").addEventListener("click",()=>{
  if(bundle&&currentMode)openExact(bundle.selection,{label:selectedPublisher.label,bookmark:true});
});
function publisherCount(text){
  return coverageIncomplete?[text,"Discovery incomplete"].filter(Boolean).join(" · "):text;
}
function filterSources(){
  const cards=$("source-publishers").children;
  $("find-terms").disabled=!$("source-filter").value.trim()||!initialized;
  if(!cards.length)return;
  const q=$("source-filter").value.trim().toLowerCase();
  let visible=0;
  for(const b of cards){
    b.hidden=!b.textContent.toLowerCase().includes(q);if(!b.hidden)visible++;
  }
  $("publisher-status").textContent=publisherCount(q?visible+" of "+cards.length+" on this page":cards.length+" on this page · Selected providers");
}
$("source-filter").addEventListener("input",()=>{resetTerms();filterSources();});
$("close-terms").addEventListener("click",()=>{resetTerms();$("source-filter").focus();});
localAction("find-sources",async()=>{
  const text=$("source-filter").value.trim();if(!initialized||!text)return;
  resetTerms();const ticket=termEpoch;$("term-section").hidden=false;
  $("term-status").textContent="Searching current definitions…";
  try{
    const reply=await call("search_knowledge",{parts:[{type:"text",text}],limit:20});
    if(ticket!==termEpoch)return;
    if(!Array.isArray(reply?.hits)||reply.hits.length>20)throw Error();
    const groups=new Map();
    for(const hit of reply.hits){
      const parts=nativeConceptParts(hit.uri);
      if(!parts||hit.collection!=="ontology.concepts"||typeof hit.title!=="string")throw Error();
      const owner=domainOwner(parts.selection);
      if(!groups.has(owner))groups.set(owner,[]);
      const label=domainRows.find(row=>row.owner===owner)?.label??(parts.selection.root||"Repository root");
      groups.get(owner).push(tile(hit.title,label+" · "+parts.selection.revision.slice(0,8),"term",
        ()=>openLinkedConcept(hit.uri,undefined,true,parts.selection,true)));
    }
    $("term-hits").replaceChildren(...[...groups.values()].flat());
    $("term-status").textContent=reply.hits.length?reply.hits.length+" results across "+groups.size+" sources":"No current matches. Drafts are searchable inside an exact review.";
    // An unchanged directory cannot confirm a ranked snapshot. Only the reader repeats a search.
    termExpiry=setTimeout(()=>{
      if(ticket!==termEpoch)return;
      $("term-hits").replaceChildren();
      $("term-status").textContent="Search again to check current definitions.";
    },recheckMs);
  }catch{if(ticket===termEpoch)$("term-status").textContent="Current search unavailable or incomplete. Choose a source to continue.";}
});
function publisherCards(message="",failed=false){
  const nav=$("directory-paging");nav.replaceChildren();
  if(failed)nav.append(button("Retry publishers",()=>page()));
  if(!message||failed){
    if(previous.length)nav.append(button("Previous sources",()=>$("prev").click()));
    if(!message&&nextCursor)nav.append(button("More sources",()=>$("next").click()));
  }
  $("publisher-status").textContent=message||(coverageIncomplete?"Some publishers have not answered or could not be verified.":"No published sources on this page.");
  $("source-publishers").replaceChildren(...domainRows.map(domain=>
    tile(domain.label,"Explore current definitions","publisher",()=>openDomain(domain,{bookmark:true}))));
  filterSources();
  if(coverageIncomplete&&!message)nav.append(button("Retry discovery",()=>page()));
}
