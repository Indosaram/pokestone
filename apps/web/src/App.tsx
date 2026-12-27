import { CardsShowcase } from './components/CardsShowcase';

function isCardsPreviewRoute(): boolean {
  if (typeof window === 'undefined') return false;
  const params = new URLSearchParams(window.location.search);
  return (
    window.location.pathname === '/cards-preview' ||
    window.location.hash === '#/cards-preview' ||
    params.get('preview') === 'cards'
  );
}

export default function App() {
  if (isCardsPreviewRoute()) {
    return <CardsShowcase />;
  }

  return (
    <main className="min-h-screen bg-slate-950 text-slate-100 flex flex-col items-center justify-center p-6">
      <div className="max-w-xl w-full rounded-2xl border border-slate-800 bg-slate-900/80 p-8 shadow-xl">
        <span className="inline-block rounded-full bg-amber-500/15 px-3 py-1 text-xs font-semibold uppercase tracking-wider text-amber-300">
          Non-Commercial Fan-Game
        </span>
        <h1 className="mt-4 text-3xl font-bold tracking-tight text-white">
          Pokestone
        </h1>
        <p className="mt-2 text-sm text-slate-300">
          Authoritative Rust rules engine + performance-first WebGL2 &amp; React 19 client.
        </p>
      </div>
    </main>
  );
}
