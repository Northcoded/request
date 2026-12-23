import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
export default {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter(),
    // The same page also answers at /movie/578/jaws, so its files need full paths.
    paths: { relative: false },
    prerender: {
      // The first page links to book covers, which the Rust server answers.
      handleHttpError: ({ path, message }) => {
        if (!path.startsWith('/api/')) throw new Error(message);
      }
    }
  }
};
