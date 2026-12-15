import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { describe, expect, it } from 'vitest';
import { CATALOGUE } from '../../catalogue';
import { pictureOf } from '..';
import { frameAt, nextStop, type Phase, phaseEnds, previousStop, totalSeconds } from '../animate';

const PHASES: Phase[] = [
  { label: 'a', note: '', seconds: 2 },
  { label: 'b', note: '', seconds: 3 },
  { label: 'c', note: '', seconds: 1 },
];

describe('the frame loop', () => {
  it('finds the phase and the share of it at a time', () => {
    expect(totalSeconds(PHASES)).toBe(6);
    expect(phaseEnds(PHASES)).toEqual([2, 5, 6]);
    expect(frameAt(PHASES, 0)).toEqual({ phase: 0, share: 0 });
    expect(frameAt(PHASES, 1)).toEqual({ phase: 0, share: 0.5 });
    expect(frameAt(PHASES, 2)).toEqual({ phase: 0, share: 1 });
    expect(frameAt(PHASES, 3.5)).toEqual({ phase: 1, share: 0.5 });
    expect(frameAt(PHASES, 6)).toEqual({ phase: 2, share: 1 });
    expect(frameAt(PHASES, 9)).toEqual({ phase: 2, share: 1 });
  });

  it('steps from the end of one phase to the end of the next, and back', () => {
    expect(nextStop(PHASES, 0)).toBe(2);
    expect(nextStop(PHASES, 2)).toBe(5);
    expect(nextStop(PHASES, 3)).toBe(5);
    expect(nextStop(PHASES, 6)).toBe(2);
    expect(previousStop(PHASES, 6)).toBe(5);
    expect(previousStop(PHASES, 5)).toBe(2);
    expect(previousStop(PHASES, 2)).toBe(0);
    expect(previousStop(PHASES, 0)).toBe(0);
  });
});

describe('the pictures of the catalogue', () => {
  it('start with the set-up, or the command, and end with what is checked', () => {
    for (const test of CATALOGUE) {
      const drawn = pictureOf(test);
      expect(drawn.phases.length, test.name).toBeGreaterThanOrEqual(2);
      expect(drawn.phases[drawn.phases.length - 1].label, test.name).toBe('checked');
      for (const phase of drawn.phases) expect(phase.seconds, test.name).toBeGreaterThan(0);
    }
  });

  it('draw every phase of every test without a number that is not one', () => {
    for (const test of CATALOGUE) {
      const drawn = pictureOf(test);
      drawn.phases.forEach((_, phase) => {
        for (const share of [0, 0.1, 0.33, 0.5, 0.77, 0.9, 1]) {
          const markup = renderToStaticMarkup(
            createElement('svg', null, drawn.draw({ phase, share })),
          );
          expect(markup, `${test.name} phase ${phase} at ${share}`).not.toMatch(
            /NaN|undefined|Infinity/,
          );
        }
      });
    }
  });

  it('draws tests of one picture differently where their details differ', () => {
    const last = (name: string) => {
      const test = CATALOGUE.find(entry => entry.name === name);
      if (!test) throw new Error(`no test ${name}`);
      const drawn = pictureOf(test);
      return drawn.phases.map(phase => phase.label).join(' / ');
    };
    expect(last('a_quorum_outvotes_a_replica_that_lies')).toContain('a lie');
    expect(last('a_tick_without_a_quorum_is_computed_again')).toContain('a fault');
    expect(last('a_replica_that_was_away_computes_the_ticks_it_missed_from_the_log')).toContain(
      '0b away',
    );
    expect(last('ctrl_c_on_one_replica_stops_all_at_the_same_tick')).toContain('Ctrl-C at 1a');
    expect(last('the_replicas_of_a_run_change_while_it_runs')).toContain('next network file');
  });

  it('sends signals along the synapses only for a model that sends', () => {
    const signals = (name: string) => {
      const test = CATALOGUE.find(entry => entry.name === name);
      if (!test) throw new Error(`no test ${name}`);
      const markup = renderToStaticMarkup(
        createElement('svg', null, pictureOf(test).draw({ phase: 1, share: 0.05 })),
      );
      return markup.includes('class="packet"');
    };
    expect(signals('synapses_change_themselves_the_same_in_every_tier')).toBe(true);
    expect(signals('a_tick_that_changes_no_synapse_writes_no_edge')).toBe(false);
    expect(signals('a_shard_run_alone_drops_edits_to_other_shards')).toBe(false);
  });

  it('draws what a test does to the lists of incoming synapses', () => {
    const picture = (name: string) => {
      const test = CATALOGUE.find(entry => entry.name === name);
      if (!test) throw new Error(`no test ${name}`);
      return pictureOf(test);
    };
    const markups = (name: string) =>
      [0.05, 0.3, 0.55, 0.8, 1].map(share =>
        renderToStaticMarkup(createElement('svg', null, picture(name).draw({ phase: 1, share }))),
      );
    expect(picture('a_model_that_keeps_moving_runs_without_stopping').phases[1].label).toBe(
      'compaction',
    );
    // Holes (dashed cells) come and go as the lists compact.
    const moving = markups('a_model_that_keeps_moving_runs_without_stopping');
    expect(moving.some(markup => markup.includes('class="wait"'))).toBe(true);
    expect(moving[moving.length - 1]).not.toContain('class="wait"');
    // A run whose lists outgrow their room stops, in red, and runs again.
    expect(
      markups('a_run_stops_cleanly_when_its_lists_outgrow_their_room').some(markup =>
        markup.includes('outgrew the room'),
      ),
    ).toBe(true);
    expect(markups('a_view_that_outgrows_its_room_stops_the_run_cleanly').join()).toContain(
      'GPU: the view of neurons 0–2',
    );
    expect(markups('a_shard_run_alone_drops_connects_to_other_shards').join()).toContain(
      'not in this run',
    );
  });
});
