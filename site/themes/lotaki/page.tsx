import type { TOCItemType } from 'fumadocs-core/toc';
import { DocsBody, DocsPage, MarkdownCopyButton } from 'fumadocs-ui/layouts/docs/page';
import type { ReactNode } from 'react';
import { Square, type Group } from './plugin';

/** A page of the docs: which group it's in, its title with what it's about in grey, and the text. */
export function LotakiPage({
  title,
  about,
  group,
  toc,
  markdownUrl,
  children,
}: {
  title: string;
  about?: string;
  group?: Pick<Group, 'name' | 'color'>;
  toc: TOCItemType[];
  markdownUrl: string;
  children: ReactNode;
}) {
  return (
    <DocsPage toc={toc} tabIndex={-1} breadcrumb={{ enabled: false }}>
      <header data-page-head="">
        <p>
          {group && (
            <>
              <Square color={group.color} />
              {group.name}
            </>
          )}
          <MarkdownCopyButton markdownUrl={markdownUrl} />
        </p>
        <h1>
          {title}
          {about && <span> {about}</span>}
        </h1>
      </header>
      <DocsBody>{children}</DocsBody>
    </DocsPage>
  );
}
