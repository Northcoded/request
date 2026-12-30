import type {Shown} from './Shelf.svelte';

type Pick = [number,string,string];
// Positive IDs are TMDB movies, negative IDs are TV. Books use the existing catalogue.
type Collection = {name:string; note:string; picks:Pick[]; books?:string[]; match?:RegExp};
export const collections:Collection[]=[
  {name:'Late-night stoner comedies',note:'One minor errand. Several extremely bad decisions.',picks:[
    [115,'The Big Lebowski','A rug turns into a whole investigation.'],
    [10147,'Pineapple Express','A rare strain leads straight to a very bad night.'],
    [9571,'Dazed and Confused','One long last day of school in 1976.'],
    [11282,'Harold & Kumar Go to White Castle','The longest possible route to a burger.']
  ]},
  {name:'Black-and-white mysteries',note:'Follow the shadows. Everyone has an alibi.',picks:[
    [1092,'The Third Man','Listen for the zither, then look in the doorway.'],
    [963,'The Maltese Falcon','A detective, a bird and a room full of liars.'],
    [996,'Double Indemnity','The confession comes first.'],
  ]},
  {name:'Feels like the holidays',note:'Snowed in, overfed and trying to keep the family together.',picks:[
    [771,'Home Alone','The ultimate bad day for two burglars.'],
    [1585,"It's a Wonderful Life",'See Bedford Falls through a stranger’s eyes.'],
    [10719,'Elf','A very tall fish out of water.'],
    [562,'Die Hard','For the person who starts this argument every December.']
  ],match:/\b(christmas|hanukkah|holiday season|santa claus|yuletide)\b/i},
  {name:'The neighbours know something',note:'A suspicious window, a quiet street and a very busy amateur detective.',picks:[
    [567,'Rear Window','See how much trouble one camera can cause.'],
    [-107113,'Only Murders in the Building','Three neighbours turn a murder into a podcast.'],
    [-1920,'Twin Peaks','Order the pie. Stay for the stranger things in the woods.']
  ],books:['The Thursday Murder Club'],match:/\b(neighbours?|neighbors?|small town)\b/i},
  {name:'Space is a terrible workplace',note:'Bad managers, broken equipment and no ride home.',picks:[
    [348,'Alien','Read the fine print before taking a salvage job.'],
    [286217,'The Martian','A survival story for anyone who likes solving problems.'],
    [-63639,'The Expanse','Every shift in the belt could be your last.'],
    [62,'2001: A Space Odyssey','Never let the computer run the meeting.']
  ],books:['Project Hail Mary'],match:/\b(astronauts?|spaceship|space station|interstellar)\b/i},
  {name:'Time is stuck on repeat',note:'One more chance to get yesterday right.',picks:[
    [137,'Groundhog Day','The alarm clock is the villain.'],
    [137113,'Edge of Tomorrow','A time loop with a very steep learning curve.'],
    [-84977,'Russian Doll','Birthday parties should have an exit.'],
    [105,'Back to the Future','Go back far enough and even your parents look unfamiliar.']
  ],books:['The Time Machine'],match:/\b(time loop|time travel|same day)\b/i},
  {name:'Dinner guests who bite',note:'Gothic romance meets a very particular diet.',picks:[
    [6114,'Bram Stoker’s Dracula','Come for the castle, stay for the costumes.'],
    [-83631,'What We Do in the Shadows','Immortal roommates still argue about chores.'],
    [923,'Dawn of the Dead','The mall stays open very late.']
  ],books:['Dracula'],match:/\b(vampires?|undead|zombies?)\b/i},
  {name:'Absolutely do not open that door',note:'Curiosity wins. It usually does.',picks:[
    [694,'The Shining','An empty hotel with a very full guest list.'],
    [141,'Donnie Darko','Follow the rabbit at your own risk.'],
    [-66732,'Stranger Things','The kids have a better plan than the adults.'],
    [348,'Alien','The quarantine procedure was there for a reason.']
  ],books:['Frankenstein','Alice’s Adventures in Wonderland'],match:/\b(haunted|forbidden|portal)\b/i},
  {name:'A boat was a mistake',note:'No dry socks. No easy way back.',picks:[
    [578,'Jaws','Listen to the first two notes and try to relax.'],
    [597,'Titanic','The most dramatic crossing of the Atlantic.'],
    [22,'Pirates of the Caribbean: The Curse of the Black Pearl','A stolen ship and an even stranger crew.']
  ],books:['Moby-Dick','Treasure Island'],match:/\b(shipwreck|pirates?|submarine|lost at sea)\b/i},
  {name:'Insults in formal wear',note:'Elaborate manners, absolutely vicious conversation.',picks:[
    [4348,'Pride & Prejudice','Watch the hand on the way out of the carriage.'],
    [-33907,'Downton Abbey','Every seating arrangement is a political decision.'],
    [120467,'The Grand Budapest Hotel','A concierge takes professional courtesy very seriously.']
  ],books:['Pride and Prejudice'],match:/\b(aristocracy|regency|aristocrats?)\b/i},
  {name:'Everybody is lying',note:'Pick a suspect before the second act.',picks:[
    [546554,'Knives Out','A family reunion with a spectacularly inconvenient will.'],
    [210577,'Gone Girl','Every new detail changes the story.'],
    [963,'The Maltese Falcon','Even the object of the chase has a secret.'],
    [-19885,'Sherlock','Watch the clues appear before anyone else notices.']
  ],books:['The Thursday Murder Club'],match:/\b(whodunit|murder mystery|detective)\b/i},
  {name:'The machine has other plans',note:'An invention gets a mind of its own.',picks:[
    [78,'Blade Runner','A rainy night for a very difficult question.'],
    [264660,'Ex Machina','A job interview where nobody knows who is being tested.'],
    [-42009,'Black Mirror','The future is already in your pocket.'],
    [62,'2001: A Space Odyssey','A very polite computer says no.']
  ],books:['Frankenstein','The Time Machine'],match:/\b(androids?|robots?|artificial intelligence)\b/i}
];

export type Discovery = Shown & {overview?:string; staff?:string};
export function mixes<T extends Discovery>(pool:T[],enrich:(i:Omit<Discovery,"book">)=>T){
  return collections.map(({name,note,picks,books,match})=>{
    const items:T[]=picks.map(([id,title,staff])=>{
      const kind=id<0?'tv':'movie',tmdb=String(Math.abs(id));
      const found=pool.find(i=>i.kind===kind&&i.tmdb===tmdb);
      return found?{...found,staff}:enrich({id:'tmdb:'+kind+':'+tmdb,kind,tmdb,title,staff});
    });
    for(const book of books??[]){
      const found=pool.find(i=>i.kind==='book'&&i.title===book);
      if(found)items.splice(1,0,found);
    }
    if(match)for(const item of pool){
      if(items.length>=14)break;
      if(match.test(item.title+' '+(item.overview??''))&&!items.some(x=>x.id===item.id||x.kind===item.kind&&x.title===item.title))items.push(item);
    }
    return {name,note,items};
  });
}
