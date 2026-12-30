<script lang="ts">
  // The sign over the Video Store. It stutters on when someone walks in, and one letter has a loose wire.
  // A tap switches it off and on, with the sound of it.
  import {neonSound} from './neon';
  let on=$state(true);
  const words=['VIDEO','STORE'];
</script>
<h1 class:on aria-label="Video Store">
  {#each words as word,w (word)}<span class="word w{w}" aria-hidden="true">{#each word as letter,n (n)}<b class:loose={w===1&&n===3}><i>{letter}</i>{letter}</b>{/each}</span>{/each}
  <button aria-label={on?'Switch the sign off':'Switch the sign on'} onclick={()=>{on=!on;neonSound(on)}}></button>
</h1>
<style>
  h1{position:relative;width:fit-content;margin:0 0 20px!important;padding:.17em .22em .19em .22em;border:.045em solid #4a3550;border-radius:.24em;line-height:.86!important;letter-spacing:.01em!important;transition:border-color .1s,box-shadow .1s}
  h1 .word{display:block;width:auto;margin:0;padding:0;background:none;font:inherit;letter-spacing:inherit;box-shadow:none}
  .w0{--gas:#ff4fa8}.w1{--gas:#ffb24d}
  /* The tube itself, and over it the same letters lit. */
  h1 b{all:unset;position:relative;display:inline-block;margin-right:.06em;font:inherit;font-stretch:112%;color:#0000;-webkit-text-stroke:.034em color-mix(in oklab,var(--gas) 30%,#2b2030)}
  h1 i{all:unset;position:absolute;inset:0;font:inherit;font-stretch:112%;opacity:0;-webkit-text-stroke:.026em #fff4ec;
    filter:drop-shadow(0 0 .02em var(--gas)) drop-shadow(0 0 .05em var(--gas)) drop-shadow(0 0 .16em var(--gas))}
  h1.on i{opacity:1;animation:strike 1.5s linear both}
  h1.on .w1 i{animation-delay:.22s}
  h1.on .loose i{animation:strike 1.5s linear .22s both,buzz 11s linear 4s infinite}
  h1.on{border-color:#ffd9ef;box-shadow:0 0 .05em #ff4fa8,0 0 .22em #ff4fa8a0,inset 0 0 .05em #ff4fa8,inset 0 0 .2em #ff4fa860;animation:frame 1.5s linear both}
  /* Slow enough to be easy on everyone's eyes: never more than three flashes in a second. */
  @keyframes strike{0%,5%{opacity:0}6%,10%{opacity:.85}11%,30%{opacity:.06}31%,37%{opacity:.75}38%,61%{opacity:.1}62%,73%{opacity:.9}74%,78%{opacity:.55}79%,100%{opacity:1}}
  @keyframes buzz{0%,88%{opacity:1}89%,90%{opacity:.25}91%,94%{opacity:.95}95%,97%{opacity:.35}98%,100%{opacity:1}}
  @keyframes frame{0%,30%{border-color:#4a3550;box-shadow:none}31%,37%{border-color:#ffd9ef}38%,61%{border-color:#4a3550;box-shadow:none}62%,100%{border-color:#ffd9ef}}
  button{position:absolute;inset:-.1em;background:none;border:0;padding:0;cursor:pointer}
  button:focus-visible{outline:3px solid var(--ink);outline-offset:4px}
  @media(prefers-reduced-motion:reduce){h1.on i,h1.on .loose i,h1.on{animation:none}}
</style>
