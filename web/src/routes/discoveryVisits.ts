// One snapshot per page load. Navigation within the app keeps the same order.
const key='request.discovery.v1';
type History=Record<string,string[]>;
function load():History {
  try {
    const data=JSON.parse(localStorage.getItem(key)??'{}');
    return data && typeof data==='object' && !Array.isArray(data)?data:{};
  } catch {return {}}
}
const previous=load();
const next={...previous};

export function rememberShelf(name:string,ids:string[]){
  if(!ids.length)return;
  const old=Array.isArray(previous[name])?previous[name]:[];
  const recent=[...new Set([...ids,...old])].slice(0,24);
  if(JSON.stringify(recent)===JSON.stringify(next[name]))return;
  next[name]=recent;
  try {localStorage.setItem(key,JSON.stringify(next))}catch{/* Private browsing */}
}

// Unseen picks retain provider order. Once everyone has had a turn,
// bring back the least recently featured titles first.
export function rotate<T>(name:string,items:T[],id:(i:T)=>string,pinned=0):T[]{
  const old=previous[name];
  if(!Array.isArray(old)||items.length<=pinned+1)return items;
  const rank=(item:T)=>{const n=old.indexOf(id(item));return n<0?0:old.length-n};
  return [...items.slice(0,pinned),...items.slice(pinned).sort((a,b)=>rank(a)-rank(b))];
}
