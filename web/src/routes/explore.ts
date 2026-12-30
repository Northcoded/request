import type {Shown} from './Shelf.svelte';

type Pick = [number,string];
// Positive IDs are TMDB movies, negative IDs are TV. Books use the existing catalogue.
type Collection = {name:string; picks:Pick[]; books?:string[]; match?:RegExp};
export const collections:Collection[]=[
  {name:'Late-night stoner comedies',picks:[
    [115,'The Big Lebowski'],
    [10147,'Pineapple Express'],
    [9571,'Dazed and Confused'],
    [11282,'Harold & Kumar Go to White Castle']
  ]},
  {name:'Black-and-white mysteries',picks:[
    [1092,'The Third Man'],
    [963,'The Maltese Falcon'],
    [996,'Double Indemnity'],
  ]},
  {name:'Feels like the holidays',picks:[
    [771,'Home Alone'],
    [1585,"It's a Wonderful Life"],
    [10719,'Elf'],
    [562,'Die Hard']
  ],match:/\b(christmas|hanukkah|holiday season|santa claus|yuletide)\b/i},
  {name:'The neighbours know something',picks:[
    [567,'Rear Window'],
    [-107113,'Only Murders in the Building'],
    [-1920,'Twin Peaks']
  ],books:['The Thursday Murder Club'],match:/\b(neighbours?|neighbors?|small town)\b/i},
  {name:'Space is a terrible workplace',picks:[
    [348,'Alien'],
    [286217,'The Martian'],
    [-63639,'The Expanse'],
    [62,'2001: A Space Odyssey']
  ],books:['Project Hail Mary'],match:/\b(astronauts?|spaceship|space station|interstellar)\b/i},
  {name:'Time is stuck on repeat',picks:[
    [137,'Groundhog Day'],
    [137113,'Edge of Tomorrow'],
    [-84977,'Russian Doll'],
    [105,'Back to the Future']
  ],books:['The Time Machine'],match:/\b(time loop|time travel|same day)\b/i},
  {name:'Dinner guests who bite',picks:[
    [6114,'Bram Stoker’s Dracula'],
    [-83631,'What We Do in the Shadows'],
    [923,'Dawn of the Dead']
  ],books:['Dracula'],match:/\b(vampires?|undead|zombies?)\b/i},
  {name:'Absolutely do not open that door',picks:[
    [694,'The Shining'],
    [141,'Donnie Darko'],
    [-66732,'Stranger Things'],
    [348,'Alien']
  ],books:['Frankenstein','Alice’s Adventures in Wonderland'],match:/\b(haunted|forbidden|portal)\b/i},
  {name:'A boat was a mistake',picks:[
    [578,'Jaws'],
    [597,'Titanic'],
    [22,'Pirates of the Caribbean: The Curse of the Black Pearl']
  ],books:['Moby-Dick','Treasure Island'],match:/\b(shipwreck|pirates?|submarine|lost at sea)\b/i},
  {name:'Insults in formal wear',picks:[
    [4348,'Pride & Prejudice'],
    [-33907,'Downton Abbey'],
    [120467,'The Grand Budapest Hotel']
  ],books:['Pride and Prejudice'],match:/\b(aristocracy|regency|aristocrats?)\b/i},
  {name:'Everybody is lying',picks:[
    [546554,'Knives Out'],
    [210577,'Gone Girl'],
    [963,'The Maltese Falcon'],
    [-19885,'Sherlock']
  ],books:['The Thursday Murder Club'],match:/\b(whodunit|murder mystery|detective)\b/i},
  {name:'The machine has other plans',picks:[
    [78,'Blade Runner'],
    [264660,'Ex Machina'],
    [-42009,'Black Mirror'],
    [62,'2001: A Space Odyssey']
  ],books:['Frankenstein','The Time Machine'],match:/\b(androids?|robots?|artificial intelligence)\b/i}
];

export type Discovery = Shown & {overview?:string};
export function mixes<T extends Discovery>(pool:T[],enrich:(i:Omit<Discovery,"book">)=>T){
  return collections.map(({name,picks,books,match})=>{
    const items:T[]=picks.map(([id,title])=>{
      const kind=id<0?'tv':'movie',tmdb=String(Math.abs(id));
      const found=pool.find(i=>i.kind===kind&&i.tmdb===tmdb);
      return found?{...found,pick:true}:enrich({id:'tmdb:'+kind+':'+tmdb,kind,tmdb,title,pick:true});
    });
    for(const book of books??[]){
      const found=pool.find(i=>i.kind==='book'&&i.title===book);
      if(found)items.splice(1,0,found);
    }
    if(match)for(const item of pool){
      if(items.length>=14)break;
      if(match.test(item.title+' '+(item.overview??''))&&!items.some(x=>x.id===item.id||x.kind===item.kind&&x.title===item.title))items.push(item);
    }
    return {name,items};
  });
}
