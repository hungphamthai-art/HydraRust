import "./pre.js";import React from "react";import{createRoot}from"react-dom/client";import p from "/home/claude/ws/decky/src/index.tsx";import{ModalHost}from"./ui.jsx";
window.SP_REACT=React;createRoot(document.getElementById("r")).render(<>{p().content}<ModalHost/></>);

function Toasts(){const[,r]=React.useState(0);window.redraw=()=>r(n=>n+1);return <div>{window.TOASTS.map((t,i)=><div key={i} style={{display:"flex",width:318,height:74,boxSizing:"border-box",padding:10,gap:13,background:"#1f252e",marginBottom:12,alignItems:"center",font:"14px sans-serif",color:"#fff",boxShadow:"0 6px 18px #0009"}}><div style={{width:50,height:50,flex:"none",display:"flex"}}>{t.logo}</div><div style={{minWidth:0,flex:1}}><div>{t.title}</div><div style={{fontSize:13}}>{t.body}</div></div></div>)}</div>}
createRoot(document.getElementById("t")).render(<Toasts/>);
