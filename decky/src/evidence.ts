import type { GameTrophies, Trophy } from "./trophies";

export function verifiedList(game:GameTrophies): GameTrophies {
  let removed = 0;
  const trophies = game.trophies.map(t => {
    if (!t.unlock || (t.unlock.how === "detected" && t.trust !== "manual" && t.way !== "hand")) return t;
    removed++;
    return {...t, unlock:null};
  });
  const originals=trophies.filter(t=>!t.own && !t.hub);
  if(!removed && originals.length===trophies.length) return game;
  return {...game,trophies,unlocked:originals.filter(t=>!!t.unlock).length,
    total:game.complete?originals.length:game.total,complete:game.complete && originals.length>0,
    points:originals.reduce((sum,t)=>sum+(t.unlock ? (t.points ?? 0) : 0),0)};
}

export function evidence(t:Trophy) {
  if (!t.unlock) return "Chưa có bằng chứng mở khóa";
  if (t.trust === "reconstructed") return "Khôi phục từ tiến trình đã lưu";
  if (t.way === "save") return "Đã đối chiếu với save";
  if (t.way === "hours") return "Dựa trên thời gian chơi";
  if (t.trust === "verified") return "Đã xác minh";
  return "Đã phát hiện trong dữ liệu game";
}

export function stamp(rows:[string,number][]) {
  return JSON.stringify([...rows].sort(([a],[b])=>a.localeCompare(b)));
}
export function orderByRarity(list:Trophy[]) {
  return [...list].sort((a,b)=>(a.percent ?? Infinity)-(b.percent ?? Infinity));
}

export function sourceName(t:Trophy){
  const name=t.unlock?.proof?.trim();
  if(!name || /secret|password|credential|token|[\/\\\x00-\x1f]/i.test(name) || name.length>90) return "";
  return name.replace(/^save:/,"");
}
export function strictMarks(game:GameTrophies|undefined){
  if(!game?.complete || game.total<1)return [];
  const list=game.trophies.filter(t=>!t.own && !t.hub);
  if(list.length!==game.total||new Set(list.map(t=>t.name)).size!==list.length)return [];
  const confirmed=list.filter(t=>t.name && t.unlock?.how==="detected" && t.way!=="hours" && t.way!=="hand" && t.trust!=="manual");
  const rare=list.filter(t=>typeof t.percent==="number" && t.percent>0 && t.percent<=5);
  return [
    {title:"Trọn bộ",text:"Đạt toàn bộ thành tựu gốc",have:confirmed.length,need:list.length},
    ...(rare.length>=3?[{title:"Vượt số đông",text:"Đạt mọi mục có tối đa 5% người chơi mở khóa",have:rare.filter(t=>confirmed.includes(t)).length,need:rare.length}]:[])
  ];
}
