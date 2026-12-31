import localFont from 'next/font/local';
import type { ReactNode } from 'react';
import '../core/colors.css';
import '../core/studio.css';
import '../core/small.css';
import { first } from '../core/first';
import { facts } from './facts';
import { StudioApp } from './studio-app';

const sans = localFont({ src: './fonts/instrument-sans.woff2', variable: '--font-instrument', weight: '400 700' });
const mono = localFont({ src: './fonts/jetbrains-mono.woff2', variable: '--font-jetbrains', weight: '100 800' });

const { name, mark } = facts.brand;
const icon = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 36 36">${mark
  .map(([color, shape]) => `<path fill="${color}" d="${shape}"/>`)
  .join('')}</svg>`;

export const metadata = {
  title: { default: name, template: `%s | ${name}` },
  description: 'Look after your data in Lotaki. Lotaki is still in design, and this runs on example data.',
  icons: `data:image/svg+xml,${encodeURIComponent(icon)}`,
};

/** The theme, when the edition decides it. */
const fixed = facts.fixed['lotaki-studio-theme'];
/** Before anything is drawn, or a page in the theme you chose would start in the other one. See core/theme.ts. */
const theme = `try { document.documentElement.dataset.theme = localStorage.getItem('lotaki-studio-theme') ?? '' } catch {}`;

/** The app lives here and not in the page, so it stays when you go from one page to another. */
export default function Layout({ children }: { children: ReactNode }) {
  return (
    <html
      lang="en"
      className={`${sans.variable} ${mono.variable}`}
      data-theme={fixed}
      suppressHydrationWarning
    >
      <body>
        {!fixed && <script dangerouslySetInnerHTML={{ __html: theme }} />}
        <StudioApp />
        <script dangerouslySetInnerHTML={{ __html: first(facts.fixed) }} />
        {children}
      </body>
    </html>
  );
}
