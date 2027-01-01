const m=window.MOCK; export const callable=(n)=>async(...a)=>typeof m[n]==="function"?m[n](...a):(n in m?m[n]:{}); window.EV={};window.TOASTS=[];export const addEventListener=(a,b)=>{(window.EV[a]??=[]).push(b);return b},removeEventListener=()=>{},toaster={toast(t){window.TOASTS.push(t);window.redraw&&window.redraw()}}; export const definePlugin=f=>f;

export const openFilePicker=async()=>undefined;
export const routerHook={addPatch(a,b){return b},removePatch(){},addGlobalComponent(n,c){(window.GLOBALS??={})[n]=c},removeGlobalComponent(n){delete window.GLOBALS?.[n]}};export const FileSelectionType={FILE:0,FOLDER:1};
