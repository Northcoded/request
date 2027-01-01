// Only enabled in the Request TV shell. No changes to desktop or mobile focus.
export function nextFocus(from, candidates, direction) {
  const vertical = direction === 'ArrowDown' || direction === 'ArrowUp';
  const sign = direction === 'ArrowDown' || direction === 'ArrowRight' ? 1 : -1;
  let best = null, score = Infinity;
  for (const item of candidates) {
    const rect = item.rect;
    const dx = rect.x - from.x, dy = rect.y - from.y;
    const forward = sign * (vertical ? dy : dx);
    if (forward <= 2) continue;
    const cross = Math.abs(vertical ? dx : dy);
    const aligned = cross <= (vertical ? from.w + rect.w : from.h + rect.h) / 2;
    const rank = forward + cross * 3 + (aligned ? 0 : 120);
    if (rank < score) { score = rank; best = item; }
  }
  return best;
}
if (typeof document !== 'undefined' && navigator.userAgent.includes('RequestTV/')) {
  const root = document.documentElement;
  root.classList.add('request-tv');
  const style = document.createElement('style');
  style.textContent = '.request-tv :focus-visible { outline: 3px solid #fff !important; outline-offset: 4px !important; } .request-tv * { scroll-behavior:auto !important; }';
  document.head.append(style);
  const selector = 'a[href],button,input,select,textarea,summary,[tabindex],[contenteditable="true"]';
  const box = e => {
    const r = e.getBoundingClientRect();
    return {x:r.left+r.width/2,y:r.top+r.height/2,w:r.width,h:r.height};
  };
  function available() {
    const scope = document.querySelector('dialog[open], [role="dialog"][aria-modal="true"]') || document;
    return [...scope.querySelectorAll(selector)].filter(e => {
      if (e.tabIndex < 0 || e.matches(':disabled') || e.closest('[inert],[aria-hidden="true"]')) return false;
      const r = e.getBoundingClientRect(), css = getComputedStyle(e);
      return r.width > 0 && r.height > 0 && css.visibility === 'visible' && css.display !== 'none';
    });
  }
  function focus(e) {
    e.focus({preventScroll:true});
    e.scrollIntoView({block:'nearest',inline:'nearest',behavior:'auto'});
  }
  document.addEventListener('keydown', event => {
    if (event.defaultPrevented || event.altKey || event.metaKey || event.ctrlKey ||
        !['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(event.key)) return;
    const active = document.activeElement;
    if (active?.matches('input:not([type="button"]):not([type="submit"]):not([type="checkbox"]):not([type="radio"]),textarea,select,[contenteditable="true"],video')) return;
    const items = available();
    if (!items.length) return;
    if (!items.includes(active)) {
      const first=items.find(e=>{const r=e.getBoundingClientRect();return r.bottom>0&&r.right>0&&r.top<innerHeight&&r.left<innerWidth});
      if (first) { event.preventDefault(); focus(first); }
      return;
    }
    const next = nextFocus(box(active),items.filter(e=>e!==active).map(e=>({e,rect:box(e)})),event.key);
    if (next) { event.preventDefault(); focus(next.e); }
  });
}
