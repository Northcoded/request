// The switch and the hum of the sign, made on the spot. Only ever after a tap.
let ctx:AudioContext|undefined;
export function neonSound(on:boolean){
  try{
    ctx??=new AudioContext();
    void ctx.resume();
    const c=ctx, t=c.currentTime+.01, out=c.createGain();
    out.gain.value=.22;out.connect(c.destination);
    // The switch: a short knock of noise.
    const n=c.createBuffer(1,c.sampleRate*.03,c.sampleRate), d=n.getChannelData(0);
    for(let i=0;i<d.length;i++)d[i]=(Math.random()*2-1)*(1-i/d.length)**6;
    const knock=c.createBufferSource(), low=c.createBiquadFilter();
    knock.buffer=n;low.type='lowpass';low.frequency.value=on?2600:1500;
    knock.connect(low).connect(out);knock.start(t);
    if(!on)return;
    // Then the tube: mains hum with an edge, catching three times before it holds.
    const hum=c.createOscillator(), edge=c.createOscillator(), tube=c.createBiquadFilter(), g=c.createGain();
    hum.type='sawtooth';hum.frequency.value=120;edge.type='square';edge.frequency.value=240.7;
    tube.type='bandpass';tube.frequency.value=950;tube.Q.value=.8;
    hum.connect(tube);edge.connect(tube);tube.connect(g).connect(out);
    g.gain.setValueAtTime(0,t);
    for(const [at,level] of [[.08,.7],[.15,0],[.46,.6],[.55,0],[.92,.75],[1.1,.3]])g.gain.setValueAtTime(level,t+at);
    g.gain.exponentialRampToValueAtTime(.001,t+2.8);
    for(const o of [hum,edge]){o.start(t);o.stop(t+2.9)}
  }catch{/* A quiet sign is fine too. */}
}
