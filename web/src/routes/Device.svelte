<script lang="ts">
  import { onMount } from "svelte";
  import { Bell, Smartphone, UserRound } from "lucide-svelte";
  import { whoami, type Person } from "./session";
  type Prompt = Event & {prompt(): Promise<void>};
  let install = $state<Prompt>();
  let secure = $state(false), supported = $state(false), installed = $state(false);
  let { shown, alerts = $bindable(false) }: {shown:boolean; alerts: boolean} = $props();
  let note = $state("");
  let person = $state<Person | null>(null);
  onMount(() => {
    void whoami().then(found => person=found).catch(() => {});
    secure = window.isSecureContext;
    installed = matchMedia("(display-mode: standalone)").matches;
    supported = secure && "Notification" in window && "serviceWorker" in navigator;
    const prompt = (event:Event) => {event.preventDefault(); install=event as Prompt;};
    const done = () => {installed=true;install=undefined;};
    window.addEventListener("beforeinstallprompt",prompt);
    window.addEventListener("appinstalled",done);
    return () => {
      window.removeEventListener("beforeinstallprompt",prompt);
      window.removeEventListener("appinstalled",done);
    };
  });
  async function toggle() {
    try {
      if (!alerts && await Notification.requestPermission() !== "granted") {
        note="Allow notifications in the browser’s site settings to enable alerts."; return;
      }
      localStorage.setItem("request.alerts",alerts ? "off" : "on");
      alerts=!alerts;
      note=alerts ? "Alerts enabled on this device." : "Alerts off.";
    } catch { note="This browser couldn’t save your notification choice."; }
  }
</script>

<section hidden={!shown}>
  <h2>This device</h2>
  {#if person}<div class="device-row">
    <UserRound size={20}/>
    <div><strong>{person.name || person.email || "Signed in"}</strong>
      <small>Signed in with Pocket ID{person.name && person.email ? " as " + person.email : ""}.</small></div>
    <form method="POST" action="/auth/logout"><button class="soft">Sign out</button></form>
  </div>{/if}
  <div class="device-row">
    <Smartphone size={20}/>
    <div><strong>{installed ? "Request is installed" : "Home screen"}</strong>
      <small>{!secure ? "Open Request over HTTPS for app installation and system alerts." :
      installed ? "Running in app mode." : "Use your browser’s Install app or Add to Home Screen option."}</small></div>
    {#if install && !installed}<button class="soft" onclick={async()=>{await install?.prompt(); install=undefined;}}>Install</button>{/if}
  </div>
  <div class="device-row">
    <Bell size={20}/>
    <div><strong>Download alerts</strong><small>Get notified when a household download finishes or needs attention while Request is open.
      {#if !supported}System notifications are unavailable here.{/if}</small></div>
    <button class="soft" aria-pressed={alerts} disabled={!supported} onclick={toggle}>{alerts ? "Turn off" : "Turn on"}</button>
  </div>
  {#if note}<small role="status">{note}</small>{/if}
</section>
