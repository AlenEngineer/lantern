<!-- The look's colour, and its image dimmed toward that colour so text reads. -->
<script lang="ts">
  import type { LookDto } from '../lib/types';

  let { look }: { look: LookDto } = $props();
</script>

<div class="backdrop" style:background={look.background}>
  {#if look.image}
    <img src={look.image} alt="" />
    <div class="dim" style:background={look.background} style:opacity={look.dim / 100}></div>
  {/if}
</div>

<style>
  .backdrop,
  .dim,
  img {
    position: absolute;
    inset: 0;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
