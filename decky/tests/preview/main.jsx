import "./pre.js";import React from "react";import{createRoot}from"react-dom/client";import{createPortal}from"react-dom";import p from "/home/claude/ws/decky/src/index.tsx";import{ModalHost}from"./ui.jsx";
window.SP_REACT=React;window.SP_REACTDOM={createPortal};window.CLOSED=0;
const own=p();window.PLUGIN=own;
// as Decky lays a plugin out: its own line, sticky, 16 dots of nothing, and more below than fits
function Panel(){const[on,s]=React.useState(true);window.panel=s;return on?<div style={{paddingBottom:24}}><div style={{position:"sticky",top:0,zIndex:1,display:"flex",alignItems:"center",paddingTop:3,paddingRight:16,paddingLeft:12,height:44,boxSizing:"border-box",gap:10,background:"#0a0b12",color:"#fff"}}><button id="arrow" onClick={()=>window.CLOSED++} style={{width:34,height:24,borderRadius:12,border:0,background:"#ffffff38",color:"#fff",flex:"none"}}>←</button>{own.titleView}<div style={{position:"absolute",left:0,right:0,top:44,height:10,background:"linear-gradient(#0a0b12,transparent)",pointerEvents:"none"}}/></div><div style={{height:"100%",paddingTop:16}}>{own.content}</div></div>:<div>other</div>}
createRoot(document.getElementById("r")).render(<><Panel/><ModalHost/>{Object.entries(window.GLOBALS||{}).map(([k,C])=><C key={k}/>)}</>);
function Toasts(){const[,r]=React.useState(0);window.redraw=()=>r(n=>n+1);return <div/>}
createRoot(document.getElementById("t")).render(<Toasts/>);
