import type { Metadata } from 'next';
import { RootProvider } from 'fumadocs-ui/provider/next';
import './global.css';
import { Instrument_Sans, JetBrains_Mono } from 'next/font/google';
import { appName } from '@/lib/shared';

const sans = Instrument_Sans({ subsets: ['latin'], variable: '--font-instrument' });
const mono = JetBrains_Mono({ subsets: ['latin'], variable: '--font-jetbrains' });

export const metadata: Metadata = {
  metadataBase: new URL(process.env.NEXT_PUBLIC_SITE_URL ?? 'https://lotaki.dev'),
  title: { default: appName, template: `%s | ${appName}` },
  description:
    'Your data, and how it got there. A database written in Rust for people and AI agents, in active development.',
  icons: {
    icon: [
      { url: '/favicon.ico', sizes: 'any' },
      { url: '/favicon-16x16.png', type: 'image/png', sizes: '16x16' },
      { url: '/favicon-32x32.png', type: 'image/png', sizes: '32x32' },
    ],
    apple: [{ url: '/apple-touch-icon.png', sizes: '180x180', type: 'image/png' }],
  },
  manifest: '/site.webmanifest',
  openGraph: {
    title: appName,
    description:
      'Your data, and how it got there. A database written in Rust for people and AI agents.',
    images: [{ url: '/og.png', width: 1200, height: 630, alt: 'Lotaki' }],
  },
  twitter: {
    card: 'summary_large_image',
    title: appName,
    description:
      'Your data, and how it got there. A database written in Rust for people and AI agents.',
    images: ['/og.png'],
  },
};

export default function Layout({ children }: LayoutProps<'/'>) {
  return (
    <html
      lang="en"
      className={`${sans.variable} ${mono.variable} font-sans`}
      suppressHydrationWarning
    >
      <body className="flex flex-col min-h-screen">
        <RootProvider theme={{ defaultTheme: 'dark' }}>{children}</RootProvider>
      </body>
    </html>
  );
}
