'use client';

import edition from '@edition';
import { fix } from '../core/kept';
import { Studio } from '../core/studio';
import { facts } from './facts';

// what the edition decides has to be there before the first thing is drawn
fix(facts.fixed);

/** The one place where an edition meets the core. next.config.mjs says which edition @edition is. */
export const StudioApp = () => <Studio edition={edition} />;
