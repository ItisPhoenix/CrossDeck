<script lang="ts">
  import brand from '../../../brand.json';
  import tokens from '../../../design/tokens.json';
  let dark = $state(window.matchMedia('(prefers-color-scheme: dark)').matches);
  let solid = $state(false);
  const features = [
    ['Clipboard', 'Text, images and history'], ['Files', 'Send and resume'],
    ['Phone', 'Browse your phone'], ['Screen', 'Mirror and control'],
    ['Notifications', 'Keep conversations close'], ['Proximity', 'Lock when you leave']
  ];
  const palette = $derived(dark ? tokens.dark : tokens.light);
</script>

<svelte:head><title>{brand.name} · M0 spike</title></svelte:head>
<div class:solid class="shell" style:--bg={palette.background} style:--surface={palette.surface} style:--text={palette.text} style:--muted={palette.muted} style:--accent={brand.accent}>
  <aside aria-label="Main navigation">
    <div class="brand"><span class="mark">C</span><strong>{brand.shortName}</strong></div>
    <div class="nav"><span aria-current="page">Link</span><span>Deck · later</span><span>Devices · later</span><span>Settings · later</span></div>
    <p class="foot">M0 · Visual spike<br>No device connection</p>
  </aside>
  <main>
    <header><span class="pill"><span class="dot"></span>Not paired</span><div class="controls"><button onclick={() => dark = !dark} aria-pressed={dark}>Dark theme</button><button onclick={() => solid = !solid} aria-pressed={solid}>Reduce transparency</button></div></header>
    <section class="intro"><p class="eyebrow">YOUR DEVICES, CLOSER</p><h1>One space.<br>Both devices.</h1><p>Foundations first. These tiles preview the shape of Link.<br>Features arrive in later milestones.</p></section>
    <section class="cards" aria-label="Planned Link features">
      {#each features as [title, description], i}<article><span class="number">0{i + 1}</span><h2>{title}</h2><p>{description}</p><span class="status">Not implemented</span></article>{/each}
    </section>
    <footer>Local first. No accounts. No telemetry. <span>M0 / Foundations</span></footer>
  </main>
</div>

<style>
  :global(*){box-sizing:border-box} :global(body){margin:0;font-family:Inter,Segoe UI,sans-serif;background:transparent} :global(button){font:inherit} :global(button:focus-visible){outline:3px solid var(--accent);outline-offset:3px}
  .shell{display:flex;min-height:100vh;color:var(--text);background:color-mix(in srgb,var(--bg) 83%,transparent)}.solid{background:var(--bg)}aside{width:216px;flex-shrink:0;padding:32px 24px;display:flex;flex-direction:column;border-right:1px solid color-mix(in srgb,var(--muted) 15%,transparent);background:color-mix(in srgb,var(--surface) 48%,transparent)}.brand{display:flex;align-items:center;gap:12px;font-size:19px}.mark{display:grid;place-items:center;width:36px;height:36px;border-radius:12px;background:var(--accent);color:white}.nav{display:grid;gap:12px;margin-top:64px}.nav span{padding:14px 18px;border-radius:16px;color:var(--muted)}.nav [aria-current]{background:var(--surface);color:var(--text);font-weight:600}.foot{margin-top:auto;font-size:12px;line-height:1.8;color:var(--muted)}main{padding:28px 42px;width:100%;max-width:1300px}header{display:flex;align-items:center;justify-content:space-between;gap:16px}.pill{display:flex;gap:8px;align-items:center;border:1px solid color-mix(in srgb,var(--muted) 20%,transparent);border-radius:999px;padding:9px 15px;font-size:13px}.dot{width:7px;height:7px;background:var(--muted);border-radius:50%}.controls{display:flex;gap:8px}button{border:1px solid color-mix(in srgb,var(--muted) 25%,transparent);border-radius:999px;padding:9px 14px;background:var(--surface);color:var(--text);cursor:pointer}button[aria-pressed=true]{box-shadow:inset 0 0 0 2px var(--accent)}.intro{padding:54px 0 30px}.eyebrow{font-size:11px;letter-spacing:2px;font-weight:700;color:var(--accent)}h1{font-size:clamp(32px,4vw,54px);line-height:1.08;letter-spacing:-2px;margin:15px 0}.intro>p:last-child{font-size:14px;line-height:1.7;color:var(--muted)}.cards{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:16px}article{background:var(--surface);border:1px solid color-mix(in srgb,var(--muted) 12%,transparent);border-radius:20px;padding:24px;min-height:185px}.number{font-size:12px;color:var(--accent);font-weight:700}h2{font-size:19px;margin:24px 0 6px}article p{font-size:12px;color:var(--muted);margin:0 0 18px}.status{font-size:10px;color:var(--muted);border:1px solid color-mix(in srgb,var(--muted) 25%,transparent);border-radius:99px;padding:4px 8px}footer{display:flex;justify-content:space-between;gap:12px;margin-top:30px;font-size:11px;color:var(--muted)}@media(max-width:800px){aside{width:150px;padding:24px 12px}main{padding:24px}.cards{grid-template-columns:repeat(2,minmax(0,1fr))}.controls{flex-wrap:wrap}}@media(prefers-reduced-transparency:reduce){.shell,aside{background:var(--bg)}}@media(forced-colors:active){article,button,.pill{border:1px solid CanvasText}}
</style>
