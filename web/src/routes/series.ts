// Preserve shelf order and never merge titles by display name.
export function bySeries<T extends {kind:string;tmdb?:string}>(rows:T[]){
  const result:T[][]=[], shows=new Map<string,T[]>();
  for(const row of rows){
    const id=row.kind==='tv'||row.kind==='season'?row.tmdb:undefined;
    const found=id&&shows.get(id);
    if(found){found.push(row);continue}
    const group=[row];
    result.push(group);
    if(id)shows.set(id,group);
  }
  return result;
}

export function contents(rows:{season?:number;episode?:number}[]){
  const packs=new Set(rows.filter(t=>!t.episode&&t.season).map(t=>t.season));
  const singles=new Set(rows.filter(t=>t.episode&&!packs.has(t.season)).map(t=>t.season+'/'+t.episode));
  const count=(n:number,label:string)=>n?n+' '+label+(n===1?'':'s'):'';
  return [count(packs.size,'season'),count(singles.size,'episode')].filter(Boolean).join(' · ');
}
