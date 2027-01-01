export type Credit = {name:string;type:'Actor'|'Director'|'Writer'|'Composer'};
export type PlaybackInfo = {
  provider:'jellyfin'; itemId:string; kind:'movie'|'episode'; title:string;
  durationMs:number|null; mediaPath:string; method:'direct';
  chapterStartsMs:number[]; credits:Credit[]; sceneFacts:SceneFact[];
};
// Temporal evidence is tied to a particular cut/episode, not a series or its cast list.
export type SceneFact = {startMs:number;endMs:number;label:string;source:string;spoilerSafe:boolean};
export function currentChapter(starts:readonly number[], positionMs:number):number|null {
  if(!Number.isFinite(positionMs)||positionMs<0)return null;
  let current:number|null=null;
  for(let i=0;i<starts.length;i++){
    if(starts[i]>positionMs)break;
    current=i+1;
  }
  return current;
}
export function visibleFacts(items:readonly SceneFact[], positionMs:number):SceneFact[] {
  if(!Number.isFinite(positionMs)||positionMs<0)return [];
  return items.filter(f=>f.spoilerSafe&&Number.isFinite(f.startMs)&&Number.isFinite(f.endMs)&&
    f.startMs>=0&&f.endMs>f.startMs&&f.startMs<=positionMs&&positionMs<f.endMs&&!!f.source.trim());
}
