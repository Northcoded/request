<script lang="ts" module>
  export type Folder = {
    id: string;
    title: string;
    peer: string;
    files: string[];
    bytes: number;
    free: boolean | null;
    queue: number | null;
    speed: number | null;
    likely: boolean;
  };
</script>

<script lang="ts">
  import { Download, Headphones } from "lucide-svelte";
  let {
    folders,
    direct,
    busy,
    save,
    size,
    notice,
    compact=false,
  }: {
    folders: Folder[];
    direct: boolean;
    busy: boolean;
    save: (f: Folder) => void;
    size: (b: number) => string;
    notice: string;
    compact?:boolean;
  } = $props();
  let others = $state(false),
    limit = $state(5);
  let likely = $derived(folders.filter((f) => f.likely));
  let visible = $derived(others ? folders : likely);
  function formats(f: Folder) {
    return [
      ...new Set(f.files.map((name) => name.split(".").pop()?.toUpperCase())),
    ].join(" / ");
  }
</script>

<section aria-label="Soulseek results">
  <div class="line">
    <h2>{compact ? "Recordings" : "Soulseek"}</h2>
    <small>{likely.length} likely audiobooks · {folders.length} folders</small>
  </div>
  {#if !folders.length}<p>
      No audio folders returned. Try the title and author.
    </p>
  {:else}
    <p>
      Grouped by peer and folder. Check the file list for missing chapters
      before downloading.
    </p>
    {#if !direct}<p>
        Search only. Enable Soulseek downloads and mount the completed folder in
        Request.
      </p>{/if}
    {#if notice}<p role="alert">{notice}</p>{/if}
    {#if !likely.length && !others}<p>
        No strong audiobook matches. Try adding the author or “audiobook”.
      </p>{/if}
    {#each visible.slice(0, limit) as f (f.id)}
      <article class="folder">
        <div class="format"><Headphones size={20} />{formats(f)}</div>
        <div class="meta">
          <h3>{f.title}</h3>
          <small>
            {f.peer} · {size(f.bytes)}{f.speed
              ? " · " + size(f.speed) + "/s"
              : ""}
            {f.queue !== null ? " · " + f.queue + " in peer queue" : ""}
          </small>
          <details>
            <summary>
              {f.files.length} audio {f.files.length === 1 ? "file" : "files"}
            </summary>
            <ol>
              {#each f.files as name}<li>{name}</li>{/each}
            </ol>
          </details>
        </div>
        <div class="cta">
          <small class:free={f.free === true}>
            {f.free === null
              ? "Slot unknown"
              : f.free
                ? "Slot available"
                : "Slots busy"}
          </small>
          {#if direct}<button
              class="primary"
              disabled={busy}
              onclick={() => save(f)}
            >
              <Download size={16} />{compact ? "Choose recording" : "Download via slskd"}
            </button>{/if}
        </div>
      </article>
    {/each}
    <div class="actions">
      {#if visible.length > limit}<button onclick={() => (limit += 10)}>
          More folders
        </button>{/if}
      {#if folders.length > likely.length}<button
          aria-pressed={others}
          onclick={() => {
            others = !others;
            limit = 5;
          }}
        >
          {others
            ? "Likely audiobooks only"
            : "Include other audio (" + (folders.length - likely.length) + ")"}
        </button>{/if}
    </div>
  {/if}
</section>

<style>
  .folder {
    display: grid;
    grid-template-columns: 84px minmax(0, 1fr) auto;
    align-items: center;
    gap: 18px;
  }
  .format {
    display: grid;
    justify-items: center;
    gap: 6px;
    text-align: center;
    border-radius: 12px;
    background: #f2e2d5;
    color: var(--accent);
    padding: 16px 6px;
    font-size: 12px;
    font-weight: 700;
  }
  h3 {
    margin: 0 0 5px;
    font-size: 18px;
    line-height: 1.4;
  }
  .cta {
    text-align: right;
  }
  .free {
    color: #21593c;
  }
  summary {
    cursor: pointer;
    color: var(--accent);
    margin-top: 6px;
    font-size: 14px;
  }
  ol {
    max-height: 240px;
    overflow: auto;
    padding-left: 32px;
    font-size: 14px;
  }
  li {
    padding: 4px 0;
  }
  @media (max-width: 700px) {
    .folder {
      grid-template-columns: 60px minmax(0, 1fr);
      gap: 12px;
      padding: 14px;
    }
    .cta {
      grid-column: 1/-1;
      display: flex;
      justify-content: space-between;
      align-items: center;
      text-align: left;
      flex-wrap: wrap;
      gap: 8px;
    }
    .cta button {
      margin: 0;
    }
    .format {
      font-size: 10px;
    }
  }
</style>
