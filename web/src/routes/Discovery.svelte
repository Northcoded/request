<script lang="ts">
  import { onMount } from "svelte";
  type Hit = {
    title: string;
    provider: string;
    key: string;
    reader: string;
    author: string;
    series: string;
    position: string;
    minutes: number | null;
    date: string;
    language: string;
    details: string;
    bytes: number | null;
    seeds: number | null;
    score: number;
    reasons: string[];
    release: string | null;
  };
  type Home = {
    enabled: boolean;
    ai: boolean;
    providers: string[];
    imported: [number, string][];
    recent: Hit[];
    watches: {
      id: number;
      kind: string;
      term: string;
      checked: number | null;
      error: string | null;
    }[];
  };
  let {
    query = "",
    reader = "",
    language = "",
    find,
    refresh,
  }: {
    query?: string;
    reader?: string;
    language?: string;
    find: (term: string) => void;
    refresh: () => Promise<void>;
  } = $props();
  let home = $state<Home>(),
    hits = $state<Hit[]>(),
    picks = $state<Hit[]>(),
    issues = $state<string[]>([]),
    busy = $state(""),
    note = $state(""),
    term = $state(""),
    kind = $state("author"),
    limit = $state(8);
  let series = $derived([
    ...new Set(home?.recent.map((hit) => hit.series).filter(Boolean) ?? []),
  ]);
  async function request(
    path: string,
    body?: object,
    method = body ? "POST" : "GET",
  ) {
    const res = await fetch("/api/v1/" + path, {
      method,
      signal: AbortSignal.timeout(path.endsWith("recommend") ? 65000 : 16000),
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    if (!res.ok)
      throw Error(
        res.status === 409
          ? path === "watches"
            ? "Already followed or the watch limit was reached."
            : "Release changed or another selection is already queued."
          : res.status === 429
            ? "Service busy. Try again shortly."
            : "Unable to complete this action. Check your provider settings.",
      );
    return res.status === 204 || res.status === 201 ? null : res.json();
  }
  async function run(label: string, fn: () => Promise<void>) {
    if (busy) return;
    busy = label;
    note = "";
    try {
      await fn();
    } catch (e) {
      note = e instanceof Error ? e.message : "Service unavailable";
    } finally {
      busy = "";
    }
  }
  async function load() {
    home = await request("explore/home");
  }
  onMount(() => {
    void run("Loading discovery", load);
    const timer = setInterval(() => {
      if (!query && home?.enabled && !busy && !document.hidden)
        void load().catch(
          () => (note = "Showing saved results. Refresh failed."),
        );
    }, 30000);
    return () => clearInterval(timer);
  });
  function compare(soul = false) {
    void run("Searching providers", async () => {
      hits = undefined;
      issues = [];
      limit = 8;
      const results = await request(
        "explore?q=" + encodeURIComponent(query) + "&soul=" + soul,
      );
      const ranked: Hit[] = results.hits;
      for (const hit of ranked) {
        if (
          reader &&
          hit.reader?.toLowerCase().includes(reader.toLowerCase())
        ) {
          hit.score += 15;
          hit.reasons.push("Preferred narrator");
        }
        if (
          language &&
          hit.language?.toLowerCase() === language.toLowerCase()
        ) {
          hit.score += 10;
          hit.reasons.push("Preferred language");
        }
      }
      hits = ranked.sort((a, b) => b.score - a.score);
      issues = results.issues;
    });
  }
  function save(h: Hit) {
    void run("Saving request", async () => {
      await (h.release
        ? request("explore/select", { id: h.release })
        : request("requests", { key: h.key, title: h.title }));
      note = "Saved to the household queue. See Activity for progress.";
      await refresh();
    });
  }
  function follow() {
    void run("Saving watch", async () => {
      await request("watches", { kind, term: term.trim() });
      term = "";
      await load();
    });
  }
</script>

{#snippet rail(items: Hit[])}
  <div class="rail">
    {#each items as item}
      <button onclick={() => find(item.title)}>
        <small>{item.provider}</small><strong>{item.title}</strong><span>
          {item.author || item.series}
        </span>
      </button>
    {/each}
  </div>
{/snippet}
{#if home && query && home.providers.length}
  <section>
    <div class="line">
      <h2>Editions & releases</h2>
      <div class="actions">
        {#if home.providers.some((p) => p !== "Soulseek")}<button
            class="primary"
            disabled={!!busy}
            onclick={() => compare()}
          >
            Compare releases
          </button>{/if}
        {#if home.providers.includes("Soulseek")}<button
            class="soft"
            disabled={!!busy}
            onclick={() => compare(true)}
          >
            Include Soulseek
          </button>{/if}
      </div>
    </div>
    <small>
      {home.providers.join(" · ")} · Search by ASIN for Audnexus details when enabled.
    </small>
    {#each issues as issue}<p>{issue}</p>{/each}
    {#if hits}
      {#each hits.slice(0, limit) as h}
        <article>
          <div>
            <small>
              {h.provider} · {h.score} points {h.reasons.join(" · ")}
            </small>
            <h3>{h.title}</h3>
            <span>
              {[
                h.author,
                h.reader && "Read by " + h.reader,
                h.series + " " + h.position,
                h.language,
                h.date,
                h.minutes && h.minutes + " min",
                h.bytes && (h.bytes / 1048576).toFixed(1) + " MiB",
                h.seeds !== null && h.seeds + " seeds",
                h.key,
              ]
                .filter((v) => v && String(v).trim())
                .join(" · ")}
            </span>
            {#if h.details}<details>
                <summary>Details</summary>{h.details}
              </details>{/if}
          </div>
          {#if h.release || h.key}<button
              class="soft"
              disabled={!!busy}
              onclick={() => save(h)}
            >
              {h.release ? "Select release" : "Request title"}
            </button>{:else}<small>Discovery only</small>{/if}
        </article>
      {:else}<p>No matching editions or releases.</p>{/each}
      {#if hits.length > limit}<button onclick={() => (limit += 12)}>
          More results
        </button>{/if}
    {/if}
  </section>
{:else if home && !query}
  {#if home.imported.length}<h2>Recently fulfilled on Audiobookshelf</h2>
    <div class="rail">
      {#each home.imported as [id, title]}<a
          href={"/api/v1/activity/" + id + "/open"}
        >
          {title} ↗
        </a>{/each}
    </div>{/if}
  {#if series.length}
    <h2>Series from your watches</h2>
    <div class="actions">
      {#each series as title}<button onclick={() => find(title)}>
          {title}
        </button>{/each}
    </div>
  {/if}
  {#if home.enabled}
    <section>
      <h2>Following</h2>
      <p>Check for new matches every six hours. Choose what to request.</p>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          follow();
        }}
      >
        <select aria-label="Watch type" bind:value={kind}>
          <option value="author">Author</option><option value="series">
            Series
          </option><option value="title">Title</option>
        </select>
        <input
          aria-label="Watch term"
          placeholder="Name or title"
          bind:value={term}
          required
          minlength="2"
          maxlength="120"
        />
        <button class="primary" disabled={!!busy || term.trim().length < 2}>
          Follow
        </button>
      </form>
      {#each home.watches as w}
        <article>
          <div>
            <strong>{w.term}</strong><small>
              {w.kind} · {w.checked
                ? new Date(w.checked * 1000).toLocaleString()
                : "First search pending"}
              {w.error || ""}
            </small>
          </div>
          <button
            disabled={!!busy}
            aria-label={"Unfollow " + w.term}
            onclick={() =>
              run("Removing watch", async () => {
                await request("watches/" + w.id, undefined, "DELETE");
                picks = undefined;
                await load();
              })}
          >
            Unfollow
          </button>
        </article>
      {/each}
    </section>
  {/if}
  {#if home.recent.length}
    <div class="line">
      <h2>New matches</h2>
      {#if home.ai}<button
          class="soft"
          disabled={!!busy}
          onclick={() =>
            run(
              "Choosing recommendations",
              async () => (picks = await request("explore/recommend")),
            )}
        >
          Suggest with Ollama
        </button>{/if}
    </div>
    {#if picks}<h3>For your household</h3>
      {#if picks.length}{@render rail(picks)}{:else}<p>
          No new suggestions yet.
        </p>{/if}{/if}
    {@render rail(home.recent)}
  {/if}
{/if}
{#if busy || note}<p role="status">{busy || note}</p>{/if}

<style>
  section {
    margin: 1.5rem 0;
  }
  .rail {
    display: flex;
    gap: 0.8rem;
    overflow: auto;
    padding: 0.4rem 0 1rem;
  }
  .rail button,
  .rail a {
    display: grid;
    align-content: center;
    justify-content: start;
    text-align: left;
    flex: 0 0 min(80%, 245px);
    min-height: 139px;
    background:
      linear-gradient(100deg, #12121bf7, #201927b8),
      url(/editions.webp) 99% 99%/208% auto;
    border: 1px solid #ffffff16;
    padding: 1rem;
    border-radius: 14px;
    overflow-wrap: anywhere;
  }
  article,
  .line,
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  article {
    border-bottom: 1px solid var(--line);
    padding: 16px;
    overflow-wrap: anywhere;
  }
  article div {
    flex: 1 1 240px;
    min-width: 0;
  }
  h3 {
    margin: 0.3rem 0;
  }
  small,
  span,
  details {
    display: block;
    color: #bdbbc9;
    font-size: 0.88rem;
  }
  summary {
    cursor: pointer;
    color: var(--accent);
  }
  form {
    width: 100%;
    height: auto;
    background: none;
    padding: 0;
    border: none;
  }
  select,
  input {
    border-radius: 10px;
    border: 1px solid #464455;
    padding: 10px;
    background: #191922;
    font: inherit;
    color: inherit;
  }
  input {
    flex: 1 1 160px;
  }
</style>
