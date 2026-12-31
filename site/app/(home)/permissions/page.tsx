import type { Metadata } from 'next';
import Link from 'next/link';
import { Closing } from '@/components/site/page-parts';
import {
  ExplainChapter,
  MaskingChapter,
  ModelsChapter,
} from '@/components/site/permissions/chapters';
import { PermissionsHero } from '@/components/site/permissions/hero';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Permissions',
  description:
    'Built-in RBAC, ReBAC, ABAC, MAC clearance, consent, quotas, masking, four-eyes approvals, and explainable why() diagnostics inside Lotaki.',
};

export default function PermissionsPage() {
  return (
    <>
      <div className="in">
        <PermissionsHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['models', 'Access models'],
            ['explain', 'Why & dry-run'],
            ['masking', 'Masking & guards'],
          ]}
        >
          <ModelsChapter />
          <ExplainChapter />
          <MaskingChapter />
        </Story>
      </div>

      <Closing
        seed={116}
        title="One permission engine across every query and agent."
        lead="Pair schema access rules with built-in authentication and cryptographic GDPR erasure."
        actions={
          <>
            <Link className="btn" href="/auth">
              Explore auth
            </Link>
            <Link className="btn al" href="/security">
              Security &amp; erasure
            </Link>
            <Link className="btn al" href="/docs/permissions">
              Read permissions spec
            </Link>
          </>
        }
        points={[
          [
            'Zero post-filtering',
            'Access rules compile directly into the query plan, so lists, counts, search hits, and live queries never leak or miscount hidden rows.',
          ],
          [
            'Dynamic without redeploys',
            'Customer admins create custom roles, temporary shares, and stricter require policies at runtime with every change logged.',
          ],
        ]}
      />
    </>
  );
}
