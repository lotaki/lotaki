import { Footer } from '@/components/site/footer';
import { Nav } from '@/components/site/nav';
import { Shell } from '@/components/site/shell';
import '@/components/site/site.css';

export default function Layout({ children }: LayoutProps<'/'>) {
  return (
    <Shell>
      <Nav />
      <main id="main" tabIndex={-1}>
        {children}
      </main>
      <Footer />
    </Shell>
  );
}
