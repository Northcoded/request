/** Getting Cinemania '95 ready to run: Windows 3.11 as it comes from the Internet Archive, set up the way the disc's
 * own installer would have left it. Everything happens here in the browser, and nothing is written back. */
export const HOME = '/api/v1/cinemania/';
const ascii = (b: Uint8Array) => Array.from(b, (c) => String.fromCharCode(c)).join('');
const bytesOf = (s: string) => Uint8Array.from(s, (c) => c.charCodeAt(0) & 255);

async function read(name: string, from: number, size: number) {
  const r = await fetch(HOME + name, { headers: { Range: `bytes=${from}-${from + size - 1}` } });
  if (r.status !== 206) throw new Error(String(r.status));
  return new Uint8Array(await r.arrayBuffer());
}

/** Where the files in one folder of a CD are. */
export function folder(b: Uint8Array) {
  const v = new DataView(b.buffer, b.byteOffset, b.length), found = new Map<string, { at: number; size: number }>();
  for (let p = 0; p < b.length;) {
    const length = b[p];
    // Nothing crosses from one block of 2048 into the next.
    if (!length) { p = (Math.floor(p / 2048) + 1) * 2048; continue; }
    const name = ascii(b.subarray(p + 33, p + 33 + b[p + 32])).replace(/\.?;1$/, '').toUpperCase();
    found.set(name, { at: v.getUint32(p + 2, true) * 2048, size: v.getUint32(p + 10, true) });
    p += length;
  }
  return found;
}
async function disc(names: string[]) {
  const top = await read('disc.iso', 16 * 2048, 2048), v = new DataView(top.buffer);
  if (ascii(top.subarray(1, 6)) !== 'CD001') throw new Error('disc');
  const open = async (e?: { at: number; size: number }) => {
    if (!e || e.size > 4e6) throw new Error('disc');
    return read('disc.iso', e.at, e.size);
  };
  const files = folder(await open(folder(await open({ at: v.getUint32(158, true) * 2048, size: v.getUint32(166, true) })).get('FILES')));
  return Object.fromEntries(await Promise.all(names.map(async (n) => [n, await open(files.get(n))] as const)));
}

/** One text file out of a zip. */
export async function unzip(zip: Uint8Array, name: string) {
  const v = new DataView(zip.buffer, zip.byteOffset, zip.length);
  let end = zip.length - 22;
  while (end >= 0 && v.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw new Error('zip');
  for (let p = v.getUint32(end + 16, true), n = v.getUint16(end + 10, true); n--;) {
    const size = v.getUint16(p + 28, true);
    if (ascii(zip.subarray(p + 46, p + 46 + size)).toUpperCase() === name) {
      const at = v.getUint32(p + 42, true), from = at + 30 + v.getUint16(at + 26, true) + v.getUint16(at + 28, true);
      const body = zip.slice(from, from + v.getUint32(p + 20, true));
      if (!v.getUint16(p + 10, true)) return ascii(body);
      return ascii(new Uint8Array(await new Response(new Blob([body]).stream().pipeThrough(new DecompressionStream('deflate-raw'))).arrayBuffer()));
    }
    p += 46 + size + v.getUint16(p + 30, true) + v.getUint16(p + 32, true);
  }
  throw new Error('zip');
}

/** What Windows wants to know about a font before it opens it. */
export const FONTS = [
  { file: 'MSREF1', name: 'MS Reference 1', up: 2074, lead: 605, gap: 0, high: 2653, usual: 1309, widest: 3302, last: 0xfc },
  { file: 'MSREF2', name: 'MS Reference 2', up: 1869, lead: 177, gap: 130, high: 2225, usual: 1266, widest: 4079, last: 0xeb },
];
/** Windows 3.11 finds a TrueType font through a small file beside it, which installers have Windows make. This is that
 * file, laid out the same way, because Windows also compares the texts in it. */
export function fontFile(f: (typeof FONTS)[number]) {
  const byte = (...n: number[]) => String.fromCharCode(...n), word = (...n: number[]) => n.map((x) => byte(x & 255, x >> 8)).join('');
  const long = (...n: number[]) => n.map((x) => word(x & 65535, x >>> 16)).join(''), sized = (s: string) => byte(s.length) + s, none = (n: number) => '\0'.repeat(n);
  const ttf = f.file + '.TTF';
  const dos = 'MZ' + word(1, 2, 0, 4, 15, 0xffff, 0, 0xb8, 0, 0, 0, 0x40) + none(34) + long(0x80)
    + byte(0x0e, 0x1f, 0xba, 0x0e, 0, 0xb4, 9, 0xcd, 0x21, 0xb8, 1, 0x4c, 0xcd, 0x21) + 'This is a TrueType font, not a program.\r\r\n$\0Kiesa\0';
  const described = word(1, 0, 0x200) + long(0x95) + 'Windows! Windows! Windows!\0\x10\x03\x01\x01'.padEnd(60, '\0')
    + word(0x4003, 0x800, 72, 72, f.up, f.lead, f.gap) + none(3) + word(400) + byte(2) + word(0, f.high) + byte(7) + word(f.usual, f.widest)
    + byte(0x1e, f.last, 1, 2) + word(0) + long(0, 0x76, 0) + '\0' + f.name + '\0' + f.name + '\0Regular\0';
  const resources = word(4, 0x8007, 1, 0, 0, 0x48, Math.ceil(described.length / 16), 0xc50, 0x2c, 0, 0, 0x80cc, 1, 0, 0, 0x40, 8, 0xc50, 0x8001, 0, 0, 0) + sized('FONTDIR');
  const names = 0x40 + resources.length, own = sized(f.file) + none(5), modules = names + own.length, ask = byte(ttf.length + 1) + ttf + '\0';
  const entries = modules + ask.length, title = 'FONTRES:' + f.name;
  const head = 'NE' + byte(5, 16) + word(entries, 2) + long(0) + word(0x8000) + none(18) + word(title.length + 4, 0x40, 0x40, names, modules, modules)
    + long(0x80 + entries + 4) + word(0, 4, 2) + byte(2) + none(7) + word(0x300);
  const library = (dos + head + resources + own + ask + none(4) + byte(title.length + 4) + title).padEnd(0x200, '\0') + '\xc3';
  const all = library.padEnd(0x400, '\0') + ttf.padEnd(0x80, '\0') + described;
  return bytesOf(all.padEnd(Math.ceil(all.length / 16) * 16, '\0'));
}

/** One line of a Windows settings file, changed. */
function line(text: string, was: RegExp, now: string) {
  if (!was.test(text)) throw new Error('windows');
  return text.replace(was, () => now);
}
/** Everything that goes on the C drive, and the disc for the D drive. */
export async function machine() {
  const r = await fetch(HOME + 'windows.zip');
  if (!r.ok) throw new Error(String(r.status));
  const zip = new Uint8Array(await r.arrayBuffer());
  const PROGRAM = ['CNMNIA95.EXE', 'PIDHOLDR.DLL'], LIBRARIES = ['MVFS12.DLL', 'MVBRKR12.DLL', ...FONTS.map((f) => f.file + '.TTF')];
  const [system, win, files] = await Promise.all([unzip(zip, 'WINDOWS/SYSTEM.INI'), unzip(zip, 'WINDOWS/WIN.INI'), disc([...PROGRAM, ...LIBRARIES])]);
  // A screen the size Cinemania was drawn for, and memory instead of a swap file.
  let setup = line(system, /^screen-size=.*$/im, 'screen-size=640\r');
  setup = line(setup, /^PagingFile=.*$/im, 'Paging=No\r').replace(/^MaxPagingFileSize=.*$/im, '\r');
  // The pointer moves exactly as far as it is told to.
  let look = line(win, /^\[windows\]\r?\n/im, '[windows]\r\nMouseSpeed=0\r\n').replace(/^WallPaper=.*$/im, 'WallPaper=(None)\r');
  look = line(look, /^\[fonts\]\r?\n/im, '[fonts]\r\n' + FONTS.map((f) => `${f.name} (TrueType)=${f.file}.FOT\r\n`).join(''));
  const put = (path: string, contents: Uint8Array) => ({ path, contents });
  return [zip,
    ...PROGRAM.map((n) => put('CIN95/' + n, files[n])), ...LIBRARIES.map((n) => put('WINDOWS/SYSTEM/' + n, files[n])),
    ...FONTS.map((f) => put(`WINDOWS/SYSTEM/${f.file}.FOT`, fontFile(f))),
    // These are in the zip too, and that is unpacked last. DOS copies them over.
    put('CIN95/SETUP/SYSTEM.INI', bytesOf(setup)), put('CIN95/SETUP/WIN.INI', bytesOf(look)),
    put('WINDOWS/CINMANIA.INI', bytesOf('[Options]\r\nStartupAudio=on\r\nListMakerList=\r\n\r\n[Files]\r\nInstallPath=C:\\CIN95\r\n\r\n[Windows]\r\nBrowseOnly=0\r\n')),
    put('disc.iso.lazy', bytesOf(location.origin + HOME + 'disc.iso')),
    { dosboxConf: CONF, jsdosConf: { version: '8' } },
  ];
}
const CONF = `[sdl]
autolock=false
[dosbox]
machine=svga_s3
memsize=32
[cpu]
core=auto
cputype=auto
cycles=60000
[mixer]
rate=22050
nosound=false
[sblaster]
sbtype=sb16
irq=7
dma=1
hdma=5
[gus]
gus=false
[autoexec]
mount c .
imgmount d disc.iso -t iso
c:
SET PATH=C:\\;C:\\WINDOWS;
SET TEMP=C:\\WINDOWS\\TEMP
copy c:\\cin95\\setup\\*.ini c:\\windows
windows\\win c:\\cin95\\cnmnia95.exe d:\\cnmnia95.m12
`;

/** What the emulator calls each key. Letters, digits and most signs go by their own character. */
const KEYS: Record<string, number> = { Escape: 256, Enter: 257, Tab: 258, Backspace: 259, Insert: 260, Delete: 261, ArrowRight: 262, ArrowLeft: 263, ArrowDown: 264, ArrowUp: 265,
  PageUp: 266, PageDown: 267, Home: 268, End: 269, ShiftLeft: 340, ControlLeft: 341, AltLeft: 342, ShiftRight: 344, ControlRight: 345, AltRight: 346, Space: 32,
  Quote: 39, Comma: 44, Minus: 45, Period: 46, Slash: 47, Semicolon: 59, Equal: 61, BracketLeft: 91, Backslash: 92, BracketRight: 93, Backquote: 96, NumpadEnter: 257 };
export const keyOf = (code: string) => KEYS[code] ?? (/^(Key|Digit)(.)$/.exec(code)?.[2].charCodeAt(0) ?? (/^F\d+$/.test(code) ? 289 + Number(code.slice(1)) : 0));
/** The key for a typed character, and whether Shift goes with it. */
export function keyFor(c: string): [number, boolean] {
  const plain = "1234567890-=[]\\;',./`", shifted = '!@#$%^&*()_+{}|:"<>?~';
  if (/^[a-z]$/i.test(c)) return [c.toUpperCase().charCodeAt(0), c !== c.toLowerCase()];
  const n = shifted.indexOf(c);
  return n >= 0 ? [plain.charCodeAt(n), true] : c === ' ' || plain.includes(c) ? [c.charCodeAt(0), false] : [0, false];
}

export type Machine = {
  width(): number; height(): number; soundFrequency(): number; pause(): void; resume(): void; exit(): Promise<void>;
  /** Answers once everything sent before it has arrived. */
  asyncifyStats(): Promise<unknown>; sendKeyEvent(key: number, down: boolean): void; sendMouseRelativeMotion(x: number, y: number): void; sendMouseButton(button: number, down: boolean): void;
  events(): { onFrameSize(f: (w: number, h: number) => void): void; onFrame(f: (rgb: Uint8Array | null, rgba: Uint8Array | null) => void): void;
    onSoundPush(f: (s: Float32Array) => void): void; onExit(f: () => void): void };
};
type Emulators = { pathPrefix: string; dosboxWorker(init: unknown[]): Promise<Machine> };
export async function boot(): Promise<Machine> {
  const w = window as unknown as { emulators?: Emulators };
  const [parts] = await Promise.all([machine(), w.emulators ? null : new Promise<void>((ok, no) => {
    const s = document.createElement('script');
    s.src = '/dosbox/emulators.js'; s.onload = () => ok(); s.onerror = () => { s.remove(); no(new Error('emulator')); };
    document.head.append(s);
  })]);
  w.emulators!.pathPrefix = '/dosbox/';
  return w.emulators!.dosboxWorker(parts);
}

/** Moves the pointer to a place. The old mouse only knows how far it moved, so a corner is the one place that is
 * certain, and it goes there first whenever it could be lost. */
export class Pointer {
  private at?: [number, number];
  private sure = 0;
  private wanted?: [number, number];
  private queue: Promise<unknown> = Promise.resolve();
  private held = false;
  private ci: Machine;
  constructor(ci: Machine) { this.ci = ci; }
  private after(f: () => Promise<unknown>) { this.queue = this.queue.then(f, f); }
  private rest = (ms = 12) => new Promise((r) => setTimeout(r, ms));
  /** One report from the old mouse holds no more than 255 steps, and the rest is lost. So each one has to arrive
   * before the next, however busy the computer is. */
  private async step(x: number, y: number) {
    this.ci.sendMouseRelativeMotion(x, y);
    await Promise.race([this.ci.asyncifyStats(), this.rest(3000)]);
    await this.rest();
  }
  private async go([x, y]: [number, number], again: boolean) {
    if (!this.at || again && !this.held) {
      for (let i = 0; i < 8; i++) await this.step(-100, -100);
      // The corner has to be reached before anything else, or both movements are added up.
      await this.rest(40);
      this.at = [0, 0]; this.sure = performance.now();
    }
    let dx = x - this.at[0], dy = y - this.at[1];
    while (dx || dy) {
      const sx = Math.max(-100, Math.min(100, dx)), sy = Math.max(-100, Math.min(100, dy));
      dx -= sx; dy -= sy;
      await this.step(sx, sy);
    }
    this.at = [x, y];
  }
  move(x: number, y: number) {
    const last = this.wanted;
    this.wanted = [Math.round(x), Math.round(y)];
    // One trip to wherever the pointer is by then.
    if (!last) this.after(async () => { const to = this.wanted; this.wanted = undefined; if (to) await this.go(to, false); });
  }
  down(x: number, y: number, button: number) {
    this.after(async () => {
      await this.go([Math.round(x), Math.round(y)], performance.now() - this.sure > 4000);
      await this.rest(40);
      this.held = true; this.ci.sendMouseButton(button, true);
      await this.rest(70);
    });
  }
  up(button: number) { this.after(async () => { this.held = false; this.ci.sendMouseButton(button, false); await this.rest(); }); }
  lost() { this.at = undefined; }
}

/** Plays the sound as it arrives, a moment behind. */
export function speaker(ci: Machine, sound: AudioContext) {
  const rate = ci.soundFrequency();
  let next = 0;
  ci.events().onSoundPush((s) => {
    if (sound.state !== 'running' || !s.length) return;
    const now = sound.currentTime;
    if (next < now + 0.02) next = now + 0.09;
    // Behind by this much, and a little is skipped.
    if (next > now + 0.25) return;
    const b = sound.createBuffer(1, s.length, rate), from = sound.createBufferSource();
    b.copyToChannel(new Float32Array(s), 0); from.buffer = b; from.connect(sound.destination); from.start(next);
    next += s.length / rate;
  });
}
