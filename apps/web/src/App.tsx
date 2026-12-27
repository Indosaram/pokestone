import { useMemo, useState } from 'react';
import { BattlefieldCanvas } from './boards/BattlefieldCanvas';
import type { SlotOccupant } from './boards/boardManager';
import { BOARD_THEMES, getBoardTheme, type BoardThemeId } from './boards/boardThemes';

const DEMO_OCCUPANTS: SlotOccupant[] = [
  { slotId: 'opponent-hero', dexId: 150, name: 'Mewtwo', finish: 'normal' },
  { slotId: 'player-hero', dexId: 6, name: 'Charizard', finish: 'golden' },
  { slotId: 'opponent-1', dexId: 94, name: 'Gengar', finish: 'normal' },
  { slotId: 'opponent-3', dexId: 130, name: 'Gyarados', finish: 'golden' },
  { slotId: 'opponent-5', dexId: 376, name: 'Metagross', finish: 'normal' },
  { slotId: 'player-1', dexId: 25, name: 'Pikachu', finish: 'golden' },
  { slotId: 'player-3', dexId: 700, name: 'Sylveon', finish: 'normal' },
  { slotId: 'player-5', dexId: 3, name: 'Venusaur', finish: 'normal' },
];

const FULL_BOARD_OCCUPANTS: SlotOccupant[] = [
  { slotId: 'opponent-hero', dexId: 150, name: 'Mewtwo', finish: 'normal' },
  { slotId: 'player-hero', dexId: 6, name: 'Charizard', finish: 'golden' },
  { slotId: 'opponent-0', dexId: 65, name: 'Alakazam', finish: 'normal' },
  { slotId: 'opponent-1', dexId: 94, name: 'Gengar', finish: 'normal' },
  { slotId: 'opponent-2', dexId: 130, name: 'Gyarados', finish: 'golden' },
  { slotId: 'opponent-3', dexId: 376, name: 'Metagross', finish: 'normal' },
  { slotId: 'opponent-4', dexId: 658, name: 'Greninja', finish: 'normal' },
  { slotId: 'opponent-5', dexId: 149, name: 'Dragonite', finish: 'golden' },
  { slotId: 'opponent-6', dexId: 143, name: 'Snorlax', finish: 'normal' },
  { slotId: 'player-0', dexId: 25, name: 'Pikachu', finish: 'golden' },
  { slotId: 'player-1', dexId: 700, name: 'Sylveon', finish: 'normal' },
  { slotId: 'player-2', dexId: 3, name: 'Venusaur', finish: 'normal' },
  { slotId: 'player-3', dexId: 9, name: 'Blastoise', finish: 'normal' },
  { slotId: 'player-4', dexId: 59, name: 'Arcanine', finish: 'golden' },
  { slotId: 'player-5', dexId: 131, name: 'Lapras', finish: 'normal' },
  { slotId: 'player-6', dexId: 212, name: 'Scizor', finish: 'normal' },
];

function BattlefieldMockupShowcase() {
  const initialBoard = useMemo<BoardThemeId>(() => {
    if (typeof window === 'undefined') return BOARD_THEMES[0].id;
    const param = new URLSearchParams(window.location.search).get('board') as BoardThemeId | null;
    if (param && BOARD_THEMES.some((t) => t.id === param)) {
      return param;
    }
    return BOARD_THEMES[0].id;
  }, []);

  const [themeId, setThemeId] = useState<BoardThemeId>(initialBoard);
  const [fullBoard, setFullBoard] = useState(false);
  const [showPerfHud, setShowPerfHud] = useState(true);
  const activeTheme = getBoardTheme(themeId);

  return (
    <main
      className="min-h-screen w-full px-4 py-4 md:px-8 md:py-5 flex flex-col items-center justify-center"
      style={{
        background: 'radial-gradient(circle at 50% 20%, #443326 0%, #2a1f17 65%, #1d150f 100%)',
        color: '#f3e7d1',
      }}
    >
      <div className="w-full max-w-[1280px] flex flex-col gap-3">
        {/* Compact Carved-Wood Tabletop Header & 9-Board Switcher */}
        <header
          className="flex flex-wrap items-center justify-between gap-2 rounded-xl border-2 px-4 py-2.5 shadow-lg"
          style={{
            backgroundColor: '#3a2b1f',
            borderColor: '#b88f46',
          }}
        >
          <div className="flex items-center gap-3">
            <span
              className="rounded-full border px-2.5 py-0.5 text-[11px] font-bold uppercase tracking-wider"
              style={{
                backgroundColor: '#543c29',
                borderColor: '#c9a055',
                color: '#f7e5be',
              }}
            >
              Non-Commercial Fan-Game
            </span>
            <div>
              <h1 className="text-base font-bold tracking-tight text-amber-100 leading-none">
                Pokestone — {activeTheme.name}
              </h1>
              <p className="mt-0.5 text-xs text-amber-200/75">
                {activeTheme.region} · {activeTheme.trainerName} ({activeTheme.primaryType})
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              data-testid="toggle-full-board"
              onClick={() => setFullBoard((prev) => !prev)}
              className="rounded-lg border px-2.5 py-1 text-xs font-semibold transition hover:brightness-110"
              style={{
                backgroundColor: fullBoard ? '#8f5f2c' : '#4f3a28',
                borderColor: '#c9a055',
                color: '#f7ebd4',
              }}
            >
              {fullBoard ? '16 Rigs (Full Board)' : '8 Rigs (Demo)'}
            </button>
          </div>
        </header>

        {/* 9 Battlefields Carved Selector Strip */}
        <nav
          aria-label="Battlefield themes"
          className="grid grid-cols-3 gap-1.5 sm:grid-cols-5 lg:grid-cols-9"
        >
          {BOARD_THEMES.map((board) => {
            const selected = board.id === themeId;
            return (
              <button
                key={board.id}
                type="button"
                data-testid={`board-tab-${board.id}`}
                aria-pressed={selected}
                onClick={() => setThemeId(board.id)}
                className="truncate rounded-lg border-2 px-2 py-1.5 text-xs font-semibold shadow-sm transition hover:brightness-110"
                style={{
                  backgroundColor: selected ? board.palette.inlayAccent : '#3e2e22',
                  borderColor: selected ? '#f0cb78' : '#7a5c3c',
                  color: selected ? '#fff8eb' : '#e6d7be',
                }}
              >
                {board.index}. {board.name.split(' ')[0]}
              </button>
            );
          })}
        </nav>

        {/* Strict 16:9 Horizontal Hearthstone Tabletop Stage */}
        <BattlefieldCanvas
          themeId={themeId}
          occupants={fullBoard ? FULL_BOARD_OCCUPANTS : DEMO_OCCUPANTS}
          showPerfHud={showPerfHud}
          onTogglePerfHud={() => setShowPerfHud((prev) => !prev)}
        />
      </div>
    </main>
  );
}

export default function App() {
  const isMockup =
    typeof window !== 'undefined' && window.location.pathname.startsWith('/mockup');

  if (isMockup) {
    return <BattlefieldMockupShowcase />;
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
        <a
          href="/mockup"
          className="mt-5 inline-block rounded-lg border-2 px-4 py-2 text-sm font-semibold transition hover:brightness-110"
          style={{
            backgroundColor: '#8c5e2b',
            borderColor: '#deb25b',
            color: '#fff7e6',
          }}
        >
          Open 9-Battlefield Tabletop Mockup
        </a>
      </div>
    </main>
  );
}
