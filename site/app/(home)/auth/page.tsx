import type { Metadata } from 'next';
import Link from 'next/link';
import { BoundaryChapter, MethodsChapter, OrgsChapter } from '@/components/site/auth/chapters';
import { AuthHero } from '@/components/site/auth/hero';
import { Closing } from '@/components/site/page-parts';
import { Story } from '@/components/site/story';

export const metadata: Metadata = {
  title: 'Auth',
  description:
    'Built-in authentication for Lotaki apps: passkeys, 2FA, OIDC, multi-tenant orgs, invitations, active device sessions, and audited support impersonation.',
};

export default function AuthPage() {
  return (
    <>
      <div className="in">
        <AuthHero />
      </div>

      <div className="in">
        <Story
          label="On this page"
          items={[
            ['methods', 'Sign-in methods'],
            ['boundary', 'Identity vs. rights'],
            ['orgs', 'Orgs & support'],
          ]}
        >
          <MethodsChapter />
          <BoundaryChapter />
          <OrgsChapter />
        </Story>
      </div>

      <Closing
        seed={106}
        title="Identity that never drifts from your tables."
        lead="Pair lotaki-auth with schema-level RBAC, ReBAC, ABAC, quotas, and approvals."
        actions={
          <>
            <Link className="btn" href="/permissions">
              Explore permissions
            </Link>
            <Link className="btn al" href="/security">
              Security &amp; erasure
            </Link>
            <Link className="btn al" href="/docs/plugins">
              Read auth plugin docs
            </Link>
          </>
        }
        points={[
          [
            'No webhook user sync',
            'Accounts, sessions, and org memberships live inside Lotaki, so joins and permission checks never wait on external auth sync jobs.',
          ],
          [
            'Works embedded or remote',
            'Call the exact same auth plugin inside an embedded Rust binary or serve full HTTP auth routes from lotaki-server.',
          ],
        ]}
      />
    </>
  );
}
