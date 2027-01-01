import { get, writable } from 'svelte/store';
import { appFetch } from './session';

/** Why notifications are or aren't on, for this device. */
export type PushState = 'checking'|'on'|'off'|'blocked'|'insecure'|'install'|'unsupported';
export const push=writable<PushState>('checking');
export const everything=writable(false);

const DEVICE='request.device', SCOPE='request.push.everything';
const read=(k:string)=>{try{return localStorage.getItem(k)}catch{return null}};
const write=(k:string,v:string|null)=>{try{if(v===null)localStorage.removeItem(k);else localStorage.setItem(k,v)}catch{/* Private browsing. */}};
/** Tells the server which device is asking, so only that one is notified. */
export const deviceHeader=():Record<string,string>=>{const id=read(DEVICE);return id?{'X-Request-Device':id}:{}};

const post=(path:string,body:unknown,keepalive=false)=>appFetch('/api/v1/push'+path,{method:'POST',keepalive,
  headers:{'Content-Type':'application/json'},body:JSON.stringify(body),signal:AbortSignal.timeout(20000)});
export const apple=()=>/iPhone|iPad|iPod/.test(navigator.userAgent)||(navigator.platform==='MacIntel'&&navigator.maxTouchPoints>1);
export const app=()=>matchMedia('(display-mode: standalone)').matches||(navigator as {standalone?:boolean}).standalone===true;

function blocked():PushState|undefined{
  if(!window.isSecureContext)return 'insecure';
  if(apple()&&!app())return 'install';
  if(!('serviceWorker' in navigator)||!('PushManager' in window)||!('Notification' in window))return 'unsupported';
  if(Notification.permission==='denied')return 'blocked';
}
/** Goes up with every Turn off, so a renewal that was under way can't turn it on again. */
let offs=0;
async function register(reg:ServiceWorkerRegistration){
  const before=offs, sub=await subscribe(reg);
  if(offs!==before){await sub.unsubscribe().catch(()=>{});return}
  const r=await post('',{...sub.toJSON(),everything:get(everything)});
  if(!r.ok)throw new Error();
  const {device}=await r.json();
  if(offs!==before){await post('/off',{device},true).catch(()=>{});await sub.unsubscribe().catch(()=>{});return}
  write(DEVICE,device);
  push.set('on');
}
async function subscribe(reg:ServiceWorkerRegistration){
  const r=await appFetch('/api/v1/push',{signal:AbortSignal.timeout(15000)});
  if(!r.ok)throw new Error();
  const text=((await r.json()).key as string).replace(/-/g,'+').replace(/_/g,'/');
  const key=Uint8Array.from(atob(text),c=>c.charCodeAt(0));
  const old=await reg.pushManager.getSubscription();
  if(old){
    const used=old.options.applicationServerKey;
    const same=used&&new Uint8Array(used).every((b,i)=>b===key[i]);
    if(same)return old;
    await old.unsubscribe();
  }
  return reg.pushManager.subscribe({userVisibleOnly:true,applicationServerKey:key});
}
/** On every launch: phones can drop a subscription without telling anyone. Also clears the badge. */
export async function refreshPush(){
  everything.set(read(SCOPE)==='yes');
  const why=blocked();
  if(why){push.set(why);return}
  const device=read(DEVICE);
  if(Notification.permission!=='granted'||!device){push.set('off');return}
  push.set('on');
  void post('/seen',{device}).catch(()=>{});
  void (navigator as {clearAppBadge?:()=>Promise<void>}).clearAppBadge?.().catch(()=>{});
  try{await register(await navigator.serviceWorker.ready)}catch{/* Keep the last known state while offline. */}
}
/** Must run from a tap. Resolves to a problem to show, or nothing. */
export async function turnOn(all=get(everything)):Promise<string|undefined>{
  everything.set(all);write(SCOPE,all?'yes':null);
  try{
    const answer=await Notification.requestPermission();
    if(answer!=='granted'){push.set(answer==='denied'?'blocked':'off');return}
    await register(await navigator.serviceWorker.ready);
  }catch{push.set('off');return 'Notifications couldn’t be turned on. Check your connection and try again.'}
}
export async function turnOff(leaving=false){
  const device=read(DEVICE);
  offs++;
  write(DEVICE,null);
  if(!leaving)push.set('off');
  if(device)await post('/off',{device},true).catch(()=>{});
  if('serviceWorker' in navigator){
    const reg=await navigator.serviceWorker.getRegistration();
    await (await reg?.pushManager?.getSubscription())?.unsubscribe().catch(()=>{});
  }
}
export async function sendTest(){
  const r=await post('/test',{device:read(DEVICE)??''}).catch(()=>null);
  return r?.ok?'Sent. It should arrive in a moment.':'It couldn’t be delivered. Turn notifications off and on again.';
}
