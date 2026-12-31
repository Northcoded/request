// The Video Store game's rules, without a store: node --experimental-strip-types tests/shift_bench.mjs
import assert from 'node:assert/strict';
import {Shift,fresh,buy,rent,LENGTH} from '../web/src/routes/shift.ts';
const tapes=Array.from({length:60},(_,n)=>({aisle:n%6,title:'Tape '+n}));
const seeded=(s)=>()=>((s=Math.imul(s^s>>>15,1|s)+0x6d2b79f5|0)>>>0)/4294967296;

// One tape's whole life: asked for, taken, rented, back, rewound, shelved.
{
  const s=new Shift(fresh(),tapes,seeded(3));
  while(!s.orders.length)s.tick(.5);
  const o=s.orders[0], right=o.tape??tapes.findIndex(t=>t.aisle===o.aisle), wrong=tapes.findIndex((t,n)=>t.aisle!==o.aisle&&n!==right);
  assert(s.take(wrong));assert.equal(s.give(o.id),false);assert.equal(s.run.cash,20);
  assert.equal(s.shelve(tapes[wrong].aisle),1);assert.equal(s.run.cash,20,'Putting back a tape taken by mistake pays nothing');
  assert(s.take(right));assert(!s.take(right),'There is one of each');
  assert(s.give(o.id));assert(s.run.cash>=24&&!s.shelved(right));
  while(!s.bin.length)s.tick(.5);
  assert.equal(s.empty(),1);assert.equal(s.shelve(tapes[right].aisle),0,'Not before it is rewound');
  let n=0;while(s.wind(.1))n++;
  assert(n>15);const before=s.run.cash;assert.equal(s.shelve(tapes[right].aisle),1);assert.equal(s.run.cash,before+1);assert(s.shelved(right));
}
// Somebody who does nothing loses. Somebody decent gets through the first week and then has to hurry.
function play(seconds,days=30){
  let run=fresh();const roll=seeded(11);
  for(let d=0;d<days;d++){
    const s=new Shift(run,tapes,roll);let busy=seconds;
    while(s.open){
      s.tick(.25);busy-=.25;
      if(busy<=0&&s.orders.length){const o=s.orders[0],t=o.tape??tapes.findIndex((x,n)=>x.aisle===o.aisle&&s.shelved(n));if(t>=0&&s.take(t))s.give(o.id);while(s.empty())while(s.wind(9));for(let a=0;a<6;a++)s.shelve(a);busy=seconds}
    }
    if(!s.settle().paid)return d+1;
    run=s.run;for(const e of ['shoes','popcorn','chairs','sign'])run=buy(run,e);
  }
  return days+1;
}
assert.equal(play(1e9),1);
const slow=play(16),quick=play(9);
assert(slow>=3&&slow<=15,'slow lasted '+slow);assert(quick>slow&&quick<31,'quick lasted '+quick);
assert(rent(1)<rent(2)&&LENGTH>60);
console.log('shift: passed. An idler lasts 1 day, a slow clerk '+slow+', a quick one '+quick);
