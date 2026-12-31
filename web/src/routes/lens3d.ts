// What a camera adds: bright things glow, and the edges are a little soft and a little apart.
import { HalfFloatType, LinearFilter, LinearMipmapLinearFilter, Mesh, OrthographicCamera, PlaneGeometry, Scene, ShaderMaterial, Vector2, WebGLRenderTarget, type Camera, type WebGLRenderer } from 'three';

const VERTEX='varying vec2 at;void main(){at=uv;gl_Position=vec4(position.xy,0.,1.);}';
export function lens(gl:WebGLRenderer){
  const whole=new WebGLRenderTarget(4,4,{type:HalfFloatType,samples:4}), bright=new WebGLRenderTarget(4,4,{type:HalfFloatType,depthBuffer:false,generateMipmaps:true,minFilter:LinearMipmapLinearFilter,magFilter:LinearFilter});
  const pick=new ShaderMaterial({depthTest:false,depthWrite:false,uniforms:{seen:{value:whole.texture},one:{value:new Vector2()}},vertexShader:VERTEX,fragmentShader:`
    varying vec2 at;uniform sampler2D seen;uniform vec2 one;
    vec3 take(vec2 o){vec3 c=min(texture2D(seen,at+o*one).rgb,vec3(7.));float l=max(c.r,max(c.g,c.b));return c*smoothstep(.95,2.4,l);}
    void main(){gl_FragColor=vec4((take(vec2(-1.,-1.))+take(vec2(1.,-1.))+take(vec2(-1.,1.))+take(vec2(1.,1.)))*.25,1.);}`});
  const show=new ShaderMaterial({depthTest:false,depthWrite:false,uniforms:{seen:{value:whole.texture},glow:{value:bright.texture},one:{value:new Vector2()}},vertexShader:VERTEX,fragmentShader:`
    varying vec2 at;uniform sampler2D seen,glow;uniform vec2 one;
    // Small pictures have square corners, so each is looked at four times.
    vec3 soft(float l){vec2 o=one*exp2(l)*.75;return (textureLod(glow,at+vec2(-o.x,-o.y*.4),l).rgb+textureLod(glow,at+vec2(o.x*.4,-o.y),l).rgb+textureLod(glow,at+vec2(o.x,o.y*.4),l).rgb+textureLod(glow,at+vec2(-o.x*.4,o.y),l).rgb)*.25;}
    void main(){
      vec2 off=at-.5;off*=dot(off,off)*.007;
      vec3 c=vec3(texture2D(seen,at+off).r,texture2D(seen,at).g,texture2D(seen,at-off).b);
      c+=soft(0.)*.16+soft(1.)*.17+soft(2.)*.18+soft(3.)*.17+soft(4.)*.15+soft(5.)*.12;
      gl_FragColor=vec4(c,1.);
      #include <tonemapping_fragment>
      #include <colorspace_fragment>
    }`});
  const flat=new Mesh(new PlaneGeometry(2,2),show), stage=new Scene(), front=new OrthographicCamera(-1,1,1,-1,0,1);flat.frustumCulled=false;stage.add(flat);
  return {
    size(w:number,h:number){const x=Math.max(8,Math.round(w/4)), y=Math.max(8,Math.round(h/4));whole.setSize(w,h);bright.setSize(x,y);pick.uniforms.one.value.set(1/w,1/h);show.uniforms.one.value.set(1/x,1/y)},
    render(scene:Scene,eye:Camera){
      gl.setRenderTarget(whole);gl.render(scene,eye);
      flat.material=pick;gl.setRenderTarget(bright);gl.render(stage,front);
      flat.material=show;gl.setRenderTarget(null);gl.render(stage,front);
    },
    dispose(){whole.dispose();bright.dispose();pick.dispose();show.dispose();flat.geometry.dispose()},
  };
}
