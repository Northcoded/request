// The Video Store game's rules, without a store: node --experimental-strip-types tests/shift_bench.mjs
import assert from 'node:assert/strict';
import {Shift,LENGTH} from '../web/src/routes/shift.ts';
const tapes=Array.from({length:60},(_,n)=>({aisle:n%6,title:'Tape '+n}));
const seeded=(s)=>()=>((s=Math.imul(s^s>>>15,1|s)+0x6d2b79f5|0)>>>0)/4294967296;

// One tape's whole life: asked for, taken, rented, back, rewound, shelved.
{
  const s=new Shift({day:1,extras:[]},tapes,seeded(3));
  while(!s.orders.length)s.tick(.5);
  const o=s.orders[0], right=o.tape??tapes.findIndex(t=>t.aisle===o.aisle), wrong=tapes.findIndex((t,n)=>t.aisle!==o.aisle&&n!==right);
  assert(s.take(wrong));assert.equal(s.give(o.id),false);assert.equal(s.earned,0);
  assert.equal(s.shelve(tapes[wrong].aisle),1);assert.equal(s.earned,0,'Putting back a tape taken by mistake pays nothing');
  assert(s.take(right));assert(!s.take(right),'There is one of each');
  assert(s.give(o.id));assert(s.earned>=4&&!s.shelved(right));
  while(!s.bin.length)s.tick(.5);
  assert.equal(s.empty(),1);assert.equal(s.shelve(tapes[right].aisle),0,'Not before it is rewound');
  let n=0;while(s.wind(.1))n++;
  assert(n>15);const before=s.earned;assert.equal(s.shelve(tapes[right].aisle),1);assert.equal(s.earned,before+1);assert(s.shelved(right));
}
// Somebody who does nothing serves nobody. A quick clerk does better than a slow one, and later days are harder.
function play(seconds,day,extras=[]){
  const s=new Shift({day,extras},tapes,seeded(11));let busy=seconds;
  while(s.open){
    s.tick(.25);busy-=.25;
    if(busy<=0&&s.orders.length){const o=s.orders[0],t=o.tape??tapes.findIndex((x,n)=>x.aisle===o.aisle&&s.shelved(n));if(t>=0&&s.take(t))s.give(o.id);while(s.empty())while(s.wind(9));for(let a=0;a<6;a++)s.shelve(a);busy=seconds}
  }
  assert(s.stars>=0&&s.stars<=5&&s.earned<=s.served*9+20,'More than the server would believe');
  return s;
}
const idle=play(1e9,1),slow=play(16,1),quick=play(9,1),late=play(16,14),helped=play(16,14,['chairs','popcorn']);
assert.equal(idle.served,0);assert.equal(idle.stars,0);
assert(quick.served>=slow.served&&quick.served>7,'quick served '+quick.served);
assert(late.lost>slow.lost&&helped.earned>late.earned&&LENGTH>60);
console.log('shift: passed. Served by a slow clerk '+slow.served+', a quick one '+quick.served+', on a late day '+late.served+' and lost '+late.lost);
