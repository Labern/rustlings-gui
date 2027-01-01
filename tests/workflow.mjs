import {chromium} from "playwright"
import {spawn,execFileSync} from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import os from "node:os"
import assert from "node:assert/strict"

const tmp=fs.mkdtempSync(path.join(os.tmpdir(),"Rustlings GUI test "))
const capture=process.env.CAPTURES
const chrome=await chromium.launch({channel:"chrome"})
const workspace=path.join(tmp,"rustlings")
const link=path.join(tmp,"connect")
execFileSync("rustlings",["init"],{cwd:tmp,input:"\n"})
const binary=process.env.GUI_BINARY||path.resolve("target/release/rustlings-gui"+(process.platform==="win32"?".exe":""))
const app=spawn(binary,["--web","--port","0","--test-connection",link],{cwd:workspace,stdio:"ignore"})
const page=await chrome.newPage({viewport:{width:1350,height:820}})
page.setDefaultTimeout(8000)
const issues=[]
page.on("pageerror",e=>issues.push(e.message))
const wait=ms=>new Promise(r=>setTimeout(r,ms))
const shot=async label=>{if(capture)await page.screenshot({path:path.join(capture,label+".png")})}
const see=async (id,text)=>{await page.waitForFunction(([id,text])=>document.getElementById(id)?.innerText?.includes(text),[id,text]);console.log(id,text)}
const click=id=>page.locator("#"+id).click()
const content=page.locator("#editor .cm-content")
const change=async text=>{
  await content.click({position:{x:15,y:15}})
  await page.keyboard.press("ControlOrMeta+a")
  await page.keyboard.insertText(text)
}
const save=async()=>page.keyboard.press("ControlOrMeta+s")
const state=async()=>await page.locator("#state").innerText()
try{
  for(let i=0;i<150&&!fs.existsSync(link);i++)await wait(40)
  const invitation=fs.readFileSync(link,"utf8")
  const origin=invitation.split("/#")[0]
  assert.equal((await fetch(origin+"/api",{method:"POST",headers:{"Origin":origin,"X-Session":"unpaired"},body:"{}"})).status,403)
  assert.equal((await fetch(origin+"/api",{method:"POST",headers:{"Origin":"https://example.org"},body:"{}"})).status,403)
  await page.goto(invitation)
  await see("run","Start")
  await click("run")
  await see("state","Passed")
  await shot("intro")
  await click("next")
  await see("name","intro2.rs")
  await see("state","1 error")
  await see("chapter","Intro");await see("part","2 of 2");await see("count","1 / 94")
  assert.equal(await page.locator("#track .complete").count(),1)
  assert.equal(await page.locator("#track .current").count(),1)
  assert.equal(await page.locator("#resources a").nth(1).getAttribute("href"),"https://rustlings.rust-lang.org/")
  assert.equal(await page.locator("#resources a").nth(2).getAttribute("href"),"https://rust-lang.org/")
  await wait(180)
  await shot("fail")
  // Exercise the link in the actual terminal instead of calling the editor API.
  const bounds=await page.locator(".xterm-screen").boundingBox()
  const cell=await page.locator(".xterm-rows > div").first().boundingBox()
  await page.mouse.move(bounds.x+145,bounds.y+cell.height*1.5)
  await wait(150)
  await page.mouse.click(bounds.x+145,bounds.y+cell.height*1.5)
  await wait(160)
  assert.match(await page.locator("#position").innerText(),/Ln 3, Col 5/)
  console.log("Compiler link focused the correct line and column")
  await click("hint");await see("hint","Hide hint");await shot("hint")
  await click("hint");await see("hint","Hint");await see("state","1 error")
  const changed='fn main() { println!("Hello world!"); }\n'
  const file=path.join(workspace,"exercises/00_intro/intro2.rs")
  await change(changed);await save();await see("state","Passed")
  assert.equal(fs.readFileSync(file,"utf8"),changed)
  await wait(250);await shot("pass")
  const solution=page.locator(".xterm-rows > div").filter({hasText:"Solution for comparison"}).first()
  const r=await solution.boundingBox()
  await page.mouse.move(r.x+300,r.y+r.height/2)
  await wait(180);await page.mouse.click(r.x+300,r.y+r.height/2)
  await see("dialog-title","Rustlings solution")
  await page.waitForSelector("#solution .cm-content")
  await shot("reference")
  await page.getByRole('button',{name:"Close",exact:true}).click()
  await change('fn main() { missing_ident; }');await save()
  await change('fn main() { println!("Last save wins"); }');await save()
  await page.waitForFunction(()=>document.querySelector(".xterm-rows").textContent.includes("Last save wins"))
  await see("state","Passed")
  console.log("Two rapid saves checked")
  fs.writeFileSync(file,'fn main() { unknown; }')
  await see("state","1 error")
  assert.match(await content.innerText(),/unknown/)
  await change("fn main() { let local = 5; }")
  fs.writeFileSync(file,"fn main() { let remote = 9; }")
  await see("save","Review");await click("save")
  await see("body","remote");await see("body","local")
  await page.getByRole('button',{name:"Load from disk"}).click()
  assert.match(await content.innerText(),/remote/)
  await change(changed);await click("save")
  await page.waitForFunction(()=>document.querySelector(".xterm-rows").textContent.includes("Hello world!"))
  await see("state","Passed");await click("next");await see("name","variables1.rs")
  await see("state","error")
  await click("exercises");await see("run","Open");await wait(250);await shot("list")
  await page.keyboard.press("ArrowDown");await wait(100);await click("run");await see("name","variables2.rs")
  await see("state","error")
  await page.locator("#terminal").click();await page.keyboard.press("q");await see("state","Stopped")
  await click("run");await see("state","error")
  await page.setViewportSize({width:390,height:844});await wait(450)
  assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),390)
  await shot("phone");await page.setViewportSize({width:810,height:480});await wait(500);await shot("compact")
  await page.reload();await see("name","variables2.rs")
  await see("count","2 / 94")
  await click("topic")
  await see("summary","2 complete")
  await click("remaining")
  assert.equal(await page.locator("#map button").count(),92)
  await page.locator("#filter").fill("structs1")
  await page.locator("#filter").press("Enter")
  await see("name","structs1.rs");await see("chapter","Structs");await see("part","1 of 3")
  await see("state","7 errors");await see("count","2 / 94")
  assert.equal(await page.locator("#reference").getAttribute("href"),"https://doc.rust-lang.org/book/ch05-01-defining-structs.html")
  await page.setViewportSize({width:1380,height:840});await wait(500);await shot("structs")
  await click("progress");await wait(160);await shot("map")
  await page.locator('button[aria-label="intro2 · Complete"]').click()
  await see("name","intro2.rs");await see("state","Passed");await see("count","2 / 94")
  await change("fn main() { /* unsaved */ }")
  await click("progress")
  await page.locator('button[aria-label="variables1 · Remaining"]').click()
  await see("mapNote","Save your edits")
  await page.getByRole("button",{name:"Close",exact:true}).click()
  assert.match(await content.innerText(),/unsaved/)
  await change('fn main(){std::thread::sleep(std::time::Duration::from_secs(6));}')
  await save();await see("run","Stop");await wait(550);await click("run");await see("state","Stopped")
  await change('fn main(){ println!("Recovered"); }')
  await save();await see("state","Passed")
  await page.waitForFunction(()=>document.querySelector(".xterm-rows").textContent.includes("Recovered"))

  // Browser zoom must reach the browser even when the editor or terminal has focus.
  const panes=["#editor .cm-content","#terminal textarea"]
  for(const pane of panes){
    const allowed=await page.locator(pane).evaluate(el=>["+", "-"].every(key=>
      el.dispatchEvent(new KeyboardEvent("keydown",{key,ctrlKey:true,bubbles:true,cancelable:true}))))
    assert.ok(allowed)
  }
  // Stand in for the native webview bridge and check the shortcuts against a real course.
  const progress=path.join(workspace,".rustlings-state.txt")
  const saved=fs.readFileSync(progress,"utf8")
  await page.addInitScript(()=>{
    window.nativeKey=localStorage.getItem("connection")
    window.messages=[]
    window.ipc={postMessage:cmd=>window.messages.push(cmd)}
  })
  await page.reload();await see("name","intro2.rs");await see("count","2 / 94")
  await change("fn main() { /* draft */ }")
  for(const pane of panes){
    await page.locator(pane).focus()
    for(const key of ["Meta+=","Meta+-","Control+Shift+=","Control+-","Control+0"])
      await page.keyboard.press(key)
  }
  const commands=await page.evaluate(()=>window.messages.filter(cmd=>cmd.startsWith("zoom")))
  assert.deepEqual(commands,Array(4).fill(["zoom-in","zoom-out"]).flat())
  assert.match(await content.innerText(),/draft/)
  assert.equal(fs.readFileSync(progress,"utf8"),saved)
  assert.match(fs.readFileSync(file,"utf8"),/Recovered/)
  console.log("Zoom preserved progress, saved code and unsaved edits in both panes")
  assert.deepStrictEqual(issues,[])
  console.log("PASS")
}catch(e){
  console.error("FAIL",e.message.split("#connect=")[0],await state(),issues)
  await shot("failure");process.exitCode=1
}finally{
  app.kill();await chrome.close();fs.rmSync(tmp,{recursive:true,force:true})
}
