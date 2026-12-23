<script lang="ts">
  // The paper's own summary, not a quotation, so it carries no quote marks.
  import type { Review } from './titles';
  let {review}:{review:Review}=$props();
</script>
<figure class="review">
  {#if review.stars!=null}<div class="stars" role="img" aria-label="{review.stars} out of 5 stars">{#each [1,2,3,4,5] as n (n)}<svg viewBox="0 0 24 24" class:on={n<=(review.stars??0)} aria-hidden="true"><path d="M12 1.6l3.2 6.9 7.4.9-5.5 5.1 1.5 7.4L12 18.2l-6.6 3.7 1.5-7.4L1.4 9.4l7.4-.9z"/></svg>{/each}</div>{/if}
  <blockquote>{review.text}</blockquote>
  <figcaption>{#if review.critic}<strong>{review.critic}</strong>,&nbsp;{/if}<a href={review.url} target="_blank" rel="noreferrer">{review.paper}</a></figcaption>
</figure>
<style>
  figure{margin:20px 0 0;padding:1px 0 1px 16px;border-left:3px solid var(--hot);max-width:520px}
  .stars{display:flex;gap:3px;margin-bottom:7px}
  svg{width:20px;height:20px;fill:#ffffff2e}
  .on{fill:var(--hot)}
  blockquote{margin:0;padding:0;border:0;font-size:clamp(16px,1.15vw,19px);font-weight:600;font-stretch:92%;line-height:1.32;text-wrap:pretty;display:-webkit-box;-webkit-line-clamp:4;line-clamp:4;-webkit-box-orient:vertical;overflow:hidden}
  figcaption{margin-top:7px;font-size:14.5px;line-height:1.4;opacity:.95}
  figcaption a{display:inline!important;padding:6px 0!important;text-decoration:underline!important;text-underline-offset:3px}
  @media(max-width:619px){figure{margin:0}}
</style>
