// The sound of the sign's switch. Only ever after a tap.
let sound:HTMLAudioElement|undefined, ctx:AudioContext|undefined;
export function neonSound(on:boolean){
  try{
    sound??=new Audio('/neon.mp3');
    sound.pause();sound.currentTime=0;
    if(on){sound.volume=.55;void sound.play().catch(()=>{});return}
    // Off is only the switch: a short knock of noise.
    const c=ctx??=new AudioContext(), t=c.currentTime+.01;
    void c.resume();
    const n=c.createBuffer(1,c.sampleRate*.03,c.sampleRate), d=n.getChannelData(0);
    for(let i=0;i<d.length;i++)d[i]=(Math.random()*2-1)*(1-i/d.length)**6;
    const knock=c.createBufferSource(), low=c.createBiquadFilter(), out=c.createGain();
    knock.buffer=n;low.type='lowpass';low.frequency.value=1500;out.gain.value=.22;
    knock.connect(low).connect(out).connect(c.destination);knock.start(t);
  }catch{/* A quiet sign is fine too. */}
}
