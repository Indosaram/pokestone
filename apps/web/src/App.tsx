import { CardsShowcase } from './components/CardsShowcase';
import { MockupPage } from './pages/MockupPage';

export default function App() {
  const pathname = typeof window !== 'undefined' ? window.location.pathname : '/';
  const search = typeof window !== 'undefined' ? window.location.search : '';
  const params = new URLSearchParams(search);

  if (pathname.startsWith('/mockup')) {
    return <MockupPage />;
  }

  if (pathname.startsWith('/cards-preview') || params.get('preview') === 'cards') {
    return <CardsShowcase />;
  }

  return (
    <main
      className="min-h-screen flex flex-col items-center justify-center p-6"
      style={{
        background: 'radial-gradient(circle at 50% 20%, #443326 0%, #261c15 70%)',
        color: '#f3e7d1',
      }}
    >
      <div
        className="max-w-xl w-full rounded-2xl border-2 p-8 shadow-2xl"
        style={{
          backgroundColor: '#382a1e',
          borderColor: '#b88f46',
        }}
      >
        <span
          className="inline-block rounded-full border px-3 py-1 text-xs font-semibold uppercase tracking-wider"
          style={{
            backgroundColor: '#523b28',
            borderColor: '#c9a055',
            color: '#f5dfa8',
          }}
        >
          Non-Commercial Fan-Game
        </span>
        <h1 className="mt-4 text-3xl font-bold tracking-tight text-amber-100">
          Pokestone
        </h1>
        <p className="mt-2 text-sm text-amber-100/80">
          Authoritative Rust rules engine + performance-first WebGL2 &amp; React 19 client.
        </p>
        <div className="mt-5 flex flex-wrap gap-3">
          <a
            href="/mockup"
            className="inline-block rounded-lg border-2 px-4 py-2 text-sm font-semibold transition hover:brightness-110"
            style={{
              backgroundColor: '#8c5e2b',
              borderColor: '#deb25b',
              color: '#fff7e6',
            }}
          >
            Open Interactive Tabletop Mockup
          </a>
          <a
            href="/cards-preview"
            className="inline-block rounded-lg border-2 px-4 py-2 text-sm font-semibold transition hover:brightness-110"
            style={{
              backgroundColor: '#4f3722',
              borderColor: '#b89252',
              color: '#f5e6c8',
            }}
          >
            Cards &amp; Type Burst Preview
          </a>
        </div>
      </div>
    </main>
  );
}
