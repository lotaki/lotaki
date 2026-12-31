import { Mark } from '@/components/site/icon';
import { PAGES } from '@/components/site/pages';
import { PageFocus } from '@/components/site/shell';
import { appName } from '@/lib/shared';
import { getSource } from '@/lib/source';
import { LotakiLayout } from '@/themes/lotaki/layout';

export default async function Layout({ children }: LayoutProps<'/docs'>) {
  return (
    <LotakiLayout
      tree={(await getSource()).getPageTree()}
      brand={
        <>
          <Mark />
          {appName}
        </>
      }
      stage="Rust database"
      links={PAGES}
    >
      <PageFocus on="nd-page" />
      {children}
    </LotakiLayout>
  );
}
