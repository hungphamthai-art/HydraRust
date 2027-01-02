type Launch={title:string;cancel:()=>void};
let current:Launch|undefined;
const listeners=new Set<()=>void>();
export const launchState=()=>current;
export function setLaunch(next?:Launch){current=next;for(const listener of listeners) listener();}
export function subscribeLaunch(listener:()=>void){listeners.add(listener);return ()=>{listeners.delete(listener)}}
