// How people are painted. The mesh only says which part a point belongs to and where it was before anybody moved
// (tools/people.mjs). Everything with a clear edge is worked out from that: eyes, brows, lips, seams, prints.
export const PERSON_VERTEX=`
  vRest=position/16000.;vPart=joint.w;
  mat4 pose=bones[int(joint.x+.5)]*(joint.z/255.)+bones[int(joint.y+.5)]*(1.-joint.z/255.);
  p=pose*vec4(vRest,1.);n=mat3(pose)*n;`;
export const PERSON_PAINT=`
uniform vec3 dye[7];uniform vec4 wear;uniform vec3 gaze;
float hash(vec3 p){return fract(sin(dot(p,vec3(12.99,78.23,37.72)))*43758.55);}
float cloud(vec3 p){vec3 i=floor(p),f=fract(p);f=f*f*(3.-2.*f);
  return mix(mix(mix(hash(i),hash(i+vec3(1,0,0)),f.x),mix(hash(i+vec3(0,1,0)),hash(i+vec3(1,1,0)),f.x),f.y),mix(mix(hash(i+vec3(0,0,1)),hash(i+vec3(1,0,1)),f.x),mix(hash(i+vec3(0,1,1)),hash(i+vec3(1,1,1)),f.x),f.y),f.z);}
vec3 bump(vec3 n,float h,float much){
  vec3 dx=dFdx(vP),dy=dFdy(vP),a=cross(dy,n),b=cross(n,dx);float det=dot(dx,a);
  vec3 g=sign(det)*(dFdx(h)*a+dFdy(h)*b);return normalize(abs(det)*n-much*g);
}
float inside(float d,float soft){return 1.-smoothstep(-soft,soft,d);}
void face(inout vec3 c,inout vec3 n,inout float shade,inout float glossy,inout float coarse,vec3 q){
  float ax=abs(q.x),px=max(fwidth(q.x)+fwidth(q.y),.0003);
  vec3 blood=dye[0]*vec3(1.08,.62,.56);
  c=mix(c,blood,.34*exp(-dot(vec2(ax-.041,q.y-1.606),vec2(ax-.041,q.y-1.606))*1900.)*step(q.z,-.02));
  c=mix(c,blood,.4*exp(-dot(vec2(q.x,q.y-1.612),vec2(q.x,q.y-1.612))*7000.)*step(q.z,-.09));
  c=mix(c,blood,.35*smoothstep(.07,.084,ax)*step(1.59,q.y)*step(q.y,1.68));
  // A shadow of a beard.
  c=mix(c,c*vec3(.72,.72,.76),wear.w*.5*smoothstep(1.6,1.578,q.y)*smoothstep(1.5,1.535,q.y)*step(q.z,-.0));
  if(q.z<-.05){
    float w=.0225,m=q.x/w,arch=1.-m*m;
    float top=1.5736+.0092*arch*(1.-.22*exp(-m*m*18.)),low=1.5736-.0102*arch;
    float lip=inside(max(q.y-top,low-q.y),px)*step(ax,w);
    c=mix(c,mix(blood*vec3(.86,.72,.74),dye[0]*vec3(.95,.42,.42),wear.z),lip*(.62+.3*wear.z));glossy+=lip*.5;
    c*=1.-.72*inside(abs(q.y-1.5738-.0015*m*m)-.0007,px)*step(ax,w*1.04);
    c*=1.-.4*inside(length(vec2(ax-.0062,(q.y-1.6008)*1.5))-.0028,px*2.);
    // Brows.
    float t=clamp((ax-.013)/.036,0.,1.),by=1.6565+.0042*sin(t*2.6)-.0014*wear.z;
    float brow=inside(abs(q.y-by)-mix(.0036,.0011,t)*mix(1.,.62,wear.z),px+.0007)*step(.011,ax)*step(ax,.05);
    c=mix(c,dye[1]*.7,brow*(.62+.3*cloud(q*vec3(900.,300.,300.))));
    // Eyes.
    vec2 e=vec2(ax-.0308,q.y-1.6392);float u=e.x/.0148,open=1.-gaze.z;
    float up=(.0067*(1.-u*u)+.0011*u)*open-.0044*(1.-u*u)*(1.-open),down=-.0046*(1.-u*u);
    float eye=inside(max(e.y-up,down-e.y),px*.8)*step(abs(u),1.);
    if(eye>0.){
      vec2 at=vec2(q.x-sign(q.x)*.0308-gaze.x*.0042,e.y-gaze.y*.0028-.0004);float d=length(at);
      vec3 ball=vec3(.56,.54,.52)*(1.-.45*smoothstep(up-.0036,up,e.y))*(1.-.25*u*u);
      ball=mix(ball,mix(dye[6]*1.5,dye[6]*.35,smoothstep(.0028,.0061,d)),inside(d-.0061,px*.7));
      ball=mix(ball,vec3(.012),inside(d-.0027,px*.7));
      ball+=vec3(1.1)*inside(length(at-vec2(.0019,.0021))-.0011,px*.6);
      c=mix(c,ball,eye);n=normalize(mix(n,vec3(0.,.2,-1.)*.0+n,1.));glossy=mix(glossy,1.4,eye);coarse=mix(coarse,.05,eye);
    }
    float lid=inside(abs(e.y-up)-mix(.0006,.0011,wear.z),px*.7)*step(abs(u),1.06);
    c=mix(c,vec3(.03,.02,.018),lid*.88);
    c*=1.-.25*inside(abs(e.y-up-.0042)-.0005,px)*step(abs(u),.95)-.14*inside(abs(e.y-down+.0008)-.0006,px)*step(abs(u),1.);
    shade*=1.-.32*exp(-dot(vec2(ax-.022,q.y-1.648),vec2(ax-.022,q.y-1.648))*5200.);
  }
  // Under the jaw.
  shade*=1.-.5*smoothstep(1.555,1.52,q.y)*smoothstep(.03,-.03,q.z)*smoothstep(1.44,1.5,q.y);
}
void paint(inout vec3 c,inout vec3 n,inout float shade,inout float glossy,inout float coarse,inout float wrap,inout float rim){
  vec3 q=vRest;int k=int(vPart+.5);float ax=abs(q.x),px=max(fwidth(q.x)+fwidth(q.y),.0004),seed=wear.x;
  c=dye[k];rim=1.;glossy=.05;coarse=.6;wrap=.28;
  if(k==0){
    wrap=.3;glossy=.55;coarse=.34;
    c*=.94+.12*cloud(q*70.+seed);c=mix(c,c*vec3(1.05,.86,.82),.35*cloud(q*24.));
    n=bump(n,cloud(q*900.),.00009);
    if(q.y>1.45&&ax<.12)face(c,n,shade,glossy,coarse,q);
    else if(q.y<.86&&ax>.25){c=mix(c,c*vec3(1.05,.72,.66),.4*cloud(q*120.));}
  }else if(k==1){
    // Hair: long thin streaks, and a sheen across them.
    float s=cloud(vec3(q.x*330.,q.y*26.,q.z*330.)),b=cloud(vec3(q.x*90.,q.y*9.,q.z*90.)+seed);
    c*=.62+.42*s+.24*b;if(q.y<1.606&&q.z<.012&&ax<.075)c*=.5+.25*s;n=bump(n,s+b,.0011);glossy=.55;coarse=.5;wrap=.25;
    shade*=.72+.28*smoothstep(1.5,1.7,q.y);
  }else if(k==2||k==5){
    if(k==5&&q.y>1.5){glossy=.08;c*=.9+.15*cloud(q*300.);
      // The front of a cap.
      c=mix(c,vec3(.9,.88,.8),.9*inside(length(vec2(q.x,q.y-1.732)*vec2(1.,1.25))-.021,px)*step(q.z,-.05));n=bump(n,cloud(q*vec3(700.)),.0002);return;}
    int kind=int(wear.y+.5);
    if(k==5)kind=0;
    float side=q.z<.0?1.:0.;
    if(kind==1){float b=fract(q.y*11.);c=mix(c,dye[5],inside(abs(b-.5)-.2,px*11.));}
    if(kind==2){float a=fract(q.x*13.+.5*sign(q.x)),b=fract(q.y*13.);c=mix(c,dye[5]*.5,.5*inside(abs(a-.5)-.17,px*13.));c=mix(c,dye[5]*.5,.5*inside(abs(b-.5)-.17,px*13.));c=mix(c,vec3(.75,.7,.6),.55*max(inside(abs(a-.1)-.02,px*13.),inside(abs(b-.1)-.02,px*13.)));}
    if(kind==3&&side>0.){vec2 e=vec2(q.x,q.y-1.27);float ring=length(e)-.058;c=mix(c,dye[5],inside(ring,px));c=mix(c,dye[2]*.6,inside(abs(e.y+.012*sin(e.x*70.))-.013,px)*inside(ring,px));}
    if(kind==4){c=mix(c,dye[5],smoothstep(.0-px,px,ax-.105-(1.44-q.y)*.22));}
    if(kind==5){float b=q.y+q.x*.45;c=mix(c,dye[5],smoothstep(-px,px,b-1.3));c=mix(c,vec3(.8,.78,.72),inside(abs(b-1.295)-.012,px));}
    if(kind==6){
      // On the clock: a dark collar, a lanyard and a name.
      c=mix(c,vec3(.03,.03,.045),smoothstep(-px,px,q.y-1.43+ax*.12)+inside(abs(ax-.0)-.012,px)*side*step(1.32,q.y));
      float strap=abs(ax-(q.y-1.13)*.24);c=mix(c,vec3(.55,.06,.1),inside(strap-.006,px)*side*step(1.14,q.y));
      vec2 t=vec2(q.x,q.y-1.105);float card=max(abs(t.x)-.034,abs(t.y)-.043);
      c=mix(c,vec3(.86,.85,.8),inside(card,px)*side);c=mix(c,vec3(.1,.1,.13),inside(max(abs(t.x)-.022,abs(abs(t.y+.012)-.009)-.0032),px)*side);c=mix(c,vec3(.55,.06,.1),inside(max(abs(t.x)-.034,abs(t.y-.03)-.012),px)*side);
    }
    float weave=cloud(q*vec3(520.,780.,520.)),fold=cloud(q*vec3(17.,9.,17.)+seed)+.5*cloud(q*vec3(34.,20.,34.)+seed);
    n=bump(n,weave*.02+fold,.0036);c*=.9+.16*weave;shade*=.84+.2*fold;
    // Ribbing round the neck, and in the armpits it gets dark.
    if(k==2)c*=1.-.2*inside(abs(length(vec2(q.x,q.z-.015))-.078)-.006,px)*step(1.42,q.y);
    shade*=1.-.45*exp(-pow(length(vec2(ax-.16,q.y-1.26))/.055,2.));
  }else if(k==3){
    bool denim=wear.w<2.;float weave=cloud(q*vec3(900.,420.,900.)),fold=cloud(q*vec3(26.,15.,26.)+seed*3.);
    c*=.82+.3*weave;n=bump(n,weave*.02+fold,.0036);shade*=.84+.2*fold;
    // Faded where they bend and rub.
    float worn=exp(-pow((q.y-.68)/.17,2.))*smoothstep(.0,-.07,q.z)+.7*exp(-pow((q.y-.49)/.05,2.))*smoothstep(-.01,-.06,q.z);
    c=mix(c,c*1.9+.02,.42*worn*(.6+.6*fold));
    float seam=inside(abs(q.z-.004)-.0014,px)*step(.12,ax);c*=1.-.35*seam;
    c=mix(c,vec3(.02),inside(abs(q.y-.975)-.0165,px)*.9);c=mix(c,vec3(.7,.62,.4),inside(max(ax-.02,abs(q.y-.975)-.013),px)*step(q.z,0.));
    shade*=1.-.5*exp(-pow(length(vec2(ax*1.4,q.y-.82))/.07,2.));shade*=.8+.2*smoothstep(.03,.2,q.y);
  }else if(k==4){
    glossy=.5;coarse=.2;float sole=inside(q.y-.03,px);
    c=mix(c,vec3(.46,.44,.39),sole);c=mix(c,dye[5]*.8,inside(abs(q.y-.052+q.z*.35)-.006,px)*step(q.z,.06)*(1.-sole));
    c=mix(c,vec3(.85),inside(abs(fract(q.z*62.)-.5)-.16,px*62.)*inside(abs(ax-.108)-.016,px)*step(.066,q.y)*step(q.z,-.012)*step(-.085,q.z));
    shade*=.7+.3*smoothstep(.0,.05,q.y);
  }else{glossy=1.8;coarse=.04;}
}`;
