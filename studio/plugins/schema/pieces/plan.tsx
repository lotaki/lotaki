'use client';

import { IconButton, Part, Sign, Toggle } from '@lotaki/studio/ui';
import type { PlanStep } from '../share';
import './plan.css';

/** What the changes to the schema would do, before anything happens. */
export function PlanSteps({
  steps,
  agreed,
  onAgree,
  onRemove,
}: {
  steps: PlanStep[];
  agreed: boolean;
  /** The words are what to say once it's kept. */
  onAgree: (agreed: boolean, words: string) => void;
  onRemove: (step: PlanStep) => void;
}) {
  return (
    <div className="pln" role="group" aria-label="What the schema change would do">
      <Part name="Schema" note="What it would do, before it happens" />
      <ul className="lns sub">
        {steps.map((s) => (
          <li key={s.title} className={s.tone}>
            <Sign of={s.tone === 'fine' ? 'yes' : 'warn'} />
            <span>
              {s.title}
              <small>{s.effect}</small>
            </span>
            <IconButton
              of="close"
              label={`Take back: ${s.title}`}
              tip="Take it back"
              onClick={() => onRemove(s)}
            />
          </li>
        ))}
      </ul>
      {steps.some((s) => s.tone === 'loses') && (
        <Toggle
          name="I know this loses data"
          note="A backup from before still has it"
          checked={agreed}
          onChange={(yes) =>
            onAgree(yes, yes ? 'You know it loses data.' : "It won't go in until you say yes.")
          }
        />
      )}
    </div>
  );
}
