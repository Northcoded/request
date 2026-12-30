<script lang="ts">
  import { onMount } from "svelte";
  import { Smartphone, UserRound } from "lucide-svelte";
  import { whoami, type Person } from "./session";
  import Notifications from "./Notifications.svelte";
  import { apple, app } from "./push";
  type Prompt = Event & {prompt(): Promise<void>};
  let install = $state<Prompt>();
  let secure = $state(false), installed = $state(false), ios = $state(false);
  let { shown }: {shown:boolean} = $props();
  let person = $state<Person | null>(null);
  onMount(() => {
    void whoami().then(found => person=found).catch(() => {});
    secure = window.isSecureContext;
    ios = apple();
    installed = app();
    const prompt = (event:Event) => {event.preventDefault(); install=event as Prompt;};
    const done = () => {installed=true;install=undefined;};
    window.addEventListener("beforeinstallprompt",prompt);
    window.addEventListener("appinstalled",done);
    return () => {
      window.removeEventListener("beforeinstallprompt",prompt);
      window.removeEventListener("appinstalled",done);
    };
  });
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
      installed ? "Running in app mode." : ios ? "On an iPhone or iPad, tap Share, then Add to Home Screen." : "Use your browser’s Install app or Add to Home Screen option."}</small></div>
    {#if install && !installed}<button class="soft" onclick={async()=>{await install?.prompt(); install=undefined;}}>Install</button>{/if}
  </div>
  {#if shown}<Notifications/>{/if}
</section>
