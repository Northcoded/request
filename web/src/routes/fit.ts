/** Draws one word as wide as its box, the way it would be set on a poster. */
export function fit(el: HTMLElement, tallest = 74) {
  const letters = () => el.textContent?.trim().length ?? 0;
  const draw = () => {
    const room = el.clientWidth;
    if (!room) return;
    const n = letters();
    el.style.fontStretch = (n <= 4 ? 120 : n <= 6 ? 100 : n <= 9 ? 78 : 66) + '%';
    el.style.fontSize = '100px';
    const range = document.createRange();
    range.selectNodeContents(el);
    const wide = range.getBoundingClientRect().width;
    el.style.fontSize = Math.min(tallest, Math.floor(1000 * room / Math.max(wide, 1)) / 10 - .4) + 'px';
  };
  let last = 0;
  const watch = new ResizeObserver(() => { if (el.clientWidth !== last) { last = el.clientWidth; draw(); } });
  const words = new MutationObserver(draw);
  watch.observe(el);
  words.observe(el, { characterData: true, childList: true, subtree: true });
  void document.fonts?.ready.then(draw);
  return { destroy() { watch.disconnect(); words.disconnect(); } };
}
