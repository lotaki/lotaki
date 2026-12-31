import type { Metadata } from 'next';
import Link from 'next/link';
import { Closing } from '@/components/site/page-parts';
import {
  AuditChapter,
  ErasureChapter,
  IsolationChapter,
  RulesChapter,
} from '@/components/site/security/chapters';
import { SecurityHero } from '@/components/site/security/hero';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Security',
  description:
    'Multi-tenant isolation, schema-level row and column permissions, cryptographic GDPR erasure with receipts, and immutable access logs built into Lotaki.',
};

export default function SecurityPage() {
  return (
    <>
      <div className="in">
        <SecurityHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['isolation', 'Tenant isolation'],
            ['rules', 'Row & column rules'],
            ['erasure', 'GDPR erasure'],
            ['audit', 'Access log'],
          ]}
        >
          <IsolationChapter />
          <RulesChapter />
          <ErasureChapter />
          <AuditChapter />
        </Story>
      </div>

      <Closing
        seed={66}
        title="Security you can prove, not just promise."
        lead="Inspect the full permission grammar, storage encryption layout, and access log specs in the docs."
        actions={
          <>
            <Link className="btn" href="/docs/permissions">
              Read permissions docs
            </Link>
            <Link className="btn al" href="/agents">
              Agent guardrails
            </Link>
            <Link className="btn al" href="/plan">
              Roadmap
            </Link>
          </>
        }
        points={[
          [
            'Compiled query lock-down',
            'In production, restrict the server to accept only compiled queries from your application build, closing ad-hoc injection paths.',
          ],
          [
            'Verifiable compliance',
            'Per-person encryption keys, separation-of-duty role walls, and signed erasure receipts turn GDPR and SOC 2 audits into a single query.',
          ],
        ]}
      />
    </>
  );
}
