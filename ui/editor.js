import {EditorState, StateEffect, StateField} from "@codemirror/state"
import {EditorView, keymap, lineNumbers, highlightActiveLineGutter,
  highlightActiveLine, highlightSpecialChars, Decoration, ViewPlugin} from "@codemirror/view"
import {syntaxHighlighting, HighlightStyle, indentUnit, indentOnInput, bracketMatching, syntaxTree} from "@codemirror/language"
import {defaultKeymap, history, historyKeymap, indentWithTab, undo, redo} from "@codemirror/commands"
import {closeBrackets, closeBracketsKeymap} from "@codemirror/autocomplete"
import {searchKeymap, openSearchPanel} from "@codemirror/search"
import {rust} from "@codemirror/lang-rust"
import {tags as t} from "@lezer/highlight"

const colours=HighlightStyle.define([
  {tag:t.comment,color:"var(--comment)"},
  {tag:[t.keyword,t.operator,t.modifier,t.controlKeyword],color:"var(--kw)"},
  {tag:[t.bool,t.number,t.constant(t.name),t.self],color:"var(--num)"},
  {tag:[t.variableName,t.propertyName],color:"var(--code-text)"},
  {tag:[t.typeName,t.className,t.namespace,t.standard(t.typeName)],color:"var(--type)"},
  {tag:[t.function(t.variableName),t.function(t.propertyName),t.macroName,t.function(t.definition(t.variableName))],color:"var(--fn)"},
  {tag:[t.string,t.character,t.regexp],color:"var(--str)"},
  {tag:[t.escape,t.special(t.string)],color:"var(--num)"},
  {tag:[t.punctuation,t.separator],color:"var(--low)"},
  {tag:t.meta,color:"var(--num)"}
])

// Use Rust's parse tree so that brackets inside strings and comments do not affect the depth.
function bracketColours(view) {
  const marks=[]
  let depth=0
  syntaxTree(view.state).iterate({enter({name,from,to}){
    if(to-from!==1||name.length!==1||!"(){}[]".includes(name))return
    const opening="({[".includes(name)
    if(!opening)depth=Math.max(0,depth-1)
    marks.push(Decoration.mark({class:"b"+(depth%3)}).range(from,to))
    if(opening)depth++
  }})
  return Decoration.set(marks,true)
}
const brackets=ViewPlugin.fromClass(class {
  constructor(view){this.decorations=bracketColours(view)}
  update(u){if(u.docChanged||syntaxTree(u.state)!==syntaxTree(u.startState))this.decorations=bracketColours(u.view)}
},{decorations:v=>v.decorations})
const errors=StateEffect.define()
const diagnostics=StateField.define({
  create:()=>Decoration.none,
  update(value,tr){
    for(const e of tr.effects)if(e.is(errors))return e.value
    return tr.docChanged?Decoration.none:value
  },
  provide:f=>EditorView.decorations.from(f)
})
function location(doc,row,col){
  const line=doc.line(Math.min(doc.lines,Math.max(1,row)))
  return line.from+Array.from(line.text).slice(0,Math.max(0,col-1)).join("").length
}

export function makeEditor(parent,update) {
  const extensions=[
    rust(),syntaxHighlighting(colours),brackets,diagnostics,lineNumbers(),history(),
    EditorState.tabSize.of(4),indentUnit.of("    "),highlightSpecialChars(),indentOnInput(),
    highlightActiveLine(),highlightActiveLineGutter(),bracketMatching(),closeBrackets(),
    // The native selection paints above the active line and inline highlights.
    EditorView.lineWrapping,
    EditorView.contentAttributes.of({"aria-label":"Rust source",spellcheck:"false",autocapitalize:"off",autocorrect:"off"}),
    keymap.of([...closeBracketsKeymap,...defaultKeymap,...historyKeymap,...searchKeymap,indentWithTab]),
    EditorView.updateListener.of(u=>{if(u.docChanged||u.selectionSet)update(u.docChanged)})
  ]
  const view=new EditorView({parent,state:EditorState.create({extensions:[EditorState.readOnly.of(true)]})})
  return {
    get text(){return view.state.doc.toString()},
    get position(){
      const head=view.state.selection.main.head,line=view.state.doc.lineAt(head)
      return 'Ln '+line.number+', Col '+(head-line.from+1)
    },
    destroy(){view.destroy()},
    load(text,pos=0,readOnly=false){
      view.setState(EditorState.create({doc:text,extensions:[...extensions,EditorState.readOnly.of(readOnly),EditorView.editable.of(!readOnly)],selection:{anchor:Math.min(pos,text.length)}}))
    },
    refresh(text){
      const top=view.scrollDOM.scrollTop
      this.load(text,view.state.selection.main.head)
      view.scrollDOM.scrollTop=top
    },
    focus(){view.focus()},
    undo(){undo(view)},redo(){redo(view)},
    find(){openSearchPanel(view)},
    go(row,col){
      const anchor=location(view.state.doc,row,col)
      view.dispatch({selection:{anchor},effects:EditorView.scrollIntoView(anchor,{y:"center"})})
      view.focus()
    },
    flag(positions){
      const doc=view.state.doc,marks=[]
      for(const {row,col} of positions){
        if(!row||row>doc.lines)continue
        const start=location(doc,row,col)
        const word=view.state.wordAt(start)
        if(start<doc.length)marks.push(Decoration.mark({class:"err"}).range(word?.from??start, word?.to??start+1))
      }
      view.dispatch({effects:errors.of(Decoration.set(marks,true))})
    }
  }
}
