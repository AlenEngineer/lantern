// The words and layout of the text step being edited: the textarea, the
// editing monitor and Backstage's layout cards all read this one draft, and
// it saves itself a moment after typing stops.

import { untrack } from 'svelte';
import { ipc } from '../../lib/ipc';
import type { Step, TextLayout } from '../../lib/types';
import { call } from '../util.svelte';
import { slidesOf } from './plan';

const SAVE_AFTER_MS = 350;

export class TextDraft {
  stepId = $state<number | null>(null);
  text = $state('');
  layout = $state<TextLayout>('centered');
  #dirty = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** Done once every save sent so far is answered. */
  #settled: Promise<void> = Promise.resolve();
  #onsaved: (stepId: number) => void;

  /** `onsaved` hears of each save that the backend took. */
  constructor(onsaved: (stepId: number) => void = () => {}) {
    this.#onsaved = onsaved;
  }

  /** Follows the step picked: a new step saves the last one's edits and
   * starts from its own words; the same step takes the backend's words
   * only while nothing typed here is waiting to be saved. */
  follow(step: Step | null) {
    untrack(() => {
      const editable = step && step.textBody != null && !step.clock ? step : null;
      if (editable?.id !== this.stepId) {
        this.flush();
        this.#dirty = false;
        this.stepId = editable?.id ?? null;
      } else if (this.#dirty) return;
      this.text = editable?.textBody ?? '';
      this.layout = editable?.textLayout ?? 'centered';
    });
  }

  edit(text: string) {
    this.text = text;
    this.#dirty = true;
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.flush(), SAVE_AFTER_MS);
  }

  setLayout(layout: TextLayout) {
    this.layout = layout;
    this.#dirty = true;
    this.flush();
  }

  /** Saves what waits, and is done once that save and those before it are
   * answered; text with no words stays unsaved (the backend refuses it). */
  flush(): Promise<void> {
    clearTimeout(this.#timer);
    if (!this.#dirty || this.stepId == null || !slidesOf(this.text).length) return this.#settled;
    this.#dirty = false;
    const id = this.stepId;
    const save = ipc.planEditText(id, this.text, this.layout).then(() => this.#onsaved(id));
    this.#settled = Promise.all([this.#settled, call(save)]).then(() => {});
    return this.#settled;
  }

  /** Lets go of what isn't saved: it is never sent. */
  drop() {
    clearTimeout(this.#timer);
    this.#dirty = false;
  }
}
