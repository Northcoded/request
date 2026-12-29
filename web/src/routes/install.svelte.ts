type Prompt = Event & { prompt(): Promise<void> };

/** Request as an app of its own. Browsers offer that once, often before anyone opens Settings. */
class Install {
  offer = $state.raw<Prompt>();
  done = $state(false);
  constructor() {
    if (typeof window === 'undefined') return;
    this.done = matchMedia('(display-mode: standalone)').matches;
    // Keep the browser's own install behaviour; only remember the offer for the Settings button.
    window.addEventListener('beforeinstallprompt', (e) => { this.offer = e as Prompt; });
    window.addEventListener('appinstalled', () => { this.done = true; this.offer = undefined; });
  }
  async ask() {
    await this.offer?.prompt();
    this.offer = undefined;
  }
}
export const install = new Install();
