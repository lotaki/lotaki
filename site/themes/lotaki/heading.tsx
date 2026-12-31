import type { ComponentProps } from 'react';
import { Heading } from 'fumadocs-ui/components/heading';

const heading = (as: 'h2' | 'h3' | 'h4' | 'h5' | 'h6') =>
  function LotakiHeading(props: ComponentProps<'h2'>) {
    const Plain = as;
    // Fumadocs makes a link of the whole heading, and there's no such thing as a link in a link
    if ('data-linked' in props) return <Plain {...props} className="scroll-m-28" />;
    return <Heading as={as} {...props} />;
  };

export const headings = {
  h2: heading('h2'),
  h3: heading('h3'),
  h4: heading('h4'),
  h5: heading('h5'),
  h6: heading('h6'),
};
