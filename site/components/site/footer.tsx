import Link from 'next/link';
import { githubUrl } from '@/lib/shared';
import { Mark } from './icon';
import { PAGES } from './pages';

export function Footer() {
  return (
    <footer>
      <div className="in">
        <div>
          <Link className="logo" href="/">
            <Mark />
            Lotaki
          </Link>
          <p className="mu">A database in design, December 2026</p>
        </div>
        <div>
          <h2>Lotaki</h2>
          <ul>
            {PAGES.map(([href, name]) => (
              <li key={href}>
                <Link href={href}>{name}</Link>
              </li>
            ))}
          </ul>
        </div>
        <div>
          <h2>Project</h2>
          <ul>
            <li>
              <Link href="/plan">The plan</Link>
            </li>
            <li>
              <a href={githubUrl}>xraph on GitHub</a>
            </li>
          </ul>
        </div>
      </div>
    </footer>
  );
}
