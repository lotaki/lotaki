import Link from 'next/link';
import { githubUrl } from '@/lib/shared';
import { Mark } from './icon';
import { PLATFORM_PAGES } from './pages';

export function Footer() {
  return (
    <footer>
      <div className="in">
        <div>
          <Link className="logo" href="/">
            <Mark />
            Lotaki
          </Link>
          <p className="mu">The Rust database for apps and AI agents. Open source under Apache 2.0.</p>
        </div>
        <div>
          <h2>Platform</h2>
          <ul>
            {PLATFORM_PAGES.map(([href, name]) => (
              <li key={href}>
                <Link href={href}>{name}</Link>
              </li>
            ))}
            <li>
              <Link href="/agents">Agents</Link>
            </li>
          </ul>
        </div>
        <div>
          <h2>Developers</h2>
          <ul>
            <li>
              <Link href="/docs">Documentation</Link>
            </li>
            <li>
              <Link href="/plan">Roadmap</Link>
            </li>
            <li>
              <a href={githubUrl}>Lotaki on GitHub</a>
            </li>
          </ul>
        </div>
      </div>
    </footer>
  );
}
