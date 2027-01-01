const $=id=>document.getElementById(id)
function element(tag,text,cls){
  const item=document.createElement(tag)
  if(text!==undefined)item.textContent=text
  if(cls)item.className=cls
  return item
}

export function makeCourse({desktop,native,api,toast,popup,canJump,unsaved}){
  const track=$("track"),peek=$("peek"),strip=$("course")
  let lessons=[],groups=[],file,current=-1
  if(desktop){
    const windows=navigator.platform.startsWith("Win")
    document.documentElement.classList.add(windows?"windows":"mac")
    if(windows){
      const controls=element("div",undefined,"controls")
      for(const [label,cmd,icon] of [["Minimize","minimize","−"],["Maximize or restore","zoom","□"],["Close","close","×"]]){
        const button=element("button",icon)
        button.setAttribute("aria-label",label)
        button.onclick=()=>native(cmd)
        controls.append(button)
      }
      strip.append(controls)
    }
    strip.onmousedown=e=>{
      if(e.button!==0||e.target.closest("button,a"))return
      e.preventDefault()
      native(e.detail===2?"zoom":"drag")
    }
    $("resources").onclick=e=>{
      const link=e.target.closest("a")
      if(!link)return
      e.preventDefault()
      native("link:"+link.href)
    }
  }

  function setLessons(all){
    lessons=all
    groups=[]
    for(const [index,lesson] of lessons.entries()){
      let group=groups.at(-1)
      if(!group||group.title!==lesson.topic){
        group={title:lesson.topic,items:[]}
        groups.push(group)
      }
      group.items.push(index)
    }
    track.replaceChildren(...lessons.map(()=>element("i")))
  }

  function update(next){
    file=next
    current=lessons.findIndex(l=>l.path===file.path)
    if(current<0)return
    const lesson=lessons[current],topic=groups.find(g=>g.items.includes(current))
    $("chapter").textContent=lesson.topic
    $("part").textContent=topic.items.length===1?"":(topic.items.indexOf(current)+1)+" of "+topic.items.length
    $("topic").title=lesson.name+".rs · Browse exercises"
    $("count").textContent=file.completed+" / "+file.total
    $("percent").textContent=Math.round(100*file.completed/file.total)+"%"
    $("progress").setAttribute("aria-label",file.completed+" of "+file.total+" completed. Show progress by topic")
    $("reference").href=lesson.reference
    $("reference").textContent=lesson.reference.includes("/book/")?"Rust Book":"Read"
    $("reference").title="Read about "+lesson.topic+" in the Rust documentation"
    file.done.forEach((done,i)=>{
      const tick=track.children[i]
      if(tick)tick.className=(done?"complete ":"")+(i===current?"current":"")
    })
    if($("dialog").open&&$("map"))drawMap()
  }

  function drawMap(){
    const list=$("map"),query=$("filter").value.toLowerCase().trim()
    const pending=$("remaining").checked
    const contents=[]
    let first
    for(const group of groups){
      const matches=group.items.filter(i=>(!pending||!file.done[i])&&
        (group.title+" "+lessons[i].name).toLowerCase().includes(query))
      if(!matches.length)continue
      const row=element("div",undefined,"chapterRow")
      const done=group.items.filter(i=>file.done[i]).length
      const title=element("div",group.title,"groupTitle")
      const numbers=element("span",done+" / "+group.items.length,"groupCount")
      const buttons=element("div",undefined,"lessons")
      if(group.items.includes(current))row.classList.add("here")
      for(const i of matches){
        const exercise=lessons[i],active=i===current
        const label=exercise.name+" · "+(active?"Current":file.done[i]?"Complete":"Remaining")
        const button=element("button",String(group.items.indexOf(i)+1),file.done[i]?"complete":"")
        button.setAttribute("aria-label",label)
        button.title=label
        if(active)button.setAttribute("aria-current","step")
        button.onclick=()=>choose(i)
        buttons.append(button)
        if(first===undefined)first=i
      }
      row.append(title,numbers,buttons)
      contents.push(row)
    }
    list.replaceChildren(...(contents.length?contents:[element("p",pending&&!query?"All exercises complete.":"No matching exercises.")]))
    $("filter").onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();e.stopPropagation();if(first!==undefined)choose(first)}}
    $("summary").textContent=file.completed+" complete · "+(file.total-file.completed)+" remaining"
  }

  async function choose(index){
    if(index===current){$("dialog").close();return}
    if(!canJump()){
      $("mapNote").textContent=unsaved()?"Save your edits before switching.":"Return to the Rustlings prompt before switching."
      return
    }
    $("dialog").close()
    try{await api("jump",{index,from:file.path})}catch(e){toast(e.message)}
  }
  function openMap(){
    if(!file||current<0)return
    peek.hidden=true
    const panel=element("div")
    panel.id="overview"
    const controls=element("div",undefined,"filters")
    const filter=element("input")
    filter.type="search";filter.id="filter";filter.placeholder="Find a topic or exercise"
    filter.setAttribute("aria-label",filter.placeholder)
    const label=element("label"),checkbox=element("input")
    checkbox.type="checkbox";checkbox.id="remaining"
    label.append(checkbox,"Remaining")
    controls.append(filter,label)
    const list=element("div")
    list.id="map"
    const summary=element("span"),note=element("span")
    summary.id="summary";note.id="mapNote";note.setAttribute("role","status")
    panel.append(controls,list,summary,note)
    popup("Course progress",panel,[["Close",null,"primary"]])
    filter.oninput=checkbox.onchange=()=>{drawMap();list.scrollTop=0}
    drawMap()
    list.querySelector(".here")?.scrollIntoView({block:"center"})
    filter.focus({preventScroll:true})
  }
  $("topic").onclick=$("progress").onclick=openMap
  track.onpointermove=e=>{
    if(current<0||e.pointerType==="touch")return
    const rect=track.getBoundingClientRect()
    const i=Math.min(lessons.length-1,Math.max(0,Math.floor((e.clientX-rect.left)*lessons.length/rect.width)))
    peek.textContent=lessons[i].name+" · "+(i===current?"Current":file.done[i]?"Complete":"Remaining")
    peek.hidden=false
    peek.style.left=Math.max(10,Math.min(e.clientX-peek.offsetWidth/2,innerWidth-peek.offsetWidth-10))+"px"
  }
  track.onpointerleave=()=>{peek.hidden=true}
  return {setLessons,update}
}
