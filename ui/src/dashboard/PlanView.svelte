<!--
  Plan Mode: the play on the left, the stage in the middle (what the picked
  step looks like, and its words and cues), Backstage on the right (the
  library and the look). Below 1180px Backstage folds into a drawer.
-->
<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { ipc } from '../lib/ipc';
  import type { AppSnapshot } from '../lib/types';
  import BackstagePanel from './plan/BackstagePanel.svelte';
  import PlanOutline from './plan/PlanOutline.svelte';
  import StagePanel from './plan/StagePanel.svelte';
  import { PlanFeedback } from './plan/feedback.svelte';
  import type { DragPayload, Selection } from './plan/plan';
  import { TextDraft } from './plan/textDraft.svelte';
  import { call, typing } from './util.svelte';

  let { snapshot }: { snapshot: AppSnapshot } = $props();

  const NARROW_PX = 1180;

  const plan = $derived(snapshot.plan);
  const steps = $derived(plan?.steps ?? []);

  let selection = $state<Selection>(null);
  const selIndex = $derived(
    selection?.kind === 'step' ? steps.findIndex((s) => s.id === selection?.id) : -1,
  );
  const selStep = $derived(selIndex >= 0 ? steps[selIndex] : null);
  const selSection = $derived(
    selection?.kind === 'section' ? (plan?.sections.find((s) => s.id === selection?.id) ?? null) : null,
  );
  /** Where a new step goes: after the step picked, at a picked section's end, else last. */
  const insertAt = $derived(
    selStep ? selIndex + 1 : selSection ? selSection.firstStep + selSection.stepCount : steps.length,
  );

  const fx = new PlanFeedback();
  const draft = new TextDraft((id) => {
    fx.textSaved = { stepId: id, seq: (fx.textSaved?.seq ?? 0) + 1 };
    fx.saved('slide', id);
  });
  $effect(() => draft.follow(selStep));
  onDestroy(() => draft.flush());

  // A picked step or section that went away (removed, another plan) lets go.
  $effect(() => {
    if (selection && !selStep && !selSection) selection = null;
  });

  // A plan opened with nothing picked starts on its first step, once.
  let openedPlan: string | null = null;
  $effect(() => {
    const id = plan?.id ?? null;
    if (id === openedPlan) return;
    openedPlan = id;
    untrack(() => {
      if (!selection && steps.length) selection = { kind: 'step', id: steps[0].id };
    });
  });

  // What was just added gets picked once it shows up in the plan.
  let awaiting: { kind: 'step' | 'section'; known: Set<number> } | null = null;
  $effect(() => {
    const ids = awaiting?.kind === 'section' ? (plan?.sections ?? []).map((s) => s.id) : steps.map((s) => s.id);
    const want = untrack(() => awaiting);
    if (!want) return;
    const fresh = ids.find((id) => !want.known.has(id));
    if (fresh != null) {
      awaiting = null;
      selection = { kind: want.kind, id: fresh };
    }
  });

  function addThen(kind: 'step' | 'section', p: Promise<unknown>) {
    const ids = kind === 'section' ? (plan?.sections ?? []).map((s) => s.id) : steps.map((s) => s.id);
    awaiting = { kind, known: new Set(ids) };
    call(p);
  }

  function keydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || typing() || !selection) return;
    e.stopPropagation();
    e.preventDefault();
    selection = null;
  }

  /** A drop on the outline, before listed step `at`. */
  function dropOnOutline(d: DragPayload, at: number) {
    if (d.step != null) {
      const from = steps.findIndex((s) => s.id === d.step);
      if (from >= 0) call(ipc.planMoveStep(d.step, from < at ? at - 1 : at));
    } else if (d.resource) {
      call(ipc.planAddStep(d.resource, at));
    }
  }

  /** A library item dropped on the stage: an image dresses the step, a sound plays under it. */
  function dropOnStage(d: DragPayload) {
    if (!selStep || !d.resource) return;
    if (d.resourceKind === 'image' && d.path) {
      fx.track(ipc.setLook({ scope: 'step', id: selStep.id }, { image: d.path, noImage: false }), 'slide', selStep.id);
    } else if (d.resourceKind === 'audio') {
      const keep = selStep.sound?.keepPlaying ?? true;
      fx.track(
        ipc.setStepSound(selStep.id, { resourceId: d.resource, keepPlaying: keep, duck: selStep.sound?.duck ?? true }),
        'slide',
        selStep.id,
      );
    } else {
      call(ipc.planAddStep(d.resource, insertAt));
    }
  }

  let width = $state(0);
  const narrow = $derived(width > 0 && width < NARROW_PX);
  let drawerOpen = $state(false);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="plan" class:narrow bind:clientWidth={width} onkeydown={keydown}>
  <PlanOutline
    {snapshot}
    {selection}
    {insertAt}
    {fx}
    onselect={(s) => (selection = s)}
    ondrop={dropOnOutline}
    onadd={addThen}
  />
  <StagePanel
    {snapshot}
    step={selStep}
    stepIndex={selIndex}
    section={selSection}
    {draft}
    {fx}
    {insertAt}
    backstageButton={narrow}
    backstageOpen={drawerOpen}
    ontogglebackstage={() => (drawerOpen = !drawerOpen)}
    onselect={(s) => (selection = s)}
    ondrop={dropOnStage}
    onadd={addThen}
  />
  {#if !narrow || drawerOpen}
    <BackstagePanel
      {snapshot}
      step={selStep}
      section={selSection}
      {draft}
      {fx}
      {insertAt}
      drawer={narrow}
      onclose={() => (drawerOpen = false)}
    />
  {/if}
</div>

<style>
  .plan {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 276px minmax(0, 1fr) 316px;
    background: var(--surface);
  }
  .plan.narrow {
    grid-template-columns: 276px minmax(0, 1fr);
  }
</style>
