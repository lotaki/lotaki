'use client';

import { useStudio } from '@lotaki/studio/ui';

/** It says which app it's in. */
export default function Where() {
  const { app } = useStudio();
  return <p className="nt">In {app!.title}</p>;
}
