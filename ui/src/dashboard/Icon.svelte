<script lang="ts">
  let { name, size = 16 }: { name: string; size?: number } = $props();

  const paths: Record<string, string> = {
    search: 'M11 11l4 4M7 12.5a5.5 5.5 0 1 0 0-11 5.5 5.5 0 0 0 0 11z',
    play: 'M5 3l9 5-9 5z',
    pause: 'M5 3v10M11 3v10',
    x: 'M4 4l8 8M12 4l-8 8',
    down: 'M4 6l4 4 4-4',
    right: 'M6 4l4 4-4 4',
    undo: 'M3 7h7a3.5 3.5 0 0 1 0 7H7M3 7l3-3M3 7l3 3',
    arrow: 'M3 8h10M9 4l4 4-4 4',
    back: 'M13 8H3M7 4L3 8l4 4',
    auto: 'M3 11a5 5 0 0 1 9.5-2.2M13 4v4.5H8.5',
    plus: 'M8 3v10M3 8h10',
    monitor: 'M2 3h12v8H2zM6 14h4M8 11v3',
    phone: 'M5 1.5h6v13H5zM7.5 12.5h1',
    gear: 'M8 10a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM8 1.5v2M8 12.5v2M1.5 8h2M12.5 8h2M3.4 3.4l1.4 1.4M11.2 11.2l1.4 1.4M3.4 12.6l1.4-1.4M11.2 4.8l1.4-1.4',
    cover: 'M2 8s2.5-4.5 6-4.5S14 8 14 8s-2.5 4.5-6 4.5S2 8 2 8zM2 2l12 12',
    mute: 'M2 6v4h3l4 3V3L5 6zM11 6l4 4M15 6l-4 4',
    film: 'M2 3h12v10H2zM5 3v10M11 3v10M2 6h3M2 10h3M11 6h3M11 10h3',
    layers: 'M8 2l6 3-6 3-6-3zM2 8l6 3 6-3M2 11l6 3 6-3',
    image: 'M2 3h12v10H2zM2 11l4-4 3 3 2-2 3 3M10.5 6.5h.01',
    music: 'M6 12V3l7-1.5V11M6 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0zM13 11a2 2 0 1 1-4 0 2 2 0 0 1 4 0z',
    book: 'M2 3c2-1 4-1 6 1 2-2 4-2 6-1v10c-2-1-4-1-6 1-2-2-4-2-6-1zM8 4v10',
    text: 'M3 3h10M8 3v10M6 13h4',
    globe: 'M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM1.5 8h13M8 1.5c2 2 2 11 0 13M8 1.5c-2 2-2 11 0 13',
    doc: 'M4 1.5h5l3 3v10H4zM9 1.5v3h3',
    warn: 'M8 2l6.5 11.5h-13zM8 6.5v3M8 11.5h.01',
    folder: 'M1.5 4h5l1.5 1.5h6.5v8h-13z',
    grip: 'M6 4h.01M10 4h.01M6 8h.01M10 8h.01M6 12h.01M10 12h.01',
    queue: 'M2 4h9M2 8h9M2 12h6M13 10v4M11 12h4',
    shuffle: 'M2 4h3l6 8h3M2 12h3l1.5-2M11 4h3M12 2l2 2-2 2M12 10l2 2-2 2',
    loop: 'M3 7V6a2 2 0 0 1 2-2h8l-2-2M13 9v1a2 2 0 0 1-2 2H3l2 2',
    note: 'M3 2h10v8l-4 4H3zM9 14v-4h4',
    clock: 'M8 14.5a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM8 4.5V8l2.5 1.5',
    pencil: 'M10.5 2.5l3 3L6 13H3v-3zM9 4l3 3',
    youtube:
      'M1.5 5.4c0-1.5.9-2.5 2.4-2.6C5.1 2.6 6.5 2.5 8 2.5s2.9.1 4.1.3c1.5.1 2.4 1.1 2.4 2.6v5.2c0 1.5-.9 2.5-2.4 2.6-1.2.2-2.6.3-4.1.3s-2.9-.1-4.1-.3c-1.5-.1-2.4-1.1-2.4-2.6z',
  };

  /** Parts drawn solid, over the outline. */
  const fills: Record<string, string> = {
    youtube: 'M6.5 5.4L10.8 8l-4.3 2.6z',
  };
</script>

<svg class="i" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
  <path d={paths[name] ?? ''} />
  {#if fills[name]}<path class="f" d={fills[name]} />{/if}
</svg>

<style>
  .i {
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.6;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .f {
    fill: currentColor;
    stroke: none;
  }
</style>
