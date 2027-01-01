// Puts the emulator that /cinemania runs in next to the app. It is js-dos' own build of DOSBox (GPL-2.0,
// github.com/js-dos/emulators) with one change: a file called "x.lazy" holds an address, and "x" is then read from
// there piece by piece. Without that a whole CD would have to fit in memory before anything starts.
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
const from = new URL('./node_modules/emulators/', import.meta.url), to = new URL('./static/dosbox/', import.meta.url);
mkdirSync(to, { recursive: true });
for (const f of ['emulators.js', 'wdosbox.wasm', 'wlibzip.js', 'wlibzip.wasm']) copyFileSync(new URL('dist/' + f, from), new URL(f, to));
copyFileSync(new URL('LICENSE', from), new URL('LICENSE.txt', to));
const was = 'Module.FS.writeFile(path+"/"+filename,body)', code = readFileSync(new URL('dist/wdosbox.js', from), 'utf8');
if (code.split(was).length !== 2) throw new Error('This version of emulators writes its files differently. See web/emulator.mjs.');
writeFileSync(new URL('wdosbox.js', to), code.replace(was, () =>
  'if(filename.endsWith(".lazy")){Module.FS.createLazyFile(path,filename.slice(0,-5),new TextDecoder().decode(body),true,false)}else ' + was));
