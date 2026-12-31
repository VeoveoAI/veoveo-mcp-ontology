// The current directory and review picker never select on behalf of the reader.
let pickerEpoch=0,termEpoch=0,repoOffset=0,pickerRoute=null,repoSnapshot="",pickerSnapshot="";
let recheckHints=null,pickerPending=null;
const repositoryId=value=>typeof value==="string"&&/^[a-f0-9]{32}$/.test(value);
const pickerRead=async target=>{
  const {page}=await veoveoApp.tool("browse_review",{target},30000);
  if(!object(page)||page.kind!==target.kind||
     target.repository&&page.repository!==target.repository||
     target.selection&&!sameSelection(page.selection,target.selection))throw Error();
  if(page.kind!=="index"&&!Array.isArray(page.items))throw Error();
  return page;
};
function tile(title,description,kind,activate){
  const b=button("",activate);b.className="source-tile "+kind;
  const icon=node("span",undefined,"source-icon");icon.setAttribute("aria-hidden","true");
  const body=node("span",undefined,"tile-text");
  body.append(node("strong",title),node("span",description,"muted"));
  b.append(icon,body);return b;
}
function resetTerms(){
  termEpoch++;$("term-section").hidden=true;$("term-hits").replaceChildren();$("term-status").textContent="";
}
function clearPicker(){
  pickerEpoch++;pickerRoute=null;pickerPending=null;recheckHints=null;pickerSnapshot="";repoSnapshot="";$("picker").replaceChildren();$("picker").hidden=true;
  $("source-repositories").replaceChildren();$("repository-paging").replaceChildren();
}
function displayDirectory(active){
  $("directory").hidden=!active;$("workspace").hidden=active;
  $("sources-home").hidden=active&&!$("source-list").hidden;$("browse-toggle").hidden=active;
}
function leaveDirectory(){
  clearPicker();resetTerms();displayDirectory(false);
}
function showDirectory(){
  clearSelection();setDrawer(false);$("source-list").hidden=false;displayDirectory(true);
  $("source-filter").value="";$("find-terms").disabled=true;
  cursor=null;previous=[];repoOffset=0;
  page();repositories();
}
function refreshDirectory(){
  if($("directory").hidden)return false;
  if(pickerRoute){pick(pickerRoute);return true;}
  resetTerms();page();repositories();return true;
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
$("back-folders").addEventListener("click",()=>{
  if(bundle&&!currentMode)pick({kind:"folders",selection:bundle.selection,offset:0});
});

function filterCards(id,status,countLabel){
  const cards=$(id).children;if(!cards.length)return;
  const q=$("source-filter").value.trim().toLowerCase();
  let visible=0;
  for(const b of cards){
    b.hidden=!b.textContent.toLowerCase().includes(q);if(!b.hidden)visible++;
  }
  $(status).textContent=q?visible+" of "+cards.length+" on this page":countLabel;
}
function filterSources(){
  const count=$("source-publishers").children.length;
  filterCards("source-publishers","publisher-status",count+" on this page · Current definitions from selected providers");
  filterCards("source-repositories","repository-status","Choose a revision to review its definitions, including drafts.");
  $("find-terms").disabled=!$("source-filter").value.trim()||!initialized;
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
  }catch{if(ticket===termEpoch)$("term-status").textContent="Current search unavailable or incomplete. Choose a source to continue.";}
});
function publisherCards(message="",failed=false){
  const nav=$("directory-paging");nav.replaceChildren();
  if(failed)nav.append(button("Retry publishers",()=>page()));
  if(!message||failed){
    if(previous.length)nav.append(button("Previous sources",()=>$("prev").click()));
    if(!message&&nextCursor)nav.append(button("More sources",()=>$("next").click()));
  }
  $("publisher-status").textContent=message||"No current sources returned yet. You can still review a repository.";
  $("source-publishers").replaceChildren(...domainRows.map(domain=>
    tile(domain.label,"Explore current definitions","publisher",()=>openDomain(domain,{bookmark:true}))));
  filterSources();
}
async function repositories(offset=repoOffset,background=false){
  const ticket=++pickerEpoch;repoOffset=offset;
  const nav=$("repository-paging"),list=$("source-repositories"),status=$("repository-status");
  if(!background){
    list.replaceChildren();nav.replaceChildren();status.textContent="Checking repository access…";
  }
  try{
    const page=await pickerRead({kind:"repositories",offset});if(ticket!==pickerEpoch)return;
    const snapshot=JSON.stringify(page);
    if(background&&snapshot===repoSnapshot)return;
    const names=new Set(),repeated=new Set();
    for(const row of page.items){
      if(!repositoryId(row.repository)||typeof row.name!=="string"||!row.name.trim())throw Error();
      if(names.has(row.name))repeated.add(row.name);names.add(row.name);
    }
    repoSnapshot=snapshot;nav.replaceChildren();
    if(offset)nav.append(button("First page",()=>repositories(0)));
    list.replaceChildren(...page.items.map(({name,repository})=>{
      const [label,...detail]=name.split(" · ");
      const subtitle=(detail.join(" · ")||"Choose revision")+(repeated.has(name)?" · "+repository.slice(0,8):"");
      return tile(label||name,subtitle,"repository",()=>pick({kind:"revisions",repository},name));
    }));
    if(Number.isSafeInteger(page.next)&&page.next>offset)nav.append(button("More repositories",()=>repositories(page.next)));
    status.textContent="No repositories returned on this page.";filterSources();
  }catch{
    if(ticket!==pickerEpoch)return;
    repoSnapshot="";list.replaceChildren();nav.replaceChildren();
    status.textContent="Repository browsing is unavailable. Check Repo access or try again.";
    if(offset)nav.append(button("First page",()=>repositories(0)));
    nav.append(button("Retry repositories",()=>repositories(offset)));
  }
}
function folderParent(root){return root.split("/").slice(0,-1).join("/");}
function renderRevisions(page,route,content){
  const rows=node("div",undefined,"push-list");
  for(const item of page.items){
    const selection={repository:route.repository,revision:item.revision,root:""};
    if(!exactSelection(selection)||typeof item.branch!=="string"||typeof item.message!=="string"||!Number.isSafeInteger(item.at))throw Error();
    const date=new Date(item.at).toLocaleDateString(undefined,{day:"numeric",month:"short",year:"numeric"});
    rows.append(tile(item.message||"Untitled push",item.branch+" · "+item.revision.slice(0,8)+" · "+date,"revision",
      ()=>pick({kind:"folders",selection,offset:0})));
  }
  content.append(rows);
  if(!page.items.length)content.append(node("p","No readable pushes on this page.","muted"));
  if(route.cursor)content.append(button("Newest pushes",()=>pick({kind:"revisions",repository:route.repository})));
  if(typeof page.next==="string"&&page.next&&page.next!==route.cursor)content.append(button("Older pushes",()=>pick({...route,cursor:page.next})));
}
function renderFolders(page,route,content,ticket){
  const hints=[],grid=node("div",undefined,"tile-grid");
  const {selection}=route;
  function folder(path,parent){
    const pin={...selection,root:path};
    if(!exactSelection(pin)||!parent&&(!path||folderParent(path)!==selection.root))throw Error();
    const fallback=parent?"Review this folder":path.split("/").at(-1);
    let title=fallback;
    const open=()=>openExact(pin,{label:title,bookmark:true});
    const item=tile(title,parent?path||"Repository root":"Review folder","folder",open);
    const box=node("div",undefined,"folder-box");
    box.append(item);
    if(!parent){
      const explore=button("Browse",()=>pick({kind:"folders",selection:pin,offset:0}));
      explore.className="review-folder";box.append(explore);
    }
    hints.push(async()=>{
      const result=await pickerRead({kind:"index",selection:pin}).catch(()=>null);
      if(ticket!==pickerEpoch)return;
      const named=typeof result?.title==="string"&&result.title.trim();
      title=named?result.title:fallback;
      const body=item.querySelector(".tile-text");
      body.replaceChildren(node("strong",title),node("span",named?(path||"/")+" · Review bundle":parent?path||"Repository root":"Review folder","muted"));
      item.className="source-tile "+(named?"publisher":"folder");
    });
    return box;
  }
  const root=folder(selection.root,true);
  content.append(root);
  if(page.items.length){
    content.append(node("h3","Folders","folder-label"),grid);
    for(const path of page.items)grid.append(folder(path,false));
  }
  if(route.offset)content.append(button("First folders",()=>pick({...route,offset:0})));
  if(Number.isSafeInteger(page.next)&&page.next>route.offset)content.append(button("More folders",()=>pick({...route,offset:page.next})));
  // Two in-flight hints at most. A slow or absent index cannot hold up the folder list.
  let busy=false;
  recheckHints=async()=>{
    if(busy)return;
    busy=true;
    const queue=hints.slice();
    async function worker(){while(ticket===pickerEpoch&&queue.length)await queue.shift()();}
    try{await Promise.all([worker(),worker()]);}finally{busy=false;}
  };
  void recheckHints();
}
function pickerShell(route,name){
  clearSelection();setDrawer(false);$("source-list").hidden=true;displayDirectory(true);
  const area=$("picker");area.hidden=false;pickerRoute=route;
  const folder=route.kind==="folders",pin=route.selection;
  const nav=node("nav",undefined,"controls picker-nav");
  if(folder){
    nav.append(button("← Revisions",()=>pick({kind:"revisions",repository:pin.repository})));
    if(pin.root)nav.append(button("Parent folder",()=>pick({kind:"folders",selection:{...pin,root:folderParent(pin.root)},offset:0})));
  }
  const heading=node("h2",folder?"Choose a bundle":"Choose a revision");
  const info=node("p",folder?"Exact review · "+pin.revision.slice(0,8)+" · "+(pin.root||"Repository root"):name||"Select a push to explore its folders.","muted");
  const status=node("p",folder?"Reading folders…":"Reading push history…","muted");
  status.setAttribute("role","status");const content=node("div",undefined,"picker-content");
  area.replaceChildren(nav,heading,info,status,content);
  heading.tabIndex=-1;
  return {heading,info,status,content};
}
async function pick(route,name,background=false){
  if(pickerPending===route)return;
  const shell=background?null:pickerShell(route,name);
  shell?.heading.focus({preventScroll:true});
  const ticket=pickerEpoch;
  pickerPending=route;
  const page=await pickerRead(route).catch(()=>null);
  if(ticket!==pickerEpoch||route!==pickerRoute)return;
  pickerPending=null;
  const snapshot=page?JSON.stringify(page):"";
  if(background&&page&&snapshot===pickerSnapshot){
    // A linked index can lose permission independently of its directory.
    void recheckHints?.();
    return;
  }
  const {info,status,content}=shell??pickerShell(route);
  try{
    if(!page)throw Error();
    status.textContent="";
    if(route.kind==="folders")renderFolders(page,route,content,pickerEpoch);else renderRevisions(page,route,content);
    pickerSnapshot=snapshot;
  }catch{
    info.textContent="";status.textContent="This selection is unavailable. Check access or try again.";
    content.replaceChildren(button("Retry",()=>pick(route)));
  }
}
window.setInterval?.(()=>{
  if(!initialized||document.hidden||$("directory").hidden)return;
  if(pickerRoute)void pick(pickerRoute,undefined,true);
  else {void page(true);void repositories(repoOffset,true);}
},60000);
