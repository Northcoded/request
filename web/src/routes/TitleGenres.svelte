<script lang="ts">
  // The certificate and the age as stamps, and each genre in lettering that suits it.
  import TitleAge from './TitleAge.svelte';
  import type { Age, Info } from './titles';
  // While the age is on its way, its place is kept.
  let {info,age,title='',waiting=false}:{info?:Info;age?:Age|null;title?:string;waiting?:boolean}=$props();
  // Widths of the names in genres.svg, for a height of one.
  const drawn:Record<string,number>={Action:2.64,Adventure:3.8,Animation:3.1,Comedy:3.51,Crime:2.31,Documentary:4.46,Drama:2.57,Family:2.45,Fantasy:2.88,History:3,Horror:2.3,Music:2.48,Mystery:3.25,Romance:2.58,'Sci-fi':2.31,'TV Movie':3.13,Thriller:2.92,War:1.6,Western:3.22,Kids:1.24,News:1.94,Reality:4.15,Soap:1.49,Talk:1.46};
  // TV genres come in pairs, such as "Sci-Fi & Fantasy".
  const names=$derived([...new Set((info?.genres??[]).flatMap(g=>g.split(' & ')).map(g=>/^(science fiction|sci-fi)$/i.test(g)?'Sci-fi':g))].slice(0,3));
</script>
{#if info?.certificate||names.length||age}
  <div class="kind" class:full={!!info?.certificate&&(!!age||waiting)}>
    {#if info?.certificate}<span class="stamp"><small>Rated</small>{info.certificate}</span>{/if}
    {#if age}<TitleAge {age} {title}/>{:else if waiting}<span class="hold" aria-hidden="true"></span>{/if}
    <ul aria-label="Genres">{#each names as g (g)}
      <li>{#if drawn[g]}<svg style="width:{drawn[g]}em" role="img" aria-label={g}><use href="/genres.svg#{g.toLowerCase().replace(' ','-')}"/></svg>{:else}{g}{/if}</li>
    {/each}</ul>
  </div>
{/if}
<style>
  .kind{position:relative;display:flex;align-items:center;gap:16px;margin-top:16px}
  .stamp{flex:none;display:grid;justify-items:center;padding:4px 8px 5px;background:var(--ink);color:var(--bg);font-weight:900;font-stretch:78%;font-size:23px;line-height:.92;letter-spacing:-.01em;white-space:nowrap}
  .stamp small{all:unset;font-size:9.5px;font-weight:800;font-stretch:112%;letter-spacing:.06em;line-height:1.2;text-transform:uppercase}
  .hold{flex:none;width:48px}
  ul{list-style:none;margin:0;padding:0;display:flex;min-width:0;align-items:center;gap:0 clamp(12px,1vw,20px)}
  li{min-width:0;font-weight:700;font-size:20px;line-height:1.5}
  svg{display:block;max-width:100%;height:1em;font-size:clamp(36px,2.5vw,44px);fill:currentColor}
  @media(max-width:619px){.kind{margin-top:12px;gap:13px}svg{font-size:34px}ul{gap:0 15px}.full li:nth-child(3){display:none}}
</style>
