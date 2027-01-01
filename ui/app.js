import {makeEditor} from "./editor.js"
import {makeTerminal} from "./terminal.js"
import "./style.css"
import {makeCourse} from "./course.js"

const $=id=>document.getElementById(id)
const desktop=window.ipc && window.nativeKey
const native=msg=>{if(desktop)window.ipc.postMessage(msg)}
const pause=n=>new Promise(r=>setTimeout(r,n))
let session="",file=null,base="",mode="",passed=false,connected=false,conflict=null
let writing=null,more=false,dirty=false,savedUntil=0,problemCount=0
const normalize=s=>s.replaceAll("\r\n","\n")
function toast(msg){
  $("message").hidden=!msg
  $("message").firstElementChild.textContent=msg
}
$("message").lastElementChild.onclick=()=>toast("")
function popup(title,body,buttons){
  const d=$("dialog")
  if(d.open)d.close()
  $("dialog-title").textContent=title
  $("body").replaceChildren(body)
  $("actions").replaceChildren()
  for(const [label,fn,style] of buttons){
    const button=document.createElement("button")
    button.textContent=label
    button.className=style||""
    button.onclick=()=>{d.close();fn?.()}
    $("actions").append(button)
  }
  d.showModal()
}
async function api(action,data={}){
  const res=await fetch("/api",{method:"POST",headers:{"Content-Type":"application/json","X-Session":session},
    body:JSON.stringify({action,...data})})
  const value=await res.json()
  if(!res.ok)throw Object.assign(new Error(value.error),{status:res.status})
  return value
}

const course=makeCourse({desktop,native,api,toast,popup,
  canJump:()=>connected&&mode==="ready"&&!dirty&&writing===null&&!conflict,
  unsaved:()=>dirty||writing!==null||!!conflict
})
const editor=makeEditor($("editor"),()=>updateEditor())
const terminal=makeTerminal($("terminal"),key=>sendKey(key),
  (cols,rows)=>{if(connected)api("resize",{cols,rows}).catch(()=>{})},
  (row,col)=>editor.go(row,col),
  async()=>{
    try{
      const {text}=await api("solution")
      const view=document.createElement("div")
      view.id="solution"
      popup("Rustlings solution",view,[["Close",()=>editor.focus(),"primary"]])
      const reference=makeEditor(view,()=>{})
      reference.load(text,0,true)
      $("dialog").addEventListener("close",()=>reference.destroy(),{once:true})
    }catch(e){toast(e.message)}
  })
function setState(text,kind,error=false){
  $("state").textContent=text
  $("state").dataset.mode=kind
  $("state").dataset.error=error
}
function render(){
  const ready=mode==="ready",list=mode==="list",off=mode==="stopped",reset=mode==="reset",welcome=mode==="welcome"
  const enabled=ready&&connected
  $("exercises").disabled=(!enabled&&!list)||!connected
  $("exercises").textContent=list?"Back":"Exercises"
  $("exercises").hidden=reset||welcome||off
  $("hint").hidden=list||reset||welcome||off
  $("hint").disabled=!enabled
  $("next").hidden=!passed||!ready
  $("next").disabled=!enabled
  $("run").hidden=passed&&ready
  $("run").classList.toggle("reconnect",off||list||welcome)
  $("run").disabled=!connected
  $("run").textContent=off?"Restart":list?"Open":reset?"Cancel":welcome?"Start":mode==="checking"?"Stop":"Run"
  $("run").title=$("run").textContent
  $("save").disabled=!file||!connected||list||reset||welcome
  $("save").classList.toggle("dirty",dirty||!!conflict)
  $("save").classList.toggle("saved",!dirty&&!conflict&&savedUntil>Date.now())
  $("save").firstChild.nodeValue=(conflict?"Review":writing?"Saving":(!dirty&&savedUntil>Date.now()?"Saved":"Save"))+" "
  $("state").title=file?file.completed+" of "+file.total+" exercises complete":""
  if(!connected)setState("Disconnected","offline",true)
  else if(ready&&problemCount)setState(problemCount+(problemCount===1?" error":" errors"),"ready",true)
  else if(ready&&passed)setState("Passed","ready")
  else if(ready)setState("Check output","ready",true)
  else setState(({list:"Exercises",reset:"Reset?",welcome:"Rustlings",stopped:"Stopped",checking:"Checking…"})[mode]||"Starting…",mode)
}
function updateEditor(){
  if(!file)return
  const wasDirty=dirty
  dirty=editor.text!==normalize(base)
  if(dirty)savedUntil=0
  $("position").textContent=editor.position
  document.title=(dirty?"• ":"")+file.path.split("/").pop()+" — Rustlings"
  if(dirty!==wasDirty)native(dirty?"dirty":"clean")
  if(dirty)editorDraft("save")
  else editorDraft("remove")
  render()
}
function editorDraft(action){
  const key="draft."+file.path
  try {
    if(action==="load")return JSON.parse(sessionStorage.getItem(key)||"null")
    if(action==="remove")sessionStorage.removeItem(key)
    else sessionStorage.setItem(key,JSON.stringify({base,text:editor.text}))
  }catch{}
}
function loadFile(f){
  course.update(f)
  $("path").textContent=f.path+"   ·   "+f.completed+"/"+f.total
  const changed=!file||file.path!==f.path
  if(changed){
    if(file&&dirty)editorDraft("save")
    file=f;base=f.text;conflict=null;savedUntil=0
    $("name").textContent=f.path.split("/").pop()
    native("title:"+$("name").textContent)
    const draft=editorDraft("load")
    if(draft&&normalize(f.text)!==draft.text){
      editor.load(draft.text);base=draft.base
      if(base!==f.text)conflict=f
      toast("Your unsaved draft is open.")
    }else editor.load(f.text)
    updateEditor()
    editor.focus()
    return
  }
  file=f
  if(f.text===base){conflict=null;return}
  if(f.text===writing||normalize(f.text)===editor.text){
    base=f.text;conflict=null
  }else if(!dirty){
    base=f.text;conflict=null;editor.refresh(f.text)
  }else {
    conflict=f
    toast("The file changed on disk. Your edits are still here. Choose Review to compare.")
  }
  updateEditor()
}
function review(){
  const other=conflict
  if(!other)return
  toast("")
  const box=document.createElement("div")
  for(const [label,text] of [["Your draft",editor.text],["Saved on disk",other.text]]){
    const title=document.createElement("b"),pre=document.createElement("pre")
    title.textContent=label;pre.textContent=text;box.append(title,pre)
  }
  popup("This file changed",box,[["Cancel"],["Load from disk",()=>{
    if(conflict!==other)return review()
    base=other.text;editor.load(other.text);conflict=null;updateEditor()
  }],["Save my draft",()=>{
    if(conflict!==other)return review()
    base=other.text;conflict=null;save()
  },"primary"]])
}
async function save(){
  if(!file||$("save").disabled)return
  if(conflict)return review()
  if(writing!==null){more=true;return}
  const current=file.path,text=base.includes("\r\n")?editor.text.replaceAll("\n","\r\n"):editor.text
  writing=text;toast("");render()
  try {
    await api("save",{path:current,base,text})
    if(file.path===current){
      base=text
      if(conflict?.text===text)conflict=null
      savedUntil=Date.now()+1300
      setTimeout(render,1400)
      updateEditor()
    }
  }catch(e){toast(e.message)}
  finally{writing=null;render();if(more){more=false;if(current===file.path)save()}}
}
let searching=false
async function sendKey(key){
  if(!connected)return
  if(key.length>1&&!key.startsWith("\x1b")){toast("Paste your code into the editor.");return}
  if((dirty||writing!==null)&&((mode==="ready"&&"nlxc".includes(key))||mode==="list"&&key==="c")){
    toast("Save your edits before changing exercises.");editor.focus();return
  }
  if(mode==="list"&&key==="r"&&!searching){
    popup("Reset the selected exercise?","Rustlings will replace this file with the original exercise.",[["Cancel"],["Reset",()=>api("key",{key}).catch(e=>toast(e.message)),"danger"]])
    return
  }
  if(mode==="list"){
    if(searching){
      if(key==="\r"||key==="\x1b")searching=false
    }else if(key==="s"||key==="/")searching=true
    else if(key==="\r")key="c"
  }
  try{await api("key",{key})}catch(e){toast(e.message)}
}
$("run").onclick=()=>{
  if(mode==="checking")api("stop").catch(e=>toast(e.message))
  else if(mode==="stopped")api("restart").catch(e=>toast(e.message))
  else if(mode==="list"){if(searching){searching=false;api("key",{key:"\x1b"}).then(()=>sendKey("c"))}else sendKey("c")}
  else if(mode==="reset")sendKey("n")
  else if(mode==="welcome")sendKey("\r")
  else if(dirty)save()
  else sendKey("r")
}
$("next").onclick=()=>sendKey("n")
$("hint").onclick=()=>sendKey("h")
$("exercises").onclick=()=>{if(searching){searching=false;api("key",{key:"\x1b"}).then(()=>sendKey("q"))}else sendKey(mode==="list"?"q":"l");terminal.focus()}
$("save").onclick=()=>{save();editor.focus()}
if(!navigator.platform.includes("Mac"))$("shortcut").textContent="Ctrl+S"
$("options").onclick=()=>{$("menu").hidden=!$("menu").hidden}
document.addEventListener("click",e=>{if(!e.target.closest("#options"))$("menu").hidden=true})
$("find").onclick=()=>editor.find()
$("vscode").onclick=async()=>{
  try{await api("code");if(dirty)toast("VS Code opened the last saved version.")}catch(e){toast(e.message)}
}
$("help").onclick=async()=>{
  const manual=(await (await fetch("/manual")).text()).trim().split("\n\n")
  const box=document.createElement("div")
  for(const p of manual.slice(1)){
    const t=document.createElement(p.startsWith("## ")?"b":"span")
    t.textContent=p.replace(/^## /,"");box.append(t,"\n\n")
  }
  const feedback=document.createElement("a")
  feedback.href="mailto:help@paradoxica.co.uk?subject=RUSTLINGS%20GUI%20Feedback"
  feedback.textContent="Send feedback";box.append(feedback)
  popup(manual[0].slice(2),box,[["Done",null,"primary"]])
}
document.addEventListener("keydown",e=>{
  if(e.key==="Escape")$("menu").hidden=true
  if((e.metaKey||e.ctrlKey)&&!e.altKey&&["+", "=", "-"].includes(e.key)){
    // Keep the shortcut out of the editor and PTY. Browsers handle their own zoom.
    e.stopPropagation()
    if(desktop){
      e.preventDefault()
      native(e.key==="-"?"zoom-out":"zoom-in")
    }
    return
  }
  if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==="s"){
    e.preventDefault();if(!$("dialog").open)save()
  }
},true)
window.addEventListener("beforeunload",e=>{if(!desktop&&dirty){e.preventDefault();e.returnValue=""}})
function requestClose(){
  if(!dirty&&writing===null)return native("quit")
  popup("Unsaved changes","Save "+$("name").textContent+" before closing Rustlings?",[
    ["Cancel"],["Discard",()=>native("quit"),"danger"],
    ["Save",async()=>{await save();if(!dirty&&!conflict)native("quit")},"primary"]])
}
$("update").hidden=!desktop
$("update").onclick=()=>native("check")
window.command=(cmd,arg)=>{
  const commands={
    save,undo:editor.undo,redo:editor.redo,close:requestClose,help:()=>$("help").click(),
    zoomed:()=>{document.documentElement.style.setProperty("--zoom",arg);terminal.fit()},
    code:()=>$("vscode").click(),error:()=>toast(arg),current:()=>toast("No newer signed build was found."),
    available:()=>{$("update").textContent="Update to "+arg+"…";$("options").classList.add("available")},
    offer:()=>{
      window.command("available",arg)
      popup("Rustlings GUI "+arg+" is available.","Install this signed update?",[
        ["Not Now",()=>native("later")],["Update",()=>{
          if(dirty||writing!==null)toast("Save your edits before updating.")
          else if(desktop)native("update")
          else installUpdate(arg)
        },"primary"]])
    }
  }
  commands[cmd]?.()
}

const split=$("split"),small=matchMedia("(max-width:760px)")
function ratio(n){
  const value=Math.round(Math.max(25,Math.min(n,small.matches?68:73)))
  document.documentElement.style.setProperty("--split",value+"%")
  split.setAttribute("aria-valuenow",value)
  split.setAttribute("aria-orientation",small.matches?"horizontal":"vertical")
  localStorage.setItem("split"+small.matches,String(value))
}
const reset=()=>ratio(small.matches?40:46)
const restore=()=>{const n=Number(localStorage.getItem("split"+small.matches));if(n)ratio(n);else reset()}
restore()
small.addEventListener("change",restore)
split.ondblclick=reset
split.onpointerdown=e=>{split.setPointerCapture(e.pointerId);document.body.classList.add("dragging")}
split.onpointermove=e=>{if(split.hasPointerCapture(e.pointerId))ratio(100*(small.matches?(e.clientY-$("course").offsetHeight)/(innerHeight-$("course").offsetHeight):e.clientX/innerWidth))}
split.onlostpointercapture=()=>document.body.classList.remove("dragging")
split.onkeydown=e=>{
  if(e.key.startsWith("Arrow"))ratio(+split.getAttribute("aria-valuenow")+(["ArrowRight","ArrowDown"].includes(e.key)?3:-3))
}

async function installUpdate(version){
  try{
    await api("install",{version})
    toast("Updated. Stop the terminal with Ctrl+C and run rustlings-gui again.")
  }catch(e){toast(e.message)}
}
function setupUpdates(){
  const button=$("update")
  button.hidden=false
  const check=async manual=>{
    if($("dialog").open&&!manual)return
    try{
      const {version,show}=await api("updates",{manual})
      if(version)window.command(show?"offer":"available",version)
      else if(manual)window.command("current")
    }catch(e){if(manual)toast(e.message)}
  }
  button.onclick=()=>check(true)
  check(false)
  setInterval(()=>check(false),120000)
}
async function connect(){
  const pin=new URLSearchParams(location.hash.slice(1)).get("connect")
  if(pin){
    history.replaceState(null,"","/")
    const res=await fetch("/connect",{method:"POST",headers:{"X-Session":pin},body:"{}"})
    if(res.ok)localStorage.setItem("connection",(await res.json()).key)
  }
  session=window.nativeKey||localStorage.getItem("connection")||""
  if(!session)return locked()
  try{
    const info=await api("course")
    course.setLessons(info.lessons)
    if(info.portable)setupUpdates()
  }catch(e){if(e.status===403)return locked(); throw e}
  let cursor=0,revision=0,file_revision=0,notice=""
  for(;;){
    try{
      const s=await api("poll",{cursor,revision,file_revision})
      if(!connected){connected=true;toast("");terminal.fit()}
      if(s.file)loadFile(s.file)
      if(s.notice!==notice){toast(s.notice);notice=s.notice}
      mode=s.mode;passed=s.passed;if(mode!=="list")searching=false
      if(s.clear||s.output||s.file){
        terminal.output(s,file,(issues,plain)=>{
          problemCount=issues.length
          if(!dirty&&mode==="ready")editor.flag(issues)
          $("hint").textContent=plain.includes("\nHint\r")?"Hide hint":"Hint"
          $("hint").onclick=()=>sendKey($("hint").textContent==="Hint"?"h":"r")
        })
      }
      if(mode==="list"||mode==="reset"||mode==="welcome")terminal.focus()
      render()
      ;({cursor,revision,file_revision}=s)
    }catch(e){
      connected=false;render()
      if(e.status===403)return locked()
      toast("Connection lost. Reconnecting to Rustlings GUI…")
      console.error(e)
      cursor=revision=file_revision=0
      await pause(1500)
    }
  }
}
function locked(){
  connected=false;render()
  popup("Connect to Rustlings","Run rustlings-gui again in the same course folder. In the Mac app, choose File → Open in Browser.",[["Retry",()=>location.reload(),"primary"]])
}
connect().catch(e=>toast(e.message))
