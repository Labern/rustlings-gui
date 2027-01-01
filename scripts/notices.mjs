import fs from "node:fs"
import path from "node:path"
import {execFileSync} from "node:child_process"
const lock=JSON.parse(fs.readFileSync("package-lock.json"))
const texts=new Map()
function collect(heading,dir) {
  const files=fs.readdirSync(dir).filter(f=>/^(licen[cs]e|copying|copyright|notice)([.\-_]|$)/i.test(f))
  if (!files.length) {console.log(heading);return}
  for (const f of files) {
    if(!fs.statSync(path.join(dir,f)).isFile())continue
    const body=fs.readFileSync(path.join(dir,f),"utf8").trim()
    if(!texts.has(body))texts.set(body,[])
    texts.get(body).push(heading)
  }
}
for (const [dir,pkg] of Object.entries(lock.packages)) {
  if (dir&&!pkg.dev)collect(dir.replace("node_modules/","")+" "+pkg.version+" · "+pkg.license,dir)
}
const targets=process.argv.slice(2)
if(!targets.length)targets.push(execFileSync("rustc",["-vV"],{encoding:"utf8"}).match(/host: (\S+)/)[1])
const seen=new Set()
for(const target of targets) {
  const meta=JSON.parse(execFileSync("cargo",["metadata","--locked","--offline","--format-version","1","--filter-platform",target],{maxBuffer:50e6}))
  for(const pkg of meta.packages){
    if(!pkg.source||seen.has(pkg.id))continue
    seen.add(pkg.id)
    collect(pkg.name+" "+pkg.version+" · "+pkg.license,path.dirname(pkg.manifest_path))
  }
}
for (const [text,pkgs] of texts)console.log("\n"+pkgs.join(", ")+"\n\n"+text+"\n")
