import {Terminal} from "@xterm/xterm"
import {Unicode11Addon} from "@xterm/addon-unicode11"
import {FitAddon} from "@xterm/addon-fit"
import "@xterm/xterm/css/xterm.css"

export function makeTerminal(parent,send,resize,goto,solution) {
  const vars=getComputedStyle(document.documentElement)
  const css=name=>vars.getPropertyValue("--"+name).trim()
  const fontSize=()=>innerWidth<760?12:Math.min(16,Math.max(13,Math.round(innerWidth/98)))
  const term=new Terminal({fontFamily:css("mono"),fontSize:fontSize(),lineHeight:1.27,
    cursorStyle:"block",cursorInactiveStyle:"outline",cursorBlink:false,scrollback:6000,
    allowProposedApi:true,allowTransparency:false,ignoreBracketedPasteMode:true,
    theme:{background:css("bg"),foreground:css("code-text"),cursor:css("buy"),selectionBackground:css("sel"),
      red:css("red"),brightRed:css("red"),blue:css("num"),brightBlue:css("num"),
      green:css("buy"),brightGreen:css("buy"),cyan:css("str"),brightCyan:css("str"),brightBlack:css("muted"),
      yellow:css("br0"),brightYellow:css("br0"),magenta:css("fn"),brightMagenta:css("fn")},
    linkHandler:{allowNonHttpProtocols:true,activate:(_,uri)=>{if(!uri.startsWith("file:"))return
      let address
      try{address=decodeURI(uri).replaceAll("\\","/")}catch{return}
      if(address.endsWith("/"+path))goto(1,1)
      if(address.endsWith("/"+path.replace(/^exercises\//,"solutions/")))solution()}}
  })
  const fit=new FitAddon()
  term.loadAddon(new Unicode11Addon())
  term.unicode.activeVersion="11"
  term.loadAddon(fit)
  term.open(parent)
  let timer,path="",text="",decoder=new TextDecoder()
  const fitPane=()=>{
    if(term.options.fontSize!==fontSize())term.options.fontSize=fontSize()
    fit.fit()
    term.refresh(0,term.rows-1)
    clearTimeout(timer)
    timer=setTimeout(()=>{if(document.hasFocus()||!document.hidden)resize(term.cols,term.rows)},110)
  }
  new ResizeObserver(fitPane).observe(parent)
  window.addEventListener("focus",fitPane)
  document.addEventListener("visibilitychange",()=>{if(!document.hidden)fitPane()})
  // WebKit can attach the terminal while the native window is still occluded.
  // Redraw from the terminal buffer on reveal without re-running the exercise.
  const repaint=()=>{if(!document.hidden)term.refresh(0,term.rows-1)}
  const visible=new IntersectionObserver(entries=>{
    if(entries[0].isIntersecting){fitPane();requestAnimationFrame(repaint)}
  })
  visible.observe(parent)
  let redraw
  term.onData(key=>send(key))
  term.attachCustomKeyEventHandler(e=>!(e.metaKey||e.ctrlKey&&e.key==="s"))
  term.registerLinkProvider({provideLinks(y,done){
    const buf=term.buffer.active
    let start=y-1,end=y-1
    while(start>0&&buf.getLine(start)?.isWrapped)start--
    while(buf.getLine(end+1)?.isWrapped&&end-start<10)end++
    let line=""
    for(let i=start;i<=end;i++)line+=buf.getLine(i)?.translateToString(i===end)??""
    const coord=n=>({x:n%term.cols+1,y:start+1+Math.floor(n/term.cols)})
    const links=[]
    for(const m of line.replaceAll("\\","/").matchAll(/exercises\/[\w/-]+\.rs:(\d+):(\d+)/g)){
      if(!m[0].startsWith(path+":"))continue
      links.push({text:m[0],range:{start:coord(m.index),end:coord(m.index+m[0].length-1)},
        activate:()=>goto(+m[1],+m[2])})
    }
    done(links)
  }})
  return {
    focus:()=>term.focus(),
    fit:fitPane,
    output(s,file,complete){
      path=file?.path||path
      if(s.clear){term.reset();text="";decoder=new TextDecoder()}
      const bytes=Uint8Array.from(atob(s.output),c=>c.charCodeAt(0))
      text+=decoder.decode(bytes,{stream:true})
      const frame=text.lastIndexOf("\x1b[3J")
      if(frame>=0)text=text.slice(frame+4)
      text=text.slice(-1000000)
      const plain=text.replace(/\x1b\[[0-9;?]*[a-zA-Z]/g,"").replace(/\x1b\]8;[^\x1b]*\x1b\\/g,"")
      const issues=[]
      if(s.mode==="ready"&&!s.passed){
        let isError=false
        for(const line of plain.split("\n")){
          if(/^error(\[|:)/.test(line))isError=true
          if(/^warning/.test(line))isError=false
          const m=line.replaceAll("\\","/").match(/--> (exercises\/[\w/-]+\.rs):(\d+):(\d+)/)
          if(m&&m[1]===path&&isError)issues.push({row:+m[2],col:+m[3]})
        }
      }
      if(bytes.length)term.write(bytes,()=>{
        if(s.mode==="ready"&&issues.length&&!plain.includes("\nHint\r"))term.scrollToTop()
        else if(s.mode==="ready")term.scrollToBottom()
        repaint()
        clearTimeout(redraw)
        redraw=setTimeout(()=>{
          if(!parent.querySelector(".xterm-rows")?.textContent.trim()) {
            fitPane()
            term.scrollToBottom()
            if(issues.length)term.scrollToTop()
            repaint()
          }
        },450)
      })
      complete(issues,plain)
    }
  }
}
