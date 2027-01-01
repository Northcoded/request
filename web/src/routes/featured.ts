/** Picked by hand. Each one plays in a browser and has stills, as of the day it was added. */
const PICKS:[id:string,title:string,year:number][]=[
  ['1981.08.01_MTV_First_Four_Hours_12am_Saturday_August_1st_1981','MTV: The First Four Hours',1981],
  ['TripDown1905','A Trip Down Market Street',1906],
  ['snick-or-treat-1993','SNICK or Treat',1993],
  ['Apollo1116mmOnboardFilm','Apollo 11: The Onboard Film',1969],
  ['Night_Of_The_Living_Dead_raw_HD_WS','Night of the Living Dead',1968],
  ['DuckandC1951','Duck and Cover',1951],
  ['halloween-iii-season-of-the-witch-tv','MonsterVision: Halloween III',1998],
  ['MyMovie_20190318','Sherlock Jr.',1924],
  ['the-invasion-of-nintendo-1995-promo-vhs','The Invasion of Nintendo',1995],
  ['Sita_Sings_the_Blues','Sita Sings the Blues',2008],
  ['mr.-dressup-1984-01-02','Mr. Dressup',1984],
  ['ATripToTheMoonGeorgeMelies','A Trip to the Moon',1902],
  ['design-for-dreaming-1956-10mbps','Design for Dreaming',1956],
  ['CarnivalofSouls','Carnival of Souls',1962],
  ['The_3rd_Max_Headroom_Incident_Rare','The Max Headroom Incident',1987],
  ['motherofalldemos_reel1','The Mother of All Demos',1968],
  ['snick-10-02-93','A Night of SNICK',1993],
  ['metropolis-1927-english-titles','Metropolis',1927],
  ['Houseint1954','The House in the Middle',1954],
  ['Expo_67','Expo 67',1967],
  ['tnt-monstervision-the-lost-boys','MonsterVision: The Lost Boys',1998],
  ['Gertie','Gertie the Dinosaur',1914],
  ['macintosh-1984-intro','Introducing the Macintosh',1984],
  ['TheLastManOnEarthHD','The Last Man on Earth',1964],
  ['PopeyeTheSailorMeetsSindbadTheSailor_540','Popeye Meets Sindbad',1936],
  ['1951penpointpercussionbynormanmclarennfb1080mp4','Pen Point Percussion',1951],
  ['House_On_Haunted_Hill.avi','House on Haunted Hill',1959],
  ['revolution-a-demonstration-of-the-video-toaster-1992-vhs','Revolution: The Video Toaster',1992],
  ['his_girl_friday','His Girl Friday',1940],
  ['TheGeneral_201312','The General',1926],
  ['ElephantsDream','Elephants Dream',2006],
  ['reefer_madness1938','Reefer Madness',1936],
  ['silent-winsor-mccay-the-famous-cartoonist-of-the-n-y-herald-and-his-moving-comics-aka-little-nemo','Little Nemo',1911],
  ['TheStranger_0','The Stranger',1946],
];
/** Five a day, and all of them get their turn before one comes back. */
export function featured(day:Date){
  const n=Math.floor(Date.UTC(day.getFullYear(),day.getMonth(),day.getDate())/864e5);
  return Array.from({length:5},(_,i)=>PICKS[(n*5+i)%PICKS.length]).map(([id,title,year])=>({id:'archive:'+id,kind:'archive' as const,title,year,poster:'https://archive.org/services/img/'+id}));
}
